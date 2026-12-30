//! 每个实例由一个维护调用调度队列。仅状态写入互斥，各账号的请求独立进行。

use crate::{
    catalog,
    domain::{Job, Question, Status, now_ms},
    exam::{self, Report, Sample},
    gateway::{self, Failure, ROUND_LIMIT},
    patrol::Config,
    storage::Store,
    views::{View, Views},
};
use gateway_plugin_sdk::{
    ErrorCode, PluginFault,
    client::{Empty, HostClient, TypedCall, TypedReply},
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, Mutex as SyncMutex, OnceLock},
    time::Duration,
};
use tokio::{
    sync::{Mutex, Notify, oneshot, watch},
    task::{JoinError, JoinSet},
    time::{Instant, timeout},
};

#[derive(Default)]
pub struct Queue {
    pub changes: Mutex<()>,
    pub views: Views,
    pub waiters: SyncMutex<HashMap<String, oneshot::Sender<()>>>,
    consumer: Mutex<()>,
    pub wake: Notify,
    live: SyncMutex<BTreeMap<u64, Live>>,
}

#[derive(Clone, Copy, Serialize)]
pub struct Progress {
    id: u64,
    round: usize,
    chars: usize,
}

struct Live {
    progress: Progress,
    stop: watch::Sender<bool>,
}

enum Outcome {
    RefreshAccess(u64),
    Finished(Box<Report>, Result<(), Failure>),
}

enum Step {
    Renew,
    Wait(Option<u64>),
    Due {
        id: u64,
        version: u64,
        config: Config,
    },
}

// CPR 在一次维护调用内冻结密钥身份，账号资料和密钥分组则可读到新值。
struct KeySnapshot {
    sequence: u64,
    started_at: i64,
    groups: OnceLock<Vec<String>>,
}

impl KeySnapshot {
    fn stale(&self, job: &Job, check: &Result<catalog::Selection, PluginFault>) -> bool {
        match check {
            // 此任务提交时已用新身份通过验权，旧身份却拒绝。新调用的序号已包含
            // 此任务，若仍被拒绝则正常失败，不能循环刷新。
            Err(fault) => {
                job.id > self.sequence
                    && matches!(fault.code, ErrorCode::Rejected | ErrorCode::Unsupported)
            }
            Ok(selection) => {
                if let Some(groups) = self.groups.get() {
                    return *groups != selection.key_groups
                        || selection.updated_at_ms > self.started_at;
                }
                let _ = self.groups.set(selection.key_groups.clone());
                false
            }
        }
    }
}

impl Queue {
    pub fn store<'a>(&'a self, host: &'a HostClient) -> Store<'a> {
        Store(host, &self.views)
    }

    // 常规读取仅复制快照。校验过期时复用同一个主索引读取，只有版本变化才重新装载。
    pub async fn view(&self, host: &HostClient, verify: bool) -> Result<Arc<View>, PluginFault> {
        let store = self.store(host);
        if let Some(view) = self.views.get() {
            if !verify || self.views.fresh() {
                return Ok(view);
            }
        } else {
            let (ledger, revision) = store.index().await?;
            return Ok(self.views.prime(&ledger, revision.unwrap_or(0)));
        }
        let _guard = self.changes.lock().await;
        let current = self.views.get().ok_or_else(gateway::invalid)?;
        if self.views.fresh() {
            return Ok(current);
        }
        let (ledger, revision) = store.index().await?;
        if current.revision == revision.unwrap_or(0) {
            self.views.checked(true);
            return Ok(current);
        }
        store.load_index(ledger, revision).await?;
        self.views.get().ok_or_else(gateway::invalid)
    }

    pub async fn patrol_view(
        &self,
        host: &HostClient,
        verify: bool,
    ) -> Result<Arc<View>, PluginFault> {
        let view = self.view(host, verify).await?;
        if view.patrol.loaded {
            return Ok(view);
        }
        let _guard = self.changes.lock().await;
        if !self.views.get().is_some_and(|v| v.patrol.loaded) {
            self.store(host).load().await?;
        }
        self.views.get().ok_or_else(gateway::invalid)
    }

