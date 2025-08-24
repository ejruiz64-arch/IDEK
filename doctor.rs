
use crate::config::Config;
use crate::rpc_pool::RpcPool;
use anyhow::{Context, Result};
use std::path::Path;

pub async fn run(cfg: &Config) -> Result<()> {
    let ledger = Path::new(&cfg.paper.ledger_path);
    if let Some(dir) = ledger.parent() { tokio::fs::create_dir_all(dir).await?; }
    if !ledger.exists() { tokio::fs::File::create(ledger).await.with_context(|| "create ledger")?; }

    let pool = RpcPool::new(cfg.rpc.endpoints.clone());
    match pool.best_effort_ping() {
        Ok((url, slot)) => println!("[doctor] rpc ok: {} | slot {}", url, slot),
        Err(e) => println!("[doctor] rpc failed: {}", e),
    }
    println!("[doctor] config looks sane.");
    Ok(())
}
