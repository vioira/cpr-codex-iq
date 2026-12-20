//! 只记录返回给用户的正文，合并事件事实与 Responses 原生事件

use crate::{
    domain::{Question, identifier},
    exam::Sample,
};
use gateway_plugin_sdk::call::model::{CanonicalEvent, ExecutionEvent, FinishReason, WirePayload};
use serde_json::Value;
use tokio::time::Instant;

pub(super) struct Answer<'a> {
    sample: &'a mut Sample,
    start: Instant,
    pub(super) chars: usize,
    remaining: usize,
    fingerprint: bool,
}

impl<'a> Answer<'a> {
    pub(super) fn new(sample: &'a mut Sample, start: Instant, question: Question) -> Self {
        Self {
            sample,
            start,
            chars: 0,
            fingerprint: question == Question::Fingerprint,
            remaining: 144 * 1024 / question.calls(),
        }
    }

    fn append(&mut self, text: &str) -> Result<(), String> {
        if text.is_empty() || self.sample.truncated {
            return Ok(());
        }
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
                WirePayload::Json { data, .. }
                | WirePayload::WebSocket {
                    data: Some(data), ..
                } => {
                    self.wire(&data, has_delta)?;
                }
                WirePayload::RawJson { body } => {
                    let value = serde_json::from_slice(&body).map_err(|_| "无法解析上游响应")?;
                    self.wire(&value, has_delta)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn wire(&mut self, data: &Value, has_delta: bool) -> Result<(), String> {
        let event = data["type"].as_str().unwrap_or_default();
        if event == "response.output_text.delta" && !has_delta {
            self.append(data["delta"].as_str().unwrap_or_default())?;
        }
        if matches!(event, "response.failed" | "response.incomplete" | "error") {
            return Err("上游返回失败或未完成的响应".into());
        }
        let response = data.get("response").unwrap_or(data);
        if matches!(
            response["status"].as_str(),
            Some("failed" | "incomplete" | "cancelled")
        ) {
            return Err("模型未完成回答".into());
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
        Ok(())
    }

    pub(super) fn finish(&self) -> Result<(), String> {
        if self.sample.text.trim().is_empty() {
            return Err("模型未返回可用的答案文本".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn canonical_and_native_messages_share_one_answer_without_reasoning() {
        let mut sample = Sample::default();
        let mut answer = Answer::new(&mut sample, Instant::now(), Question::Candy);
        answer.append("答案：").unwrap();
        answer
            .wire(
                &json!({"type":"response.output_text.delta", "delta":"答案："}),
                true,
            )
            .unwrap();
        answer
            .wire(
                &json!({"type":"response.reasoning_text.delta", "delta":"内部"}),
                false,
            )
            .unwrap();
        answer
            .wire(
                &json!({"type":"response.output_text.delta", "delta":"21"}),
                false,
            )
            .unwrap();
        answer
            .wire(
                &json!({"type":"response.completed", "response":{
                    "output_text":"答案：21", "model":"gpt-example",
                    "usage":{"output_tokens":10, "output_tokens_details":{"reasoning_tokens":4}}
                }}),
                false,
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
            )
            .unwrap();
        assert_eq!(answer.sample.text, "<svg/>");
        assert!(
            answer
                .wire(&json!({"type":"response.incomplete"}), false)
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
