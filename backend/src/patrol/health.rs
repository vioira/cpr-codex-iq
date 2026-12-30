//! 按计划、账号分别追踪。只用结构化评分，失败、人工复核和主动停止均不算答错。

use super::{Config, Patrol};
use crate::{
    domain::{Account, Job, Question, Status},
    exam::{Report, Verdict},
};
use dubias_offline::Decision;
use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, sync::Arc};

// 只比较 GPT 型号中的数字版本，不推断同版本后缀或其他系列的能力高低。
fn gpt_version(model: &str) -> Option<(u32, u32)> {
    let mut parts = model.split('-');
    if !parts.next()?.eq_ignore_ascii_case("gpt") {
        return None;
    }
    let version = parts.next()?;
    let (major, minor) = version.split_once('.').unwrap_or((version, "0"));
    Some((major.parse().ok()?, minor.parse().ok()?))
}

fn is_downgrade(requested: &str, inferred: &str) -> bool {
    gpt_version(requested)
        .zip(gpt_version(inferred))
        .is_some_and(|(requested, inferred)| inferred < requested)
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Health {
    Normal,
    Watch,
    Degraded,
    LowScore,
    ModelChanged,
    RequestError,
    Review,
    Recovered,
    Cancelled,
    Interrupted,
}

impl Health {
    pub fn alarm(self) -> bool {
        matches!(
            self,
            Self::Degraded | Self::LowScore | Self::ModelChanged | Self::RequestError
        )
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub account: Account,
    pub waiting: bool,
    pub recent: VecDeque<Health>,
    pub streak: u8,
    pub last_id: Option<u64>,
    pub last_at: Option<u64>,
    pub summary: String,
    pub baseline: Option<String>,
    candidate: Option<String>,
    alerted: bool,
}

impl Member {
    pub fn new(account: Account) -> Self {
        Self {
            account: account.for_index(),
            waiting: false,
            recent: VecDeque::new(),
            streak: 0,
            last_id: None,
            last_at: None,
            summary: String::new(),
            baseline: None,
            candidate: None,
            alerted: false,
        }
    }

    fn evaluate(&mut self, config: &Config, report: &Report) -> Health {
        let mut threshold = config.consecutive;
        let problem = match &report.verdict {
            Some(Verdict::Candy { correct, .. }) => (!correct).then_some(Health::Degraded),
            Some(Verdict::Pompeii { score, .. }) => {
                (*score < f64::from(config.min_score)).then_some(Health::LowScore)
            }
            Some(Verdict::Fingerprint) => {
                let Some(first) = report
                    .fingerprint
                    .as_ref()
                    .filter(|fp| fp.decision == Decision::Scored && fp.used == 3)
                    .and_then(|fp| fp.results.first())
                    .filter(|first| first.probability.is_some_and(|p| p >= 0.8))
                else {
                    return Health::Review;
                };
                // 先与请求型号比较，避免第一次巡检就把低版本当成正常基准。
                let issue = if is_downgrade(&config.spec.model, &first.model) {
                    threshold = 1;
                    Some(Health::Degraded)
                } else {
                    let reference = self.baseline.get_or_insert_with(|| first.model.clone());
                    (reference != &first.model).then_some(Health::ModelChanged)
                };
                if issue.is_some() && self.candidate.as_ref() != Some(&first.model) {
                    self.candidate = Some(first.model.clone());
                    self.streak = 0;
                }
                issue
            }
            _ => return Health::Review,
        };
        if let Some(issue) = problem {
            self.streak = self.streak.saturating_add(1);
            if self.streak < threshold {
                Health::Watch
            } else {
                issue
            }
        } else if self.alerted {
            Health::Recovered
        } else {
            Health::Normal
        }
    }

    pub fn observe(&mut self, config: &Config, job: &Job, report: Option<&Report>) -> Health {
        let state = match job.status {
            Status::Cancelled => return Health::Cancelled,
            Status::Interrupted => return Health::Interrupted,
            Status::Completed => report.map_or(Health::Review, |r| self.evaluate(config, r)),
            _ => Health::RequestError,
        };
        if !matches!(
            state,
            Health::Watch | Health::Degraded | Health::LowScore | Health::ModelChanged
        ) {
            self.streak = 0;
            self.candidate = None;
        }
        if state.alarm() {
            self.alerted = true;
        } else if state == Health::Recovered {
            self.alerted = false;
        }
        self.last_id = Some(job.id);
        self.last_at = job.finished_at;
        self.summary.clone_from(&job.summary);
        self.recent.push_front(state);
        self.recent.truncate(5);
        state
    }
}

impl Patrol {
    // 旧版只有三轮达标且命中基准才会判为正常或恢复。修正时沿用这个证据，
    // 不重新请求模型，也不把待复核的低概率结果当作降智。
    pub fn repair_fingerprint_baselines(&mut self) -> bool {
        let mut changed = false;
        for plan in &mut self.plans {
            let spec = &plan.config.spec;
            let lower = |model: &String| is_downgrade(&spec.model, model);
            if spec.question != Question::Fingerprint
                || !plan
                    .members
                    .iter()
                    .any(|m| m.baseline.as_ref().is_some_and(lower))
            {
                continue;
            }
            for member in Arc::make_mut(&mut plan.members) {
                let Some(model) = member.baseline.take_if(|m| lower(m)) else {
                    continue;
                };
                let summary = format!("指纹推测 · {model}");
                for state in &mut member.recent {
                    if matches!(state, Health::Normal | Health::Recovered) {
                        *state = Health::Degraded;
                    }
                }
                member.alerted = true;
                if member.recent.front() == Some(&Health::Degraded) {
                    member.streak = member
                        .recent
                        .iter()
                        .take_while(|&&s| s == Health::Degraded)
                        .count() as u8;
                    member.candidate = Some(model);
                    // 批次与任务共用递增序号，上一批次的任务都小于本轮批次号。
                    // 即使本轮超过历史保留上限，也能判定成员的最近一次是否属于本轮。
                    if let Some(run) = &mut plan.last
                        && member.last_id.is_some_and(|id| id > run.batch)
                    {
                        run.alarms += 1;
                    }
                }

                // 历史可能跨越计划配置重置，仅修正与旧基准和当时请求都一致的记录。
                for entry in &mut self.history {
                    let job = &entry.job;
                    if job.patrol_id == Some(plan.id)
                        && job.account.id == member.account.id
                        && job.spec == *spec
                        && matches!(entry.health, Health::Normal | Health::Recovered)
                        && job.summary.trim_end_matches(" · 详情保存失败") == summary
                    {
                        entry.health = Health::Degraded;
                        self.history_dirty = true;
                    }
                }
            }
            plan.dirty = true;
            changed = true;
        }
        changed
    }
}
