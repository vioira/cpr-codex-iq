//! 列表、账号卡片、详情使用独立查询。存储槽位和成员内部判定字段不进入 v2。
use super::{Problem, ResultBody, bad, conflict, reply};
use crate::{
    domain::{Job, Question, Status, identifier, now_ms, validate_accounts},
    patrol::{Health, Plan},
    views::View,
};
use serde::Deserialize;
use serde_json::{Value, json};

pub(super) fn job(j: &Job) -> Value {
    json!({
        "id":j.id, "batch":j.batch, "account":j.account,"patrolId":j.patrol_id,
        "status":j.status,"spec":j.spec,"summary":j.summary,
        "createdAt":j.created_at,"startedAt":j.started_at,"finishedAt":j.finished_at,
        "tokens":j.tokens,"observedModel":j.observed_model,"hasReport":j.slot.is_some(),
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Accounts {
    account_ids: Vec<String>,
    question: Question,
}

pub(super) fn accounts(view: &View, query: Accounts) -> ResultBody {
    validate_accounts(&query.account_ids).map_err(bad)?;
    if query.account_ids.len() > 50 {
        return Err(bad("每页最多查询 50 个账号"));
    }
    let items: Vec<_> = query.account_ids.iter().map(|id| {
        let matches: Vec<_> = view.history.iter()
            .filter(|j| j.account.id == *id && j.spec.question == query.question).collect();
        let recent: Vec<_> = matches.iter().take(5).map(|j| json!({
            "id":j.id,"status":j.status,"summary":j.summary,"spec":j.spec,
            "startedAt":j.started_at,"finishedAt":j.finished_at,
        })).collect();
        json!({"accountId":id,"recent":recent,"orderedIds":matches.iter().map(|j|j.id).collect::<Vec<_>>(),
            "patrol":view.patrol.badges.get(id)})
    }).collect();
    reply(json!({"items":items, "alarms":view.patrol.stats.alarms}))
}

fn range(page: usize, size: usize, total: usize) -> Result<std::ops::Range<usize>, Problem> {
    if page == 0 || !(1..=50).contains(&size) {
        return Err(bad("请检查页码与每页数量"));
    }
    let start = (page - 1).saturating_mul(size).min(total);
    Ok(start..(start + size).min(total))
}

fn search(keyword: &str, account_id: &Option<String>) -> Result<String, Problem> {
    if keyword.len() > 512 || account_id.as_ref().is_some_and(|id| !identifier(id)) {
        return Err(bad("搜索条件无效"));
    }
    Ok(keyword.trim().to_lowercase())
}

fn first_page() -> usize {
    1
}
fn page_size() -> usize {
    10
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct HistoryQuery {
    #[serde(default = "first_page")]
    page: usize,
    #[serde(default = "page_size")]
    page_size: usize,
    #[serde(default)]
    keyword: String,
    question: Option<Question>,
    status: Option<Status>,
    account_id: Option<String>,
    version: Option<u64>,
}

pub(super) fn history(view: &View, query: HistoryQuery, summary: bool) -> ResultBody {
    let keyword = search(&query.keyword, &query.account_id)?;
    if query.version.is_some_and(|v| v != view.versions.history) {
        return Err(conflict("记录已变化，请重新确认筛选结果"));
    }
    let matches: Vec<_> = view
        .history
        .iter()
        .filter(|j| {
            query
                .account_id
                .as_ref()
                .is_none_or(|id| *id == j.account.id)
                && query.question.is_none_or(|q| q == j.spec.question)
                && query.status.is_none_or(|s| s == j.status)
                && (keyword.is_empty()
                    || format!(
                        "{} {} {} {} #{}",
                        j.account.name,
                        j.account.id,
                        j.spec.model,
                        j.observed_model.as_deref().unwrap_or_default(),
                        j.batch
                    )
                    .to_lowercase()
                    .contains(&keyword))
        })
        .collect();
    let total = matches.len();
    let page = if summary {
        0..total
    } else {
        range(query.page, query.page_size, total)?
    };
    reply(json!({
        "version":view.versions.history, "revision":view.revision,
        "total":total, "count":view.history.len(), "completed":matches.iter().filter(|j| j.status == Status::Completed).count(),
        "failed":matches.iter().filter(|j| j.status == Status::Failed).count(),
        "orderedIds": matches.iter().map(|j| j.id).collect::<Vec<_>>(),
        "items":matches[page].iter().map(|j| job(j)).collect::<Vec<_>>(),
    }))
}

fn plan_view(p: &Plan, now: u64, detail: bool) -> Value {
    let c = &p.config;
    let scope = if detail || c.scope.ids().is_none() {
        json!(c.scope)
    } else {
        json!({"kind":"selected"})
    };
    let config = json!({
        "name":c.name, "spec":c.spec, "scope":scope, "schedule":c.schedule,
        "offsetMinutes":c.offset_minutes, "dailyLimit":c.daily_limit,
        "consecutive":c.consecutive, "minScore":c.min_score,
    });
    json!({"id":p.id,"version":p.version,"config":config,"enabled":p.enabled,
        "nextAt":p.next_at,"count":p.count,"used":p.used_today(now),"last":p.last})
}

pub(super) fn plans(view: &View, id: Option<u64>) -> ResultBody {
    let patrol = &view.patrol.source;
    let now = now_ms();
    if let Some(id) = id {
        let plan = patrol.plan(id).ok_or_else(|| conflict("该计划已删除"))?;
        return reply(plan_view(plan, now, true));
    }
    reply(json!({
        "revision":patrol.revision,"stats":view.patrol.stats, "historyCount":patrol.history.len(),
        "resetAt":patrol.plans.iter().map(|p|p.next_midnight(now)).min(),
        "plans":patrol.plans.iter().map(|p|plan_view(p,now,false)).collect::<Vec<_>>(),
    }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct PatrolQuery {
    #[serde(default = "first_page")]
    page: usize,
    #[serde(default = "page_size")]
    page_size: usize,
    #[serde(default)]
    keyword: String,
    plan_id: Option<u64>,
    account_id: Option<String>,
    #[serde(default)]
    alarms: bool,
}

pub(super) fn patrol(view: &View, query: PatrolQuery, archive: bool) -> ResultBody {
    let patrol = &view.patrol.source;
    let keyword = search(&query.keyword, &query.account_id)?;
    let matches = |plan: u64, account: &crate::domain::Account, health: Option<Health>| {
        query.plan_id.is_none_or(|id| id == plan)
            && query.account_id.as_ref().is_none_or(|id| *id == account.id)
            && (!query.alarms || health.is_some_and(Health::alarm))
            && (keyword.is_empty()
                || account.name.to_lowercase().contains(&keyword)
                || account.id.to_lowercase().contains(&keyword))
    };
    if archive {
        let rows: Vec<_> = patrol
            .history
            .iter()
            .filter(|e| {
                matches(
                    e.job.patrol_id.unwrap_or_default(),
                    &e.job.account,
                    Some(e.health),
                )
            })
            .collect();
        let page = range(query.page, query.page_size, rows.len())?;
        return reply(json!({
            "total":rows.len(), "orderedIds":rows.iter().map(|e| e.job.id).collect::<Vec<_>>(),
            "items":rows[page].iter().map(|e|json!({"job":job(&e.job),"planName":e.plan_name,"health":e.health})).collect::<Vec<_>>(),
        }));
    }
    let rows: Vec<_> = patrol
        .plans
        .iter()
        .flat_map(|p| p.members.iter().map(move |m| (p.id, m)))
        .filter(|(id, m)| matches(*id, &m.account, m.recent.front().copied()))
        .collect();
    let page = range(query.page, query.page_size, rows.len())?;
    let items: Vec<_> = rows[page]
        .iter()
        .map(|(id, m)| {
            // 最近一次报告可能已经从独立的 100 条巡检记录中淘汰。
            let ids: Vec<_> = patrol
                .history
                .iter()
                .filter(|e| e.job.patrol_id == Some(*id) && e.job.account.id == m.account.id)
                .map(|e| e.job.id)
                .collect();
            json!({"planId":id,"orderedIds":ids,"member":{
                "account":m.account,"waiting":m.waiting,"recent":m.recent,"streak":m.streak,
                "lastId":m.last_id,"lastAt":m.last_at,"summary":m.summary,"baseline":m.baseline,
            }})
        })
        .collect();
    reply(json!({"total":rows.len(),"items":items}))
}
