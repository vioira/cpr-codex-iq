//! 仅向登录管理员开放页面与队列接口，所有路径相对当前插件实例

mod actions;

use crate::{
    catalog,
    domain::{self, Question, identifier},
    exam, gateway,
    storage::Store,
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
const BINARY: &str = "application/octet-stream";
const BANK: &[u8] = include_bytes!("../../assets/unified_bank.json");
const PARTS: [&str; 3] = ["api/bank/0", "api/bank/1", "api/bank/2"];
const PART_SIZE: usize = BANK.len().div_ceil(PARTS.len());
const _: () = assert!(PART_SIZE <= 1024 * 1024);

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
    let post = |path: &str, content: &str| ManagementRoute {
        method: "POST".into(),
        path: path.into(),
        request_content_types: vec![content.into()],
        response_content_types: vec![JSON.into()],
    };
    let mut routes = vec![
        get("api/status", JSON),
        get("api/keys", JSON),
        get("api/questions", JSON),
        get("api/puzzle", "image/jpeg"),
        get("api/solution", "image/jpeg"),
        post("api/models", JSON),
        post("api/accounts", JSON),
        post("api/submit", JSON),
        post("api/control", JSON),
        post("api/report", JSON),
        post("api/clear", JSON),
        post("api/rp040", "image/png"),
    ];
    routes.extend(PARTS.into_iter().map(|path| get(path, BINARY)));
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
    let store = Store(host);
    let body = &call.payload;
    match (call.request.method.as_str(), call.request.path.as_str()) {
        ("GET", "api/status") => {
            let (ledger, version) = store.load().await?;
            reply(json!({
                "revision": version.unwrap_or(0),
                "now": domain::now_ms(),
                "paused": ledger.paused,
                "pending": ledger.pending,
                "history": ledger.history,
                "preferences": ledger.preferences,
                "progress": queue.progress(),
                "rp040Ready": queue.rp040.get().is_some(),
                "maxPending": domain::MAX_PENDING,
                "historyLimit": domain::HISTORY,
            }))
        }
        ("GET", "api/keys") => reply(catalog::keys(host).await?),
        ("GET", "api/questions") => reply(json!({
            "candy": exam::prompts(Question::Candy),
            "fingerprint": exam::prompts(Question::Fingerprint),
            "pelican": exam::prompts(Question::Pelican),
            "pompeii": exam::prompts(Question::Pompeii),
        })),
        ("GET", "api/puzzle") => Ok(bytes(200, "image/jpeg", exam::PUZZLE.to_vec())),
        ("GET", "api/solution") => Ok(bytes(200, "image/jpeg", exam::SOLUTION.to_vec())),
        ("GET", path) if PARTS.contains(&path) => {
            let index = PARTS
                .iter()
                .position(|&v| v == path)
                .ok_or_else(|| bad("未知数据段"))?;
            let part = BANK
                .chunks(PART_SIZE)
                .nth(index)
                .ok_or_else(|| bad("缺少数据段"))?;
            Ok(bytes(200, BINARY, part.to_vec()))
        }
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
        ("POST", "api/rp040") => {
            let image = exam::rp040_data(body)
                .ok_or_else(|| bad("题图校验失败，请选择 RP040 v3 的原始 question.png"))?;
            queue.rp040.get_or_init(|| image);
            reply(json!({"ready": true}))
        }
        ("POST", "api/report") => {
            let Lookup { id } = decode(body)?;
            let (ledger, _) = store.load().await?;
            if let Some(slot) = ledger
                .history
                .iter()
                .find(|job| job.id == id)
                .and_then(|j| j.slot)
                && let Some(report) = store.report(slot, id).await?
            {
                return reply(report);
            }
            Err(Problem(404, "这条详情已清理或未保存".into()))
        }
        ("POST", "api/submit") => actions::submit(queue, host, decode(body)?).await,
        ("POST", "api/control") => actions::control(queue, host, decode(body)?).await,
        ("POST", "api/clear") => actions::clear(queue, host, decode(body)?).await,
        _ => Err(Problem(404, "未知管理接口".into())),
    }
}
