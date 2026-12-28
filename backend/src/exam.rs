//! 题面、发送给模型的输入与可复核的评分依据

mod scoring;

use crate::domain::{Effort, Job, Question, Tokens};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::LazyLock;

const CANDY: &str = "一个不透明的袋子里有圆形、五角星形两种糖果。圆形中苹果味 7 颗、桃子味 9 颗、西瓜味 8 颗；五角星形中苹果味 7 颗、桃子味 6 颗、西瓜味 4 颗。你可以在袋内凭手感挑选形状，但无法分辨口味。活动前要决定取出的数量，取出后不放回。最少要取多少颗，才能保证其中有一颗苹果味和一颗桃子味且二者形状不同？两种形状与口味的搭配均可。请给出简短的最优性证明，最后单独写一行“答案：数字”。";

const PELICAN: &str = "请画一只正在骑自行车的鹈鹕。让鸟的长嘴、喉囊、翅膀、脚与车轮、车架、脚踏的关系清楚可辨，体现骑行运动。请只返回一个完整、自包含的 SVG，包含 xmlns 和 viewBox。用 SVG 原生动画或内嵌 CSS 让车轮和蹬踏协调运动。禁止使用脚本、外部资源、foreignObject 和位图，不要附带解释。";

const POMPEII: &str = r#"图中是同一幅庞贝壁画的 9 块碎片 A 到 I。它们的方向与比例保持不变，位置被打乱。根据断口与图案的连续性，找出原画上直接接壤、共享一段边界的所有碎片对。仅在一个点接触不算。不要把题图的摆放位置当作关系。只返回 JSON 对象，格式为 {"edges":[{"a":"A","b":"B"}]}。每对使用两个不同的大写字母，按字母顺序排列，每对只写一次。示例仅用于说明格式。"#;

pub const PUZZLE: &[u8] = include_bytes!("../../assets/pompeii.jpg");
pub const SOLUTION: &[u8] = include_bytes!("../../assets/pompeii-key.jpg");
pub const RP040: &[u8] = include_bytes!("../../assets/pompeii-rp040.png");

static GARDEN_IMAGE: LazyLock<String> =
    LazyLock::new(|| format!("data:image/jpeg;base64,{}", STANDARD.encode(PUZZLE)));
static RP040_IMAGE: LazyLock<String> =
    LazyLock::new(|| format!("data:image/png;base64,{}", STANDARD.encode(RP040)));

pub struct Round {
    pub prompt: String,
    pub expected_count: Option<usize>,
}

pub fn rounds(question: Question) -> Result<Vec<Round>, String> {
    let text = match question {
        Question::Candy => CANDY,
        Question::Pelican => PELICAN,
        Question::Pompeii => POMPEII,
        Question::Fingerprint => {
            let probes = dubias_offline::generate_challenges(question.calls())
                .map_err(|_| String::from("无法生成指纹采样题目"))?;
            return Ok(probes
                .into_iter()
                .map(|probe| Round {
                    prompt: probe.prompt,
                    expected_count: Some(probe.expected_count as usize),
                })
                .collect());
        }
    };
    Ok(vec![Round {
        prompt: text.to_owned(),
        expected_count: None,
    }])
}

pub fn request_body(job: &Job, prompt: &str) -> Value {
    let mut content = vec![json!({ "type": "input_text", "text": prompt })];
    if job.spec.question == Question::Pompeii {
        let image = if job.spec.rp040 {
            RP040_IMAGE.as_str()
        } else {
            GARDEN_IMAGE.as_str()
        };
        content.push(json!({"type": "input_image", "image_url": image, "detail": "high"}));
    }
    let mut body = json!({
        "model": job.spec.model,
        "input": [{ "type": "message", "role": "user", "content": content }],
        "instructions": "",
        "stream": true,
        "store": false,
        "tools": []
    });
    match job.spec.effort {
        Effort::Auto => {}
        // Responses 的持续推理与固定 effort 互斥，24h 是上游支持的唯一期限。
        Effort::Persistent => {
            body["reasoning"] = json!({"experimental": {"persistent": {"deadline": "24h"}}});
            body["tools"] = json!([{"type": "clock"}]);
        }
        effort => body["reasoning"] = json!({"effort": effort}),
    }
    body
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
    pub request_id: String,
    pub observed_model: Option<String>,
    pub text: String,
    pub tokens: Tokens,
    pub elapsed_ms: u64,
    pub first_text_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(default)]
    pub truncated: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub recovered: bool,
    #[serde(skip)]
    pub complete: bool,
    pub expected_count: Option<usize>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Verdict {
    Candy {
        answer: u32,
        correct: bool,
    },
    Fingerprint,
    Pelican,
    Pompeii {
        score: f64,
        correct: Vec<String>,
        extra: Vec<String>,
        missing: Vec<String>,
        ignored: Vec<String>,
    },
    Review {
        reason: String,
    },
}

#[derive(Serialize, Deserialize)]
pub struct Report {
    pub id: u64,
    pub samples: Vec<Sample>,
    pub verdict: Option<Verdict>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<crate::fingerprint::Fingerprint>,
}

impl Report {
    pub fn new(id: u64) -> Self {
        Self {
            id,
            samples: Vec::new(),
            verdict: None,
            fingerprint: None,
        }
    }

    pub fn summarize(&mut self, job: &mut Job, finished: bool) {
        let mut models = self
            .samples
            .iter()
            .filter_map(|s| s.observed_model.as_deref());
        job.observed_model = models.next().map(|first| {
            if models.any(|m| m != first) {
                "返回多个模型".into()
            } else {
                first.to_owned()
            }
        });
        let sum = |field: fn(&Tokens) -> Option<u64>| {
            if self.samples.is_empty() {
                return None;
            }
            self.samples
                .iter()
                .try_fold(0_u64, |acc, sample| acc.checked_add(field(&sample.tokens)?))
        };
        job.tokens.input = sum(|t| t.input);
        job.tokens.output = sum(|t| t.output);
        job.tokens.reasoning = sum(|t| t.reasoning);
        if !finished {
            return;
        }
        let text = self.samples.first().map_or("", |s| s.text.as_str());
        let verdict = scoring::grade(job.spec.question, text, job.spec.rp040);
        job.summary = match &verdict {
            Verdict::Candy { correct: true, .. } => "正确 · 21 颗".to_owned(),
            Verdict::Candy { answer, .. } => format!("错误 · {answer} 颗"),
            Verdict::Fingerprint => self
                .fingerprint
                .as_ref()
                .map_or_else(|| "评分不可用，请查看采样".to_owned(), |fp| fp.summary()),
            Verdict::Pelican => "查看 SVG".to_owned(),
            Verdict::Pompeii { score, .. } => format!("F1 · {score:.1}%"),
            Verdict::Review { .. } => "待人工核对".to_owned(),
        };
        self.verdict = Some(verdict);
    }
}
