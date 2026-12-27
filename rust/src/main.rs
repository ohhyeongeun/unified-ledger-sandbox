use std::collections::BTreeMap;
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use serde_json::json;

use unified_ledger_sandbox::crossborder::{
    plan_cross_border_payment, plan_pvp, CrossBorderParams,
};
use unified_ledger_sandbox::demo;
use unified_ledger_sandbox::world::{
    build_world, luma, FIREFLY, KESTREL, LANTERN, MOONMOSS, POLARIS, VAULTLINE,
};

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Lang {
    Ko,
    En,
}

impl Lang {
    fn as_str(self) -> &'static str {
        match self {
            Lang::Ko => "ko",
            Lang::En => "en",
        }
    }
}

#[derive(Debug, Parser)]
#[command(
    name = "unified-ledger",
    version,
    about = "Unified Ledger Sandbox — multi-currency unified ledger simulation"
)]
struct Cli {
    /// Language for the default walkthrough demo (ko or en)
    #[arg(long, value_enum, default_value_t = Lang::Ko)]
    lang: Lang,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Run the 7-scene interactive walkthrough demo (default when no subcommand is given)
    Demo {
        #[arg(long, value_enum, default_value_t = Lang::Ko)]
        lang: Lang,
    },
    /// Run the quickstart cross-border payment example
    Quickstart {
        #[arg(long)]
        json: bool,
    },
    /// Inspect the initial fictional world (currencies, participants, quotes, balance sheets)
    World {
        #[arg(long)]
        json: bool,
    },
    /// Simulate an atomic cross-border payment on the default world
    Pay {
        #[arg(long, default_value = FIREFLY)]
        payer: String,
        #[arg(long, default_value = LANTERN)]
        payer_bank: String,
        #[arg(long, default_value = MOONMOSS)]
        payee: String,
        #[arg(long, default_value = KESTREL)]
        payee_bank: String,
        /// Amount in major units (e.g. 2500 or 120000.50)
        #[arg(long)]
        amount: String,
        #[arg(long, default_value = "LUMA")]
        send: String,
        #[arg(long, default_value = "NIMB")]
        receive: String,
        #[arg(long, default_value = "")]
        memo: String,
        #[arg(long)]
        purpose: Option<String>,
        #[arg(long, default_value_t = 2)]
        max_hops: usize,
        #[arg(long)]
        json: bool,
    },
    /// Simulate an atomic PvP FX swap between two banks on the default world
    Pvp {
        #[arg(long, default_value = POLARIS)]
        bank_a: String,
        #[arg(long, default_value = "ORRA")]
        currency_a: String,
        /// Amount A in major units
        #[arg(long)]
        amount_a: String,
        #[arg(long, default_value = VAULTLINE)]
        bank_b: String,
        #[arg(long, default_value = "NIMB")]
        currency_b: String,
        /// Amount B in major units
        #[arg(long)]
        amount_b: String,
        #[arg(long, default_value = "")]
        memo: String,
        #[arg(long)]
        json: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<(), String> {
    match cli.command {
        None => {
            demo::run(cli.lang.as_str());
            Ok(())
        }
        Some(Commands::Demo { lang }) => {
            demo::run(lang.as_str());
            Ok(())
        }
        Some(Commands::Quickstart { json: as_json }) => {
            let mut world = build_world(None);
            let cur_luma = luma();
            let plan = plan_cross_border_payment(
                &world.ledger,
                &world.quotes,
                CrossBorderParams::new(
                    FIREFLY,
                    LANTERN,
                    MOONMOSS,
                    KESTREL,
                    cur_luma.to_minor_i64(2_500),
                    "LUMA",
                    "NIMB",
                )
                .with_memo("sample invoice"),
            )
            .map_err(|e| e.to_string())?;
            let lines = plan.describe(&world.ledger);
            let entry = world
                .ledger
                .execute(plan.transaction)
                .map_err(|e| e.to_string())?;
            world.ledger.check_invariants().map_err(|e| e.to_string())?;
            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "tx_id": entry.tx_id,
                        "hash": entry.hash,
                        "legs": entry.legs,
                        "sent": plan.sent,
                        "received": plan.received,
                        "moonmoss_holdings": world.ledger.holdings(MOONMOSS),
                        "verified": world.ledger.verify_log(),
                    }))
                    .unwrap()
                );
            } else {
                for line in lines {
                    println!("{line}");
                }
                println!("settled as {}, hash {}…", entry.tx_id, &entry.hash[..16]);
                println!("Moonmoss now holds: {:?}", world.ledger.holdings(MOONMOSS));
            }
            Ok(())
        }
        Some(Commands::World { json: as_json }) => {
            let world = build_world(None);
            if as_json {
                let sheets: BTreeMap<_, _> = [LANTERN, KESTREL, POLARIS, VAULTLINE]
                    .into_iter()
                    .map(|b| (b, world.ledger.balance_sheet(b)))
                    .collect();
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "currencies": world.ledger.currencies,
                        "participants": world.ledger.participants,
                        "quotes": world.quotes.quotes,
                        "balance_sheets": sheets,
                    }))
                    .unwrap()
                );
            } else {
                println!("Currencies:");
                for cur in world.ledger.currencies.values() {
                    println!(
                        "  {} ({}, {}, {} decimals)",
                        cur.code, cur.name, cur.jurisdiction, cur.minor_units
                    );
                }
                println!("\nQuotes:");
                for q in &world.quotes.quotes {
                    println!("  {} -> {} @ {} via {}", q.sell, q.buy, q.rate, q.correspondent);
                }
                println!("\nBank balance sheets:");
                for b in [LANTERN, KESTREL, POLARIS, VAULTLINE] {
                    let sheet = world.ledger.balance_sheet(b);
                    let res = sheet
                        .reserves
                        .iter()
                        .map(|(c, &v)| world.ledger.currencies[c].format(v))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let dep = sheet
                        .deposits_owed
                        .iter()
                        .filter(|(_, &v)| v != 0)
                        .map(|(c, &v)| world.ledger.currencies[c].format(v))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let dep = if dep.is_empty() { "0".to_string() } else { dep };
                    println!("  {} ({}): reserves [{}] | deposits [{}]", b, world.ledger.participant(b).unwrap().name, res, dep);
                }
            }
            Ok(())
        }
        Some(Commands::Pay {
            payer,
            payer_bank,
            payee,
            payee_bank,
            amount,
            send,
            receive,
            memo,
            purpose,
            max_hops,
            json: as_json,
        }) => {
            let mut world = build_world(None);
            let src_cur = world
                .ledger
                .currencies
                .get(&send)
                .ok_or_else(|| format!("unknown currency {send}"))?
                .clone();
            let minor = src_cur.to_minor(&amount).map_err(|e| e.to_string())?;
            let mut meta = BTreeMap::new();
            if let Some(p) = purpose {
                meta.insert("purpose".to_string(), p);
            }
            let plan = plan_cross_border_payment(
                &world.ledger,
                &world.quotes,
                CrossBorderParams::new(
                    &payer,
                    &payer_bank,
                    &payee,
                    &payee_bank,
                    minor,
                    &send,
                    &receive,
                )
                .with_memo(&memo)
                .with_metadata(meta)
                .with_max_hops(max_hops),
            )
            .map_err(|e| e.to_string())?;
            let lines = plan.describe(&world.ledger);
            let entry = world
                .ledger
                .execute(plan.transaction)
                .map_err(|e| e.to_string())?;
            world.ledger.check_invariants().map_err(|e| e.to_string())?;
            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "tx_id": entry.tx_id,
                        "hash": entry.hash,
                        "sent": plan.sent,
                        "received": plan.received,
                        "send_currency": plan.send_currency,
                        "receive_currency": plan.receive_currency,
                        "route": plan.route,
                        "legs": entry.legs,
                        "verified": world.ledger.verify_log(),
                    }))
                    .unwrap()
                );
            } else {
                for line in lines {
                    println!("{line}");
                }
                let dst_cur = &world.ledger.currencies[&receive];
                println!(
                    "Settled {} (hash {}…): {} -> {}",
                    entry.tx_id,
                    &entry.hash[..16],
                    src_cur.format(plan.sent),
                    dst_cur.format(plan.received)
                );
            }
            Ok(())
        }
        Some(Commands::Pvp {
            bank_a,
            currency_a,
            amount_a,
            bank_b,
            currency_b,
            amount_b,
            memo,
            json: as_json,
        }) => {
            let mut world = build_world(None);
            let cur_a = world
                .ledger
                .currencies
                .get(&currency_a)
                .ok_or_else(|| format!("unknown currency {currency_a}"))?
                .clone();
            let cur_b = world
                .ledger
                .currencies
                .get(&currency_b)
                .ok_or_else(|| format!("unknown currency {currency_b}"))?
                .clone();
            let minor_a = cur_a.to_minor(&amount_a).map_err(|e| e.to_string())?;
            let minor_b = cur_b.to_minor(&amount_b).map_err(|e| e.to_string())?;
            let tx = plan_pvp(
                &world.ledger,
                &bank_a,
                &currency_a,
                minor_a,
                &bank_b,
                &currency_b,
                minor_b,
                memo,
            )
            .map_err(|e| e.to_string())?;
            let entry = world.ledger.execute(tx).map_err(|e| e.to_string())?;
            world.ledger.check_invariants().map_err(|e| e.to_string())?;
            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "tx_id": entry.tx_id,
                        "hash": entry.hash,
                        "legs": entry.legs,
                        "verified": world.ledger.verify_log(),
                    }))
                    .unwrap()
                );
            } else {
                println!(
                    "Settled PvP {} (hash {}…): {} ({}) <-> {} ({})",
                    entry.tx_id,
                    &entry.hash[..16],
                    cur_a.format(minor_a),
                    bank_a,
                    cur_b.format(minor_b),
                    bank_b
                );
            }
            Ok(())
        }
    }
}
