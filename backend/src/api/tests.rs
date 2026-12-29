use super::{Problem, ResultBody, queries, registration, sync};
use crate::{
    domain::{Account, Effort, Job, Ledger, Question, Spec, Status},
    views::{View, Views},
    worker::Queue,
};
use serde_json::{Value, from_slice, from_value, json};
use std::{collections::HashSet, sync::Arc, time::Duration};
use tokio::time::timeout;

fn read(body: ResultBody) -> Value {
    let reply = body.unwrap_or_else(|Problem(code, message)| panic!("{code} {message}"));
    assert_eq!(reply.result.status, 200);
    from_slice(&reply.payload).unwrap()
}

fn job(id: u64) -> Job {
    Job::queued(
        id,
        1,
        Account {
            id: "account".into(),
            name: "测试".into(),
        },
        Spec {
            question: Question::Candy,
            model: "test".into(),
            client_key_id: "key".into(),
            rp040: false,
            effort: Effort::Auto,
        },
        1,
    )
}

#[test]
fn management_routes_are_unique_and_v2_has_no_aggregate_read() {
    let registry = registration();
    let mut paths = HashSet::new();
    for route in &registry.routes {
        assert!(paths.insert((route.method.as_str(), route.path.as_str())));
    }
    for path in ["bootstrap", "queue", "patrol/plans"] {
        assert!(paths.contains(&("GET", format!("v2/{path}").as_str())));
    }
    assert!(paths.contains(&("POST", "v2/watch")));
    assert!(!paths.contains(&("GET", "v2/status")));
    assert!(!paths.contains(&("GET", "v2/patrol")));
    assert!(paths.contains(&("GET", "api/status")));
    assert!(paths.contains(&("GET", "api/patrol")));
}

#[test]
fn cold_index_neither_masquerades_as_a_roster_nor_overrides_a_commit() {
    let views = Views::default();
    let mut ledger = Ledger::default();
    ledger.patrol.active = true;
    ledger.patrol.slots[0] = 3;
    ledger.patrol.history_version = 2;
    ledger.history.push_back(job(1));
    let cold = views.prime(&ledger, 8);
    assert!(views.patrol(&ledger.patrol).is_none());
    assert_eq!(read(sync::queue_view(&cold))["waiting"], Value::Null);
    assert_eq!(cold.history.len(), 1);
    let ready = views.publish(&ledger, 8);
    assert!(ready.patrol.loaded);
    assert!(Arc::ptr_eq(&cold.history, &ready.history));
    assert_ne!(cold.versions.queue, ready.versions.queue);
    assert_ne!(cold.versions.patrol_history, ready.versions.patrol_history);
    assert!(views.patrol(&ledger.patrol).is_some());
    let newer = views.publish(&ledger, 9);
    assert!(Arc::ptr_eq(&newer, &views.prime(&Ledger::default(), 1)));
}

#[test]
fn versions_follow_the_actual_content_including_rescoring_an_existing_id() {
    let views = Views::default();
    let mut ledger = Ledger::default();
    let mut failed = job(4);
    failed.status = Status::Failed;
    failed.slot = Some(1);
    ledger.history.push_back(failed);
    let first = views.publish(&ledger, 10);
    ledger.paused = true;
    let paused = views.publish(&ledger, 11);
    assert_ne!(paused.versions.queue, first.versions.queue);
    assert!(Arc::ptr_eq(&first.patrol, &paused.patrol));
    assert!(Arc::ptr_eq(&first.history, &paused.history));
    assert_eq!(paused.versions.history, first.versions.history);
    ledger.history[0].slot = Some(2);
    ledger.history[0].status = Status::Completed;
    let scored = views.publish(&ledger, 12);
    assert_eq!(scored.versions.history, 12);
    assert_eq!(scored.versions.queue, 11);
    assert_eq!(paused.history[0].status, Status::Failed);
    assert_eq!(scored.history[0].status, Status::Completed);
    let mut rx = views.subscribe();
    assert!(Arc::ptr_eq(&scored, &views.publish(&ledger, 12)));
    assert!(!rx.has_changed().unwrap());
    views.publish(&ledger, 13);
    assert_eq!(
        rx.borrow_and_update().as_ref().unwrap().versions,
        scored.versions
    );
}

