//! 仅向登录管理员开放页面与队列接口，所有路径相对当前插件实例

mod actions;
mod patrol;
mod queries;
mod sync;
#[cfg(test)]
mod tests;

use crate::{
    catalog,
    domain::{self, Question, identifier},
    exam, fingerprint, gateway,
    worker::Queue,
};
use gateway_plugin_sdk::{
    ErrorCode, PluginFault,
    call::management::{
        ManagementPage, ManagementRegistration, ManagementRequest, ManagementResource,
        ManagementResponse, ManagementRoute,
    },
    client::{TypedCall, TypedReply},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::json;

const JSON: &str = "application/json";

fn prompts(question: Question) -> Result<Vec<String>, Problem> {
    exam::rounds(question)
        .map(|rounds| rounds.into_iter().map(|r| r.prompt).collect())
        .map_err(|reason| Problem(500, reason))
}

pub fn registration() -> ManagementRegistration {
    let get = |path: &str, content: &str| ManagementRoute {
        method: "GET".into(),
        path: path.into(),
        request_content_types: vec![],
        response_content_types: if content == JSON {
            vec![JSON.into()]
        } else {
            vec![content.into(), JSON.into()]
        },
    };
    let post = |path: &str| ManagementRoute {
        method: "POST".into(),
        path: path.into(),
        request_content_types: vec![JSON.into()],
        response_content_types: vec![JSON.into()],
    };
    let routes = vec![
        get("v2/bootstrap", JSON),
        post("v2/watch"),
        get("v2/queue", JSON),
        post("v2/queue/submit"),
        post("v2/queue/control"),
        get("v2/keys", JSON),
        post("v2/models"),
        post("v2/accounts/query"),
        post("v2/accounts/summary"),
        post("v2/accounts/access"),
        post("v2/history/query"),
        post("v2/history/summary"),
        post("v2/history/clear"),
        post("v2/reports/detail"),
        post("v2/reports/rescore"),
        get("v2/patrol/plans", JSON),
        post("v2/patrol/plan"),
        post("v2/patrol/members"),
        post("v2/patrol/history"),
        post("v2/patrol/plans/save"),
        post("v2/patrol/plans/enable"),
        post("v2/patrol/plans/delete"),
        post("v2/patrol/runs/start"),
        post("v2/patrol/runs/stop"),
        get("v2/questions", JSON),
        get("v2/puzzle", "image/jpeg"),
        get("v2/solution", "image/jpeg"),
        get("v2/rp040", "image/png"),
        // 过渡期内向旧版管理页与脚本提供原合同。
        get("api/status", JSON),
        get("api/patrol", JSON),
        post("api/patrol"),
        post("api/patrol/accounts"),
        get("api/keys", JSON),
        get("api/questions", JSON),
        get("api/puzzle", "image/jpeg"),
        get("api/solution", "image/jpeg"),
        get("api/rp040", "image/png"),
        post("api/models"),
        post("api/accounts"),
        post("api/submit"),
        post("api/control"),
        post("api/report"),
        post("api/rescore"),
        post("api/clear"),
    ];
    ManagementRegistration {
        routes,
        resources: ["web/index.html", "web/app.js", "web/app.css"]
            .into_iter()
            .map(|path| ManagementResource {
                path: path.into(),
                public: false,
            })
            .collect(),
        pages: vec![ManagementPage {
            id: "codex-iq".into(),
            title: "Codex 账号测评".into(),
            description: Some("对比账号在不同模型与推理强度下的表现".into()),
            entry: "web/index.html".into(),
            icon: None,
        }],
        callbacks: vec![],
    }
}

struct Problem(u16, String);
type Reply = TypedReply<ManagementResponse>;
type ResultBody = Result<Reply, Problem>;

fn bad(message: &str) -> Problem {
    Problem(400, message.to_owned())
}
fn conflict(message: &str) -> Problem {
    Problem(409, message.to_owned())
}

impl From<PluginFault> for Problem {
    fn from(fault: PluginFault) -> Self {
        let status = match fault.code {
            ErrorCode::Conflict | ErrorCode::Rejected => 409,
            ErrorCode::PermissionDenied => 403,
            ErrorCode::Unsupported | ErrorCode::InvalidInput => 400,
            ErrorCode::Capacity => 429,
            _ => 502,
        };
        Self(status, gateway::explain(fault))
    }
}

fn bytes(status: u16, content_type: &str, payload: Vec<u8>) -> Reply {
    TypedReply::new(ManagementResponse {
        status,
        content_type: content_type.to_owned(),
        headers: Vec::new(),
    })
    .with_payload(payload)
}

fn reply(value: impl Serialize) -> ResultBody {
    let payload = serde_json::to_vec(&value).map_err(|_| gateway::invalid())?;
    if payload.len() > 1024 * 1024 {
        return Err(Problem(
            413,
            "结果超过宿主管理页面容量，请缩小查询范围".into(),
        ));
    }
    Ok(bytes(200, JSON, payload))
}

fn decode<T: DeserializeOwned>(body: &[u8]) -> Result<T, Problem> {
    if body.len() > 64 * 1024 {
        return Err(bad("请求过大"));
    }
    serde_json::from_slice(body).map_err(|_| bad("请检查请求字段或刷新页面"))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CatalogQuery {
    client_key_id: String,
    model: Option<String>,
    cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Lookup {
    id: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReportView {
    #[serde(flatten)]
    report: exam::Report,
    can_rescore: bool,
}

pub async fn handle(
    queue: &Queue,
    call: TypedCall<ManagementRequest>,
) -> Result<Reply, PluginFault> {
    match route(queue, call).await {
        Ok(reply) => Ok(reply),
        Err(Problem(status, message)) => {
            if matches!(status, 409 | 502) {
                queue.views.checked(false);
            }
            let payload = serde_json::to_vec(&json!({ "message": message }))
                .map_err(|_| gateway::invalid())?;
            Ok(bytes(status, JSON, payload))
        }
    }
}

async fn route(queue: &Queue, call: TypedCall<ManagementRequest>) -> ResultBody {
    if !call.request.query.is_empty() || (call.request.method == "GET" && !call.payload.is_empty())
    {
        return Err(bad("此接口不支持查询参数或额外正文"));
    }
    let host = &call.host;
    let store = queue.store(host);
    let body = &call.payload;
    match (call.request.method.as_str(), call.request.path.as_str()) {
        ("GET", "v2/bootstrap") => sync::bootstrap(queue, queue.view(host, true).await?.as_ref()),
        ("POST", "v2/watch") => {
            let request = decode(body)?;
            sync::changes(queue, queue.view(host, true).await?, request).await
        }
        ("GET", "v2/queue") => sync::queue_view(queue.view(host, false).await?.as_ref()),
        ("POST", "v2/accounts/summary") => queries::accounts(
            queue.patrol_view(host, false).await?.as_ref(),
            decode(body)?,
        ),
        ("POST", "v2/accounts/access") => reply(catalog::recheck(host, decode(body)?).await?),
        ("POST", path @ ("v2/history/query" | "v2/history/summary")) => queries::history(
            queue.view(host, false).await?.as_ref(),
            decode(body)?,
            path.ends_with("/summary"),
        ),
        ("GET", "v2/patrol/plans") => {
            queries::plans(queue.patrol_view(host, false).await?.as_ref(), None)
        }
        ("POST", "v2/patrol/plan") => queries::plans(
            queue.patrol_view(host, false).await?.as_ref(),
            Some(decode::<Lookup>(body)?.id),
        ),
        ("POST", path @ ("v2/patrol/history" | "v2/patrol/members")) => queries::patrol(
            queue.patrol_view(host, false).await?.as_ref(),
            decode(body)?,
            path.ends_with("/history"),
        ),
        ("POST", path) if path.starts_with("v2/patrol/") => {
            patrol::change(queue, host, patrol::command(path, body)?).await
        }
        ("GET", "api/status") => {
            let view = queue.view(host, true).await?;
            reply(json!({
                "revision": view.revision, "now": domain::now_ms(),
                "paused": view.paused, "patrolRevision": view.patrol.source.revision,
                "patrolActive": view.patrol.source.active, "concurrency": view.concurrency,
                "maxConcurrency": domain::MAX_CONCURRENCY,
                "roundLimitMinutes": gateway::ROUND_LIMIT_MINUTES,
                "pending": *view.pending, "history": *view.history,
                "preferences": view.preferences, "progress": queue.visible_progress(&view),
                "maxPending": domain::MAX_PENDING, "historyLimit": domain::HISTORY,
            }))
        }
        ("GET", "api/patrol") => {
            patrol::overview(&queue.patrol_view(host, true).await?.patrol.source)
        }
        ("POST", "api/patrol") => patrol::change(queue, host, decode(body)?).await,
        ("POST", "api/patrol/accounts") => {
            let Lookup { id } = decode(body)?;
            let view = queue.patrol_view(host, true).await?;
            let plan = view
                .patrol
                .source
                .plan(id)
                .ok_or_else(|| conflict("该计划已删除"))?;
            reply(&plan.members)
        }
        ("GET", "api/keys" | "v2/keys") => reply(catalog::keys(host).await?),
        ("GET", "api/questions" | "v2/questions") => reply(json!({
            "candy": prompts(Question::Candy)?,
            "fingerprint": prompts(Question::Fingerprint)?,
            "pelican": prompts(Question::Pelican)?,
            "pompeii": prompts(Question::Pompeii)?,
        })),
        ("GET", "api/puzzle" | "v2/puzzle") => Ok(bytes(200, "image/jpeg", exam::PUZZLE.to_vec())),
        ("GET", "api/solution" | "v2/solution") => {
            Ok(bytes(200, "image/jpeg", exam::SOLUTION.to_vec()))
        }
        ("GET", "api/rp040" | "v2/rp040") => Ok(bytes(200, "image/png", exam::RP040.to_vec())),
        ("POST", path @ ("api/models" | "api/accounts" | "v2/models" | "v2/accounts/query")) => {
            let query: CatalogQuery = decode(body)?;
            let key = &query.client_key_id;
            if !identifier(key) {
                return Err(bad("请选择客户端密钥"));
            }
            if path.ends_with("/models") {
                return reply(catalog::models(host, key).await?);
            }
            let model = query
                .model
                .filter(|m| identifier(m))
                .ok_or_else(|| bad("请选择模型"))?;
            if query
                .cursor
                .as_ref()
                .is_some_and(|s| s.is_empty() || s.len() > 2048 || s.contains(char::is_control))
            {
                return Err(bad("账号列表游标无效，请重新加载"));
            }
            reply(catalog::account_page(host, key, &model, query.cursor, None).await?)
        }
        (
            "POST",
            path @ ("api/report" | "api/rescore" | "v2/reports/detail" | "v2/reports/rescore"),
        ) => {
            let Lookup { id } = decode(body)?;
            let view = queue.view(host, false).await?;
            let view = if !view.patrol.loaded && !view.history.iter().any(|job| job.id == id) {
                queue.patrol_view(host, false).await?
            } else {
                view
            };
            if let Some(job) = view
                .history
                .iter()
                .chain(view.patrol.source.history.iter().map(|e| &e.job))
                .find(|job| job.id == id)
            {
                if path == "v2/reports/detail" && job.slot.is_none() {
                    return reply(json!({"job":queries::job(job),"report":null}));
                }
                let gone = || Problem(404, "这条详情已清理或未保存".into());
                let slot = job.slot.ok_or_else(gone)?;
                let report = store
                    .report(slot, id, job.patrol_id.is_some())
                    .await?
                    .ok_or_else(gone)?;
                if !path.ends_with("/rescore") {
                    let can_rescore =
                        job.patrol_id.is_none() && fingerprint::can_rescore(job, &report);
                    let detail = ReportView {
                        report,
                        can_rescore,
                    };
                    return if path == "api/report" {
                        reply(detail)
                    } else {
                        reply(json!({"job":queries::job(job),"report":detail}))
                    };
                }
                if job.patrol_id.is_some() {
                    return Err(bad("巡检报告不支持重新评分"));
                }
                return actions::rescore(queue, &store, job, report).await;
            }
            Err(Problem(404, "这条详情已清理或未保存".into()))
        }
        ("POST", "api/submit" | "v2/queue/submit") => {
            actions::submit(queue, host, decode(body)?).await
        }
        ("POST", "api/control" | "v2/queue/control") => {
            actions::control(queue, host, decode(body)?).await
        }
        ("POST", "api/clear" | "v2/history/clear") => {
            actions::clear(queue, host, decode(body)?).await
        }
        _ => Err(Problem(404, "未知管理接口".into())),
    }
}