    pub fn visible_progress(&self, view: &View) -> Vec<Progress> {
        self.live()
            .values()
            .filter(|l| {
                view.pending.iter().any(|j| {
                    j.id == l.progress.id
                        && matches!(j.status, Status::Running | Status::Cancelling)
                })
            })
            .map(|l| l.progress)
            .collect()
    }

    fn live(&self) -> std::sync::MutexGuard<'_, BTreeMap<u64, Live>> {
        self.live
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn cancel(&self, id: u64) {
        if let Some(live) = self.live().get(&id) {
            live.stop.send_replace(true);
        }
    }

    pub async fn run(
        self: Arc<Self>,
        call: TypedCall<Empty>,
    ) -> Result<TypedReply<Empty>, PluginFault> {
        let _consumer = self.consumer.lock().await;
        let host = &call.host;
        let store = self.store(host);
        // 宿主在上一个维护调用的资源已经撤销后才会再调度
        {
            let _guard = self.changes.lock().await;
            self.live().clear();
            let (mut ledger, version) = store.load().await?;
            let repaired = ledger.patrol.repair_fingerprint_baselines();
            if ledger.interrupt() || repaired {
                store.commit(&mut ledger, version).await?;
            }
        }

        let mut running = JoinSet::new();
        let mut result = self.schedule(host, &mut running).await;
        // 预算不足、流关闭异常或持久化失败时停止补位，但不丢弃其他已发出的请求。
        while let Some(done) = running.join_next().await {
            let saved = self.finish(&store, done).await;
            result = result.and(saved.map(|_| ()));
        }
        result?;
        Ok(TypedReply::new(Empty {}))
    }

    async fn schedule(
        self: &Arc<Self>,
        host: &HostClient,
        running: &mut JoinSet<Outcome>,
    ) -> Result<(), PluginFault> {
        let mut identities = HashMap::new();
        loop {
            let next = match self.dispatch(host, &mut identities, running).await? {
                Step::Renew => break,
                Step::Due {
                    id,
                    version,
                    config,
                } => {
                    self.prepare(host, id, version, &config).await?;
                    continue;
                }
                Step::Wait(at) => at,
            };
            let delay = next
                .map(|at| Duration::from_millis(at.saturating_sub(now_ms())))
                .unwrap_or(Duration::from_secs(4 * 3600));
            if running.is_empty() {
                // 空闲后归还冻结的 Key 快照，仍有任务时不能提前结束父调用。
                let idle = if identities.is_empty() { 3 * 3600 } else { 90 };
                let wait = host
                    .remaining_budget()
                    .unwrap_or_default()
                    .saturating_sub(Duration::from_secs(30))
                    .min(Duration::from_secs(idle));
                if timeout(wait.min(delay), self.wake.notified())
                    .await
                    .is_err()
                    && wait <= delay
                {
                    break;
                }
                continue;
            }

            tokio::select! {
                biased;
                Some(done) = running.join_next() => {
                    if self.finish(&self.store(host), done).await? {
                        break;
                    }
                }
                // 更改并行数、追加任务或继续队列时，即使当前账号还在测试也可补位。
                _ = self.wake.notified() => {}
                _ = tokio::time::sleep(delay) => {}
            }
        }
        Ok(())
    }

    // 查询目录期间允许管理员暂停或编辑。版本、到期时间和状态必须仍然一致。
    async fn prepare(
        &self,
        host: &HostClient,
        id: u64,
        version: u64,
        config: &Config,
    ) -> Result<(), PluginFault> {
        let targets = catalog::patrol_targets(host, config, None)
            .await
            .map_err(gateway::explain);
        let _guard = self.changes.lock().await;
        let store = self.store(host);
        let (mut ledger, rev) = store.load().await?;
        let now = now_ms();
        if !ledger.paused
            && ledger.patrol.plan(id).is_some_and(|plan| {
                plan.version == version && !plan.busy() && plan.next_at.is_some_and(|at| at <= now)
            })
        {
            ledger
                .start_patrol(id, targets, None, now)
                .map_err(|_| gateway::invalid())?;
            store.commit(&mut ledger, rev).await?;
        }
        Ok(())
    }

