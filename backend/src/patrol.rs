//! 巡检计划只在有空位时向主队列交付任务。未交付的账号不占手动名额。

mod health;
mod schedule;

use crate::{
    domain::{Account, Action, HISTORY, Job, Ledger, Spec, Status, now_ms, validate_accounts},
    exam::Report,
};
pub use health::{Health, Member};
pub use schedule::Schedule;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
};

pub const MAX_PLANS: usize = 8;
pub const MAX_MEMBERS: usize = 1000;
pub const MAX_DAILY: usize = 10_000;

#[derive(Clone, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Scope {
    All {},
    Selected { account_ids: Vec<String> },
}

impl Scope {
    pub fn ids(&self) -> Option<&[String]> {
        match self {
            Self::All {} => None,
            Self::Selected { account_ids } => Some(account_ids),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Config {
    pub name: String,
    pub spec: Spec,
    pub scope: Scope,
    pub schedule: Schedule,
    pub offset_minutes: i16,
    pub daily_limit: usize,
    pub consecutive: u8,
    pub min_score: u8,
}

impl Config {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.name.trim().is_empty()
            || self.name.chars().count() > 40
            || self.name.contains(char::is_control)
        {
            return Err("计划名称须为 1 至 40 个字符");
        }
        self.spec.validate()?;
        if let Some(ids) = self.scope.ids() {
            validate_accounts(ids)?;
        }
        if !self.schedule.valid() || !(-720..=840).contains(&self.offset_minutes) {
            return Err("请检查巡检周期、时间和时区");
        }
        if !(self.spec.question.calls()..=MAX_DAILY).contains(&self.daily_limit) {
            return Err("每日上限须至少够一个账号完成测评，最多 10000 次");
        }
        if !(1..=10).contains(&self.consecutive) || !(1..=100).contains(&self.min_score) {
            return Err("连续次数须为 1 至 10，F1 阈值须为 1 至 100");
        }
        Ok(())
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub batch: u64,
    pub started_at: u64,
    pub finished_at: Option<u64>,
    pub total: usize,
    pub finished: usize,
    pub alarms: usize,
    pub occupied: usize,
    pub unavailable: usize,
    pub limited: usize,
    pub cancelled: usize,
    pub error: Option<String>,
}

impl Run {
    fn settle(&mut self, now: u64) {
        if self.finished_at.is_none()
            && self.finished + self.occupied + self.unavailable + self.limited + self.cancelled
                >= self.total
        {
            self.finished_at = Some(now);
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub id: u64,
    pub version: u64,
    pub config: Config,
    pub enabled: bool,
    pub next_at: Option<u64>,
    pub last: Option<Run>,
    pub used: usize,
    pub usage_day: i64,
    pub count: usize,
    pub last_dispatch: u64,
    #[serde(default)]
    pub member_pages: Vec<bool>,
    #[serde(skip)]
    // 已提交视图和写事务共用名单，只有变更中的计划需要复制成员。
    pub members: Arc<Vec<Member>>,
    #[serde(skip)]
    pub dirty: bool,
    #[serde(skip)]
    pub slot: usize,
}

impl Plan {
    pub fn new(id: u64, slot: usize, config: Config, accounts: Vec<Account>, now: u64) -> Self {
        let mut plan = Self {
            id,
            slot,
            version: 1,
            enabled: false,
            next_at: None,
            last: None,
            used: 0,
            usage_day: schedule::day(now, config.offset_minutes),
            config,
            members: Arc::default(),
            count: 0,
            last_dispatch: 0,
            member_pages: Vec::new(),
            dirty: true,
        };
        plan.refresh_members(accounts);
        plan
    }

    pub fn edit(&mut self, config: Config, accounts: Vec<Account>, now: u64) {
        self.reset_day(now);
        if config.spec != self.config.spec
            || config.consecutive != self.config.consecutive
            || config.min_score != self.config.min_score
        {
            self.members = Arc::default();
        }
        if self.enabled
            && (config.schedule != self.config.schedule
                || config.offset_minutes != self.config.offset_minutes)
        {
            self.next_at = Some(config.schedule.next(now, config.offset_minutes, None));
        }
        self.usage_day = schedule::day(now, config.offset_minutes);
        self.config = config;
        self.refresh_members(accounts);
        self.version += 1;
        self.dirty = true;
    }

    pub fn set_enabled(&mut self, enabled: bool, now: u64) {
        self.enabled = enabled;
        self.next_at = enabled.then(|| {
            self.config
                .schedule
                .next(now, self.config.offset_minutes, None)
        });
        self.version += 1;
        self.dirty = true;
    }

    pub fn busy(&self) -> bool {
        self.last
            .as_ref()
            .is_some_and(|run| run.finished_at.is_none())
    }

    pub fn day(&self, now: u64) -> i64 {
        schedule::day(now, self.config.offset_minutes)
    }

    pub fn next_midnight(&self, now: u64) -> u64 {
        Schedule::Daily { minute: 0 }.next(now, self.config.offset_minutes, None)
    }

    pub fn used_today(&self, now: u64) -> usize {
        if self.day(now) > self.usage_day {
            0
        } else {
            self.used
        }
    }

    fn reset_day(&mut self, now: u64) {
        if self.day(now) > self.usage_day {
            self.usage_day = self.day(now);
            self.used = 0;
        }
    }

    fn refresh_members(&mut self, accounts: Vec<Account>) {
        let mut previous: HashMap<_, _> = Arc::unwrap_or_clone(std::mem::take(&mut self.members))
            .into_iter()
            .map(|m| (m.account.id.clone(), m))
            .collect();
        self.members = Arc::new(
            accounts
                .into_iter()
                .map(|a| {
                    if let Some(mut member) = previous.remove(&a.id) {
                        member.account = a.for_index();
                        member.waiting = false;
                        member
                    } else {
                        Member::new(a)
                    }
                })
                .collect(),
        );
        self.count = self.members.len();
    }

    // 只推进到未来的首个时刻。正在运行的计划跨过另一个执行点时也不排第二轮。
    pub fn advance(&mut self, now: u64) {
        if self.next_at.is_some_and(|due| due <= now) {
            self.next_at = Some(self.config.schedule.next(
                now,
                self.config.offset_minutes,
                self.next_at,
            ));
            self.dirty = true;
        }
    }

    fn start(
        &mut self,
        batch: u64,
        targets: Result<Vec<Account>, String>,
        only: Option<&str>,
        occupied: &HashSet<&str>,
        now: u64,
    ) {
        self.advance(now);
        self.reset_day(now);
        self.version += 1;
        self.dirty = true;
        let mut run = Run {
            batch,
            started_at: now,
            ..Run::default()
        };
        match targets {
            Err(message) => run.error = Some(message),
            Ok(accounts) => {
                let ids: HashSet<_> = accounts.iter().map(|a| a.id.clone()).collect();
                if only.is_none() {
                    // 固定名单内本次失权的人保留原有记录，恢复授权后可继续巡检。
                    let roster = if let Some(selected) = self.config.scope.ids() {
                        let mut found: HashMap<_, _> =
                            accounts.into_iter().map(|a| (a.id.clone(), a)).collect();
                        selected
                            .iter()
                            .map(|id| {
                                found
                                    .remove(id)
                                    .or_else(|| {
                                        self.members
                                            .iter()
                                            .find(|m| m.account.id == *id)
                                            .map(|m| m.account.clone())
                                    })
                                    .unwrap_or_else(|| Account {
                                        id: id.clone(),
                                        name: id.clone(),
                                    })
                            })
                            .collect()
                    } else {
                        accounts
                    };
                    self.refresh_members(roster);
                }
                for member in Arc::make_mut(&mut self.members) {
                    let id = &member.account.id;
                    if only.is_some_and(|single| single != id) {
                        continue;
                    }
                    run.total += 1;
                    if !ids.contains(id) {
                        run.unavailable += 1;
                    } else if occupied.contains(id.as_str()) {
                        run.occupied += 1;
                    } else if self.used + self.config.spec.question.calls()
                        > self.config.daily_limit
                    {
                        run.limited += 1;
                    } else {
                        member.waiting = true;
                    }
                }
                if run.total == 0 {
                    run.error = Some("当前没有可用账号".into());
                }
            }
        }
        run.settle(now);
        self.last = Some(run);
    }

    // 每次只交付一项。按上次完成时间轮换，避免小额度的计划永远只测前几个账号。
    fn next_job(&mut self, id: u64, pending: &VecDeque<Job>, now: u64) -> Option<Job> {
        self.reset_day(now);
        let run = self.last.as_mut()?;
        if run.finished_at.is_some() {
            return None;
        }
        let calls = self.config.spec.question.calls();
        let mut next = None;
        for member in Arc::make_mut(&mut self.members) {
            if !member.waiting {
                continue;
            }
            if pending.iter().any(|j| j.account.id == member.account.id) {
                member.waiting = false;
                run.occupied += 1;
                self.dirty = true;
            } else if self.used + calls > self.config.daily_limit {
                member.waiting = false;
                run.limited += 1;
                self.dirty = true;
            } else if next
                .as_ref()
                .is_none_or(|m: &&mut Member| m.last_at > member.last_at)
            {
                next = Some(member);
            }
        }
        run.settle(now);
        let member = next?;
        member.waiting = false;
        self.used += calls;
        self.last_dispatch = id;
        self.dirty = true;
        let mut job = Job::queued(
            id,
            run.batch,
            member.account.clone(),
            self.config.spec.clone(),
            now,
        );
        job.patrol_id = Some(self.id);
        // 本轮已用完额度时立即结算余下的名单，不让积压的任务跨过零点再消耗次日额度。
        if self.used + calls > self.config.daily_limit {
            for member in Arc::make_mut(&mut self.members) {
                if member.waiting {
                    member.waiting = false;
                    run.limited += 1;
                }
            }
        }
        Some(job)
    }

    // 极少数任务（如三轮指纹）会跨过本地午夜，新一天也必须有额度才能继续。
    pub fn reserve_after_midnight(&mut self, now: u64) -> bool {
        self.reset_day(now);
        if self.used >= self.config.daily_limit {
            return false;
        }
        self.used += 1;
        self.dirty = true;
        true
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub plan_name: String,
    pub health: Health,
    pub job: Job,
}

// 主索引只存各计划和历史的槽位版本，详细数据由 Store 加载。旧版索引缺少此项时为空。
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Patrol {
    pub revision: u64,
    pub active: bool,
    pub slots: [u64; MAX_PLANS],
    pub history_version: u64,
    #[serde(skip)]
    pub plans: Vec<Plan>,
    #[serde(skip)]
    pub history: VecDeque<Entry>,
    #[serde(skip)]
    pub history_dirty: bool,
}

impl Patrol {
    pub fn busy(&self) -> bool {
        self.plans.iter().any(Plan::busy)
    }

    pub fn next_at(&self) -> Option<u64> {
        self.plans.iter().filter_map(|p| p.next_at).min()
    }

    pub fn plan(&self, id: u64) -> Option<&Plan> {
        self.plans.iter().find(|p| p.id == id)
    }

    pub fn plan_mut(&mut self, id: u64) -> Option<&mut Plan> {
        self.plans.iter_mut().find(|p| p.id == id)
    }

    // 在接受任务的同一笔变更中跳过其他轮次的候选账号。
    // 即使队列只有一个名额、下次补位时手动测试已结束，也不会立刻再次扣费。
    pub fn skip_occupied(&mut self, ids: &[String], at: u64) {
        for plan in self.plans.iter_mut().filter(|p| p.busy()) {
            let Some(run) = &mut plan.last else { continue };
            for member in Arc::make_mut(&mut plan.members) {
                if member.waiting && ids.contains(&member.account.id) {
                    member.waiting = false;
                    run.occupied += 1;
                    plan.dirty = true;
                }
            }
            run.settle(at);
            plan.advance(at);
        }
    }

    pub fn stop_waiting(&mut self, action: &Action) {
        let now = now_ms();
        for plan in &mut self.plans {
            if let Some(run) = &mut plan.last
                && run.finished_at.is_none()
                && (matches!(action, Action::CancelAll { .. })
                    || matches!(action, Action::CancelBatch { batch } if *batch == run.batch))
            {
                for member in Arc::make_mut(&mut plan.members) {
                    if member.waiting {
                        run.cancelled += 1;
                        member.waiting = false;
                    }
                }
                run.settle(now);
                plan.advance(now);
                plan.dirty = true;
            }
        }
    }

    pub fn free_slot(&self) -> Option<u8> {
        (0..=HISTORY as u8).find(|slot| !self.history.iter().any(|e| e.job.slot == Some(*slot)))
    }

    pub fn record(&mut self, job: Job, report: Option<&Report>) {
        let plan = self
            .plan_mut(job.patrol_id.expect("巡检编号"))
            .expect("运行中计划不能删除");
        let member = Arc::make_mut(&mut plan.members)
            .iter_mut()
            .find(|m| m.account.id == job.account.id)
            .expect("计划成员");
        let health = member.observe(&plan.config, &job, report);
        let run = plan.last.as_mut().expect("巡检批次");
        if matches!(job.status, Status::Cancelled | Status::Interrupted) {
            run.cancelled += 1;
        } else {
            run.finished += 1;
            run.alarms += usize::from(health.alarm());
        }
        let at = job.finished_at.unwrap_or_else(now_ms);
        run.settle(at);
        plan.advance(at);
        plan.dirty = true;
        let plan_name = plan.config.name.clone();
        self.history.push_front(Entry {
            plan_name,
            health,
            job,
        });
        self.history.truncate(HISTORY);
        self.history_dirty = true;
    }
}

impl Ledger {
    pub fn start_patrol(
        &mut self,
        id: u64,
        targets: Result<Vec<Account>, String>,
        only: Option<&str>,
        now: u64,
    ) -> Result<u64, &'static str> {
        let plan = self.patrol.plan_mut(id).ok_or("该计划已删除")?;
        if plan.busy() {
            return Err("上一轮尚未结束");
        }
        if let Some(account_id) = only
            && !plan.members.iter().any(|m| m.account.id == account_id)
        {
            return Err("该账号不在当前计划中");
        }
        self.sequence += 1;
        let occupied = self.pending.iter().map(|j| j.account.id.as_str()).collect();
        plan.start(self.sequence, targets, only, &occupied, now);
        Ok(self.sequence)
    }

    pub fn fill_patrol(&mut self, now: u64) {
        if self.paused {
            return;
        }
        while self.pending.len() < self.concurrency.get() {
            let Some(plan) = self
                .patrol
                .plans
                .iter_mut()
                .filter(|p| p.busy() && p.members.iter().any(|m| m.waiting))
                .min_by_key(|p| p.last_dispatch)
            else {
                break;
            };
            if let Some(job) = plan.next_job(self.sequence + 1, &self.pending, now) {
                self.sequence += 1;
                self.patrol
                    .skip_occupied(std::slice::from_ref(&job.account.id), now);
                self.pending.push_back(job);
            }
        }
    }
}

#[cfg(test)]
mod tests;
