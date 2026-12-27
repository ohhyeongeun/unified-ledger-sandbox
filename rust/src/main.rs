//! CLI benchmark for `unified-ledger-rs` high-performance atomic settlement engine.

use std::collections::HashSet;
use std::time::Instant;
use unified_ledger_rs::{Currency, Leg, Participant, Role, Transaction, UnifiedLedger};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let count: usize = args
        .iter()
        .position(|a| a == "--txs")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(20_000);

    let mut l = UnifiedLedger::new();
    let luma = Currency::new("LUMA", "Lumen", "Lumaria", 2).unwrap();
    let nimb = Currency::new("NIMB", "Nimbo", "Nimbara", 0).unwrap();
    let luma_res = l
        .add_currency(
            luma,
            Participant {
                id: "cb-lumaria".into(),
                name: "Central Bank of Lumaria".into(),
                role: Role::CentralBank,
                jurisdiction: "Lumaria".into(),
                reserve_access: HashSet::new(),
                banks: HashSet::new(),
            },
        )
        .unwrap();
    let nimb_res = l
        .add_currency(
            nimb,
            Participant {
                id: "cb-nimbara".into(),
                name: "Central Bank of Nimbara".into(),
                role: Role::CentralBank,
                jurisdiction: "Nimbara".into(),
                reserve_access: HashSet::new(),
                banks: HashSet::new(),
            },
        )
        .unwrap();

    l.add_participant(Participant {
        id: "lantern".into(),
        name: "Lantern Bank".into(),
        role: Role::CommercialBank,
        jurisdiction: "Lumaria".into(),
        reserve_access: HashSet::from(["LUMA".into()]),
        banks: HashSet::new(),
    })
    .unwrap();
    l.add_participant(Participant {
        id: "polaris".into(),
        name: "Polaris Bridge".into(),
        role: Role::CommercialBank,
        jurisdiction: "Lumaria".into(),
        reserve_access: HashSet::from(["LUMA".into(), "NIMB".into()]),
        banks: HashSet::new(),
    })
    .unwrap();
    l.add_participant(Participant {
        id: "kestrel".into(),
        name: "Kestrel Bank".into(),
        role: Role::CommercialBank,
        jurisdiction: "Nimbara".into(),
        reserve_access: HashSet::from(["NIMB".into()]),
        banks: HashSet::new(),
    })
    .unwrap();

    let luma_dep = l.open_deposit_token("lantern", "LUMA").unwrap();
    let nimb_dep = l.open_deposit_token("kestrel", "NIMB").unwrap();

    l.add_participant(Participant {
        id: "firefly".into(),
        name: "Firefly Optics".into(),
        role: Role::Customer,
        jurisdiction: "Lumaria".into(),
        reserve_access: HashSet::new(),
        banks: HashSet::from(["lantern".into()]),
    })
    .unwrap();
    l.add_participant(Participant {
        id: "moonmoss".into(),
        name: "Moonmoss Textiles".into(),
        role: Role::Customer,
        jurisdiction: "Nimbara".into(),
        reserve_access: HashSet::new(),
        banks: HashSet::from(["kestrel".into()]),
    })
    .unwrap();

    let seed_amt: u64 = 10_000_000_000_000;
    l.execute(Transaction {
        id: String::new(),
        legs: vec![Leg::Mint { asset: luma_res.clone(), to: "lantern".into(), amount: seed_amt }],
        authorized_by: HashSet::from(["cb-lumaria".into()]),
        kind: "reserve_supply".into(),
        memo: "seed".into(),
        consume_holds: vec![],
    })
    .unwrap();
    l.execute(Transaction {
        id: String::new(),
        legs: vec![Leg::Mint { asset: nimb_res.clone(), to: "polaris".into(), amount: seed_amt }],
        authorized_by: HashSet::from(["cb-nimbara".into()]),
        kind: "reserve_supply".into(),
        memo: "seed".into(),
        consume_holds: vec![],
    })
    .unwrap();
    l.execute(Transaction {
        id: String::new(),
        legs: vec![Leg::Mint { asset: luma_dep.clone(), to: "firefly".into(), amount: seed_amt }],
        authorized_by: HashSet::from(["lantern".into()]),
        kind: "loan".into(),
        memo: "seed".into(),
        consume_holds: vec![],
    })
    .unwrap();

    let auth: HashSet<String> = HashSet::from([
        "firefly".into(),
        "lantern".into(),
        "polaris".into(),
        "kestrel".into(),
    ]);

    let start = Instant::now();
    for i in 0..count {
        l.execute(Transaction {
            id: String::new(),
            legs: vec![
                Leg::Burn { asset: luma_dep.clone(), holder: "firefly".into(), amount: 100 },
                Leg::Transfer { asset: luma_res.clone(), frm: "lantern".into(), to: "polaris".into(), amount: 100 },
                Leg::Transfer { asset: nimb_res.clone(), frm: "polaris".into(), to: "kestrel".into(), amount: 148 },
                Leg::Mint { asset: nimb_dep.clone(), to: "moonmoss".into(), amount: 148 },
            ],
            authorized_by: auth.clone(),
            kind: "cross_border".into(),
            memo: format!("tx-{i}"),
            consume_holds: vec![],
        })
        .unwrap();
    }
    let elapsed = start.elapsed();
    let verify_start = Instant::now();
    let ok = l.verify_log();
    let verify_elapsed = verify_start.elapsed();
    l.check_invariants().unwrap();

    let tps = count as f64 / elapsed.as_secs_f64();
    println!(
        "Rust UnifiedLedger Benchmark: {count} 4-leg atomic cross-border txs in {:.3}s ({:.0} tx/s) | SHA-256 verify ({} entries): {:.3}s (valid={ok})",
        elapsed.as_secs_f64(),
        tps,
        l.log.len(),
        verify_elapsed.as_secs_f64(),
    );
}
