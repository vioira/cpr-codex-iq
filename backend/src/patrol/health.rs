//! 按计划、账号分别追踪。只用结构化评分，失败、人工复核和主动停止均不算答错。

use super::Config;
use crate::{
    domain::{Account, Job, Status},
    exam::{Report, Verdict},
};
use dubias_offline::Decision;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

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
                let reference = self.baseline.get_or_insert_with(|| first.model.clone());
                if reference != &first.model {
                    if self.candidate.as_ref() != Some(&first.model) {
                        self.candidate = Some(first.model.clone());
                        self.streak = 0;
                    }
                    Some(Health::ModelChanged)
                } else {
                    None
                }
            }
            _ => return Health::Review,
        };
        if let Some(issue) = problem {
            self.streak = self.streak.saturating_add(1);
            if self.streak < config.consecutive {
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
