//! 以宿主私有状态保存队列和巡检。先写空槽，再一次性切换主索引，失败时旧索引仍然有效。

use crate::{
    domain::{HISTORY, Ledger},
    exam::Report,
    gateway::{call, invalid},
    patrol::{MAX_MEMBERS, Member, Patrol, Plan},
};
use gateway_plugin_sdk::{
    ErrorCode, PluginFault,
    call::host::{
        STATE_DELETE, STATE_GET, STATE_PUT, StateDeleteRequest, StateDeleteResult, StateGetRequest,
        StateGetResult, StatePutRequest, StatePutResult, StateRecord,
    },
    client::HostClient,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::sync::{Arc, Mutex};

const NAMESPACE: &str = "evaluation";
const PATROL: &str = "patrol";
const PATROL_REPORTS: &str = "patrol-reports";
const INDEX: &str = "queue";
const PAGE: usize = 100;

#[derive(Serialize, Deserialize)]
struct Rows<T> {
    rows: T,
}

// 每个插件实例独享。主索引始终从宿主读取，只有索引指向同一快照时才复用名单。
#[derive(Default)]
pub struct PatrolCache(Mutex<Option<Arc<Patrol>>>);

impl PatrolCache {
    fn get(&self, index: &Patrol) -> Option<Arc<Patrol>> {
        self.0
            .lock()
            .ok()?
            .as_ref()
            .filter(|p| {
                p.revision == index.revision
                    && p.slots == index.slots
                    && p.history_version == index.history_version
            })
            .cloned()
    }

    fn put(&self, patrol: &Patrol) {
        if let Ok(mut cache) = self.0.lock() {
            *cache = Some(Arc::new(patrol.clone()));
        }
    }
}

pub struct Store<'a>(pub &'a HostClient, pub &'a PatrolCache);

impl Store<'_> {
    async fn read(&self, namespace: &str, key: &str) -> Result<Option<StateRecord>, PluginFault> {
        let query = StateGetRequest {
            namespace: namespace.into(),
            key: key.into(),
        };
        let (reply, _): (StateGetResult, _) = call(self.0, STATE_GET, query, vec![]).await?;
        Ok(reply.record)
    }

    async fn save(
        &self,
        namespace: &str,
        key: &str,
        data: &impl Serialize,
        expected_version: Option<u64>,
    ) -> Result<u64, PluginFault> {
        let value = serde_json::to_value(data).map_err(|_| invalid())?;
        if serde_json::to_vec(&value).map_err(|_| invalid())?.len() > 256 * 1024 {
            return Err(PluginFault::new(
                ErrorCode::Capacity,
                "插件记录超过单条大小限制",
            ));
        }
        let request = StatePutRequest {
            namespace: namespace.into(),
            key: key.into(),
            value,
            expected_version,
        };
        let (reply, _): (StatePutResult, _) = call(self.0, STATE_PUT, request, vec![]).await?;
        Ok(reply.version)
    }

    async fn replace(
        &self,
        namespace: &str,
        key: &str,
        data: &impl Serialize,
    ) -> Result<(), PluginFault> {
        let version = self.read(namespace, key).await?.map(|r| r.version);
        self.save(namespace, key, data, version).await?;
        Ok(())
    }

    pub async fn index(&self) -> Result<(Ledger, Option<u64>), PluginFault> {
        match self.read(NAMESPACE, INDEX).await? {
            None => Ok((Ledger::default(), None)),
            Some(record) => Ok((
                serde_json::from_value(record.value).map_err(|_| invalid())?,
                Some(record.version),
            )),
        }
    }

    async fn patrol_value<T: DeserializeOwned>(&self, key: &str) -> Result<T, PluginFault> {
        let record = self.read(PATROL, key).await?.ok_or_else(invalid)?;
        serde_json::from_value(record.value).map_err(|_| invalid())
    }

    pub async fn load(&self) -> Result<(Ledger, Option<u64>), PluginFault> {
        let (mut ledger, version) = self.index().await?;
        let patrol = &mut ledger.patrol;
        if let Some(snapshot) = self.1.get(patrol) {
            *patrol = (*snapshot).clone();
        } else {
            self.hydrate(patrol).await?;
            self.1.put(patrol);
        }
        // 只有批次与成员均可追溯时才允许继续调度或按中断归档。
        for job in &ledger.pending {
            if let Some(id) = job.patrol_id
                && !patrol.plan(id).is_some_and(|p| {
                    p.busy()
                        && p.last.as_ref().is_some_and(|r| r.batch == job.batch)
                        && p.members
                            .iter()
                            .any(|m| m.account.id == job.account.id && !m.waiting)
                })
            {
                return Err(invalid());
            }
        }
        Ok((ledger, version))
    }

    async fn hydrate(&self, patrol: &mut Patrol) -> Result<(), PluginFault> {
        for (slot, rev) in patrol.slots.iter().enumerate() {
            if *rev == 0 {
                continue;
            }
            let key = format!("plan-{slot}-{}", rev % 2);
            let mut plan: Plan = self.patrol_value(&key).await?;
            plan.slot = slot;
            if plan.count > MAX_MEMBERS
                || plan.config.validate().is_err()
                || plan.member_pages.len() != plan.count.div_ceil(PAGE)
            {
                return Err(invalid());
            }
            for (i, side) in plan.member_pages.iter().enumerate() {
                let key = format!("plan-{slot}-{}-{i}", u8::from(*side));
                let page: Rows<Vec<Member>> = self.patrol_value(&key).await?;
                plan.members.extend(page.rows);
            }
            if plan.members.len() != plan.count {
                return Err(invalid());
            }
            patrol.plans.push(plan);
        }
        if patrol.history_version != 0 {
            let key = format!("history-{}", patrol.history_version % 2);
            patrol.history = self.patrol_value::<Rows<_>>(&key).await?.rows;
        }
        Ok(())
    }

    // 每个计划独立切换，调度或完成一个账号时不重写其他计划；计划槽位可复用。
    async fn stage_patrol(&self, patrol: &mut Patrol) -> Result<(), PluginFault> {
        let mut changed = false;
        let snapshot = self.1.get(patrol);
        for (slot, rev) in patrol.slots.iter_mut().enumerate() {
            let Some(plan) = patrol.plans.iter_mut().find(|plan| plan.slot == slot) else {
                changed |= *rev != 0;
                *rev = 0;
                continue;
            };
            if !plan.dirty {
                continue;
            }
            if plan.count != plan.members.len() || plan.count > MAX_MEMBERS {
                return Err(invalid());
            }
            *rev += 1;
            let key = format!("plan-{slot}-{}", *rev % 2);
            // 更新一个账号只重写所在的 100 人分页。其余页仍指向已提交的槽位。
            let previous = snapshot.as_ref().and_then(|p| p.plan(plan.id));
            plan.member_pages.resize(plan.count.div_ceil(PAGE), false);
            for (i, rows) in plan.members.chunks(PAGE).enumerate() {
                let start = i * PAGE;
                if previous.is_some_and(|p| {
                    p.members.get(start..(start + PAGE).min(p.count)) == Some(rows)
                }) {
                    continue;
                }
                let side = !plan.member_pages[i];
                self.replace(
                    PATROL,
                    &format!("plan-{slot}-{}-{i}", u8::from(side)),
                    &Rows { rows },
                )
                .await?;
                plan.member_pages[i] = side;
            }
            self.replace(PATROL, &key, plan).await?;
            plan.dirty = false;
            changed = true;
        }
        if patrol.history_dirty {
            patrol.history_version += 1;
            let key = format!("history-{}", patrol.history_version % 2);
            self.replace(
                PATROL,
                &key,
                &Rows {
                    rows: &patrol.history,
                },
            )
            .await?;
            patrol.history_dirty = false;
            changed = true;
        }
        if changed {
            patrol.revision += 1;
            patrol.active = patrol.busy();
        }
        Ok(())
    }

    pub async fn commit(
        &self,
        ledger: &mut Ledger,
        version: Option<u64>,
    ) -> Result<u64, PluginFault> {
        let before = ledger.patrol.revision;
        self.stage_patrol(&mut ledger.patrol).await?;
        let saved = self.save(NAMESPACE, INDEX, ledger, version).await?;
        if ledger.patrol.revision != before {
            self.1.put(&ledger.patrol);
        }
        Ok(saved)
    }

    pub async fn save_report(
        &self,
        slot: u8,
        report: &Report,
        patrol: bool,
    ) -> Result<(), PluginFault> {
        let ns = if patrol { PATROL_REPORTS } else { NAMESPACE };
        self.replace(ns, &format!("report-{slot}"), report).await
    }

    pub async fn report(
        &self,
        slot: u8,
        id: u64,
        patrol: bool,
    ) -> Result<Option<Report>, PluginFault> {
        let ns = if patrol { PATROL_REPORTS } else { NAMESPACE };
        let Some(record) = self.read(ns, &format!("report-{slot}")).await? else {
            return Ok(None);
        };
        let report: Report = serde_json::from_value(record.value).map_err(|_| invalid())?;
        Ok((report.id == id).then_some(report))
    }

    async fn remove(&self, namespace: &str, key: String) -> Result<(), PluginFault> {
        if let Some(record) = self.read(namespace, &key).await? {
            let request = StateDeleteRequest {
                namespace: namespace.into(),
                key,
                expected_version: record.version,
            };
            let _: (StateDeleteResult, _) = call(self.0, STATE_DELETE, request, vec![]).await?;
        }
        Ok(())
    }

    // 仅在主索引删除成功且仍持有队列锁时回收；遗漏的旧槽位也不会被新计划读取。
    pub async fn purge_plan(&self, slot: usize) {
        for side in 0..2 {
            let key = format!("plan-{slot}-{side}");
            for i in 0..MAX_MEMBERS.div_ceil(PAGE) {
                let _ = self.remove(PATROL, format!("{key}-{i}")).await;
            }
            let _ = self.remove(PATROL, key).await;
        }
    }

    pub async fn purge_reports(&self) -> Result<(), PluginFault> {
        // 清空时也回收已经从列表淘汰的旧槽位
        for slot in 0..=HISTORY {
            self.remove(NAMESPACE, format!("report-{slot}")).await?;
        }
        Ok(())
    }
}
