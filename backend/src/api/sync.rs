//! 有界变更等待。保留一个独立的通知通道，不消费调度器的 wake。
//! 同一页切换进度订阅时，后来的请求释放上一个等待者。
use super::{Problem, ResultBody, bad, reply};
use crate::{
    domain::{self, Status, now_ms},
    gateway, patrol,
    views::{Versions, View},
    worker::Queue,
};
use serde::Deserialize;
use serde_json::json;
use std::{sync::Arc, time::Duration};
use tokio::sync::oneshot;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Watch {
    client_id: String,
    epoch: String,
    versions: Versions,
    wait_ms: u64,
    #[serde(default)]
    include_progress: bool,
}

pub(super) fn bootstrap(queue: &Queue, view: &View) -> ResultBody {
    reply(json!({
        "epoch": queue.views.epoch, "versions": view.versions, "revision": view.revision, "now": now_ms(),
        "preferences": view.preferences,
        "limits": {
            "maxConcurrency": domain::MAX_CONCURRENCY, "roundLimitMinutes": gateway::ROUND_LIMIT_MINUTES,
            "maxPending": domain::MAX_PENDING, "historyLimit": domain::HISTORY,
            "maxPlans": patrol::MAX_PLANS, "maxMembers": patrol::MAX_MEMBERS, "maxDaily": patrol::MAX_DAILY,
        }
    }))
}

pub(super) fn queue_view(view: &View) -> ResultBody {
    reply(json!({
        "version": view.versions.queue, "revision": view.revision,
        "paused": view.paused, "concurrency": view.concurrency,
        "patrolActive": view.patrol.source.active, "waiting": (view.patrol.loaded || !view.patrol.source.active).then_some(view.patrol.waiting),
        "pending": view.pending.iter().map(|j| json!({
            "id": j.id, "batch": j.batch, "patrolId": j.patrol_id,
            "account": j.account, "spec": j.spec, "status": j.status, "startedAt": j.started_at,
        })).collect::<Vec<_>>(),
    }))
}

pub(super) async fn changes(queue: &Queue, current: Arc<View>, request: Watch) -> ResultBody {
    if request.client_id.len() > 64 || !domain::identifier(&request.client_id) {
        return Err(bad("页面标识无效"));
    }
    // 先订阅再比较，覆盖准备请求和进入等待之间的提交。
    let mut notify = queue.views.subscribe();
    let mut view = notify.borrow_and_update().clone().unwrap_or(current);
    let same = request.epoch == queue.views.epoch && request.versions == view.versions;
    let progress =
        request.include_progress && view.pending.iter().any(|j| j.status != Status::Queued);
    let limit = if progress { 1200 } else { 25000 };
    let wait = request.wait_ms.min(limit);
    let waiting = {
        let mut clients = queue
            .waiters
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        clients.retain(|_, sender| !sender.is_closed());
        // 立即校验和已经过期的游标也要结束本页上一次长等待。
        clients.remove(&request.client_id);
        if same && wait != 0 {
            if clients.len() >= 16 {
                return Err(Problem(429, "等待连接较多，请稍后刷新".into()));
            }
            let (stop, stopped) = oneshot::channel();
            clients.insert(request.client_id, stop);
            Some(stopped)
        } else {
            None
        }
    };
    if let Some(stopped) = waiting {
        // 不持有旧快照，避免巡检频繁写入时每个慢页面保留整份旧名单。
        drop(view);
        tokio::select! {
            _ = notify.changed() => {},
            _ = stopped => {},
            _ = tokio::time::sleep(Duration::from_millis(wait)) => {},
        }
        view = queue.views.get().ok_or_else(gateway::invalid)?;
    }
    let mut response = json!({
        "epoch": queue.views.epoch, "now": now_ms(), "versions": view.versions, "revision": view.revision,
    });
    if request.include_progress {
        response["progress"] = json!(queue.visible_progress(&view));
    }
    reply(response)
}
