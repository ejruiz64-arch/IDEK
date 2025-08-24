
use crate::ledger::{append, load_all, now_ts, LedgerEntry};
use anyhow::Result;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Clone)]
pub struct PaperEngine {
    ledger_path: PathBuf,
    position_qty: HashMap<String, f64>,
}

impl PaperEngine {
    pub fn new(ledger_path: impl AsRef<Path>) -> Self {
        Self { ledger_path: ledger_path.as_ref().to_path_buf(), position_qty: HashMap::new() }
    }
    pub fn init_from_ledger(&mut self) -> Result<()> {
        let entries = load_all(&self.ledger_path)?;
        let mut pos: HashMap<String, f64> = HashMap::new();
        for e in entries {
            let q = pos.entry(e.symbol.clone()).or_insert(0.0);
            if e.side.to_lowercase() == "buy"   { *q += e.qty; }
            if e.side.to_lowercase() == "sell"  { *q -= e.qty; }
        }
        self.position_qty = pos;
        Ok(())
    }
    pub fn position(&self, symbol: &str) -> f64 { *self.position_qty.get(symbol).unwrap_or(&0.0) }
    pub fn exec(&mut self, side: &str, symbol: &str, qty: f64, price: f64, note: Option<String>) -> Result<()> {
        let entry = LedgerEntry {
            id: Uuid::new_v4().to_string(),
            ts: now_ts(),
            side: side.to_lowercase(),
            symbol: symbol.to_string(),
            qty, price,
            notional: qty * price,
            note,
        };
        append(&self.ledger_path, &entry)?;
        let q = self.position_qty.entry(symbol.to_string()).or_insert(0.0);
        if side.eq_ignore_ascii_case("buy")  { *q += qty; }
        if side.eq_ignore_ascii_case("sell") { *q -= qty; }
        Ok(())
    }
}
