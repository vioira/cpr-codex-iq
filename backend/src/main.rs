//! 校验宿主握手并启动 SDK 会话，标准输出只用于插件协议

use cpr_codex_iq::{MAINTENANCE_MS, manifest, plugin};
use gateway_plugin_sdk::{
    CallBudgets, Stage,
    client::{PluginSession, SessionConfig, SessionError},
};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut session = PluginSession::accept(
        tokio::io::stdin(),
        tokio::io::stdout(),
        SessionConfig::default(),
    )
    .await?;
    let author = manifest()?;
    let hello = session.handshake();
    if hello.plugin_id != author.plugin_id()?
        || hello.contributes != author.contributes
        || !hello
            .configuration
            .as_object()
            .is_some_and(serde_json::Map::is_empty)
    {
        return Err(SessionError::Handshake.into());
    }
    session.set_call_budgets(CallBudgets::from([(Stage::Maintenance, MAINTENANCE_MS)]))?;
    session.run(plugin()?).await?;
    Ok(())
}
