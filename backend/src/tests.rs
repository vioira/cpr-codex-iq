use crate::{
    domain::{Account, Action, Effort, HISTORY, Ledger, Question, Spec, Status, Submission},
    exam::{Report, Sample, Verdict, request_body, rounds, rp040_data},
};

fn submission(nonce: &str, question: Question, ids: &[&str]) -> Submission {
    Submission {
        nonce: nonce.into(),
        spec: Spec {
            question,
            client_key_id: "client-1".into(),
            model: "gpt-test".into(),
            effort: Effort::High,
            rp040: false,
        },
        account_ids: ids.iter().map(|id| id.to_string()).collect(),
    }
}

fn submit(ledger: &mut Ledger, request: Submission) -> Result<u64, &'static str> {
    request.validate()?;
    let accounts = request
        .account_ids
        .iter()
        .map(|id| Account {
            id: id.clone(),
            name: format!("测试账号 {id}"),
        })
        .collect();
    ledger.enqueue(request, accounts)
}

#[test]
fn official_manifest_can_register_both_capabilities() {
    assert!(crate::manifest().is_ok());
    assert!(crate::plugin().is_ok());
}

#[test]
fn simultaneous_batches_reject_the_whole_conflicting_selection() {
    let mut queue = Ledger::default();
    submit(
        &mut queue,
        submission("batch-aa", Question::Candy, &["a", "b"]),
    )
    .unwrap();
    let running = queue.start().unwrap();
    assert_eq!(running.account.id, "a");
    assert!(queue.start().is_none());
    for id in ["a", "b"] {
        assert!(
            submit(
                &mut queue,
                submission("batch-bb", Question::Fingerprint, &["c", id])
            )
            .is_err()
        );
    }
    assert_eq!(queue.pending.len(), 2);
    assert_eq!(
        queue.apply(Action::Cancel { id: running.id }),
        Some(running.id)
    );
    assert_eq!(queue.first().unwrap().status, Status::Cancelling);
    assert!(
        submit(
            &mut queue,
            submission("batch-cc", Question::Pompeii, &["a"])
        )
        .is_err()
    );
    queue.finish(queue.first().unwrap().clone());
    submit(
        &mut queue,
        submission("batch-cc", Question::Pompeii, &["a"]),
    )
    .unwrap();
    assert_eq!(queue.start().unwrap().account.id, "b");
}

#[test]
fn request_replay_and_restarts_do_not_charge_twice() {
    let mut queue = Ledger::default();
    let first = || submission("batch-aa", Question::Pelican, &["a", "b"]);
    let id = submit(&mut queue, first()).unwrap();
    queue.start().unwrap();
    let mut saved: Ledger = serde_json::from_slice(&serde_json::to_vec(&queue).unwrap()).unwrap();
    saved.interrupt();
    assert_eq!(saved.history[0].status, Status::Interrupted);
    assert_eq!(submit(&mut saved, first()).unwrap(), id);
    assert_eq!(saved.pending.len(), 1);
    assert!(saved.paused && saved.start().is_none());
    saved.apply(Action::Resume);
    assert_eq!(saved.start().unwrap().account.id, "b");
}

#[test]
fn pause_and_cancel_batch_keep_later_work() {
    let mut queue = Ledger::default();
    let batch = submit(
        &mut queue,
        submission("batch-aa", Question::Pelican, &["a", "b"]),
    )
    .unwrap();
    submit(&mut queue, submission("batch-bb", Question::Candy, &["c"])).unwrap();
    queue.apply(Action::Pause);
    queue.apply(Action::CancelBatch { batch });
    assert!(queue.start().is_none());
    assert_eq!(queue.history.len(), 2);
    queue.apply(Action::Resume);
    assert_eq!(queue.start().unwrap().account.id, "c");
    assert!(
        queue
            .history
            .iter()
            .all(|job| job.status == Status::Cancelled)
    );
}

#[test]
fn history_wrap_preserves_an_unreferenced_slot() {
    let mut queue = Ledger::default();
    for id in 0..HISTORY + 20 {
        let key = format!("queued-{id}");
        submit(&mut queue, submission(&key, Question::Candy, &["a"])).unwrap();
        let mut job = queue.start().unwrap();
        job.status = Status::Completed;
        job.slot = Some(queue.free_slot().unwrap());
        queue.finish(job);
    }
    assert_eq!(queue.history.len(), HISTORY);
    assert!(queue.free_slot().is_some());
    assert_eq!(queue.history.back().unwrap().id, 21);
}

#[test]
fn submissions_reject_duplicates_and_unexpected_variants() {
    assert!(
        submission("batch-aa", Question::Candy, &["b", "b"])
            .validate()
            .is_err()
    );
    assert!(
        submission("batch-aa", Question::Candy, &[])
            .validate()
            .is_err()
    );
    let mut req = submission("batch-aa", Question::Candy, &["b"]);
    req.spec.rp040 = true;
    assert!(req.validate().is_err());
    req.spec.rp040 = false;
    req.spec.model = "wrong\nmodel".into();
    assert!(req.validate().is_err());
}