#[test]
fn recent_results_are_bounded_and_filter_by_question_only() {
    let mut ledger = Ledger::default();
    for id in 1..=8 {
        let mut result = job(id);
        result.status = Status::Completed;
        result.spec.model = format!("model-{id}");
        result.slot = Some(id as u8);
        ledger.history.push_front(result);
    }
    ledger.history[0].spec.question = Question::Pelican;
    let view = Views::default().publish(&ledger, 9);
    let query = from_value(json!({"accountIds":["account"], "question":"candy"})).unwrap();
    let item = &read(queries::accounts(&view, query))["items"][0];
    assert_eq!(item["recent"].as_array().unwrap().len(), 5);
    assert_eq!(item["recent"][0]["id"], 7);
    assert_eq!(item["orderedIds"], json!([7, 6, 5, 4, 3, 2, 1]));
    assert!(item["recent"][0].get("slot").is_none());
    let page = from_value(json!({"page":usize::MAX, "pageSize":50})).unwrap();
    let empty = read(queries::history(&view, page, false));
    assert_eq!(empty["items"], json!([]));
    assert_eq!(empty["total"], 8);
}

fn wait_request(queue: &Queue, view: &View, client: &str, ms: u64) -> sync::Watch {
    from_value(json!({
        "epoch":queue.views.epoch, "versions":view.versions, "clientId":client, "waitMs":ms
    }))
    .unwrap()
}

#[tokio::test]
async fn subscribe_catches_commits_before_and_during_wait_without_taking_the_writer_lock() {
    let queue = Queue::default();
    let mut ledger = Ledger::default();
    let first = queue.views.publish(&ledger, 1);
    let stale = wait_request(&queue, &first, "test", 25000);
    ledger.pending.push_back(job(2));
    let current = queue.views.publish(&ledger, 2);
    let _lock = queue.changes.lock().await;
    let event = timeout(Duration::from_secs(1), sync::changes(&queue, first, stale))
        .await
        .unwrap();
    assert_eq!(read(event)["versions"]["queue"], 2);
    let request = wait_request(&queue, &current, "test", 25000);
    let response = sync::changes(&queue, current, request);
    let commit = async {
        tokio::task::yield_now().await;
        ledger.paused = true;
        queue.views.publish(&ledger, 3);
    };
    let (result, _) = tokio::join!(timeout(Duration::from_secs(1), response), commit);
    let data = read(result.unwrap());
    assert_eq!(data["versions"]["queue"], 3);
    assert!(data.get("pending").is_none());
    assert!(data.get("history").is_none());
    assert!(data.get("progress").is_none());
}

#[tokio::test]
async fn watch_capacity_does_not_block_immediate_checks_and_replacement_releases_a_slot() {
    let queue = Queue::default();
    let view = queue.views.publish(&Ledger::default(), 1);
    let mut receivers = Vec::new();
    for id in 0..16 {
        let (tx, rx) = tokio::sync::oneshot::channel();
        queue.waiters.lock().unwrap().insert(id.to_string(), tx);
        receivers.push(rx);
    }
    let check = |client, wait| {
        sync::changes(
            &queue,
            Arc::clone(&view),
            wait_request(&queue, &view, client, wait),
        )
    };
    assert!(matches!(check("new", 500).await, Err(Problem(429, _))));
    assert_eq!(read(check("new", 0).await)["revision"], 1);
    assert_eq!(read(check("0", 0).await)["revision"], 1);
    assert!(
        receivers[0]
            .try_recv()
            .is_err_and(|e| e == tokio::sync::oneshot::error::TryRecvError::Closed)
    );
    assert_eq!(read(check("new", 1).await)["revision"], 1);
}
