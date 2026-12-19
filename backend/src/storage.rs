//! 以宿主私有状态保存队列索引和结果详情，更新须携带精确版本

use crate::{
    domain::{HISTORY, Ledger},
    exam::Report,
    gateway::{call, invalid},
};
use gateway_plugin_sdk::{
    ErrorCode, PluginFault,
    call::host::{
        STATE_DELETE, STATE_GET, STATE_PUT, StateDeleteRequest, StateDeleteResult, StateGetRequest,
        StateGetResult, StatePutRequest, StatePutResult, StateRecord,
    },
    client::HostClient,
};

const NAMESPACE: &str = "evaluation";
const INDEX: &str = "queue";

pub struct Store<'a>(pub &'a HostClient);

impl Store<'_> {
    async fn read(&self, key: &str) -> Result<Option<StateRecord>, PluginFault> {
        let query = StateGetRequest {
            namespace: NAMESPACE.into(),
            key: key.into(),
        };
        let (reply, _): (StateGetResult, _) = call(self.0, STATE_GET, query, vec![]).await?;
        Ok(reply.record)
    }

    async fn save(
        &self,
        key: &str,
        data: &impl serde::Serialize,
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
            namespace: NAMESPACE.into(),
            key: key.into(),
            value,
            expected_version,
        };
        let (reply, _): (StatePutResult, _) = call(self.0, STATE_PUT, request, vec![]).await?;
        Ok(reply.version)
    }

    pub async fn load(&self) -> Result<(Ledger, Option<u64>), PluginFault> {
        match self.read(INDEX).await? {
            None => Ok((Ledger::default(), None)),
            Some(record) => Ok((
                serde_json::from_value(record.value).map_err(|_| invalid())?,
                Some(record.version),
            )),
        }
    }

    pub async fn commit(&self, ledger: &Ledger, version: Option<u64>) -> Result<u64, PluginFault> {
        self.save(INDEX, ledger, version).await
    }

    pub async fn save_report(&self, slot: u8, report: &Report) -> Result<(), PluginFault> {
        let key = format!("report-{slot}");
        let version = self.read(&key).await?.map(|r| r.version);
        self.save(&key, report, version).await?;
        Ok(())
    }

    pub async fn report(&self, slot: u8, id: u64) -> Result<Option<Report>, PluginFault> {
        let Some(record) = self.read(&format!("report-{slot}")).await? else {
            return Ok(None);
        };
        let report: Report = serde_json::from_value(record.value).map_err(|_| invalid())?;
        Ok((report.id == id).then_some(report))
    }

    pub async fn purge_reports(&self) -> Result<(), PluginFault> {
        // 清空时也回收已经从列表淘汰的旧槽位
        for slot in 0..=HISTORY {
            let key = format!("report-{slot}");
            if let Some(record) = self.read(&key).await? {
                let request = StateDeleteRequest {
                    namespace: NAMESPACE.into(),
                    key,
                    expected_version: record.version,
                };
                let _: (StateDeleteResult, _) = call(self.0, STATE_DELETE, request, vec![]).await?;
            }
        }
        Ok(())
    }
}
