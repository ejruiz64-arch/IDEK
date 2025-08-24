
mod config;
mod doctor;
mod ledger;
mod paper_trade;
mod rpc;
mod rpc_pool;
mod telegram;
mod orchestrator;
mod compound;
mod pxs_core;

use anyhow::Result;
use clap::{Parser, Subcommand, ValueEnum};
use config::Config;
use paper_trade::PaperEngine;
use tracing_subscriber::{EnvFilter, FmtSubscriber};

#[derive(Parser, Debug)]
#[command(name = "omega_sniper_x_fusion", version, about = "Omega Sniper X Fusion — L7")]
struct Cli {
    #[arg(long, default_value = "config/config.toml")]
    config: String,
    #[arg(long, default_value_t = 2000)]
    interval_ms: u64,
    #[arg(long, default_value_t = 30000)]
    max_backoff_ms: u64,
    #[arg(long, default_value = "full")]
    profile: String,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    Orchestrate,
    Daemon,
    PaperExec { #[arg(long)] side: Side, #[arg(long)] symbol: String, #[arg(long)] qty: f64, #[arg(long)] price: f64 },
    PaperStatus,
    Doctor,
}

#[derive(Copy, Clone, Debug, ValueEnum)]
enum Side { Buy, Sell }

#[tokio::main(flavor = "multi_thread")]
async fn main() -> Result<()> {
    let subscriber = FmtSubscriber::builder()
        .with_env_filter(EnvFilter::from_default_env().add_directive("info".parse().unwrap()))
        .finish();
    let _ = tracing::subscriber::set_global_default(subscriber);

    let cli = Cli::parse();
    let cfg = Config::load_from(&cli.config)?;

    match cli.command {
        Commands::Orchestrate | Commands::Daemon => {
            let orch = orchestrator::Orchestrator::new(cfg);
            orch.run(cli.interval_ms, cli.max_backoff_ms).await?;
        }
        Commands::PaperExec { side, symbol, qty, price } => {
            let mut paper = PaperEngine::new(&cfg.paper.ledger_path);
            paper.init_from_ledger()?;
            match side {
                Side::Buy => paper.exec("buy", &symbol, qty, price, Some("manual".into()))?,
                Side::Sell => paper.exec("sell", &symbol, qty, price, Some("manual".into()))?,
            }
            println!("[paper] ok");
        }
        Commands::PaperStatus => {
            use ledger::load_all;
            use chrono::{Local};
            let entries = load_all(std::path::Path::new(&cfg.paper.ledger_path))?;
            let today = Local::now().date_naive();
            let (mut buys, mut sells, mut pnl) = (0.0f64, 0.0f64, 0.0f64);
            for e in entries {
                if let Some(dt) = chrono::DateTime::<chrono::Utc>::from_timestamp(e.ts, 0) {
                    let dlocal = dt.with_timezone(&Local).date_naive();
                    if dlocal == today {
                        if e.side == "buy"  { buys  += e.notional; pnl -= e.notional; }
                        if e.side == "sell" { sells += e.notional; pnl += e.notional; }
                    }
                }
            }
            println!("Buys today:   ${:.2}", buys);
            println!("Sells today:  ${:.2}", sells);
            println!("Realized PnL: ${:.2}", pnl);
        }
        Commands::Doctor => { doctor::run(&cfg).await?; }
    }
    Ok(())
}