#[test]
fn isolated_sample_requests_preserve_selection_without_saved_context() {
    let mut ledger = Ledger::default();
    submit(
        &mut ledger,
        submission("batch-aa", Question::Fingerprint, &["a"]),
    )
    .unwrap();
    let mut job = ledger.start().unwrap();
    let rounds = rounds(job.spec.question).unwrap();
    assert_eq!(rounds.len(), job.spec.question.calls());
    let mut seen = std::collections::HashSet::new();
    for round in &rounds {
        let prompt = &round.prompt;
        let count = round.expected_count.unwrap();
        assert!((292..=332).contains(&count) && seen.insert(count));
        assert!(prompt.contains(&count.to_string()));
        let body = request_body(&job, prompt, None).unwrap();
        assert_eq!(body["model"], "gpt-test");
        assert_eq!(body["reasoning"]["effort"], "high");
        assert_eq!(body["store"], false);
        assert!(body.get("previous_response_id").is_none());
        assert_eq!(body["input"].as_array().unwrap().len(), 1);
    }
    job.spec.effort = Effort::Auto;
    let body = request_body(&job, &rounds[0].prompt, None).unwrap();
    assert!(body.get("reasoning").is_none());
    job.spec.question = Question::Pompeii;
    job.spec.rp040 = true;
    assert!(request_body(&job, "拼图", None).is_none());
    assert!(rp040_data(&[0; 64]).is_none());
}

#[test]
fn verdict_does_not_treat_missing_usage_as_zero() {
    let mut ledger = Ledger::default();
    submit(&mut ledger, submission("batch-aa", Question::Candy, &["a"])).unwrap();
    let mut job = ledger.start().unwrap();
    let mut report = Report::new(job.id);
    report.samples.push(Sample {
        text: "答案：21".into(),
        ..Sample::default()
    });
    report.summarize(&mut job, true);
    assert!(matches!(
        report.verdict,
        Some(Verdict::Candy { correct: true, .. })
    ));
    assert_eq!(job.tokens.output, None);
}

#[test]
fn full_queue_and_history_fit_the_host_state_limit() {
    use crate::domain::{MAX_PENDING, Tokens};
    let mut queue = Ledger::default();
    for i in 0..(HISTORY + MAX_PENDING) {
        let id = format!("{i:0160}");
        let mut req = submission(&format!("{i:064}"), Question::Fingerprint, &[&id]);
        req.spec.client_key_id = "k".repeat(160);
        req.spec.model = "m".repeat(160);
        req.validate().unwrap();
        queue
            .enqueue(
                req,
                vec![Account {
                    id,
                    name: "测试账号含引号\"及换行\n".repeat(80),
                }],
            )
            .unwrap();
        if i < HISTORY {
            let mut job = queue.start().unwrap();
            job.finished_at = Some(u64::MAX);
            job.status = Status::Completed;
            job.observed_model = Some("r".repeat(160));
            job.tokens = Tokens {
                input: Some(u64::MAX),
                output: Some(u64::MAX),
                reasoning: Some(u64::MAX),
            };
            job.summary = "测".repeat(52);
            job.slot = queue.free_slot();
            queue.finish(job);
        }
    }
    assert_eq!(queue.history.len(), HISTORY);
    assert_eq!(queue.pending.len(), MAX_PENDING);
    assert_eq!(queue.receipts.len(), 128);
    assert!(
        submit(
            &mut queue,
            submission("overflow", Question::Candy, &["new"])
        )
        .is_err()
    );
    assert!(serde_json::to_vec(&queue).unwrap().len() < 256 * 1024);
}

#[test]
fn exhaustive_candy_inventory_proves_the_minimum() {
    // 枚举每种取法所能遇到的全部口味组合，标记无法保证配对的取法。
    let mut can_fail = [[false; 18]; 25];
    for apple in 0..=7 {
        for peach in 0..=9 {
            for melon in 0..=8 {
                for star_apple in 0..=7 {
                    for star_peach in 0..=6 {
                        if (apple > 0 && star_peach > 0) || (peach > 0 && star_apple > 0) {
                            continue;
                        }
                        for star_melon in 0..=4 {
                            can_fail[apple + peach + melon][star_apple + star_peach + star_melon] =
                                true;
                        }
                    }
                }
            }
        }
    }
    assert!(!can_fail[9][12]);
    for (round, choices) in can_fail.iter().enumerate() {
        for (star, &fails) in choices.iter().enumerate() {
            assert!(round + star >= 21 || fails);
        }
    }
}

#[test]
fn legacy_fingerprint_report_preserves_original_samples() {
    let report: Report = serde_json::from_value(serde_json::json!({
        "id": 10,
        "verdict": {"kind": "fingerprint"},
        "samples": [{
            "requestId": "req_old", "observedModel": null, "text": "1,2,3",
            "tokens": {"input": 5, "output": 3, "reasoning": null},
            "elapsedMs": 100, "firstTextMs": 10, "expectedCount": 309
        }]
    }))
    .unwrap();
    assert!(report.fingerprint.is_none());
    assert!(matches!(report.verdict, Some(Verdict::Fingerprint)));
    assert_eq!(report.samples[0].text, "1,2,3");
    assert!(!report.samples[0].truncated);
    assert!(report.samples[0].prompt.is_none());
}
