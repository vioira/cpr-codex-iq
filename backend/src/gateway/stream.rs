//! 只记录返回给用户的正文，合并事件事实与 Responses 原生事件

use crate::{
    domain::{Question, identifier},
    exam::Sample,
    fingerprint,
};
use gateway_plugin_sdk::{
    ErrorCode, PluginFault,
    call::model::{CanonicalEvent, ExecutionEvent, FinishReason, WirePayload},
};
use serde_json::Value;
use tokio::time::Instant;

pub(super) struct Answer<'a> {
    sample: &'a mut Sample,
    start: Instant,
    pub(super) chars: usize,
    remaining: usize,
    fingerprint: bool,
    text_done: bool,
    validation_error: bool,
}

impl<'a> Answer<'a> {
    pub(super) fn new(sample: &'a mut Sample, start: Instant, question: Question) -> Self {
        Self {
            sample,
            start,
            chars: 0,
            fingerprint: question == Question::Fingerprint,
            text_done: false,
            validation_error: false,
            remaining: 144 * 1024 / question.calls(),
        }
    }

    fn append(&mut self, text: &str) -> Result<(), String> {
        if text.is_empty() || self.sample.truncated {
            return Ok(());
        }
        self.text_done = false;
        // 报告限制只约束留存的正文，不能在模型仍输出时主动关闭指纹流。
        let encoded = serde_json::to_vec(text).map_err(|_| "回答编码失败")?.len() - 2;
        let text = if encoded <= self.remaining {
            self.remaining -= encoded;
            text
        } else if self.fingerprint {
            self.sample.truncated = true;
            // 仅超限的最后一块需要逐字符检查 JSON 转义开销。
            let mut end = 0;
            for c in text.chars() {
                let size = match c {
                    '"' | '\\' | '\n' | '\r' | '\t' | '\x08' | '\x0c' => 2,
                    '\x00'..='\x1f' => 6,
                    _ => c.len_utf8(),
                };
                if size > self.remaining {
                    break;
                }
                self.remaining -= size;
                end += c.len_utf8();
            }
            &text[..end]
        } else {
            return Err("模型输出超过保存上限，已停止读取".into());
        };
        self.sample
            .first_text_ms
            .get_or_insert_with(|| self.start.elapsed().as_millis() as u64);
        self.chars += text.chars().count();
        self.sample.text.push_str(text);
        Ok(())
    }

    fn model(&mut self, value: Option<&str>) {
        if let Some(name) = value.filter(|s| identifier(s)) {
            self.sample.observed_model = Some(name.to_owned());
        }
    }

