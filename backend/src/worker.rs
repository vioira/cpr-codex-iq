//! 每个插件实例只有一个维护消费者，队列更新与耗时的上游调用分开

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
    collections::HashSet,
    sync::{Mutex as SyncMutex, OnceLock},
    time::Duration,
};
use tokio::{
    sync::{Mutex, Notify, watch},
    time::{Instant, timeout},
};

#[derive(Default)]
pub struct Queue {
    pub changes: Mutex<()>,
    consumer: Mutex<()>,
    pub wake: Notify,
    live: SyncMutex<Option<Live>>,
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

enum Next {
    Run(Box<Job>, watch::Receiver<bool>),
    Wait,
    Renew,
}

impl Queue {
    fn live(&self) -> std::sync::MutexGuard<'_, Option<Live>> {
        self.live
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn progress(&self) -> Option<Progress> {
        self.live().as_ref().map(|l| l.progress)
    }

    pub fn cancel(&self, id: u64) {
        if let Some(live) = self.live().as_ref().filter(|l| l.progress.id == id) {
            live.stop.send_replace(true);
        }
    }

    pub async fn run(&self, call: TypedCall<Empty>) -> Result<TypedReply<Empty>, PluginFault> {
        let _consumer = self.consumer.lock().await;
        let host = &call.host;
        let store = Store(host);
        let mut identities = HashSet::new();
        // 宿主在上一个维护调用的资源已经撤销后才会再调度
        {
            let _guard = self.changes.lock().await;
            self.live().take();
            let (mut ledger, version) = store.load().await?;
            if ledger.first().is_some() {
                ledger.interrupt();
                store.commit(&ledger, version).await?;
            }
        }
        loop {
            match self.next(host, &mut identities).await? {
                Next::Renew => break,
                Next::Wait => {
                    // 在同一个父调用内等待提交通知，空闲后归还冻结的 Key 快照
                    let idle = if identities.is_empty() { 3 * 3600 } else { 90 };
                    let wait = host
                        .remaining_budget()
                        .unwrap_or_default()
                        .saturating_sub(Duration::from_secs(30))
                        .min(Duration::from_secs(idle));
                    if timeout(wait, self.wake.notified()).await.is_err() {
                        break;
                    }
                }
                Next::Run(job, mut stop) => {
                    let mut report = Report::new(job.id);
                    let outcome = self.test(host, &job, &mut stop, &mut report).await;
                    if job.spec.question == Question::Fingerprint && !*stop.borrow() {
                        report.fingerprint = crate::fingerprint::analyze(&report.samples).await;
                    }
                    let retire = outcome.as_ref().is_err_and(|f| f.retire);
                    self.finish(&store, job.id, report, outcome).await?;
                    if retire {
                        break;
                    }
                }
            }
        }
        Ok(TypedReply::new(Empty {}))
    }

    async fn next(
        &self,
        host: &HostClient,
        identities: &mut HashSet<String>,
    ) -> Result<Next, PluginFault> {
        let _guard = self.changes.lock().await;
        let store = Store(host);
        let (mut ledger, version) = store.load().await?;
        let Some(job) = ledger.start() else {
            return Ok(Next::Wait);
        };
        if job.spec.rp040 && self.rp040.get().is_none() {
            // 重启后题图不会留在磁盘，等管理员重新导入后再继续
            let (mut original, version) = store.load().await?;
            original.paused = true;
            store.commit(&original, version).await?;
            return Ok(Next::Wait);
        }
        let needed = ROUND_LIMIT * job.spec.question.calls() as u32 + Duration::from_secs(120);
        if host.remaining_budget().is_none_or(|budget| budget < needed)
            || (identities.len() >= 16 && !identities.contains(&job.spec.client_key_id))
        {
            return Ok(Next::Renew);
        }
        identities.insert(job.spec.client_key_id.clone());
        store.commit(&ledger, version).await?;
        let (stop, receiver) = watch::channel(false);
        *self.live() = Some(Live {
            progress: Progress {
                id: job.id,
                round: 1,
                chars: 0,
            },
            stop,
        });
        Ok(Next::Run(Box::new(job), receiver))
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
                if let Some(live) = self.live().as_mut() {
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
        id: u64,
        mut report: Report,
        outcome: Result<(), Failure>,
    ) -> Result<(), PluginFault> {
        let _guard = self.changes.lock().await;
        // 执行过程中其他页面可能增补、暂停或取消任务，必须重新读取
        let (mut ledger, version) = store.load().await?;
        let mut job = ledger
            .first()
            .filter(|j| j.id == id)
            .cloned()
            .ok_or_else(gateway::invalid)?;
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
        ledger.finish(job);
        store.commit(&ledger, version).await?;
        self.live().take();
        Ok(())
    }
}
