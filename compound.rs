use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use std::fs;
use std::path::Path;
use std::io::{BufRead, BufReader};
use crate::config::Config;
use crate::telegram::Telegram;
use crate::pxs_core;                 // ← L12: use daily/reset helpers
use tracing::info;                   // ← L12: reason logs

#[derive(Debug, Clone, Deserialize)]
pub struct CompoundConfig {
    pub enabled: bool,
    pub rebalance_interval_secs: u64,
    pub compound_pct: f64,              // fraction of realized pnl to add to risk budget
    pub max_compound_step_usd: f64,     // cap increment per rebalance
    pub risk_budget_floor_usd: f64,
    pub risk_budget_ceiling_usd: f64,
    pub link_max_order: bool,
    pub link_max_position: bool,
    pub pnl_source: Option<String>,     // "ledger_pnl" | "trade_count"
    pub avg_profit_per_trade_usd: Option<f64>, // used if pnl_source != ledger
}

#[derive(Debug, Clone, Deserialize)]
pub struct AutosweepConfig {
    pub enabled: bool,
    pub threshold_take_usd: f64,
    pub threshold_pct_equity: f64,
    pub max_sweeps_per_day: u32,
    pub destination_wallet: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FileConfig {
    pub compound: CompoundConfig,
    pub autosweep: AutosweepConfig,
    pub equity_seed_usd: f64,
}

#[derive(Debug)]
pub struct CompoundRuntime;

impl CompoundRuntime {
    fn cfg_path() -> &'static str { "config/compound.toml" }
    fn overrides_path() -> &'static str { "config/runtime_overrides.toml" }

    fn load_file_cfg() -> Result<FileConfig> {
        let s = fs::read_to_string(Self::cfg_path())
            .with_context(|| format!("missing {}", Self::cfg_path()))?;
        let f: FileConfig = toml::from_str(&s).context("compound.toml parse error")?;
        Ok(f)
    }

    fn load_runtime_state() -> (i64, u32) {
        // simplest: encode as tiny TOML; tolerate absence
        if let Ok(s) = fs::read_to_string(Self::overrides_path()) {
            let mut last_ts: i64 = 0;
            let mut sweeps: u32 = 0;
            for line in s.lines() {
                if let Some(v) = line.strip_prefix("last_rebalance_ts=") {
                    last_ts = v.trim().parse().unwrap_or(0);
                }
                if let Some(v) = line.strip_prefix("sweeps_today=") {
                    sweeps = v.trim().parse().unwrap_or(0);
                }
            }
            (last_ts, sweeps)
        } else { (0, 0) }
    }

    fn save_overrides(max_order: f64, max_pos: f64, last_ts: i64, sweeps_today: u32) -> Result<()> {
        let body = format!("max_order_usd={:.6}\nmax_position_usd={:.6}\nlast_rebalance_ts={}\nsweeps_today={}\n", 
            max_order, max_pos, last_ts, sweeps_today);
        fs::write(Self::overrides_path(), body)?;
        Ok(())
    }

    fn estimate_realized_pnl_since(path: &Path, since_ts: i64, avg_profit_per_trade_usd: f64) -> f64 {
        // robust reader of JSONL ledger: use "pnl" or "realized_pnl" if present; else fallback to per-trade estimate
        let f = match fs::File::open(path) { Ok(f) => f, Err(_) => return 0.0 };
        let r = BufReader::new(f);
        let mut pnl = 0.0f64;
        let mut trades = 0u64;
        for line in r.lines().flatten() {
            if line.trim().is_empty() { continue; }
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
                let ts = v.get("ts").and_then(|x| x.as_i64()).unwrap_or(0);
                if ts <= since_ts { continue; }
                // prefer explicit pnl
                if let Some(p) = v.get("pnl").and_then(|x| x.as_f64()) {
                    pnl += p;
                    trades += 1;
                    continue;
                }
                if let Some(p) = v.get("realized_pnl").and_then(|x| x.as_f64()) {
                    pnl += p;
                    trades += 1;
                    continue;
                }
                // else: count as one trade for estimate
                trades += 1;
            }
        }
        if pnl.abs() < 1e-9 && trades > 0 {
            pnl = avg_profit_per_trade_usd * (trades as f64);
        }
        pnl
    }

