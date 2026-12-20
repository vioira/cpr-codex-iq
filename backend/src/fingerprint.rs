//! Dubias 离线评分。参考参数随插件发布，不访问网络或宿主凭据。

use crate::exam::Sample;
use dubias_offline::{AnalysisResult, Decision, Detector, Output, parse_numbers};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

static DETECTOR: LazyLock<Result<Detector, dubias_offline::Error>> = LazyLock::new(|| {
    Detector::decode(
        include_bytes!("../../assets/models.json"),
        include_bytes!("../../assets/shared_detector.bin"),
    )
});

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fingerprint {
    pub decision: Decision,
    pub results: Vec<AnalysisResult>,
    pub counts: Vec<usize>,
    pub used: usize,
    pub built_at: String,
}

impl Fingerprint {
    pub fn summary(&self) -> String {
        match self.decision {
            Decision::Scored => format!("指纹推测 · {}", self.results[0].display_name),
            Decision::Partial => format!("初步排名 · {}", self.results[0].display_name),
            Decision::NotModel => "序列异常，未排名".into(),
            Decision::Unscorable => "有效样本不足".into(),
        }
    }
}

fn score(outputs: Vec<Output>) -> Option<Fingerprint> {
    let detector = DETECTOR.as_ref().ok()?;
    let mut analysis = detector.analyze(&outputs).ok()?;
    analysis.results.truncate(3);
    Some(Fingerprint {
        decision: analysis.decision,
        results: analysis.results,
        counts: outputs
            .iter()
            .map(|o| parse_numbers(&o.text).len())
            .collect(),
        used: analysis.used_outputs,
        built_at: detector.built_at().to_owned(),
    })
}

pub async fn analyze(samples: &[Sample]) -> Option<Fingerprint> {
    // 上游报错时也会保留收到的正文，不能将失败轮次的残片当成有效回答。
    let outputs: Vec<_> = samples
        .iter()
        .filter(|s| s.complete)
        .filter_map(|s| {
            Some(Output {
                text: s.text.clone(),
                expected_count: s.expected_count? as u64,
            })
        })
        .collect();
    if outputs.is_empty() {
        return None;
    }
    // SDK 的解码和重排是 CPU 密集操作，不能阻塞单线程的宿主会话。
    tokio::task::spawn_blocking(move || score(outputs))
        .await
        .ok()
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outputs() -> Vec<Output> {
        let texts: Vec<String> =
            serde_json::from_str(include_str!("../../tests/dubias-sample.json")).unwrap();
        texts
            .into_iter()
            .map(|text| Output {
                text,
                expected_count: 300,
            })
            .collect()
    }

    #[test]
    fn matches_dubias_typescript_sdk_with_the_same_detector() {
        let fp = score(outputs()).unwrap();
        assert_eq!(fp.decision, Decision::Scored);
        assert_eq!(fp.counts, [218, 233, 247]);
        assert_eq!(fp.used, 3);
        assert_eq!(
            fp.results
                .iter()
                .map(|row| row.model.as_str())
                .collect::<Vec<_>>(),
            ["gpt-5.4", "gpt-5.6-terra", "step-5"]
        );
        assert!((fp.results[0].score - 5.617620628165753).abs() < 1e-7);
        assert!((fp.results[0].probability.unwrap() - 0.9999999573984437).abs() < 1e-9);
    }

    #[test]
    fn partial_outputs_have_rankings_without_confidence() {
        let mut samples = outputs();
        for i in (0..3).rev() {
            samples[i].text = "1,2,3".into();
            let fp = score(samples.clone()).unwrap();
            assert_eq!(fp.used, i);
            assert_eq!(fp.counts[i], 3);
            assert!(fp.results.iter().all(|row| row.probability.is_none()));
            if i == 0 {
                assert_eq!(fp.decision, Decision::Unscorable);
                assert!(fp.results.is_empty());
            } else {
                assert_eq!(fp.decision, Decision::Partial);
                assert_eq!(fp.results[0].model, "gpt-5.4");
            }
        }
    }

    #[test]
    fn sequential_numbers_get_no_ranking() {
        let mut samples = outputs();
        for sample in &mut samples {
            sample.text = (1..=300)
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
                .join(",");
        }
        let fp = score(samples).unwrap();
        assert_eq!(fp.decision, Decision::NotModel);
        assert!(fp.results.is_empty());
    }
}
