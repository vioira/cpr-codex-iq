use crate::{
    domain::{
        Account, Action, Concurrency, Effort, HISTORY, Ledger, MAX_CONCURRENCY, Question, Spec,
        Status, Submission,
    },
    exam::{PUZZLE, RP040, Report, Sample, Verdict, request_body, rounds},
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
    let manifest = crate::manifest().unwrap();
    assert_eq!(gateway_plugin_sdk::PROTOCOL_VERSION, 9);
    let hosts = manifest.engines.codex_proxy_rs;
    assert!(hosts.matches(&"3.70.0".parse().unwrap()));
    assert!(!hosts.matches(&"3.69.0".parse().unwrap()));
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
    let running = queue.next_ready().unwrap().start();
    assert_eq!(running.account.id, "a");
    assert!(queue.next_ready().is_none());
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
        vec![running.id]
    );
    assert_eq!(queue.pending[0].status, Status::Cancelling);
    assert!(
        submit(
            &mut queue,
            submission("batch-cc", Question::Pompeii, &["a"])
        )
        .is_err()
    );
    let mut cancelled = queue.take_active(running.id).unwrap();
    cancelled.status = Status::Cancelled;
    queue.archive(cancelled);
    submit(
        &mut queue,
        submission("batch-cc", Question::Pompeii, &["a"]),
    )
    .unwrap();
    assert_eq!(queue.next_ready().unwrap().start().account.id, "b");
}

#[test]
fn concurrency_is_bounded_and_old_queues_still_run_serially() {
    use serde_json::{from_value, json, to_value};
    let mut old = to_value(Ledger::default()).unwrap();
    old.as_object_mut().unwrap().remove("concurrency");
    let mut queue: Ledger = from_value(old).unwrap();
    assert_eq!(to_value(queue.concurrency).unwrap(), 1);
    for invalid in [
        json!(0),
        json!(-1),
        json!(6),
        json!(1.5),
        json!("2"),
        json!(null),
    ] {
        assert!(
            from_value::<Action>(json!({
                "action":"setConcurrency", "concurrency": invalid
            }))
            .is_err()
        );
    }
    for value in 1..=MAX_CONCURRENCY {
        queue.apply(
            from_value(json!({
                "action":"setConcurrency", "concurrency": value
            }))
            .unwrap(),
        );
        let saved: Ledger = from_value(to_value(&queue).unwrap()).unwrap();
        assert_eq!(to_value(saved.concurrency).unwrap(), value);
    }
}

#[test]
fn out_of_order_completion_refills_only_available_slots() {
    let mut queue = Ledger::default();
    submit(
        &mut queue,
        submission("batch-aa", Question::Candy, &["a", "b", "c", "d", "e", "f"]),
    )
    .unwrap();
    queue.apply(Action::SetConcurrency {
        concurrency: Concurrency::try_from(2).unwrap(),
    });
    let a = queue.next_ready().unwrap().start();
    let b = queue.next_ready().unwrap().start();
    assert!(queue.next_ready().is_none());
    assert!(queue.take_active(queue.pending[2].id).is_none());
    let mut second = queue.take_active(b.id).unwrap();
    second.status = Status::Completed;
    queue.archive(second);
    assert_eq!(queue.pending[0].id, a.id);
    assert_eq!(queue.history[0].id, b.id);
    assert!(queue.take_active(b.id).is_none());
    let c = queue.next_ready().unwrap().start();
    assert_eq!(c.account.id, "c");
    queue.apply(Action::SetConcurrency {
        concurrency: Concurrency::default(),
    });
    assert!(queue.next_ready().is_none());
    assert_eq!(queue.take_active(c.id).unwrap().status, Status::Running);
    assert!(queue.next_ready().is_none());
    assert_eq!(queue.apply(Action::Cancel { id: a.id }), vec![a.id]);
    assert!(queue.next_ready().is_none());
    assert_eq!(queue.take_active(a.id).unwrap().status, Status::Cancelling);
    assert_eq!(queue.next_ready().unwrap().account.id, "d");
}

