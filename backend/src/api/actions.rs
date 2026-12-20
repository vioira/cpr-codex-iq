//! 管理页写操作采用同一把实例锁，状态成功持久化后才唤醒消费者

use super::{ResultBody, bad, conflict, reply};
use crate::{
    catalog,
    domain::{Action, Submission},
    storage::Store,
    worker::Queue,
};
use gateway_plugin_sdk::client::HostClient;
use serde::Deserialize;
use serde_json::json;

pub(super) async fn submit(queue: &Queue, host: &HostClient, request: Submission) -> ResultBody {
    request.validate().map_err(bad)?;
    let store = Store(host);
    let (initial, _) = store.load().await?;
    if let Some(batch) = initial.receipt(&request.nonce) {
        return reply(json!({"batch": batch, "duplicate": true}));
    }
    initial
        .check_available(&request.account_ids)
        .map_err(conflict)?;
    let accounts = catalog::select(host, &request.spec, &request.account_ids).await?;
    let _guard = queue.changes.lock().await;
    let (mut ledger, version) = store.load().await?;
    if let Some(batch) = ledger.receipt(&request.nonce) {
        return reply(json!({"batch": batch, "duplicate": true}));
    }
    let batch = ledger.enqueue(request, accounts).map_err(conflict)?;
    store.commit(&ledger, version).await?;
    queue.wake.notify_one();
    reply(json!({"batch": batch, "duplicate": false}))
}

pub(super) async fn control(queue: &Queue, host: &HostClient, action: Action) -> ResultBody {
    let _guard = queue.changes.lock().await;
    let store = Store(host);
    let (mut ledger, version) = store.load().await?;
    if let Action::CancelAll { revision } = &action
        && *revision != version.unwrap_or(0)
    {
        return Err(conflict("队列已变化，请核对当前账号后再确认停止全部"));
    }
    let stopped = ledger.apply(action);
    store.commit(&ledger, version).await?;
    for id in stopped {
        queue.cancel(id);
    }
    queue.wake.notify_one();
    reply(json!({"paused": ledger.paused, "concurrency": ledger.concurrency}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Clear {
    revision: u64,
}

pub(super) async fn clear(queue: &Queue, host: &HostClient, request: Clear) -> ResultBody {
    let _guard = queue.changes.lock().await;
    let store = Store(host);
    let (mut ledger, version) = store.load().await?;
    if !ledger.pending.is_empty() || request.revision != version.unwrap_or(0) {
        return Err(conflict("队列或结果发生变化，请在全部完成后重新确认"));
    }
    ledger.history.clear();
    store.commit(&ledger, version).await?;
    store.purge_reports().await?;
    reply(json!({"cleared": true}))
}