    pub fn global_tick(cfg: &Config) -> Result<()> {
        // L12: reset day counters for PXS Core (no-op if same UTC day)
        pxs_core::reset_daily_if_needed();

        let file_cfg = match Self::load_file_cfg() {
            Ok(c) => c,
            Err(_) => return Ok(()), // silently skip if no compound.toml
        };
        if !file_cfg.compound.enabled && !file_cfg.autosweep.enabled { return Ok(()); }

        let (mut last_ts, mut sweeps_today) = Self::load_runtime_state();
        let now: DateTime<Utc> = Utc::now();
        let now_ts = now.timestamp();

        // Rebalance?
        if file_cfg.compound.enabled && (now_ts - last_ts) >= (file_cfg.compound.rebalance_interval_secs as i64) {
            let ledger_path = Path::new(&cfg.paper.ledger_path);
            let avg_pp = file_cfg.compound.avg_profit_per_trade_usd.unwrap_or(0.0);
            let realized = Self::estimate_realized_pnl_since(ledger_path, last_ts, avg_pp);

            // compute new risk budgets
            let mut max_order = cfg.risk.max_order_usd;
            let mut max_pos   = cfg.risk.max_position_usd;

            let step = (file_cfg.compound.compound_pct * realized)
                .clamp(-file_cfg.compound.max_compound_step_usd, file_cfg.compound.max_compound_step_usd);

            // L12: profit lock — if realized profits exceed configured lock pct of seed equity, clamp to floor
            let lock_pct = cfg.pxs_core.profit_lock_pct.max(0.0);
            let mut profit_lock_engaged = false;
            if lock_pct > 0.0 {
                let lock_trigger = file_cfg.equity_seed_usd * lock_pct;
                // realized_total since day 0 (seed baseline)
                let realized_total = Self::estimate_realized_pnl_since(ledger_path, 0, avg_pp);
                if realized_total >= lock_trigger {
                    // lock at floor budgets
                    max_order = file_cfg.compound.risk_budget_floor_usd;
                    max_pos   = (file_cfg.compound.risk_budget_floor_usd * 3.0)
                                  .min(if cfg.pxs_core.max_exposure_usd > 0.0 { cfg.pxs_core.max_exposure_usd } else { f64::INFINITY });
                    profit_lock_engaged = true;
                    info!("compound: profit_lock engaged (realized_total=${:.2} >= trigger=${:.2})", realized_total, lock_trigger);
                    // optional notice
                    let tg = Telegram::new(cfg.telegram.bot_token.clone(), cfg.notify.enabled);
                    let msg = format!("[pxs] profit lock engaged: realized_total=${:.2} trigger=${:.2} -> budgets set to floor", realized_total, lock_trigger);
                    let _ = tokio::spawn(async move { let _ = tg.send_text(&msg).await; });
                }
            }

            // apply linkage if not profit-locked
            if !profit_lock_engaged {
                if file_cfg.compound.link_max_order {
                    max_order = (max_order + step)
                        .clamp(file_cfg.compound.risk_budget_floor_usd, file_cfg.compound.risk_budget_ceiling_usd);
                }
                if file_cfg.compound.link_max_position {
                    max_pos = (max_pos + 2.0*step)
                        .clamp(file_cfg.compound.risk_budget_floor_usd, file_cfg.compound.risk_budget_ceiling_usd * 3.0);
                }
            }

            // L12: enforce exposure ceiling regardless of linkage/lock
            if cfg.pxs_core.max_exposure_usd > 0.0 {
                let before = max_pos;
                max_pos = max_pos.min(cfg.pxs_core.max_exposure_usd);
                if max_pos < before {
                    info!("compound: exposure clamp max_pos {:.2} -> {:.2}", before, max_pos);
                }
            }

            Self::save_overrides(max_order, max_pos, now_ts, sweeps_today)?;
            last_ts = now_ts;
        }

        // Autosweep? (notification-only here; actual transfer is out of scope for L11/L12)
        if file_cfg.autosweep.enabled {
            // estimate equity as seed + total realized from entire ledger
            let ledger_path = Path::new(&cfg.paper.ledger_path);
            let realized_total = Self::estimate_realized_pnl_since(ledger_path, 0, file_cfg.compound.avg_profit_per_trade_usd.unwrap_or(0.0));
            let equity = file_cfg.equity_seed_usd + realized_total;

            // threshold in USD takes priority
            let trigger_usd = file_cfg.autosweep.threshold_take_usd
                .max(equity * (file_cfg.autosweep.threshold_pct_equity / 100.0));

            // naive: if realized since last rebalance exceeds trigger, emit a sweep notice
            let realized_since = Self::estimate_realized_pnl_since(ledger_path, last_ts, file_cfg.compound.avg_profit_per_trade_usd.unwrap_or(0.0));
            if realized_since >= trigger_usd && sweeps_today < file_cfg.autosweep.max_sweeps_per_day {
                let tg = Telegram::new(cfg.telegram.bot_token.clone(), cfg.notify.enabled);
                let dest = file_cfg.autosweep.destination_wallet.clone().unwrap_or_else(|| "DEST_NOT_SET".into());
                let msg = format!("[autosweep] trigger=${:.2} equity=${:.2} realized_since=${:.2} -> dest={}", trigger_usd, equity, realized_since, dest);
                let _ = tokio::spawn(async move {
                    let _ = tg.send_text(&msg).await;
                });
                sweeps_today += 1;
                // persist sweeps_today immediately
                let max_order = cfg.risk.max_order_usd;
                let max_pos   = cfg.risk.max_position_usd;
                Self::save_overrides(max_order, max_pos, last_ts, sweeps_today)?;
            }
        }

        Ok(())
    }
}
