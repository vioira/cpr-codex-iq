//! 持久队列的状态转换、账号独占和有限历史

use crate::patrol::Patrol;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashSet, VecDeque},
    time::{SystemTime, UNIX_EPOCH},
};

pub const MAX_PENDING: usize = 100;
pub const HISTORY: usize = 100;
pub const MAX_CONCURRENCY: usize = 5;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(try_from = "usize")]
pub struct Concurrency(usize);

impl Default for Concurrency {
    fn default() -> Self {
        Self(1)
    }
}

impl Concurrency {
    pub fn get(self) -> usize {
        self.0
    }
}

impl TryFrom<usize> for Concurrency {
    type Error = &'static str;

    fn try_from(value: usize) -> Result<Self, Self::Error> {
        if (1..=MAX_CONCURRENCY).contains(&value) {
            Ok(Self(value))
        } else {
            Err("并行数须在 1 至 5 之间")
        }
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Question {
    Candy,
    Fingerprint,
    Pelican,
    Pompeii,
}

impl Question {
    pub fn calls(self) -> usize {
        if self == Self::Fingerprint { 3 } else { 1 }
    }
}

#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    #[default]
    Auto,
    None,
    Minimal,
    Low,
    Medium,
    High,
    Xhigh,
    Max,
    Ultra,
    Persistent,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Spec {
    pub client_key_id: String,
    pub model: String,
    pub effort: Effort,
    pub question: Question,
    #[serde(default)]
    pub rp040: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Submission {
    pub nonce: String,
    pub spec: Spec,
    pub account_ids: Vec<String>,
}

pub fn identifier(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 160
        && id.trim() == id
        && !id.contains(char::is_control)
        && id.len() + id.matches(['"', '\\']).count() <= 160
}

impl Spec {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !identifier(&self.client_key_id) || !identifier(&self.model) {
            return Err("请检查客户端密钥与模型");
        }
        if self.rp040 && self.question != Question::Pompeii {
            return Err("只有庞贝题可以选择 RP040");
        }
        Ok(())
    }
}

impl Submission {
    pub fn validate(&self) -> Result<(), &'static str> {
        self.spec.validate()?;
        if self.nonce.len() < 8
            || self.nonce.len() > 64
            || !self
                .nonce
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err("请检查客户端密钥、模型与任务标识");
        }
        validate_accounts(&self.account_ids)
    }
}

pub fn validate_accounts(ids: &[String]) -> Result<(), &'static str> {
    if ids.is_empty() || ids.len() > MAX_PENDING {
        return Err("每次请选择 1 至 100 个账号");
    }
    let mut seen = HashSet::new();
    if ids.iter().any(|id| !identifier(id) || !seen.insert(id)) {
        return Err("账号标识为空、过长或重复");
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Queued,
    Running,
    Cancelling,
    Completed,
    Failed,
    Cancelled,
    Interrupted,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub name: String,
}

impl Account {
    // 长名称只在目录中完整显示，为队列索引的 200 条任务及幂等标识预留空间。
    pub(crate) fn for_index(mut self) -> Self {
        let mut remaining = 112_usize;
        self.name = self
            .name
            .chars()
            .filter(|c| !c.is_control())
            .take_while(|&c| {
                let size = c.len_utf8() + usize::from(matches!(c, '"' | '\\'));
                let Some(rest) = remaining.checked_sub(size) else {
                    return false;
                };
                remaining = rest;
                true
            })
            .collect();
        if self.name.trim().is_empty() {
            self.name.clone_from(&self.id);
        }
        self
    }
}

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    pub input: Option<u64>,
    pub output: Option<u64>,
    pub reasoning: Option<u64>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: u64,
    pub batch: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patrol_id: Option<u64>,
    pub account: Account,
    pub spec: Spec,
    pub status: Status,
    pub created_at: u64,
    pub started_at: Option<u64>,
    pub finished_at: Option<u64>,
    pub summary: String,
    pub tokens: Tokens,
    pub observed_model: Option<String>,
    pub slot: Option<u8>,
}

impl Job {
    pub fn queued(id: u64, batch: u64, account: Account, spec: Spec, created_at: u64) -> Self {
        Self {
            id,
            batch,
            account: account.for_index(),
            spec,
            created_at,
            patrol_id: None,
            status: Status::Queued,
            started_at: None,
            finished_at: None,
            summary: String::new(),
            observed_model: None,
            tokens: Tokens::default(),
            slot: None,
        }
    }

