//! 页面的改动携带计划版本。目录读取不占队列锁，提交前复核状态，防止重复执行或覆盖别人的修改。

use super::{Problem, ResultBody, bad, conflict, reply};
use crate::{
    catalog,
    domain::{Action, Ledger, now_ms},
    patrol::{Config, MAX_DAILY, MAX_MEMBERS, MAX_PLANS, Plan},
    worker::Queue,
};
use gateway_plugin_sdk::client::HostClient;
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub(super) enum Change {
    Save {
        id: Option<u64>,
        version: u64,
        config: Config,
    },
    SetEnabled {
        id: u64,
        version: u64,
        enabled: bool,
    },
    Run {
        id: u64,
        version: u64,
        account_id: Option<String>,
    },
    Stop {
        id: u64,
        batch: u64,
    },
    Delete {
        id: u64,
        version: u64,
    },
}

pub(super) fn command(path: &str, body: &[u8]) -> Result<Change, Problem> {
    let action = match path {
        "v2/patrol/plans/save" => "save",
        "v2/patrol/plans/enable" => "setEnabled",
        "v2/patrol/plans/delete" => "delete",
        "v2/patrol/runs/start" => "run",
        "v2/patrol/runs/stop" => "stop",
        _ => return Err(Problem(404, "未知巡检操作".into())),
    };
    let mut object: serde_json::Map<String, serde_json::Value> = super::decode(body)?;
    if object.insert("action".into(), json!(action)).is_some() {
        return Err(bad("巡检操作由请求路径指定"));
    }
    serde_json::from_value(object.into()).map_err(|_| bad("请检查巡检参数"))
}

pub(super) fn overview(patrol: &crate::patrol::Patrol) -> ResultBody {
    let now = now_ms();
    let plans: Vec<_> = patrol
        .plans
        .iter()
        .map(|plan| {
            json!({
                "id": plan.id, "version": plan.version, "updated": patrol.slots[plan.slot],
                "config": plan.config, "enabled": plan.enabled, "nextAt": plan.next_at,
                "count": plan.count, "used": plan.used_today(now), "last": plan.last,
            })
        })
        .collect();
    reply(json!({
        "revision": patrol.revision, "plans": plans, "history": patrol.history,
        "maxPlans": MAX_PLANS, "maxMembers": MAX_MEMBERS, "maxDaily": MAX_DAILY,
        "historyLimit": crate::domain::HISTORY,
    }))
}

fn current(ledger: &Ledger, id: u64, version: u64, idle: bool) -> Result<&Plan, Problem> {
    let plan = ledger
        .patrol
        .plan(id)
        .ok_or_else(|| conflict("该计划已删除"))?;
    if plan.version != version {
        return Err(conflict("计划已变化，请刷新后重新确认"));
    }
    if idle && plan.busy() {
        return Err(conflict("请等待本轮巡检结束或先停止本轮"));
    }
    Ok(plan)
}

pub(super) async fn change(queue: &Queue, host: &HostClient, action: Change) -> ResultBody {
    let store = queue.store(host);
    let accounts = match &action {
        Change::Save { config, .. } => {
            config.validate().map_err(bad)?;
            let accounts = catalog::patrol_targets(host, config, None).await?;
            if accounts.is_empty() {
                return Err(bad("当前配置没有可巡检的账号"));
            }
            if config
                .scope
                .ids()
                .is_some_and(|ids| ids.len() != accounts.len())
            {
                return Err(conflict("部分账号已停用或无权使用所选模型，请核对名单"));
            }
            accounts
        }
        Change::Run {
            id,
            version,
            account_id,
        } => {
            let config = {
                let _guard = queue.changes.lock().await;
                let (ledger, _) = store.load().await?;
                let plan = current(&ledger, *id, *version, true)?;
                if account_id
                    .as_ref()
                    .is_some_and(|id| !plan.members.iter().any(|m| m.account.id == *id))
                {
                    return Err(bad("该账号不在当前计划中"));
                }
                plan.config.clone()
            };
            let accounts = catalog::patrol_targets(host, &config, account_id.as_deref()).await?;
            if accounts.is_empty() {
                return Err(conflict("所选账号不可用或无权使用该模型"));
            }
            accounts
        }
        _ => Vec::new(),
    };
    let _guard = queue.changes.lock().await;
    let (mut ledger, version) = store.load().await?;
    let now = now_ms();
    let mut cancel = vec![];
    let mut deleted = None;
    let id = match action {
        Change::Save {
            id,
            version,
            mut config,
        } => {
            config.name = config.name.trim().to_owned();
            if let Some(id) = id {
                current(&ledger, id, version, true)?;
                ledger
                    .patrol
                    .plan_mut(id)
                    .unwrap()
                    .edit(config, accounts, now);
                id
            } else {
                if version != ledger.patrol.revision {
                    return Err(conflict("巡检列表已变化，请再次确认"));
                }
                let slot = ledger
                    .patrol
                    .slots
                    .iter()
                    .position(|rev| *rev == 0)
                    .ok_or_else(|| conflict("最多可保存 8 个巡检计划"))?;
                ledger.sequence += 1;
                let id = ledger.sequence;
                ledger
                    .patrol
                    .plans
                    .push(Plan::new(id, slot, config, accounts, now));
                id
            }
        }
        Change::SetEnabled {
            id,
            version,
            enabled,
        } => {
            current(&ledger, id, version, false)?;
            ledger
                .patrol
                .plan_mut(id)
                .unwrap()
                .set_enabled(enabled, now);
            id
        }
        Change::Run {
            id,
            version,
            account_id,
        } => {
            let plan = current(&ledger, id, version, true)?;
            if plan.used_today(now) + plan.config.spec.question.calls() > plan.config.daily_limit {
                return Err(conflict("今日剩余巡检额度不足，请检查计划上限"));
            }
            if let Some(single) = &account_id
                && ledger.pending.iter().any(|j| &j.account.id == single)
            {
                return Err(conflict("该账号正在排队或测试中"));
            }
            ledger
                .start_patrol(id, Ok(accounts), account_id.as_deref(), now)
                .map_err(conflict)?;
            id
        }
        Change::Stop { id, batch } => {
            if !ledger
                .patrol
                .plan(id)
                .is_some_and(|p| p.busy() && p.last.as_ref().is_some_and(|r| r.batch == batch))
            {
                return Err(conflict("本轮巡检已结束或已变更"));
            }
            cancel = ledger.apply(Action::CancelBatch { batch });
            id
        }
        Change::Delete { id, version } => {
            deleted = Some(current(&ledger, id, version, true)?.slot);
            ledger.patrol.plans.retain(|p| p.id != id);
            id
        }
    };
    store.commit(&mut ledger, version).await?;
    if let Some(slot) = deleted {
        store.purge_plan(slot).await;
    }
    for id in cancel {
        queue.cancel(id);
    }
    queue.wake.notify_one();
    reply(json!({"id": id, "revision": ledger.patrol.revision}))
}