    // 一次提交本轮所有启动项，提交成功后才允许发出请求。预算不足时停止补位，
    // 等待其他账号正常收尾，再由宿主回收此维护调用的资源。
    async fn dispatch(
        self: &Arc<Self>,
        host: &HostClient,
        identities: &mut HashMap<String, Arc<KeySnapshot>>,
        running: &mut JoinSet<Outcome>,
    ) -> Result<Step, PluginFault> {
        let _guard = self.changes.lock().await;
        let store = self.store(host);
        let (mut ledger, version) = store.load().await?;
        if ledger.paused {
            return Ok(Step::Wait(None));
        }
        let now = now_ms();
        for plan in &mut ledger.patrol.plans {
            if plan.busy() {
                plan.advance(now);
            }
        }
        ledger.fill_patrol(now);
        let mut jobs = Vec::new();
        let mut renew = false;
        let sequence = ledger.sequence;
        while let Some(job) = ledger.next_ready() {
            let needed = ROUND_LIMIT * job.spec.question.calls() as u32 + Duration::from_secs(120);
            let key = &job.spec.client_key_id;
            if host.remaining_budget().is_none_or(|budget| budget < needed)
                || (identities.len() >= 16 && !identities.contains_key(key))
            {
                renew = true;
                break;
            }
            let snapshot = identities.entry(key.clone()).or_insert_with(|| {
                Arc::new(KeySnapshot {
                    sequence,
                    started_at: now_ms() as i64,
                    groups: OnceLock::new(),
                })
            });
            jobs.push((job.start(), Arc::clone(snapshot)));
        }
        if !jobs.is_empty() || ledger.patrol.plans.iter().any(|p| p.dirty) {
            store.commit(&mut ledger, version).await?;
        }
        for (job, snapshot) in jobs {
            let midnight = job
                .patrol_id
                .and_then(|id| ledger.patrol.plan(id))
                .map(|p| p.next_midnight(job.created_at));
            let (stop, mut receiver) = watch::channel(false);
            self.live().insert(
                job.id,
                Live {
                    progress: Progress {
                        id: job.id,
                        round: 1,
                        chars: 0,
                    },
                    stop,
                },
            );
            let queue = Arc::clone(self);
            let host = host.clone();
            running.spawn(async move {
                // 仅在发出任何模型请求之前允许归还旧身份，不能重放已发出的轮次。
                let check =
                    catalog::select(&host, &job.spec, std::slice::from_ref(&job.account.id)).await;
                if snapshot.stale(&job, &check) {
                    return Outcome::RefreshAccess(job.id);
                }
                let mut report = Box::new(Report::new(job.id));
                if let Err(fault) = check {
                    return Outcome::Finished(report, Err(gateway::explain(fault).into()));
                }
                let outcome = queue
                    .test(&host, &job, &mut receiver, &mut report, midnight)
                    .await;
                if job.spec.question == Question::Fingerprint && !*receiver.borrow() {
                    report.fingerprint = crate::fingerprint::analyze(&report.samples).await;
                }
                Outcome::Finished(report, outcome)
            });
        }
        if renew {
            return Ok(Step::Renew);
        }
        if let Some(plan) = ledger
            .patrol
            .plans
            .iter()
            .find(|p| !p.busy() && p.next_at.is_some_and(|at| at <= now))
        {
            if host
                .remaining_budget()
                .is_none_or(|budget| budget < Duration::from_secs(120))
            {
                return Ok(Step::Renew);
            }
            return Ok(Step::Due {
                id: plan.id,
                version: plan.version,
                config: plan.config.clone(),
            });
        }
        Ok(Step::Wait(ledger.patrol.next_at()))
    }

    async fn reserve_new_day(&self, host: &HostClient, id: u64) -> Result<(), Failure> {
        let _guard = self.changes.lock().await;
        let store = self.store(host);
        let (mut ledger, version) = store.load().await.map_err(gateway::explain)?;
        if !ledger
            .patrol
            .plan_mut(id)
            .is_some_and(|p| p.reserve_after_midnight(now_ms()))
        {
            return Err(String::from("新一天的请求额度不足，未继续发送").into());
        }
        store
            .commit(&mut ledger, version)
            .await
            .map_err(gateway::explain)?;
        Ok(())
    }

