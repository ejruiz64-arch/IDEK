use anyhow::{Context, Result};
use serde::Deserialize;
use std::{fs, path::Path};

#[derive(Debug, Deserialize, Clone)]
pub struct RpcConfig { pub endpoints: Vec<String> }

#[derive(Debug, Deserialize, Clone)]
pub struct TelegramConfig { pub bot_token: String, pub authorized_users: Vec<i64> }

#[derive(Debug, Deserialize, Clone)]
pub struct ModesConfig { pub paper_trade: bool, pub flash_mode: bool, pub safe_mode: bool }

#[derive(Debug, Deserialize, Clone)]
pub struct RiskConfig { pub max_order_usd: f64, pub max_position_usd: f64 }

#[derive(Debug, Deserialize, Clone)]
pub struct StrategyConfig {
    pub enabled: bool,
    pub symbol: String,
    pub buy_qty: f64,
    pub buy_price: f64,
    pub sell_price: f64,
    pub cooldown_secs: u64,
    pub max_trades_per_day: u32,
}

#[derive(Debug, Deserialize, Clone)]
pub struct PaperConfig { pub ledger_path: String }

#[derive(Debug, Deserialize, Clone)]
pub struct NotifyConfig {
    pub enabled: bool,
    pub on_fill: bool,
    pub on_breach: bool,
    pub primary_channel: String,
    // L12 additions (with safe defaults)
    #[serde(default = "default_heartbeat_secs")]
    pub heartbeat_secs: u64,
    #[serde(default = "default_tick_log_every")]
    pub tick_log_every: u64,
}

#[derive(Debug, Deserialize, Clone)]
pub struct PxsCoreConfig {
    pub max_exposure_usd: f64,
    pub daily_buy_cap_usd: f64,
    pub daily_sell_cap_usd: f64,
    pub profit_lock_pct: f64,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Config {
    pub rpc: RpcConfig,
    pub telegram: TelegramConfig,
    pub modes: ModesConfig,
    pub risk: RiskConfig,
    pub strategy: StrategyConfig,
    pub paper: PaperConfig,
    pub notify: NotifyConfig,
    // L12: PXS Core (defaults allow existing TOMLs to keep working)
    #[serde(default = "default_pxs_core")]
    pub pxs_core: PxsCoreConfig,
}

fn default_heartbeat_secs() -> u64 { 15 }
fn default_tick_log_every() -> u64 { 5 }
fn default_pxs_core() -> PxsCoreConfig {
    PxsCoreConfig {
        max_exposure_usd: 1500.0,
        daily_buy_cap_usd: 2000.0,
        daily_sell_cap_usd: 2000.0,
        profit_lock_pct: 0.15,
    }
}

impl Config {
    pub fn load_from(path: impl AsRef<Path>) -> Result<Self> {
        let p = path.as_ref();
        let data = fs::read_to_string(p)
            .with_context(|| format!("failed to read config: {}", p.display()))?;
        let cfg: Self = toml::from_str(&data).context("failed to parse TOML")?;
        Ok(cfg)
    }
}
