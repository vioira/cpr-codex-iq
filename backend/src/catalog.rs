//! 按宿主可见目录和 Key 权限筛选 OpenAI 账号，不读取原始密钥与账号凭据

use crate::{
    domain::{Account, Spec},
    gateway::{call, invalid},
};
use gateway_plugin_sdk::{
    ErrorCode, PluginFault,
    call::{
        data::{AccessQuery, AccountFactsQuery, ClientKeyFactsQuery},
        host::{ClientKey, KeyListRequest, MODELS_LIST, ModelListRequest, ModelListResult},
    },
    client::HostClient,
};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

pub async fn keys(host: &HostClient) -> Result<Vec<ClientKey>, PluginFault> {
    let mut cursor = None;
    let mut result = Vec::new();
    loop {
        let page = host
            .list_keys(KeyListRequest {
                cursor: cursor.clone(),
                limit: 100,
            })
            .await?;
        result.extend(page.keys);
        if page.next_cursor.is_none() {
            return Ok(result);
        }
        if cursor == page.next_cursor {
            return Err(invalid());
        }
        cursor = page.next_cursor;
    }
}

pub async fn models(host: &HostClient, key: &str) -> Result<Vec<String>, PluginFault> {
    let query = ModelListRequest {
        client_key_id: key.into(),
        protocol: "codex".into(),
        client_version: concat!("cpr-codex-iq/", env!("CARGO_PKG_VERSION")).into(),
    };
    let (reply, _): (ModelListResult, _) = call(host, MODELS_LIST, query, vec![]).await?;
    Ok(reply.models)
}

#[derive(Serialize)]
pub struct Choice {
    #[serde(flatten)]
    pub account: Account,
    pub email: Option<String>,
    pub enabled: bool,
    pub allowed: bool,
}

pub async fn accounts(
    host: &HostClient,
    key: &str,
    model: &str,
    selected: Option<&[String]>,
) -> Result<Vec<Choice>, PluginFault> {
    let mut cursor = None;
    let mut result = Vec::new();
    let mut remaining = selected.map(|ids| ids.iter().map(String::as_str).collect::<HashSet<_>>());
    loop {
        let page = host
            .account_facts(AccountFactsQuery {
                provider_id: Some("openai".into()),
                cursor: cursor.clone(),
                limit: 100,
            })
            .await?;
        let entries = page
            .accounts
            .into_iter()
            .filter(|a| {
                a.provider_id == "openai"
                    && remaining
                        .as_mut()
                        .is_none_or(|ids| ids.remove(a.account_id.as_str()))
            })
            .collect::<Vec<_>>();
        if !entries.is_empty() {
            let access = host
                .check_access(AccessQuery {
                    client_key_id: key.into(),
                    account_ids: entries.iter().map(|a| a.account_id.clone()).collect(),
                    upstream_model: Some(model.into()),
                })
                .await?;
            if access.client_key_id != key || access.accounts.len() != entries.len() {
                return Err(invalid());
            }
            for (a, permission) in entries.into_iter().zip(access.accounts) {
                if permission.account_id != a.account_id {
                    return Err(invalid());
                }
                result.push(Choice {
                    account: Account {
                        id: a.account_id,
                        name: a.name.chars().take(80).collect(),
                    },
                    email: a.email,
                    enabled: a.enabled,
                    allowed: permission.allowed,
                });
            }
        }
        if page.next_cursor.is_none() || remaining.as_ref().is_some_and(HashSet::is_empty) {
            return Ok(result);
        }
        if cursor == page.next_cursor {
            return Err(invalid());
        }
        cursor = page.next_cursor;
    }
}

// 重新核验当前 Key 状态、模型和人员选择，不接受页面提交的名称或权限结论
pub async fn select(
    host: &HostClient,
    spec: &Spec,
    ids: &[String],
) -> Result<Vec<Account>, PluginFault> {
    let key = &spec.client_key_id;
    if !host
        .key_facts(ClientKeyFactsQuery {
            client_key_id: key.clone(),
        })
        .await?
        .enabled
    {
        return Err(PluginFault::new(
            ErrorCode::PermissionDenied,
            "客户端密钥已停用",
        ));
    }
    if !models(host, key).await?.contains(&spec.model) {
        return Err(PluginFault::new(
            ErrorCode::Unsupported,
            "所选模型不在当前目录中",
        ));
    }
    let mut candidates = accounts(host, key, &spec.model, Some(ids))
        .await?
        .into_iter()
        .filter(|a| a.enabled && a.allowed)
        .map(|a| (a.account.id.clone(), a.account))
        .collect::<HashMap<_, _>>();
    ids.iter()
        .map(|id| {
            candidates.remove(id).ok_or_else(|| {
                PluginFault::new(ErrorCode::Rejected, "账号不可用或无权使用所选模型")
            })
        })
        .collect()
}
