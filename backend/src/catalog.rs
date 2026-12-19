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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountPage {
    pub accounts: Vec<Choice>,
    pub next_cursor: Option<String>,
}

// 管理桥单次响应有限，透传宿主的游标，页面可分段读取大目录。
pub async fn account_page(
    host: &HostClient,
    key: &str,
    model: &str,
    cursor: Option<String>,
    selected: Option<&HashSet<&str>>,
) -> Result<AccountPage, PluginFault> {
    let page = host
        .account_facts(AccountFactsQuery {
            provider_id: Some("openai".into()),
            cursor: cursor.clone(),
            limit: 100,
        })
        .await?;
    if cursor.is_some() && cursor == page.next_cursor {
        return Err(invalid());
    }
    let entries = page
        .accounts
        .into_iter()
        .filter(|a| {
            a.provider_id == "openai"
                && selected.is_none_or(|ids| ids.contains(a.account_id.as_str()))
        })
        .collect::<Vec<_>>();
    let mut accounts = Vec::with_capacity(entries.len());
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
            accounts.push(Choice {
                account: Account {
                    id: a.account_id,
                    name: a.name,
                },
                email: a.email,
                enabled: a.enabled,
                allowed: permission.allowed,
            });
        }
    }
    Ok(AccountPage {
        accounts,
        next_cursor: page.next_cursor,
    })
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
    let mut cursor = None;
    let mut candidates = HashMap::with_capacity(ids.len());
    let mut remaining = ids.iter().map(String::as_str).collect::<HashSet<_>>();
    loop {
        let page = account_page(host, key, &spec.model, cursor, Some(&remaining)).await?;
        for choice in page.accounts {
            let account = choice.account;
            remaining.remove(account.id.as_str());
            if choice.enabled && choice.allowed {
                candidates.insert(account.id.clone(), account);
            }
        }
        if page.next_cursor.is_none() || remaining.is_empty() {
            break;
        }
        cursor = page.next_cursor;
    }
    ids.iter()
        .map(|id| {
            candidates.remove(id).ok_or_else(|| {
                PluginFault::new(ErrorCode::Rejected, "账号不可用或无权使用所选模型")
            })
        })
        .collect()
}