#[test]
fn refreshing_access_preserves_order_pause_and_cancellation() {
    let mut queue = Ledger::default();
    submit(
        &mut queue,
        submission("refresh1", Question::Candy, &["a", "b", "c", "d"]),
    )
    .unwrap();
    queue.apply(Action::SetConcurrency {
        concurrency: Concurrency::try_from(3).unwrap(),
    });
    let a = queue.next_ready().unwrap().start();
    let b = queue.next_ready().unwrap().start();
    let c = queue.next_ready().unwrap().start();
    queue.apply(Action::Pause);
    queue.apply(Action::Cancel { id: b.id });
    assert!(queue.defer_unstarted(c.id));
    assert!(queue.defer_unstarted(a.id));
    assert!(!queue.defer_unstarted(b.id));
    assert!(!queue.defer_unstarted(a.id));
    assert!(queue.paused);
    assert_eq!(queue.pending[0].id, b.id);
    assert_eq!(queue.pending[0].status, Status::Cancelling);
    assert!(queue.pending.iter().skip(1).all(|j| j.started_at.is_none()));
    assert!(queue.interrupt());
    assert_eq!(queue.history.len(), 1);
    assert_eq!(queue.history[0].id, b.id);
    queue.apply(Action::Resume);
    assert_eq!(queue.next_ready().unwrap().start().id, a.id);
    assert_eq!(queue.next_ready().unwrap().start().id, c.id);
    assert_eq!(queue.next_ready().unwrap().start().account.id, "d");
}

#[test]
fn lowering_concurrency_from_three_to_one_keeps_running_jobs_and_queues_the_rest() {
    let mut queue = Ledger::default();
    submit(
        &mut queue,
        submission("batch-aa", Question::Candy, &["a", "b", "c", "d", "e"]),
    )
    .unwrap();
    queue.apply(Action::SetConcurrency {
        concurrency: Concurrency::try_from(3).unwrap(),
    });
    let a = queue.next_ready().unwrap().start();
    let b = queue.next_ready().unwrap().start();
    let c = queue.next_ready().unwrap().start();
    assert!(queue.next_ready().is_none());

    let stopped = queue.apply(Action::SetConcurrency {
        concurrency: Concurrency::default(),
    });
    assert!(stopped.is_empty());
    for original in [b, a, c] {
        assert!(queue.next_ready().is_none());
        let job = queue.take_active(original.id).unwrap();
        assert_eq!(job.status, Status::Running);
        assert_eq!(job.started_at, original.started_at);
    }
    for expected in ["d", "e"] {
        let job = queue.next_ready().unwrap().start();
        assert_eq!(job.account.id, expected);
        assert!(queue.next_ready().is_none());
        queue.take_active(job.id).unwrap();
    }
    assert!(queue.pending.is_empty());
}

#[test]
fn cancelling_and_restarting_preserves_every_active_account() {
    let mut queue = Ledger::default();
    let batch = submit(
        &mut queue,
        submission("batch-aa", Question::Fingerprint, &["a", "b", "c"]),
    )
    .unwrap();
    submit(
        &mut queue,
        submission("batch-bb", Question::Candy, &["d", "e", "f"]),
    )
    .unwrap();
    queue.apply(Action::SetConcurrency {
        concurrency: Concurrency::try_from(5).unwrap(),
    });
    let mut ids = vec![];
    while let Some(job) = queue.next_ready() {
        ids.push(job.start().id);
    }
    assert_eq!(ids.len(), 5);
    assert_eq!(queue.apply(Action::CancelBatch { batch }), ids[..3]);
    assert_eq!(queue.pending[3].status, Status::Running);
    assert!(queue.next_ready().is_none());
    let mut all = queue.clone();
    assert_eq!(all.apply(Action::CancelAll { revision: 1 }), ids);
    assert_eq!(all.pending.len(), 5);
    assert_eq!(all.history[0].account.id, "f");
    assert!(
        all.pending
            .iter()
            .all(|job| job.status == Status::Cancelling)
    );
    assert!(queue.interrupt());
    assert!(!queue.interrupt());
    assert!(queue.paused);
    assert_eq!(queue.history.len(), 5);
    assert!(
        queue
            .history
            .iter()
            .all(|job| job.status == Status::Interrupted)
    );
    assert_eq!(queue.pending.len(), 1);
    assert_eq!(queue.pending[0].account.id, "f");
}

