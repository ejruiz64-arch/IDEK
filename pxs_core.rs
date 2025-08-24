use crate::config::Config;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug)]
pub enum Side { Buy, Sell }

#[inline]
fn today_utc_day() -> u64 {
    (SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() / 86_400) as u64
}

static DAY_ID: AtomicU64 = AtomicU64::new(0);
static BUY_TODAY_USD: AtomicU64 = AtomicU64::new(0);   // cents
static SELL_TODAY_USD: AtomicU64 = AtomicU64::new(0);  // cents

#[inline]
pub fn reset_daily_if_needed() {
    let d = today_utc_day();
    let prev = DAY_ID.load(Ordering::Relaxed);
    if d != prev {
        DAY_ID.store(d, Ordering::Relaxed);
        BUY_TODAY_USD.store(0, Ordering::Relaxed);
        SELL_TODAY_USD.store(0, Ordering::Relaxed);
    }
}

#[inline] fn to_cents(x: f64) -> u64 { if x <= 0.0 { 0 } else { (x * 100.0).floor() as u64 } }
#[inline] fn from_cents(x: u64) -> f64 { (x as f64) / 100.0 }

/// Clamp a proposed *order* notional by PXS Core caps (to be used at execution sites).
/// Returns (final_step_usd, reason). If final_step_usd == 0.0, caller should no-op.
pub fn clamp_step(
    cfg: &Config,
    proposed_step_usd: f64,
    side: Side,
    current_exposure_usd: f64,
) -> (f64, &'static str) {
    reset_daily_if_needed();

    let mut cap = proposed_step_usd.max(0.0);
    if cap <= 0.0 { return (0.0, "proposed<=0"); }

    // Daily caps
    match side {
        Side::Buy => {
            let used = BUY_TODAY_USD.load(Ordering::Relaxed);
            let rem = cfg.pxs_core.daily_buy_cap_usd.max(0.0) - from_cents(used);
            if rem <= 0.0 { return (0.0, "cap_buy"); }
            cap = cap.min(rem);
        }
        Side::Sell => {
            let used = SELL_TODAY_USD.load(Ordering::Relaxed);
            let rem = cfg.pxs_core.daily_sell_cap_usd.max(0.0) - from_cents(used);
            if rem <= 0.0 { return (0.0, "cap_sell"); }
            cap = cap.min(rem);
        }
    }

    // Exposure cap (gross)
    let max_expo = cfg.pxs_core.max_exposure_usd.max(0.0);
    if max_expo > 0.0 {
        let headroom = (max_expo - current_exposure_usd).max(0.0);
        if headroom <= 0.0 { return (0.0, "cap_exposure"); }
        cap = cap.min(headroom);
    }

    (cap.max(0.0), "ok")
}

/// After a successful execution, record notional into the daily counters.
pub fn record_exec(side: Side, executed_step_usd: f64) {
    let cents = to_cents(executed_step_usd);
    match side {
        Side::Buy  => { BUY_TODAY_USD.fetch_add(cents, Ordering::Relaxed); }
        Side::Sell => { SELL_TODAY_USD.fetch_add(cents, Ordering::Relaxed); }
    }
}
