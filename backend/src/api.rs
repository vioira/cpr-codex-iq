//! 仅向登录管理员开放页面与队列接口，所有路径相对当前插件实例

mod actions;
mod patrol;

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
        ("GET", "api/status") => {
            // 保证进度和队列属于同一次调度，避免完成、补位之间读到其他账号的进度。
            let _guard = queue.changes.lock().await;
            let (ledger, version) = store.index().await?;
            reply(json!({
                "revision": version.unwrap_or(0),
                "now": domain::now_ms(),
                "paused": ledger.paused,
                "patrolRevision": ledger.patrol.revision,
                "patrolActive": ledger.patrol.active,
                "concurrency": ledger.concurrency,
                "maxConcurrency": domain::MAX_CONCURRENCY,
                "roundLimitMinutes": gateway::ROUND_LIMIT_MINUTES,
                "pending": ledger.pending,
                "history": ledger.history,
                "preferences": ledger.preferences,
                "progress": queue.progress(),
                "maxPending": domain::MAX_PENDING,
                "historyLimit": domain::HISTORY,
            }))
        }
        ("GET", "api/patrol") => {
            let _guard = queue.changes.lock().await;
            let (ledger, _) = store.load().await?;
            patrol::overview(&ledger)
        }
        ("POST", "api/patrol") => patrol::change(queue, host, decode(body)?).await,
        ("POST", "api/patrol/accounts") => {
            let Lookup { id } = decode(body)?;
            let _guard = queue.changes.lock().await;
            let (ledger, _) = store.load().await?;
            let plan = ledger
                .patrol
                .plan(id)
                .ok_or_else(|| conflict("该计划已删除"))?;
            reply(&plan.members)
        }
        ("GET", "api/keys") => reply(catalog::keys(host).await?),
        ("GET", "api/questions") => reply(json!({
            "candy": prompts(Question::Candy)?,
            "fingerprint": prompts(Question::Fingerprint)?,
            "pelican": prompts(Question::Pelican)?,
            "pompeii": prompts(Question::Pompeii)?,
        })),
        ("GET", "api/puzzle") => Ok(bytes(200, "image/jpeg", exam::PUZZLE.to_vec())),
        ("GET", "api/solution") => Ok(bytes(200, "image/jpeg", exam::SOLUTION.to_vec())),
        ("GET", "api/rp040") => Ok(bytes(200, "image/png", exam::RP040.to_vec())),
        ("POST", path @ ("api/models" | "api/accounts")) => {
            let query: CatalogQuery = decode(body)?;
            let key = &query.client_key_id;
            if !identifier(key) {
                return Err(bad("请选择客户端密钥"));
            }
            if path == "api/models" {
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
        ("POST", path @ ("api/report" | "api/rescore")) => {
            let Lookup { id } = decode(body)?;
            let (ledger, _) = {
                let _guard = queue.changes.lock().await;
                store.load().await?
            };
            if let Some(job) = ledger
                .history
                .iter()
                .chain(ledger.patrol.history.iter().map(|e| &e.job))
                .find(|job| job.id == id)
                && let Some(slot) = job.slot
                && let Some(report) = store.report(slot, id, job.patrol_id.is_some()).await?
            {
                if path == "api/report" {
                    let can_rescore =
                        job.patrol_id.is_none() && fingerprint::can_rescore(job, &report);
                    return reply(ReportView {
                        report,
                        can_rescore,
                    });
                }
                if job.patrol_id.is_some() {
                    return Err(bad("巡检报告不支持重新评分"));
                }
                return actions::rescore(queue, &store, job, report).await;
            }
            Err(Problem(404, "这条详情已清理或未保存".into()))
        }
        ("POST", "api/submit") => actions::submit(queue, host, decode(body)?).await,
        ("POST", "api/control") => actions::control(queue, host, decode(body)?).await,
        ("POST", "api/clear") => actions::clear(queue, host, decode(body)?).await,
        _ => Err(Problem(404, "未知管理接口".into())),
    }
}
