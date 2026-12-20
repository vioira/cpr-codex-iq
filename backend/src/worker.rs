//! 每个实例由一个维护调用调度队列。仅状态写入互斥，各账号的请求独立进行。

use crate::{
    catalog,
    domain::{Job, Question, Status, now_ms},
    exam::{self, Report, Sample},
    gateway::{self, Failure, ROUND_LIMIT},
    storage::Store,
};
use gateway_plugin_sdk::{
    PluginFault,
    client::{Empty, HostClient, TypedCall, TypedReply},
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashSet},
    sync::{Arc, Mutex as SyncMutex, OnceLock},
    time::Duration,
};
use tokio::{
    sync::{Mutex, Notify, watch},
    task::{JoinError, JoinSet},
    time::{Instant, timeout},
};

#[derive(Default)]
pub struct Queue {
    pub changes: Mutex<()>,
    consumer: Mutex<()>,
    pub wake: Notify,
    live: SyncMutex<BTreeMap<u64, Live>>,
    pub rp040: OnceLock<String>,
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

type Outcome = (Report, Result<(), Failure>);

impl Queue {
    fn live(&self) -> std::sync::MutexGuard<'_, BTreeMap<u64, Live>> {
        self.live
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn progress(&self) -> Vec<Progress> {
        self.live().values().map(|l| l.progress).collect()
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
        let store = Store(host);
        // 宿主在上一个维护调用的资源已经撤销后才会再调度
        {
            let _guard = self.changes.lock().await;
            self.live().clear();
            let (mut ledger, version) = store.load().await?;
            if ledger.interrupt() {
                store.commit(&ledger, version).await?;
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
        let mut identities = HashSet::new();
        while !self.dispatch(host, &mut identities, running).await? {
            if running.is_empty() {
                // 空闲后归还冻结的 Key 快照，仍有任务时不能提前结束父调用。
                let idle = if identities.is_empty() { 3 * 3600 } else { 90 };
                let wait = host
                    .remaining_budget()
                    .unwrap_or_default()
                    .saturating_sub(Duration::from_secs(30))
                    .min(Duration::from_secs(idle));
                if timeout(wait, self.wake.notified()).await.is_err() {
                    break;
                }
                continue;
            }

            tokio::select! {
                biased;
                Some(done) = running.join_next() => {
                    if self.finish(&Store(host), done).await? {
                        break;
                    }
                }
                // 更改并行数、追加任务或继续队列时，即使当前账号还在测试也可补位。
                _ = self.wake.notified() => {}
            }
        }
        Ok(())
    }

    // 一次提交本轮所有启动项，提交成功后才允许发出请求。返回 true 时停止补位，
    // 等待其他账号正常收尾，再由宿主回收此维护调用的资源。
    async fn dispatch(
        self: &Arc<Self>,
        host: &HostClient,
        identities: &mut HashSet<String>,
        running: &mut JoinSet<Outcome>,
    ) -> Result<bool, PluginFault> {
        let _guard = self.changes.lock().await;
        let store = Store(host);
        let (mut ledger, version) = store.load().await?;
        if ledger.paused {
            return Ok(false);
        }
        let mut jobs = Vec::new();
        let mut renew = false;
        while let Some(job) = ledger.next_ready() {
            if job.spec.rp040 && self.rp040.get().is_none() {
                ledger.paused = true;
                break;
            }
            let needed = ROUND_LIMIT * job.spec.question.calls() as u32 + Duration::from_secs(120);
            if host.remaining_budget().is_none_or(|budget| budget < needed)
                || (identities.len() >= 16 && !identities.contains(&job.spec.client_key_id))
            {
                renew = true;
                break;
            }
            identities.insert(job.spec.client_key_id.clone());
            jobs.push(job.start());
        }
        if jobs.is_empty() && !ledger.paused {
            return Ok(renew);
        }
        store.commit(&ledger, version).await?;
        for job in jobs {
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
                let mut report = Report::new(job.id);
                let outcome = queue.test(&host, &job, &mut receiver, &mut report).await;
                if job.spec.question == Question::Fingerprint && !*receiver.borrow() {
                    report.fingerprint = crate::fingerprint::analyze(&report.samples).await;
                }
                (report, outcome)
            });
        }
        Ok(renew)
    }

    async fn test(
        &self,
        host: &HostClient,
        job: &Job,
        stop: &mut watch::Receiver<bool>,
        report: &mut Report,
    ) -> Result<(), Failure> {
        // 排队期间账号可能被禁用或移出分组，执行前再次检查
        catalog::select(host, &job.spec, std::slice::from_ref(&job.account.id))
            .await
            .map_err(gateway::explain)?;
        let rounds = exam::rounds(job.spec.question)?;
        for (index, round) in rounds.into_iter().enumerate() {
            if *stop.borrow() {
                return Err(String::from("已取消").into());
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
            let body = exam::request_body(job, &round.prompt, self.rp040.get().map(String::as_str))
                .ok_or_else(|| String::from("请重新导入 RP040 题图"))?;
            let mut sample = Sample::default();
            if job.spec.question == Question::Fingerprint {
                sample.expected_count = round.expected_count;
                sample.prompt = Some(round.prompt);
            }
            let start = Instant::now();
            let outcome = gateway::execute(host, job, body, &mut sample, stop, progress).await;
            sample.complete = outcome.is_ok();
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
        let (mut report, outcome) = done.map_err(|_| gateway::invalid())?;
        let retire = outcome.as_ref().is_err_and(|failure| failure.retire);
        let _guard = self.changes.lock().await;
        // 执行过程中其他页面可能增补、暂停或取消任务，必须重新读取
        let (mut ledger, version) = store.load().await?;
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
            let slot = ledger.free_slot().ok_or_else(gateway::invalid)?;
            if store.save_report(slot, &report).await.is_ok() {
                job.slot = Some(slot);
            } else {
                job.summary.push_str(" · 详情保存失败");
            }
        }
        ledger.archive(job);
        store.commit(&ledger, version).await?;
        self.live().remove(&report.id);
        Ok(retire)
    }
}