#[test]
fn request_replay_and_restarts_do_not_charge_twice() {
    let mut queue = Ledger::default();
    let first = || submission("batch-aa", Question::Pelican, &["a", "b"]);
    let id = submit(&mut queue, first()).unwrap();
    queue.next_ready().unwrap().start();
    let mut saved: Ledger = serde_json::from_slice(&serde_json::to_vec(&queue).unwrap()).unwrap();
    saved.interrupt();
    assert_eq!(saved.history[0].status, Status::Interrupted);
    assert_eq!(submit(&mut saved, first()).unwrap(), id);
    assert_eq!(saved.pending.len(), 1);
    assert!(saved.paused && saved.next_ready().is_none());
    saved.apply(Action::Resume);
    assert_eq!(saved.next_ready().unwrap().start().account.id, "b");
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
    assert!(queue.next_ready().is_none());
    assert_eq!(queue.history.len(), 2);
    queue.apply(Action::Resume);
    assert_eq!(queue.next_ready().unwrap().start().account.id, "c");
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
        let id = queue.next_ready().unwrap().start().id;
        let mut job = queue.take_active(id).unwrap();
        job.status = Status::Completed;
        job.slot = Some(queue.free_slot().unwrap());
        queue.archive(job);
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
    let mut job = ledger.next_ready().unwrap().start();
    let rounds = rounds(job.spec.question).unwrap();
    assert_eq!(rounds.len(), job.spec.question.calls());
    let mut seen = std::collections::HashSet::new();
    for round in &rounds {
        let prompt = &round.prompt;
        let count = round.expected_count.unwrap();
        assert!((292..=332).contains(&count) && seen.insert(count));
        assert!(prompt.contains(&count.to_string()));
        let body = request_body(&job, prompt);
        assert_eq!(body["model"], "gpt-test");
        assert_eq!(body["reasoning"], serde_json::json!({"effort": "high"}));
        assert_eq!(body["tools"], serde_json::json!([]));
        assert_eq!(body["store"], false);
        assert!(body.get("previous_response_id").is_none());
        assert_eq!(body["input"].as_array().unwrap().len(), 1);
        assert_eq!(body["input"][0]["content"].as_array().unwrap().len(), 1);
    }
    job.spec.effort = Effort::Auto;
    let body = request_body(&job, &rounds[0].prompt);
    assert!(body.get("reasoning").is_none());
    assert_eq!(body["tools"], serde_json::json!([]));
}

#[test]
fn persistent_selection_survives_reload_and_uses_the_hosted_clock_without_effort() {
    use serde_json::{from_value, json, to_value};
    let mut ledger = Ledger::default();
    let mut request = submission("batch-aa", Question::Candy, &["a"]);
    request.spec.model = "gpt-6.3-astra".into();
    request.spec.effort = Effort::Persistent;
    submit(&mut ledger, request).unwrap();
    let saved = to_value(&ledger).unwrap();
    assert_eq!(saved["preferences"]["effort"], "persistent");
    let mut restored: Ledger = from_value(saved).unwrap();
    let job = restored.next_ready().unwrap().start();
    let body = request_body(&job, "测试");
    assert_eq!(body["model"], "gpt-6.3-astra");
    assert_eq!(
        body["reasoning"],
        json!({"experimental": {"persistent": {"deadline": "24h"}}})
    );
    assert_eq!(body["tools"], json!([{"type": "clock"}]));
    assert_eq!(body["stream"], true);
    assert_eq!(body["store"], false);
}