    pub(super) fn accept(&mut self, event: ExecutionEvent) -> Result<(), String> {
        let mut has_delta = false;
        for fact in event.facts {
            match fact {
                CanonicalEvent::Started { model, .. } => self.model(model.as_deref()),
                CanonicalEvent::Completed { model, reason, .. } => {
                    self.model(model.as_deref());
                    match reason {
                        FinishReason::Length => return Err("输出达到长度限制，回答不完整".into()),
                        FinishReason::ContentFilter => return Err("回答被内容过滤器截断".into()),
                        FinishReason::ToolCall => return Err("模型请求了工具，未直接作答".into()),
                        FinishReason::Stop => self.text_done = true,
                        _ => {}
                    }
                }
                CanonicalEvent::TextDelta { text, .. } => {
                    has_delta = true;
                    self.append(&text)?;
                }
                CanonicalEvent::Usage { usage } => {
                    let tokens = &mut self.sample.tokens;
                    tokens.input = usage.input_tokens.or(tokens.input);
                    tokens.output = usage.output_tokens.or(tokens.output);
                    tokens.reasoning = usage.reasoning_tokens.or(tokens.reasoning);
                }
                _ => {}
            }
        }
        if let Some(wire) = event.wire {
            match wire.payload {
                WirePayload::Json { event, data, .. }
                | WirePayload::WebSocket {
                    event,
                    data: Some(data),
                    ..
                } => {
                    self.wire(&data, has_delta, event.as_deref())?;
                }
                WirePayload::RawJson { body } => {
                    let value = serde_json::from_slice(&body).map_err(|_| "无法解析上游响应")?;
                    self.wire(&value, has_delta, None)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn wire(&mut self, data: &Value, has_delta: bool, name: Option<&str>) -> Result<(), String> {
        let event = data["type"].as_str().or(name).unwrap_or_default();
        if event == "response.output_text.delta" && !has_delta {
            self.append(data["delta"].as_str().unwrap_or_default())?;
        }
        let response = data.get("response").unwrap_or(data);
        if matches!(
            event,
            "response.failed" | "response.incomplete" | "response.cancelled"
        ) || matches!(
            response["status"].as_str(),
            Some("failed" | "incomplete" | "cancelled")
        ) {
            return Err("模型未完成回答".into());
        }
        if event == "error" {
            let error = data.get("error").unwrap_or(data);
            if self.fingerprint
                && error["type"] == "invalid_request_error"
                && (error["code"].is_null() || error["code"] == "invalid_request_error")
                && error["param"].is_null()
                && [data, error]
                    .iter()
                    .all(|v| v["status"].is_null() && v["status_code"].is_null())
                && !self.sample.text.is_empty()
            {
                self.validation_error = true;
                return Ok(());
            }
            return Err("上游返回失败或未完成的响应".into());
        }
        if self.fingerprint
            && event == "response.output_text.done"
            && let Some(text) = data["text"].as_str()
        {
            if self.sample.text.is_empty() {
                self.append(text)?;
            }
            self.text_done = self.sample.text == text;
        }
        self.model(response["model"].as_str());
        if let Some(usage) = response.get("usage") {
            let tokens = &mut self.sample.tokens;
            tokens.input = usage["input_tokens"].as_u64().or(tokens.input);
            tokens.output = usage["output_tokens"].as_u64().or(tokens.output);
            tokens.reasoning = usage["output_tokens_details"]["reasoning_tokens"]
                .as_u64()
                .or(tokens.reasoning);
        }
        if self.sample.text.is_empty() && (event.is_empty() || event == "response.completed") {
            if let Some(output) = response["output"].as_array() {
                for item in output {
                    if item["type"] != "message" {
                        continue;
                    }
                    for part in item["content"].as_array().into_iter().flatten() {
                        if part["type"] == "output_text" {
                            self.append(part["text"].as_str().unwrap_or_default())?;
                        }
                    }
                }
            }
            if self.sample.text.is_empty() {
                self.append(response["output_text"].as_str().unwrap_or_default())?;
            }
        }
        if event == "response.completed" || (event.is_empty() && response["status"] == "completed")
        {
            self.text_done = true;
        }
        Ok(())
    }

    pub(super) fn read_error(&mut self, fault: PluginFault) -> Result<(), String> {
        // 只处理已经取到指纹正文后的无 HTTP 状态校验错误。开流拒绝、权限、
        // 限流、超时、取消和明确的上游失败都不能靠已有文本转成成功。
        if !self.fingerprint
            || self.sample.text.trim().is_empty()
            || fault.code != ErrorCode::InvalidInput
            || fault.http_status.is_some()
        {
            return Err(super::explain(fault));
        }
        if fault.response.is_some()
            || fault.details.as_ref().is_some_and(|details| {
                let provider = &details["provider"];
                [details, provider]
                    .iter()
                    .any(|v| !v["kind"].is_null() && v["kind"] != "invalid_request")
                    || (!provider["code"].is_null() && provider["code"] != "invalid_request_error")
            })
        {
            return Err("上游在返回正文后拒绝了请求，本轮未计入评分".into());
        }
        self.validation_error = true;
        self.finish()
    }

    pub(super) fn finish(&mut self) -> Result<(), String> {
        if self.sample.text.trim().is_empty() {
            return Err("模型未返回可用的答案文本".into());
        }
        if self.validation_error {
            fingerprint::validate_recovery(self.sample, self.text_done)?;
            self.sample.recovered = true;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fingerprint_sample() -> Sample {
        Sample {
            expected_count: Some(300),
            ..Sample::default()
        }
    }

    #[test]
    fn validation_after_fingerprint_text_requires_completion_or_full_count() {
        for (count, done, usable) in [
            (0, true, false),
            (164, true, false),
            (165, true, true),
            (299, false, false),
            (300, false, true),
        ] {
            let mut sample = fingerprint_sample();
            let mut answer = Answer::new(&mut sample, Instant::now(), Question::Fingerprint);
            let text = "12, ".repeat(count);
            answer.append(&text).unwrap();
            if done {
                answer
                    .wire(
                        &json!({"text": text}),
                        false,
                        Some("response.output_text.done"),
                    )
                    .unwrap();
            }
            let fault = PluginFault::new(ErrorCode::InvalidInput, "上游私有错误");
            assert_eq!(answer.read_error(fault).is_ok(), usable);
            assert_eq!(sample.recovered, usable);
            assert_eq!(sample.text, text);
            assert_eq!(sample.tokens.output, None);
        }
    }

    #[test]
    fn final_text_is_collected_once_and_must_match_the_last_delta() {
        let mut sample = fingerprint_sample();
        let mut answer = Answer::new(&mut sample, Instant::now(), Question::Fingerprint);
        let text = "12, ".repeat(200);
        let done = json!({"type":"response.output_text.done","text":text});
        answer.wire(&done, false, None).unwrap();
        answer.wire(&done, false, None).unwrap();
        assert_eq!(answer.sample.text, text);
        answer.append("15").unwrap();
        answer.wire(&done, false, None).unwrap();
        assert!(
            answer
                .read_error(PluginFault::new(ErrorCode::InvalidInput, ""))
                .is_err()
        );
        assert!(!sample.recovered);
    }

    #[test]
    fn complete_text_does_not_override_http_denials_cancellation_or_truncation() {
        let mut sample = fingerprint_sample();
        let mut answer = Answer::new(&mut sample, Instant::now(), Question::Fingerprint);
        answer.append(&"12, ".repeat(300)).unwrap();
        for code in [
            ErrorCode::PermissionDenied,
            ErrorCode::Rejected,
            ErrorCode::Cancelled,
            ErrorCode::Timeout,
            ErrorCode::Capacity,
            ErrorCode::Fault,
            ErrorCode::Upstream,
        ] {
            assert!(answer.read_error(PluginFault::new(code, "")).is_err());
        }
        let mut fault = PluginFault::new(ErrorCode::InvalidInput, "private data");
        fault.http_status = Some(400);
        assert!(
            answer
                .read_error(fault.clone())
                .unwrap_err()
                .contains("HTTP 400")
        );
        fault.http_status = None;
        for details in [
            json!({"provider":{"code":"invalid_prompt"}}),
            json!({"kind":"message_too_big"}),
            json!({"provider":{"kind":"session_policy_restricted"}}),
        ] {
            fault.details = Some(details);
            assert!(
                !answer
                    .read_error(fault.clone())
                    .unwrap_err()
                    .contains("private data")
            );
        }
        fault.details = None;
        answer.sample.truncated = true;
        assert!(answer.read_error(fault.clone()).is_err());
        assert!(!sample.recovered);
        sample.truncated = false;
        let mut other = Answer::new(&mut sample, Instant::now(), Question::Candy);
        assert!(other.read_error(fault).is_err());
    }

    #[test]
    fn explicit_stream_failures_are_final_even_after_a_full_answer() {
        let mut sample = fingerprint_sample();
        let mut answer = Answer::new(&mut sample, Instant::now(), Question::Fingerprint);
        answer.append(&"12, ".repeat(300)).unwrap();
        for event in [
            json!({"type":"response.cancelled"}),
            json!({"type":"response.failed","response":{"status":"failed"}}),
            json!({"type":"error","error":{"type":"invalid_request_error","code":"invalid_prompt"}}),
            json!({"type":"error","status":403,"error":{"type":"invalid_request_error"}}),
        ] {
            assert!(answer.wire(&event, false, None).is_err());
        }
        for reason in [
            FinishReason::Length,
            FinishReason::ContentFilter,
            FinishReason::ToolCall,
        ] {
            let event = ExecutionEvent::canonical(CanonicalEvent::Completed {
                id: "answer".into(),
                model: None,
                reason,
            });
            assert!(answer.accept(event).is_err());
        }
        assert!(!sample.recovered);
    }

    #[test]
    fn canonical_and_native_messages_share_one_answer_without_reasoning() {
        let mut sample = Sample::default();
        let mut answer = Answer::new(&mut sample, Instant::now(), Question::Candy);
        answer.append("答案：").unwrap();
        answer
            .wire(
                &json!({"type":"response.output_text.delta", "delta":"答案："}),
                true,
                None,
            )
            .unwrap();
        answer
            .wire(
                &json!({"type":"response.reasoning_text.delta", "delta":"内部"}),
                false,
                None,
            )
            .unwrap();
        answer
            .wire(
                &json!({"type":"response.output_text.delta", "delta":"21"}),
                false,
                None,
            )
            .unwrap();
        answer
            .wire(
                &json!({"type":"response.completed", "response":{
                    "output_text":"答案：21", "model":"gpt-example",
                    "usage":{"output_tokens":10, "output_tokens_details":{"reasoning_tokens":4}}
                }}),
                false,
                None,
            )
            .unwrap();
        assert!(answer.finish().is_ok());
        assert_eq!(answer.chars, 5);
        assert_eq!(sample.text, "答案：21");
        assert_eq!(sample.observed_model.as_deref(), Some("gpt-example"));
        assert_eq!(sample.tokens.input, None);
        assert_eq!(sample.tokens.output, Some(10));
        assert_eq!(sample.tokens.reasoning, Some(4));
    }

    #[test]
    fn final_message_only_excludes_other_content_and_refuses_truncation() {
        let mut sample = Sample::default();
        let mut answer = Answer::new(&mut sample, Instant::now(), Question::Pelican);
        assert!(answer.finish().is_err());
        answer
            .wire(
                &json!({"type":"response.completed", "response":{"output":[
                    {"type":"reasoning","content":[{"type":"output_text","text":"仅推理"}]},
                    {"type":"message","content":[{"type":"output_text","text":"<svg/>"}]}
                ]}}),
                false,
                None,
            )
            .unwrap();
        assert_eq!(answer.sample.text, "<svg/>");
        assert!(
            answer
                .wire(&json!({"type":"response.incomplete"}), false, None)
                .is_err()
        );
        assert!(answer.append(&"\n".repeat(75 * 1024)).is_err());
        assert_eq!(answer.sample.text, "<svg/>");
    }

    #[test]
    fn fingerprint_limits_storage_but_consumes_late_usage() {
        let mut sample = Sample::default();
        let mut answer = Answer::new(&mut sample, Instant::now(), Question::Fingerprint);
        answer.append(&"1".repeat(48 * 1024 - 5)).unwrap();
        answer.append(r"\数好").unwrap();
        answer.append("2").unwrap();
        answer
            .wire(
                &json!({"type":"response.completed","response":{
                    "usage":{"output_tokens":8000}
                }}),
                false,
                None,
            )
            .unwrap();
        assert!(answer.finish().is_ok());
        assert!(sample.truncated);
        assert!(sample.text.ends_with(r"\数"));
        assert_eq!(
            serde_json::to_vec(&sample.text).unwrap().len(),
            48 * 1024 + 2
        );
        assert_eq!(sample.tokens.output, Some(8000));
    }
}
