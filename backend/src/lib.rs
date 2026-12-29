//! Codex 账号测评插件的管理入口与并行队列

mod api;
mod catalog;
mod domain;
mod exam;
mod fingerprint;
mod gateway;
mod patrol;
mod storage;
mod views;
mod worker;

use gateway_plugin_sdk::{
    Manifest, ManifestError,
    client::{AuthorError, ComposedPlugin, PluginBuilder, methods},
};
use std::sync::Arc;

const MANIFEST: &[u8] = include_bytes!("../../plugin.json");
pub const MAINTENANCE_MS: u64 = 4 * 60 * 60 * 1_000;

pub fn manifest() -> Result<Manifest, ManifestError> {
    Manifest::from_author_slice(MANIFEST)
}

pub fn plugin() -> Result<ComposedPlugin, AuthorError> {
    let queue = Arc::new(worker::Queue::default());
    let manager = Arc::clone(&queue);
    PluginBuilder::from_json(MANIFEST)?
        .management(api::registration(), move |call| {
            let queue = Arc::clone(&manager);
            async move { api::handle(&queue, call).await }
        })?
        .on(methods::RECONCILE, move |call| {
            let queue = Arc::clone(&queue);
            async move { queue.run(call).await }
        })?
        .build()
}

#[cfg(test)]
mod tests;
