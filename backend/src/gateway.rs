//! 使用宿主执行身份、固定账号与 Responses 流接口，绝不自行持有密钥

mod stream;

use crate::{
    domain::{Job, Question},
    exam::Sample,
};
use gateway_plugin_sdk::{
    ErrorCode, PluginFault,
    call::host::{
        MODEL_EXECUTE_STREAM, MODEL_STREAM_CLOSE, MODEL_STREAM_READ, ModelEventBatch,
        ModelExecuteRequest, ModelOperation, ModelStreamCloseRequest, ModelStreamReadRequest,
        ModelStreamReadResult, ModelStreamResult,
    },
    client::{HostClient, SessionError},
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::time::Duration;
use tokio::{
    sync::watch,
    time::{Instant, timeout, timeout_at},
};

pub const ROUND_LIMIT_MINUTES: u64 = 30;
pub const ROUND_LIMIT: Duration = Duration::from_secs(ROUND_LIMIT_MINUTES * 60);

pub fn invalid() -> PluginFault {
    PluginFault::new(ErrorCode::Fault, "宿主返回的数据格式异常")
}

pub async fn call<I: Serialize, O: DeserializeOwned>(
    host: &HostClient,
    method: &str,
    input: I,
    payload: Vec<u8>,
) -> Result<(O, Vec<u8>), PluginFault> {
    let params = serde_json::to_value(input).map_err(|_| invalid())?;
    let reply = host
        .call(method, params, payload)
        .await
        .map_err(SessionError::into_plugin_fault)?;
    let result = serde_json::from_value(reply.result).map_err(|_| invalid())?;
    Ok((result, reply.payload))
}

// 不透传上游原始报错、请求头与凭据
pub fn explain(fault: PluginFault) -> String {
    let message = match fault.code {
        ErrorCode::Unsupported => "当前模型或能力不可用，请更换模型",
        ErrorCode::Rejected => "账号不在可用范围，请检查权限和模型授权",
        ErrorCode::InvalidInput => "请求未通过校验，请检查模型、推理强度和题目类型",
        ErrorCode::PermissionDenied => "访问被拒绝，请检查客户端密钥和账号权限",
        ErrorCode::Capacity if fault.message == crate::catalog::PATROL_CAPACITY => {
            crate::catalog::PATROL_CAPACITY
        }
        ErrorCode::Capacity => "暂无可用容量，请检查账号状态、限流与余额",
        ErrorCode::Timeout => "请求超时，请检查上游和网络",
        ErrorCode::Cancelled => "请求已取消",
        ErrorCode::Conflict => "记录已更新，请刷新后重试",
        ErrorCode::Uncertain => "请求状态不确定，请先核对宿主用量记录",
        ErrorCode::Upstream => "上游请求失败，请查看宿主请求日志",
        ErrorCode::Fault => "宿主处理失败，请检查插件日志",
    };
    match fault.http_status {
        Some(status) => format!("{message}（HTTP {status}）"),
        None => message.to_owned(),
    }
}

fn metadata(job: &Job) -> ModelExecuteRequest {
    ModelExecuteRequest {
        client_key_id: Some(job.spec.client_key_id.clone()),
        model: job.spec.model.clone(),
        protocol: "openai".into(),
        operation: ModelOperation::Generate,
        provider: Some("openai".into()),
        account_id: Some(job.account.id.clone()),
        previous_response_id: None,
    }
}

pub struct Failure {
    pub reason: String,
    // 句柄未能确认关闭时必须先结束父调用，才允许调度其他账号
    pub retire: bool,
}

impl From<String> for Failure {
    fn from(reason: String) -> Self {
        Self {
            reason,
            retire: false,
        }
    }
}

pub async fn execute(
    host: &HostClient,
    job: &Job,
    body: Value,
    sample: &mut Sample,
    stop: &mut watch::Receiver<bool>,
    progress: impl Fn(usize),
) -> Result<(), Failure> {
    if *stop.borrow() {
        return Err(String::from("已取消").into());
    }
    let start = Instant::now();
    let deadline = start + ROUND_LIMIT;
    let payload = serde_json::to_vec(&body).map_err(|_| String::from("无法编码题目"))?;
    // 在获得句柄之前不能直接丢弃正在提交的请求，否则无法可靠地关闭上游
    let opening = call::<_, ModelStreamResult>(host, MODEL_EXECUTE_STREAM, metadata(job), payload);
    let (opened, _) = timeout_at(deadline, opening)
        .await
        .map_err(|_| Failure {
            reason: "等待模型响应超时，请先核对用量".into(),
            retire: true,
        })?
        .map_err(explain)?;
    sample.request_id = opened.request_id;
    let mut answer = stream::Answer::new(sample, start, job.spec.question);
    let mut ended = false;
    let read = async {
        let mut rejected = None;
        loop {
            let query = ModelStreamReadRequest {
                stream: opened.stream.clone(),
                maximum_bytes: 1024 * 1024,
            };
            let next = call::<_, ModelStreamReadResult>(host, MODEL_STREAM_READ, query, vec![]);
            let (chunk, payload) = match next.await {
                Ok(reply) => reply,
                // CPR 可能先交付终态事件，下一次读取才返回对应的 RPC 错误。
                Err(fault) => return rejected.map_or_else(|| answer.read_error(fault), Err),
            };
            ended = chunk.end;
            if !payload.is_empty() {
                let batch = ModelEventBatch::decode(&payload)
                    .map_err(|_| String::from("无法解码响应流"))?;
                if batch.events.len() != chunk.events as usize {
                    return Err("响应分块数量不一致".to_owned());
                }
                for event in batch.events {
                    // 结束原因可能早于流的 end 标记。保留首个错误，读到宿主确认结束，
                    // 避免把上游截断、过滤等情况记成客户端取消。
                    if rejected.is_none()
                        && let Err(reason) = answer.accept(event)
                    {
                        if job.spec.question != Question::Fingerprint {
                            return Err(reason);
                        }
                        rejected = Some(reason);
                    }
                }
                progress(answer.chars);
            } else if chunk.events != 0 || !chunk.end {
                return Err("收到空响应分块".to_owned());
            }
            if chunk.end {
                return rejected.map_or_else(|| answer.finish(), Err);
            }
        }
    };
    let result = tokio::select! {
        biased;
        _ = stop.wait_for(|cancel| *cancel) => Err("已取消".to_owned()),
        result = timeout_at(deadline, read) => {
            result.unwrap_or_else(|_| Err(format!("单轮测试超过 {ROUND_LIMIT_MINUTES} 分钟")))
        }
    };
    if !ended {
        let close = call::<_, Value>(
            host,
            MODEL_STREAM_CLOSE,
            ModelStreamCloseRequest {
                stream: opened.stream,
            },
            vec![],
        );
        if !matches!(timeout(Duration::from_secs(10), close).await, Ok(Ok(_))) {
            return Err(Failure {
                reason: "无法确认响应流已关闭，等待宿主清理".into(),
                retire: true,
            });
        }
    }
    result.map_err(Into::into)
}