    pub fn start(&mut self) -> Self {
        self.started_at = Some(now_ms());
        self.status = Status::Running;
        self.clone()
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ledger {
    pub sequence: u64,
    pub paused: bool,
    #[serde(default)]
    pub concurrency: Concurrency,
    pub pending: VecDeque<Job>,
    pub history: VecDeque<Job>,
    pub preferences: Option<Spec>,
    // 即使刚完成的结果已被清理，网络重发也不能触发第二轮计费
    pub receipts: VecDeque<(String, u64)>,
    #[serde(default)]
    pub patrol: Patrol,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
pub enum Action {
    Pause,
    Resume,
    SetConcurrency { concurrency: Concurrency },
    Cancel { id: u64 },
    CancelBatch { batch: u64 },
    CancelAll { revision: u64 },
}

impl Ledger {
    pub fn receipt(&self, nonce: &str) -> Option<u64> {
        self.receipts
            .iter()
            .find(|(key, _)| key == nonce)
            .map(|r| r.1)
    }

    pub fn check_available(&self, ids: &[String]) -> Result<(), &'static str> {
        if ids.len() + self.pending.len() > MAX_PENDING {
            return Err("队列最多容纳 100 个账号，请等待部分测试完成");
        }
        if self.pending.iter().any(|job| ids.contains(&job.account.id)) {
            return Err("所选账号已在排队或测试中，本批未加入，请刷新后重新选择");
        }
        Ok(())
    }

    pub fn enqueue(
        &mut self,
        request: Submission,
        accounts: Vec<Account>,
    ) -> Result<u64, &'static str> {
        if let Some(batch) = self.receipt(&request.nonce) {
            return Ok(batch);
        }
        self.check_available(&request.account_ids)?;
        if !accounts.iter().map(|a| &a.id).eq(&request.account_ids) {
            return Err("账号目录发生变化，请刷新后重试");
        }
        let batch = self.sequence + 1;
        let created_at = now_ms();
        self.patrol.skip_occupied(&request.account_ids, created_at);
        self.preferences = Some(request.spec.clone());
        // 仅有尚未发起请求、等待刷新权限的巡检可能处于排队状态。
        let start = self
            .pending
            .partition_point(|j| j.status != Status::Queued || j.patrol_id.is_none());
        for (offset, account) in accounts.into_iter().enumerate() {
            self.sequence += 1;
            self.pending.insert(
                start + offset,
                Job::queued(
                    self.sequence,
                    batch,
                    account,
                    request.spec.clone(),
                    created_at,
                ),
            );
        }
        self.receipts.push_front((request.nonce, batch));
        self.receipts.truncate(128);
        Ok(batch)
    }

    pub fn next_ready(&mut self) -> Option<&mut Job> {
        if self.paused {
            return None;
        }
        // 启动顺序始终与入队顺序一致。运行中和停止中的账号都占用前面的名额。
        self.pending
            .iter_mut()
            .take(self.concurrency.0)
            .find(|job| job.status == Status::Queued)
    }

    pub fn take_active(&mut self, id: u64) -> Option<Job> {
        let index = self.pending.iter().position(|job| {
            job.id == id && matches!(job.status, Status::Running | Status::Cancelling)
        })?;
        let job = self.pending.remove(index)?;
        if self.pending.is_empty() && !self.patrol.busy() {
            self.paused = false;
        }
        Some(job)
    }

    // 仅用于执行前发现权限快照过期的任务。已在停止中的任务不能重新排队。
    pub fn defer_unstarted(&mut self, id: u64) -> bool {
        let Some(index) = self
            .pending
            .iter()
            .position(|j| j.id == id && j.status == Status::Running)
        else {
            return false;
        };
        let Some(mut job) = self.pending.remove(index) else {
            return false;
        };
        job.status = Status::Queued;
        job.started_at = None;
        // 仍在执行的账号排在前面，待执行项按原始入队顺序保留，便于中断恢复。
        let index = self.pending.partition_point(|j| {
            j.status != Status::Queued
                || (j.patrol_id.is_some(), j.id) < (job.patrol_id.is_some(), id)
        });
        self.pending.insert(index, job);
        true
    }

    pub fn interrupt(&mut self) -> bool {
        let mut interrupted = false;
        while let Some(mut job) = self
            .pending
            .pop_front_if(|job| job.status != Status::Queued)
        {
            job.status = Status::Interrupted;
            job.summary = "上次执行中断，未自动重试".to_owned();
            job.finished_at = Some(now_ms());
            self.archive(job);
            interrupted = true;
        }
        if interrupted {
            self.paused = !self.pending.is_empty() || (self.paused && self.patrol.busy());
        }
        interrupted
    }

    pub fn archive(&mut self, job: Job) {
        if job.patrol_id.is_some() {
            self.patrol.record(job, None);
            return;
        }
        self.history.push_front(job);
        self.history.truncate(HISTORY);
    }

    // 正在执行的账号直到上游操作已结束或关闭才解除占用
    pub fn apply(&mut self, action: Action) -> Vec<u64> {
        match action {
            Action::Pause => {
                self.paused = !self.pending.is_empty() || self.patrol.busy();
                return vec![];
            }
            Action::Resume => {
                self.paused = false;
                return vec![];
            }
            Action::SetConcurrency { concurrency } => {
                self.concurrency = concurrency;
                return vec![];
            }
            _ => {}
        }
        self.patrol.stop_waiting(&action);
        let mut stopped = Vec::new();
        let mut retain = VecDeque::new();
        while let Some(mut job) = self.pending.pop_front() {
            let matched = match action {
                Action::Cancel { id } => job.id == id,
                Action::CancelBatch { batch } => job.batch == batch,
                Action::CancelAll { .. } => true,
                _ => false,
            };
            if matched && job.status == Status::Queued {
                job.status = Status::Cancelled;
                job.finished_at = Some(now_ms());
                job.summary = "未发起请求".to_owned();
                self.archive(job);
            } else {
                if matched {
                    job.status = Status::Cancelling;
                    stopped.push(job.id);
                }
                retain.push_back(job);
            }
        }
        self.pending = retain;
        if self.pending.is_empty() && !self.patrol.busy() {
            self.paused = false;
        }
        stopped
    }

    // 始终保留一个空槽，先写详情再提交索引，写失败不会覆盖可见历史
    pub fn free_slot(&self) -> Option<u8> {
        (0..=HISTORY as u8).find(|slot| !self.history.iter().any(|j| j.slot == Some(*slot)))
    }
}