#[test]
fn pompeii_requests_use_the_selected_built_in_image() {
    use base64::{Engine as _, engine::general_purpose::STANDARD};

    for (rp040, prefix, expected) in [
        (false, "data:image/jpeg;base64,", PUZZLE),
        (true, "data:image/png;base64,", RP040),
    ] {
        let mut ledger = Ledger::default();
        let mut request = submission("batch-aa", Question::Pompeii, &["a"]);
        request.spec.rp040 = rp040;
        submit(&mut ledger, request).unwrap();
        let mut ledger: Ledger =
            serde_json::from_value(serde_json::to_value(ledger).unwrap()).unwrap();
        let job = ledger.next_ready().unwrap().start();
        let body = request_body(&job, "拼图");
        let content = body["input"][0]["content"].as_array().unwrap();
        assert_eq!(content.len(), 2);
        assert_eq!(content[0]["text"], "拼图");
        assert_eq!(content[1]["type"], "input_image");
        assert_eq!(content[1]["detail"], "high");
        let url = content[1]["image_url"].as_str().unwrap();
        let image = STANDARD.decode(url.strip_prefix(prefix).unwrap()).unwrap();
        assert!(image == expected);
    }
}

#[test]
fn verdict_does_not_treat_missing_usage_as_zero() {
    let mut ledger = Ledger::default();
    submit(&mut ledger, submission("batch-aa", Question::Candy, &["a"])).unwrap();
    let mut job = ledger.next_ready().unwrap().start();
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
        req.spec.effort = Effort::Persistent;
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
            let id = queue.next_ready().unwrap().start().id;
            let mut job = queue.take_active(id).unwrap();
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
            queue.archive(job);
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
    assert!(!report.samples[0].recovered);
    assert!(report.samples[0].prompt.is_none());
}

#[tokio::test]
async fn only_a_complete_legacy_validation_failure_can_be_rescored() {
    use crate::fingerprint::{analyze, can_rescore, rescore};
    let mut ledger = Ledger::default();
    submit(
        &mut ledger,
        submission("legacy-aa", Question::Fingerprint, &["a"]),
    )
    .unwrap();
    let mut job = ledger.next_ready().unwrap().start();
    job.status = Status::Failed;
    job.summary = "第 3 轮 · 请求未通过校验，请检查模型、推理强度和题目类型".into();
    let texts: Vec<String> =
        serde_json::from_str(include_str!("../../tests/dubias-sample.json")).unwrap();
    let mut report = Report::new(job.id);
    for (i, text) in texts.iter().enumerate() {
        report.samples.push(Sample {
            request_id: format!("req-{i}"),
            expected_count: Some(300 + i),
            text: text.clone(),
            complete: i < 2,
            ..Sample::default()
        });
    }
    report.fingerprint = analyze(&report.samples).await;
    assert_eq!(report.fingerprint.as_ref().unwrap().used, 2);
    assert!(rescore(&job, &mut report).await.is_err());
    report.samples[2].text.push_str(&texts[0]);
    let saved = serde_json::to_value(&report).unwrap();
    let mut legacy: Report = serde_json::from_value(saved.clone()).unwrap();
    assert!(legacy.samples.iter().all(|s| !s.complete));
    assert!(can_rescore(&job, &legacy));
    let mut other = job.clone();
    other.status = Status::Cancelled;
    assert!(!can_rescore(&other, &legacy));
    other.status = Status::Failed;
    other.summary.push_str("（HTTP 400）");
    assert!(!can_rescore(&other, &legacy));
    legacy.samples[2].truncated = true;
    assert!(!can_rescore(&job, &legacy));
    legacy.samples[2].truncated = false;
    rescore(&job, &mut legacy).await.unwrap();
    assert_eq!(legacy.fingerprint.as_ref().unwrap().used, 3);
    assert!(legacy.samples[2].recovered);
    assert!(!can_rescore(&job, &legacy));
    legacy.summarize(&mut job, true);
    assert!(matches!(legacy.verdict, Some(Verdict::Fingerprint)));
    assert_eq!(job.tokens.output, None);
    let mut updated = serde_json::to_value(&legacy).unwrap();
    updated["samples"][2]
        .as_object_mut()
        .unwrap()
        .remove("recovered");
    assert_eq!(updated["samples"], saved["samples"]);
}