    async fn test(
        &self,
        host: &HostClient,
        job: &Job,
        stop: &mut watch::Receiver<bool>,
        report: &mut Report,
        midnight: Option<u64>,
    ) -> Result<(), Failure> {
        let rounds = exam::rounds(job.spec.question)?;
        for (index, round) in rounds.into_iter().enumerate() {
            if *stop.borrow() {
                return Err(String::from("已取消").into());
            }
            if let (Some(id), Some(end)) = (job.patrol_id, midnight)
                && now_ms() >= end
            {
                self.reserve_new_day(host, id).await?;
            }
            let progress = |chars| {
                if let Some(live) = self.live().get_mut(&job.id) {
                    live.progress = Progress {
                        id: job.id,
                        round: index + 1,
                        chars,
                    };
                }
            };
            progress(0);
            let body = exam::request_body(job, &round.prompt);
            let mut sample = Sample::default();
            if job.spec.question == Question::Fingerprint {
                sample.expected_count = round.expected_count;
                sample.prompt = Some(round.prompt);
            }
            let start = Instant::now();
            let outcome = gateway::execute(host, job, body, &mut sample, stop, progress).await;
            sample.complete = outcome.is_ok();
            sample.recovered &= sample.complete;
            sample.elapsed_ms = start.elapsed().as_millis() as u64;
            if !sample.request_id.is_empty() {
                report.samples.push(sample);
            }
            if let Err(mut failure) = outcome {
                if job.spec.question == Question::Fingerprint {
                    failure.reason = format!("第 {} 轮 · {}", index + 1, failure.reason);
                }
                return Err(failure);
            }
        }
        Ok(())
    }

    async fn finish(
        &self,
        store: &Store<'_>,
        done: Result<Outcome, JoinError>,
    ) -> Result<bool, PluginFault> {
        let done = done.map_err(|_| gateway::invalid())?;
        let _guard = self.changes.lock().await;
        // 执行过程中其他页面可能增补、暂停或取消任务，必须重新读取
        let (mut ledger, version) = store.load().await?;
        let (mut report, outcome) = match done {
            Outcome::RefreshAccess(id) if ledger.defer_unstarted(id) => {
                store.commit(&mut ledger, version).await?;
                self.live().remove(&id);
                return Ok(true);
            }
            // 验权期间用户已经停止了这项测试，按取消归档。
            Outcome::RefreshAccess(id) => (Report::new(id), Err(String::from("已取消").into())),
            Outcome::Finished(report, outcome) => (*report, outcome),
        };
        let retire = outcome.as_ref().is_err_and(|failure| failure.retire);
        let mut job = ledger.take_active(report.id).ok_or_else(gateway::invalid)?;
        job.finished_at = Some(now_ms());
        let complete = outcome.is_ok() && job.status != Status::Cancelling;
        report.summarize(&mut job, complete);
        if job.status == Status::Cancelling {
            report.fingerprint = None;
            job.status = Status::Cancelled;
            job.summary = "已停止测试".into();
        } else if let Err(failure) = outcome {
            job.status = Status::Failed;
            job.summary = failure.reason;
        } else {
            job.status = Status::Completed;
        }
        if !report.samples.is_empty() {
            let patrol = job.patrol_id.is_some();
            let slot = if patrol {
                ledger.patrol.free_slot()
            } else {
                ledger.free_slot()
            }
            .ok_or_else(gateway::invalid)?;
            if store.save_report(slot, &report, patrol).await.is_ok() {
                job.slot = Some(slot);
            } else {
                job.summary.push_str(" · 详情保存失败");
            }
        }
        if job.patrol_id.is_some() {
            ledger.patrol.record(job, Some(&report));
            if ledger.pending.is_empty() && !ledger.patrol.busy() {
                ledger.paused = false;
            }
        } else {
            ledger.archive(job);
        }
        store.commit(&mut ledger, version).await?;
        self.live().remove(&report.id);
        Ok(retire)
    }
}
