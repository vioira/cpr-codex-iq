//! 只判定明确给出的答案，不把中间数字、无效 JSON 或图片占位符视为通过

use super::{Question, Verdict};
use serde::Deserialize;
use std::collections::BTreeSet;

const GARDEN: &str = "AD AF AH AI BE BF BI CD CE CG CI DG DH DI EI FI";
const RP040: &str = "AF BC BG BH CF CG CH DE DH DI FG HI";
const EXCLUDED: [&str; 3] = ["CD", "DF", "EI"];

pub(super) fn grade(question: Question, text: &str, rp040: bool) -> Verdict {
    let result = match question {
        Question::Candy => candy(text)
            .map(|answer| Verdict::Candy {
                answer,
                correct: answer == 21,
            })
            .ok_or("未找到格式明确的最终数值，请核对原文"),
        Question::Fingerprint => Ok(Verdict::Fingerprint),
        Question::Pelican => {
            let lower = text.to_ascii_lowercase();
            if lower
                .split_once("<svg")
                .is_some_and(|(_, s)| s.contains("</svg>"))
            {
                Ok(Verdict::Pelican)
            } else {
                Err("未找到完整的 SVG，请核对原文")
            }
        }
        Question::Pompeii => edges(text, rp040),
    };
    result.unwrap_or_else(|reason| Verdict::Review {
        reason: reason.to_owned(),
    })
}

fn candy(text: &str) -> Option<u32> {
    let last = text
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty() && *line != "```")?;
    let plain = last.replace(['*', '＄', '$', ' ', '\t', '\u{3000}', '`'], "");
    let plain = plain.trim_end_matches(['.', '。', '！', '!']);
    let answer = ["最终答案", "答案", "结论", "Answer"]
        .iter()
        .find_map(|prefix| plain.strip_prefix(prefix))
        .unwrap_or(plain)
        .trim_start_matches([':', '：', '是', '为', '=']);
    let answer = answer.trim_end_matches(['颗', '个', '粒', '糖', '果']);
    let answer = answer
        .strip_prefix("\\boxed{")
        .and_then(|v| v.strip_suffix('}'))
        .unwrap_or(answer);
    let digits = answer
        .chars()
        .map(|c| match c {
            '０'..='９' => (c as u32 - '０' as u32 + 48) as u8 as char,
            _ => c,
        })
        .collect::<String>();
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

#[derive(Deserialize)]
struct Graph {
    edges: Vec<Edge>,
}

#[derive(Deserialize)]
struct Edge {
    a: char,
    b: char,
}

fn edges(text: &str, rp040: bool) -> Result<Verdict, &'static str> {
    let body = text.trim();
    let body = body
        .strip_prefix("```")
        .and_then(|v| v.strip_suffix("```"))
        .map(|v| v.strip_prefix("json").unwrap_or(v).trim())
        .unwrap_or(body);
    let graph: Graph =
        serde_json::from_str(body).map_err(|_| "未得到约定的 edges JSON，请核对原文")?;
    let mut proposed = BTreeSet::new();
    for Edge { a, b } in graph.edges {
        if !('A'..='I').contains(&a) || !('A'..='I').contains(&b) || a == b {
            return Err("出现无效标签或自身相连，请核对原文");
        }
        if !proposed.insert(format!("{}{}", a.min(b), a.max(b))) {
            return Err("同一碎片对被重复提交，请核对原文");
        }
    }
    let ignored = if rp040 {
        EXCLUDED
            .into_iter()
            .filter_map(|edge| proposed.take(edge))
            .collect()
    } else {
        Vec::new()
    };
    let gold: BTreeSet<_> = (if rp040 { RP040 } else { GARDEN })
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    let correct: Vec<_> = proposed.intersection(&gold).cloned().collect();
    Ok(Verdict::Pompeii {
        score: 200.0 * correct.len() as f64 / (gold.len() + proposed.len()) as f64,
        correct,
        missing: gold.difference(&proposed).cloned().collect(),
        extra: proposed.difference(&gold).cloned().collect(),
        ignored,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explicit_final_values_are_graded() {
        for text in ["21", "**最终答案：２１颗。**", r"$\boxed{21}$"] {
            assert_eq!(candy(text), Some(21));
        }
        assert_eq!(candy("取 21 颗也行\n答案：20"), Some(20));
        for text in ["", "21 或 22", "可能是 21", "结果 21.3", "21+1"] {
            assert_eq!(candy(text), None);
        }
    }

    fn graph(pairs: &str) -> String {
        let edges = pairs
            .split_whitespace()
            .map(|s| serde_json::json!({ "a": &s[..1], "b": &s[1..] }))
            .collect::<Vec<_>>();
        serde_json::json!({ "edges": edges }).to_string()
    }

    #[test]
    fn unordered_edges_and_exclusions_follow_each_key() {
        let Verdict::Pompeii {
            score,
            correct,
            ignored,
            ..
        } = edges(&graph(&format!("{RP040} DC FD IE")), true).unwrap()
        else {
            panic!()
        };
        assert_eq!(score, 100.0);
        assert_eq!(correct.len(), 12);
        assert_eq!(ignored, EXCLUDED);
        let Verdict::Pompeii {
            score,
            correct,
            ignored,
            ..
        } = edges(&graph(GARDEN), false).unwrap()
        else {
            panic!()
        };
        assert_eq!(score, 100.0);
        assert_eq!(correct.len(), 16);
        assert!(ignored.is_empty());
        assert!(edges(&graph("AA"), false).is_err());
        assert!(edges(&graph("AB BA"), false).is_err());
        assert!(edges(&graph("AJ"), true).is_err());
        assert!(edges("{}", false).is_err());
    }
}
