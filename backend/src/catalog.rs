//! 按宿主可见目录和 Key 权限筛选 OpenAI 账号，不读取原始密钥与账号凭据

use crate::{
    domain::{Account, Spec, identifier},
    gateway::{call, invalid},
    patrol::{Config, MAX_MEMBERS},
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
#[serde(rename_all = "camelCase")]
pub struct Choice {
    #[serde(flatten)]
    pub account: Account,
    pub email: Option<String>,
    pub enabled: bool,
    pub allowed: bool,
    pub model_restricted: bool,
    #[serde(skip)]
    updated_at_ms: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountPage {
    pub accounts: Vec<Choice>,
    pub next_cursor: Option<String>,
}

async fn access(
    host: &HostClient,
    key: &str,
    ids: &[String],
    model: Option<&str>,
) -> Result<Vec<bool>, PluginFault> {
    let result = host
        .check_access(AccessQuery {
            client_key_id: key.into(),
            account_ids: ids.to_vec(),
            upstream_model: model.map(str::to_owned),
        })
        .await?;
    if result.client_key_id != key || !result.accounts.iter().map(|a| &a.account_id).eq(ids) {
        return Err(invalid());
    }
    Ok(result.accounts.into_iter().map(|a| a.allowed).collect())
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AccessCheck {
    client_key_id: String,
    model: String,
    account_ids: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Permission {
    id: String,
    allowed: bool,
    model_restricted: bool,
}

// 仅更新已展示账号的访问权限，不重复扫描宿主目录。执行前仍从宿主重新确认账号和密钥。
pub async fn recheck(
    host: &HostClient,
    check: AccessCheck,
) -> Result<Vec<Permission>, PluginFault> {
    let key = &check.client_key_id;
    let ids = check.account_ids;
    if !identifier(key)
        || !identifier(&check.model)
        || crate::domain::validate_accounts(&ids).is_err()
    {
        return Err(PluginFault::new(
            ErrorCode::InvalidInput,
            "请检查账号权限查询参数",
        ));
    }
    let permissions = access(host, key, &ids, Some(&check.model)).await?;
    let scope = if permissions.contains(&false) {
        Some(access(host, key, &ids, None).await?)
    } else {
        None
    };
    Ok(ids
        .into_iter()
        .zip(permissions)
        .enumerate()
        .map(|(i, (id, allowed))| Permission {
            id,
            allowed,
            model_restricted: !allowed && scope.as_ref().is_some_and(|row| row[i]),
        })
        .collect())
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
        let ids = entries
            .iter()
            .map(|a| a.account_id.clone())
            .collect::<Vec<_>>();
        let permissions = access(host, key, &ids, Some(model)).await?;
        // 仅在列表展示受限账号时区分密钥范围和模型限制。提交和执行始终按模型验权。
        let scope = if selected.is_none()
            && entries
                .iter()
                .zip(&permissions)
                .any(|(a, ok)| a.enabled && !ok)
        {
            Some(access(host, key, &ids, None).await?)
        } else {
            None
        };
        for (index, (a, allowed)) in entries.into_iter().zip(permissions).enumerate() {
            accounts.push(Choice {
                account: Account {
                    id: a.account_id,
                    name: a.name,
                },
                email: a.email,
                enabled: a.enabled,
                allowed,
                model_restricted: a.enabled && !allowed && scope.as_ref().is_some_and(|s| s[index]),
                updated_at_ms: a.updated_at_ms,
            });
        }
    }
    Ok(AccountPage {
        accounts,
        next_cursor: page.next_cursor,
    })
}

pub struct Selection {
    pub accounts: Vec<Account>,
    pub key_groups: Vec<String>,
    pub updated_at_ms: i64,
}

async fn verify_key(host: &HostClient, spec: &Spec) -> Result<Vec<String>, PluginFault> {
    let key = &spec.client_key_id;
    let facts = host
        .key_facts(ClientKeyFactsQuery {
            client_key_id: key.clone(),
        })
        .await?;
    if !facts.enabled {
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
    Ok(facts.group_ids)
}

pub const PATROL_CAPACITY: &str = "巡检可用账号超过 1000 个，请指定账号";

// 每轮从宿主重新取名单。只返回当前可用账号，固定名单中缺少的账号由计划单独计数。
pub async fn patrol_targets(
    host: &HostClient,
    config: &Config,
    only: Option<&str>,
) -> Result<Vec<Account>, PluginFault> {
    let spec = &config.spec;
    verify_key(host, spec).await?;
    let selected = if let Some(id) = only {
        Some(HashSet::from([id]))
    } else {
        config
            .scope
            .ids()
            .map(|ids| ids.iter().map(String::as_str).collect())
    };
    let mut accounts = Vec::new();
    let mut seen = HashSet::new();
    let mut cursors = HashSet::new();
    let mut cursor = None;
    loop {
        let page = account_page(
            host,
            &spec.client_key_id,
            &spec.model,
            cursor,
            selected.as_ref(),
        )
        .await?;
        for choice in page.accounts {
            if choice.enabled
                && choice.allowed
                && identifier(&choice.account.id)
                && seen.insert(choice.account.id.clone())
            {
                accounts.push(choice.account);
                if accounts.len() > MAX_MEMBERS {
                    return Err(PluginFault::new(ErrorCode::Capacity, PATROL_CAPACITY));
                }
            }
        }
        let Some(next) = page.next_cursor else { break };
        if !cursors.insert(next.clone()) {
            return Err(invalid());
        }
        if selected
            .as_ref()
            .is_some_and(|ids| ids.len() == accounts.len())
        {
            break;
        }
        cursor = Some(next);
    }
    if let Some(ids) = config.scope.ids() {
        accounts.sort_by_key(|a| ids.iter().position(|id| id == &a.id));
    }
    Ok(accounts)
}

// 重新核验当前 Key 状态、模型和人员选择，不接受页面提交的名称或权限结论
pub async fn select(
    host: &HostClient,
    spec: &Spec,
    ids: &[String],
) -> Result<Selection, PluginFault> {
    let key = &spec.client_key_id;
    let key_groups = verify_key(host, spec).await?;
    let mut cursor = None;
    let mut updated_at_ms = 0;
    let mut candidates = HashMap::with_capacity(ids.len());
    let mut remaining = ids.iter().map(String::as_str).collect::<HashSet<_>>();
    loop {
        let page = account_page(host, key, &spec.model, cursor, Some(&remaining)).await?;
        for choice in page.accounts {
            let account = choice.account;
            remaining.remove(account.id.as_str());
            if choice.enabled && choice.allowed {
                updated_at_ms = updated_at_ms.max(choice.updated_at_ms);
                candidates.insert(account.id.clone(), account);
            }
        }
        if page.next_cursor.is_none() || remaining.is_empty() {
            break;
        }
        cursor = page.next_cursor;
    }
    let accounts = ids
        .iter()
        .map(|id| {
            candidates.remove(id).ok_or_else(|| {
                PluginFault::new(ErrorCode::Rejected, "账号不可用或无权使用所选模型")
            })
        })
        .collect::<Result<_, _>>()?;
    Ok(Selection {
        accounts,
        key_groups,
        updated_at_ms,
    })
}
