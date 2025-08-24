use crate::compound::CompoundRuntime;
use crate::config::Config;
use crate::telegram::Telegram;

use anyhow::Result;
use chrono::Utc;
use std::time::{Duration as StdDuration, Instant as StdInstant};
use tokio::time::sleep;
use tracing::{info, warn};

#[derive(Clone, Debug)]
pub struct Orchestrator {
    cfg: Config,
}

impl Orchestrator {
    pub fn new(cfg: Config) -> Self {
        Self { cfg }
    }

    /// Matches main.rs call: run(interval_ms, max_backoff_ms)
    pub async fn run(&self, interval_ms: u64, max_backoff_ms: u64) -> Result<()> {
        info!("[orchestrator] starting…");

        // Telegram startup ping (token at cfg.telegram.bot_token; gated by notify.enabled)
        if self.cfg.notify.enabled {
            let tg = Telegram::new(self.cfg.telegram.bot_token.clone(), self.cfg.notify.enabled);
            let _ = tg.send_text("Omega Orchestrator: starting (L12)").await;
        }

        let base = interval_ms.max(1);
        let mut backoff = base;

        // Heartbeat/tick visibility from config (L12)
        let hb_every = StdDuration::from_secs(self.cfg.notify.heartbeat_secs.max(1));
        let tick_every_n = self.cfg.notify.tick_log_every.max(1);
        let mut last_hb = StdInstant::now();
        let mut tick_count: u64 = 0;

        loop {
            // --- L11/L12 core: global compounding/autosweep tick (synchronous; no `.await`) ---
            let t0 = StdInstant::now();
            match CompoundRuntime::global_tick(&self.cfg) {
                Ok(_) => {
                    tick_count = tick_count.wrapping_add(1);
                    if tick_count % tick_every_n as u64 == 0 {
                        let ms = t0.elapsed().as_millis();
                        info!("[orchestrator] tick-ok in {} ms | tick#={}", ms, tick_count);
                    }
                    backoff = base; // reset backoff on success
                }
                Err(e) => {
                    warn!("[orchestrator] tick error: {e}");
                    backoff = (backoff.saturating_mul(2)).min(max_backoff_ms.max(1));
                }
            }

            // --- Heartbeat: every cfg.notify.heartbeat_secs ---
            if last_hb.elapsed() >= hb_every {
                let now = Utc::now();
                info!(
                    "[orchestrator] heartbeat @ {now} | paper={} safe={} flash={} | sleep={}ms",
                    self.cfg.modes.paper_trade,
                    self.cfg.modes.safe_mode,
                    self.cfg.modes.flash_mode,
                    backoff
                );
                last_hb = StdInstant::now();
            }

            sleep(StdDuration::from_millis(backoff)).await;
        }
    }
}
