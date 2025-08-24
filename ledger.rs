
use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LedgerEntry {
    pub id: String,
    pub ts: i64,
    pub side: String,
    pub symbol: String,
    pub qty: f64,
    pub price: f64,
    pub notional: f64,
    pub note: Option<String>,
}

pub fn append(path: &Path, e: &LedgerEntry) -> Result<()> {
    if let Some(dir) = path.parent() { fs::create_dir_all(dir)?; }
    let mut f = OpenOptions::new().create(true).append(true).open(path)
        .with_context(|| format!("open ledger for append: {}", path.display()))?;
    let line = serde_json::to_string(e)?;
    writeln!(f, "{}", line)?;
    Ok(())
}

pub fn reset(path: &Path) -> Result<()> {
    if let Some(dir) = path.parent() { fs::create_dir_all(dir)?; }
    fs::write(path, b"")?;
    Ok(())
}

pub fn load_all(path: &Path) -> Result<Vec<LedgerEntry>> {
    if !path.exists() { return Ok(Vec::new()); }
    let f = OpenOptions::new().read(true).open(path)?;
    let r = BufReader::new(f);
    let mut out = Vec::new();
    for line in r.lines() {
        let line = line?;
        if line.trim().is_empty() { continue; }
        let e: LedgerEntry = serde_json::from_str(&line)?;
        out.push(e);
    }
    Ok(out)
}

pub fn now_ts() -> i64 {
    let now: DateTime<Utc> = Utc::now();
    now.timestamp()
}
