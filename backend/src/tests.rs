use crate::{
    domain::{Account, Action, Effort, HISTORY, Ledger, Question, Spec, Status, Submission},
    exam::{Report, Sample, Verdict, prompts, request_body, rp040_data},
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
    let rounds = prompts(job.spec.question);
    assert_eq!(rounds.len(), job.spec.question.calls());
    for (prompt, count) in rounds.iter().zip([309, 321, 337]) {
        assert!(prompt.contains(&count.to_string()));
        let body = request_body(&job, prompt, None).unwrap();
        assert_eq!(body["model"], "gpt-test");
        assert_eq!(body["reasoning"]["effort"], "high");
        assert_eq!(body["store"], false);
        assert!(body.get("previous_response_id").is_none());
        assert_eq!(body["input"].as_array().unwrap().len(), 1);
    }
    job.spec.effort = Effort::Auto;
    let body = request_body(&job, &rounds[0], None).unwrap();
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
