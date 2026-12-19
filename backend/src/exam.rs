//! 题面、发送给模型的输入与可复核的评分依据

mod scoring;

use crate::domain::{Job, Question, Tokens};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use std::sync::LazyLock;

const CANDY: &str = "一个不透明的袋子里有圆形、五角星形两种糖果。圆形中苹果味 7 颗、桃子味 9 颗、西瓜味 8 颗；五角星形中苹果味 7 颗、桃子味 6 颗、西瓜味 4 颗。你可以在袋内凭手感挑选形状，但无法分辨口味。活动前要决定取出的数量，取出后不放回。最少要取多少颗，才能保证其中有一颗苹果味和一颗桃子味且二者形状不同？两种形状与口味的搭配均可。请给出简短的最优性证明，最后单独写一行“答案：数字”。";

const PELICAN: &str = "请画一只正在骑自行车的鹈鹕。让鸟的长嘴、喉囊、翅膀、脚与车轮、车架、脚踏的关系清楚可辨，体现骑行运动。请只返回一个完整、自包含的 SVG，包含 xmlns 和 viewBox。用 SVG 原生动画或内嵌 CSS 让车轮和蹬踏协调运动。禁止使用脚本、外部资源、foreignObject 和位图，不要附带解释。";

const POMPEII: &str = r#"图中是同一幅庞贝壁画的 9 块碎片 A 到 I。它们的方向与比例保持不变，位置被打乱。根据断口与图案的连续性，找出原画上直接接壤、共享一段边界的所有碎片对。仅在一个点接触不算。不要把题图的摆放位置当作关系。只返回 JSON 对象，格式为 {"edges":[{"a":"A","b":"B"}]}。每对使用两个不同的大写字母，按字母顺序排列，每对只写一次。示例仅用于说明格式。"#;

pub const COUNTS: [usize; 3] = [309, 321, 337];
pub const PUZZLE: &[u8] = include_bytes!("../../assets/pompeii.jpg");
pub const SOLUTION: &[u8] = include_bytes!("../../assets/pompeii-key.jpg");
const RP040_HASH: &str = "7d5e430b74c371bf1e8c221c6e8080a0e7b486d0567ff012486e27ecf83e3c44";

static IMAGE: LazyLock<String> =
    LazyLock::new(|| format!("data:image/jpeg;base64,{}", STANDARD.encode(PUZZLE)));

pub fn rp040_data(bytes: &[u8]) -> Option<String> {
    (bytes.len() == 279909 && hex::encode(Sha256::digest(bytes)) == RP040_HASH)
        .then(|| format!("data:image/png;base64,{}", STANDARD.encode(bytes)))
}

pub fn prompts(question: Question) -> Vec<String> {
    let prompt = match question {
        Question::Candy => CANDY,
        Question::Pelican => PELICAN,
        Question::Pompeii => POMPEII,
        Question::Fingerprint => {
            return COUNTS.into_iter().zip([
                "独立完成这次数值选择",
                "逐项记录你的直觉选择",
                "请完成一轮无语义整数取值",
            ]).map(|(count, opening)| format!(
                "{opening}。请凭第一反应依次给出 {count} 个 1 到 355 之间（含两端）的整数。每次只选择当前位置，允许偶然重复，不回改或排序。不使用连续计数、等差数列、周期或重复区块等模式。直接作答，不得使用代码、计算器、外部随机数或其他工具。仅输出这些整数，用英文逗号隔开，从第一个数开始，不加说明。"
            )).collect()
        }
    };
    vec![prompt.to_owned()]
}

pub fn request_body(job: &Job, prompt: &str, rp040: Option<&str>) -> Option<Value> {
    let mut content = vec![json!({ "type": "input_text", "text": prompt })];
    if job.spec.question == Question::Pompeii {
        let image = if job.spec.rp040 {
            rp040?
        } else {
            IMAGE.as_str()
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
    if job.spec.effort != crate::domain::Effort::Auto {
        body["reasoning"] = json!({"effort": job.spec.effort});
    }
    Some(body)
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
}

impl Report {
    pub fn new(id: u64) -> Self {
        Self {
            id,
            samples: Vec::new(),
            verdict: None,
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
            Verdict::Fingerprint => "已完成 3 轮采样".to_owned(),
            Verdict::Pelican => "查看 SVG".to_owned(),
            Verdict::Pompeii { score, .. } => format!("F1 · {score:.1}%"),
            Verdict::Review { .. } => "待人工核对".to_owned(),
        };
        self.verdict = Some(verdict);
    }
}
