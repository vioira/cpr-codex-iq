//! 管理页写操作采用同一把实例锁，状态成功持久化后才唤醒消费者

use super::{ResultBody, bad, conflict, reply};
use crate::{
    catalog,
    domain::{Action, Job, Status, Submission},
    exam::Report,
    fingerprint, gateway,
    storage::Store,
    worker::Queue,
};
use gateway_plugin_sdk::client::HostClient;
use serde::Deserialize;
use serde_json::json;

pub(super) async fn submit(queue: &Queue, host: &HostClient, request: Submission) -> ResultBody {
    request.validate().map_err(bad)?;
    let store = queue.store(host);
    let (initial, _) = store.index().await?;
    if let Some(batch) = initial.receipt(&request.nonce) {
        return reply(json!({"batch": batch, "duplicate": true}));
    }
    initial
        .check_available(&request.account_ids)
        .map_err(conflict)?;
    let selection = catalog::select(host, &request.spec, &request.account_ids).await?;
    let _guard = queue.changes.lock().await;
    let (mut ledger, version) = store.load().await?;
    if let Some(batch) = ledger.receipt(&request.nonce) {
        return reply(json!({"batch": batch, "duplicate": true}));
    }
    let batch = ledger
        .enqueue(request, selection.accounts)
        .map_err(conflict)?;
    store.commit(&mut ledger, version).await?;
    queue.wake.notify_one();
    reply(json!({"batch": batch, "duplicate": false}))
}

pub(super) async fn control(queue: &Queue, host: &HostClient, action: Action) -> ResultBody {
    let _guard = queue.changes.lock().await;
    let store = queue.store(host);
    let (mut ledger, version) = store.load().await?;
    if let Action::CancelAll { revision } = &action
        && *revision != version.unwrap_or(0)
    {
        return Err(conflict("队列已变化，请核对当前账号后再确认停止全部"));
    }
    let stopped = ledger.apply(action);
    store.commit(&mut ledger, version).await?;
    for id in stopped {
        queue.cancel(id);
    }
    queue.wake.notify_one();
    reply(json!({"paused": ledger.paused, "concurrency": ledger.concurrency}))
}

pub(super) async fn rescore(
    queue: &Queue,
    store: &Store<'_>,
    original: &Job,
    mut report: Report,
) -> ResultBody {
    // 仅使用宿主已保存的三轮正文，不排队、不请求模型。离线评分时不占用队列锁。
    fingerprint::rescore(original, &mut report)
        .await
        .map_err(conflict)?;

    let _guard = queue.changes.lock().await;
    let (mut ledger, version) = store.load().await?;
    let slot = ledger.free_slot().ok_or_else(gateway::invalid)?;
    let job = ledger
        .history
        .iter_mut()
        .find(|j| j.id == report.id && j.slot == original.slot && j.status == Status::Failed)
        .ok_or_else(|| conflict("此记录已变更或清理，请刷新后重试"))?;
    report.summarize(job, true);
    job.status = Status::Completed;
    job.slot = Some(slot);
    // 先写空槽，再切换索引，任一步失败都不覆盖当前可见的详情。
    store.save_report(slot, &report, false).await?;
    store.commit(&mut ledger, version).await?;
    reply(json!({"id": report.id}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Clear {
    revision: u64,
}

pub(super) async fn clear(queue: &Queue, host: &HostClient, request: Clear) -> ResultBody {
    let _guard = queue.changes.lock().await;
    let store = queue.store(host);
    let (mut ledger, version) = store.load().await?;
    if !ledger.pending.is_empty() || request.revision != version.unwrap_or(0) {
        return Err(conflict("队列或结果发生变化，请在全部完成后重新确认"));
    }
    ledger.history.clear();
    store.commit(&mut ledger, version).await?;
    store.purge_reports().await?;
    reply(json!({"cleared": true}))
}
