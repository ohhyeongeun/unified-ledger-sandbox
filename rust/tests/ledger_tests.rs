use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use chrono::Duration;

use unified_ledger_sandbox::contracts::{ConditionalPayment, ConditionalTerms, EventBoard, State};
use unified_ledger_sandbox::crossborder::{
    convert, plan_cross_border_payment, plan_pvp, CrossBorderParams, Quote,
};
use unified_ledger_sandbox::decimal::Decimal;
use unified_ledger_sandbox::demo;
use unified_ledger_sandbox::errors::LedgerError;
use unified_ledger_sandbox::ledger::{Leg, Transaction, UnifiedLedger};
use unified_ledger_sandbox::legacy::run_sequentially;
use unified_ledger_sandbox::model::Currency;
use unified_ledger_sandbox::world::{
    build_world, luma, nimb, World, CB_LUMARIA, CB_NIMBARA, DRIFTWOOD, FIREFLY, KESTREL, LANTERN,
    MOONMOSS, POLARIS, SHADOW, SHIPPER, VAULTLINE,
};

type Snapshot = (
    BTreeMap<(String, String), i128>,
    BTreeMap<String, i128>,
    usize,
);

fn snapshot(ledger: &UnifiedLedger) -> Snapshot {
    (
        ledger.balances.clone(),
        ledger.supply.clone(),
        ledger.log.len(),
    )
}

fn check_clean(ledger: &UnifiedLedger) {
    ledger.check_invariants().expect("invariants must hold");
    assert!(ledger.verify_log(), "hash chain must verify");
}

fn pay_plan(
    world: &World,
    amount_major: i64,
    payee: &str,
    meta: BTreeMap<String, String>,
) -> Result<unified_ledger_sandbox::crossborder::PaymentPlan, LedgerError> {
    plan_cross_border_payment(
        &world.ledger,
        &world.quotes,
        CrossBorderParams::new(
            FIREFLY,
            LANTERN,
            payee,
            KESTREL,
            luma().to_minor_i64(amount_major),
            "LUMA",
            "NIMB",
        )
        .with_metadata(meta),
    )
}

fn auth(ids: &[&str]) -> BTreeSet<String> {
    ids.iter().map(|s| (*s).to_string()).collect()
}

// ----------------------------------------------------------------- CurrencyTests

#[test]
fn test_codes_are_four_letters_so_they_never_match_iso() {
    assert!(matches!(
        Currency::new("USD", "Not allowed", "Nowhere", 2),
        Err(LedgerError::InvalidValue(_))
    ));
    assert!(matches!(
        Currency::new("luma", "lower", "Nowhere", 2),
        Err(LedgerError::InvalidValue(_))
    ));
}

#[test]
fn test_minor_units() {
    let cur_luma = luma();
    let cur_nimb = nimb();
    assert_eq!(cur_luma.to_minor("12.34").unwrap(), 1234);
    assert_eq!(cur_nimb.to_minor("500").unwrap(), 500);
    assert!(matches!(
        cur_nimb.to_minor("1.5"),
        Err(LedgerError::InvalidValue(_))
    ));
    assert_eq!(cur_luma.format(123_456), "1,234.56 LUMA");
    assert_eq!(cur_nimb.format(-7), "-7 NIMB");
}

// ---------------------------------------------------------------- AtomicityTests

#[test]
fn test_cross_border_payment_moves_every_leg_together() {
    let mut w = build_world(None);
    let ff_luma = w.ledger.deposit_asset(LANTERN, "LUMA").unwrap();
    let mm_nimb = w.ledger.deposit_asset(KESTREL, "NIMB").unwrap();

    let plan = pay_plan(&w, 120_000, MOONMOSS, BTreeMap::new()).unwrap();
    assert_eq!(plan.received, 17_784_000);
    w.ledger.execute(plan.transaction).unwrap();

    assert_eq!(w.ledger.balance(&ff_luma, FIREFLY), luma().to_minor_i64(680_000));
    assert_eq!(
        w.ledger.balance(&mm_nimb, MOONMOSS),
        nimb().to_minor_i64(20_000_000 + 17_784_000)
    );
    let sheet = w.ledger.balance_sheet(LANTERN);
    assert_eq!(sheet.reserves["LUMA"], luma().to_minor_i64(4_880_000));
    assert_eq!(sheet.deposits_owed["LUMA"], luma().to_minor_i64(680_000));
    check_clean(&w.ledger);
}

#[test]
fn test_a_failing_leg_leaves_everything_unchanged() {
    let mut w = build_world(None);
    let before = snapshot(&w.ledger);
    let tx = Transaction::new(
        vec![
            Leg::Transfer {
                asset: w.ledger.reserve_asset("LUMA").unwrap(),
                frm: LANTERN.to_string(),
                to: POLARIS.to_string(),
                amount: 100,
            },
            Leg::Transfer {
                asset: w.ledger.reserve_asset("NIMB").unwrap(),
                frm: POLARIS.to_string(),
                to: KESTREL.to_string(),
                amount: 10i128.pow(15),
            },
        ],
        auth(&[LANTERN, POLARIS]),
    );
    assert!(matches!(
        w.ledger.execute(tx),
        Err(LedgerError::InsufficientFunds(_))
    ));
    assert_eq!(snapshot(&w.ledger), before);
    check_clean(&w.ledger);
}

#[test]
fn test_order_of_legs_inside_a_bundle_does_not_matter() {
    let mut w = build_world(None);
    let luma_res = w.ledger.reserve_asset("LUMA").unwrap();
    let total = w.ledger.balance(&luma_res, POLARIS);
    let tx = Transaction::new(
        vec![
            Leg::Transfer {
                asset: luma_res.clone(),
                frm: POLARIS.to_string(),
                to: LANTERN.to_string(),
                amount: total + 5,
            },
            Leg::Transfer {
                asset: luma_res.clone(),
                frm: LANTERN.to_string(),
                to: POLARIS.to_string(),
                amount: 5,
            },
        ],
        auth(&[LANTERN, POLARIS]),
    );
    w.ledger.execute(tx).unwrap();
    assert_eq!(w.ledger.balance(&luma_res, POLARIS), 0);
    check_clean(&w.ledger);
}

#[test]
fn test_pvp_is_all_or_nothing() {
    let mut w = build_world(None);
    let before = snapshot(&w.ledger);
    let bad = plan_pvp(
        &w.ledger,
        POLARIS,
        "ORRA",
        100,
        VAULTLINE,
        "NIMB",
        10i128.pow(15),
        "",
    )
    .unwrap();
    assert!(matches!(
        w.ledger.execute(bad),
        Err(LedgerError::InsufficientFunds(_))
    ));
    assert_eq!(snapshot(&w.ledger), before);

    let good = plan_pvp(&w.ledger, POLARIS, "ORRA", 100, VAULTLINE, "NIMB", 160, "").unwrap();
    w.ledger.execute(good).unwrap();
    let orra_res = w.ledger.reserve_asset("ORRA").unwrap();
    assert_eq!(w.ledger.balance(&orra_res, VAULTLINE), 1_000_000_000 + 100);
    check_clean(&w.ledger);
}

// --------------------------------------------------------------------- RuleTests

#[test]
fn test_only_the_issuer_mints() {
    let mut w = build_world(None);
    let luma_res = w.ledger.reserve_asset("LUMA").unwrap();
    let bad = Transaction::new(
        vec![Leg::Mint {
            asset: luma_res.clone(),
            to: LANTERN.to_string(),
            amount: 1,
        }],
        auth(&[LANTERN]),
    );
    assert!(matches!(
        w.ledger.execute(bad),
        Err(LedgerError::NotEligible(_))
    ));
    let good = Transaction::new(
        vec![Leg::Mint {
            asset: luma_res,
            to: LANTERN.to_string(),
            amount: 1,
        }],
        auth(&[CB_LUMARIA]),
    );
    w.ledger.execute(good).unwrap();
    check_clean(&w.ledger);
}

#[test]
fn test_customers_cannot_hold_reserves() {
    let mut w = build_world(None);
    let tx = Transaction::new(
        vec![Leg::Transfer {
            asset: w.ledger.reserve_asset("LUMA").unwrap(),
            frm: LANTERN.to_string(),
            to: FIREFLY.to_string(),
            amount: 1,
        }],
        auth(&[LANTERN]),
    );
    assert!(matches!(
        w.ledger.execute(tx),
        Err(LedgerError::NotEligible(_))
    ));
    check_clean(&w.ledger);
}

#[test]
fn test_reserves_need_an_account_at_that_central_bank() {
    let mut w = build_world(None);
    let tx = Transaction::new(
        vec![Leg::Transfer {
            asset: w.ledger.reserve_asset("NIMB").unwrap(),
            frm: POLARIS.to_string(),
            to: LANTERN.to_string(),
            amount: 1,
        }],
        auth(&[POLARIS]),
    );
    assert!(matches!(
        w.ledger.execute(tx),
        Err(LedgerError::NotEligible(_))
    ));
    check_clean(&w.ledger);
}

#[test]
fn test_deposits_are_held_only_by_the_banks_customers() {
    let mut w = build_world(None);
    let ff_luma = w.ledger.deposit_asset(LANTERN, "LUMA").unwrap();
    let tx = Transaction::new(
        vec![Leg::Transfer {
            asset: ff_luma,
            frm: FIREFLY.to_string(),
            to: MOONMOSS.to_string(),
            amount: 1,
        }],
        auth(&[FIREFLY]),
    );
    assert!(matches!(
        w.ledger.execute(tx),
        Err(LedgerError::NotEligible(_))
    ));
    check_clean(&w.ledger);
}

#[test]
fn test_sender_must_authorise() {
    let mut w = build_world(None);
    let tx1 = Transaction::new(
        vec![Leg::Transfer {
            asset: w.ledger.reserve_asset("LUMA").unwrap(),
            frm: LANTERN.to_string(),
            to: POLARIS.to_string(),
            amount: 1,
        }],
        auth(&[POLARIS]),
    );
    assert!(matches!(
        w.ledger.execute(tx1),
        Err(LedgerError::NotEligible(_))
    ));

    let ff_luma = w.ledger.deposit_asset(LANTERN, "LUMA").unwrap();
    let tx2 = Transaction::new(
        vec![Leg::Burn {
            asset: ff_luma,
            holder: FIREFLY.to_string(),
            amount: 1,
        }],
        auth(&[LANTERN]),
    );
    assert!(matches!(
        w.ledger.execute(tx2),
        Err(LedgerError::NotEligible(_))
    ));
    check_clean(&w.ledger);
}

#[test]
fn test_amounts_must_be_positive_integers() {
    let mut w = build_world(None);
    let luma_res = w.ledger.reserve_asset("LUMA").unwrap();
    for bad in [0i128, -1] {
        let tx = Transaction::new(
            vec![Leg::Mint {
                asset: luma_res.clone(),
                to: LANTERN.to_string(),
                amount: bad,
            }],
            auth(&[CB_LUMARIA]),
        );
        assert!(w.ledger.execute(tx).is_err());
    }
    check_clean(&w.ledger);
}

// --------------------------------------------------------------- ComplianceTests

#[test]
fn test_unverified_customer_is_rejected_before_settlement() {
    let mut w = build_world(None);
    let before = snapshot(&w.ledger);
    let plan = pay_plan(&w, 1_000, DRIFTWOOD, BTreeMap::new()).unwrap();
    let err = w.ledger.execute(plan.transaction).unwrap_err();
    assert!(matches!(err, LedgerError::ComplianceViolation(_)));
    assert!(err.to_string().contains("KYC"));
    assert_eq!(snapshot(&w.ledger), before);

    w.compliance_mut().kyc_mut().unwrap().verify(DRIFTWOOD);
    let plan = pay_plan(&w, 1_000, DRIFTWOOD, BTreeMap::new()).unwrap();
    w.ledger.execute(plan.transaction).unwrap();
    check_clean(&w.ledger);
}

#[test]
fn test_sanctioned_party_is_rejected() {
    let mut w = build_world(None);
    let plan = pay_plan(&w, 1_000, SHADOW, BTreeMap::new()).unwrap();
    let err = w.ledger.execute(plan.transaction).unwrap_err();
    assert!(matches!(err, LedgerError::ComplianceViolation(_)));
    assert!(err.to_string().contains("sanctions"));
    check_clean(&w.ledger);
}

#[test]
fn test_large_payment_needs_a_purpose() {
    let mut w = build_world(None);
    let ff_luma = w.ledger.deposit_asset(LANTERN, "LUMA").unwrap();
    w.ledger
        .execute(Transaction::new(
            vec![Leg::Mint {
                asset: ff_luma,
                to: FIREFLY.to_string(),
                amount: luma().to_minor_i64(2_000_000),
            }],
            auth(&[LANTERN]),
        ))
        .unwrap();

    let plan = pay_plan(&w, 1_500_000, MOONMOSS, BTreeMap::new()).unwrap();
    assert!(matches!(
        w.ledger.execute(plan.transaction),
        Err(LedgerError::ComplianceViolation(_))
    ));

    let mut meta = BTreeMap::new();
    meta.insert("purpose".to_string(), "machinery import".to_string());
    let plan = pay_plan(&w, 1_500_000, MOONMOSS, meta).unwrap();
    w.ledger.execute(plan.transaction).unwrap();
    check_clean(&w.ledger);
}

#[test]
fn test_screening_runs_once_per_bundle() {
    let mut w = build_world(None);
    let before = w.compliance().screened;
    let plan = pay_plan(&w, 10, MOONMOSS, BTreeMap::new()).unwrap();
    w.ledger.execute(plan.transaction).unwrap();
    assert_eq!(w.compliance().screened - before, 1);
    check_clean(&w.ledger);
}

// ------------------------------------------------------------------ RoutingTests

#[test]
fn test_direct_route_is_one_hop() {
    let w = build_world(None);
    let route = w.quotes.route("LUMA", "NIMB", 2).unwrap();
    let pairs: Vec<_> = route
        .iter()
        .map(|r| (r.sell.as_str(), r.buy.as_str()))
        .collect();
    assert_eq!(pairs, vec![("LUMA", "NIMB")]);
}

#[test]
fn test_vehicle_currency_route() {
    let mut w = build_world(None);
    w.quotes
        .quotes
        .retain(|q| !(q.sell == "LUMA" && q.buy == "NIMB"));
    let plan = pay_plan(&w, 30_000, MOONMOSS, BTreeMap::new()).unwrap();
    let pairs: Vec<_> = plan
        .route
        .iter()
        .map(|r| (r.sell.as_str(), r.buy.as_str()))
        .collect();
    assert_eq!(pairs, vec![("LUMA", "ORRA"), ("ORRA", "NIMB")]);
    assert_eq!(plan.received, 4_430_430);
    w.ledger.execute(plan.transaction).unwrap();
    check_clean(&w.ledger);
}

#[test]
fn test_no_route() {
    let mut w = build_world(None);
    w.quotes.quotes.clear();
    assert!(matches!(
        pay_plan(&w, 10, MOONMOSS, BTreeMap::new()),
        Err(LedgerError::RouteNotFound(_))
    ));
    assert!(matches!(
        w.quotes.route("LUMA", "NIMB", 0),
        Err(LedgerError::RouteNotFound(_))
    ));
}

#[test]
fn test_conversion_rounds_down() {
    let w = build_world(None);
    let q = Quote {
        correspondent: POLARIS.to_string(),
        sell: "LUMA".to_string(),
        buy: "NIMB".to_string(),
        rate: Decimal::from_str("148.20").unwrap(),
    };
    assert_eq!(convert(&w.ledger, 1, &q).unwrap(), 1);
    let tiny = Quote {
        correspondent: POLARIS.to_string(),
        sell: "NIMB".to_string(),
        buy: "LUMA".to_string(),
        rate: Decimal::from_str("0.0001").unwrap(),
    };
    assert!(convert(&w.ledger, 1, &tiny).is_err());
}

#[test]
fn test_better_rate_wins() {
    let mut w = build_world(None);
    w.quotes.add(POLARIS, "LUMA", "NIMB", "149.00").unwrap();
    assert_eq!(
        w.quotes.best("LUMA", "NIMB").unwrap().rate,
        Decimal::from_str("149.00").unwrap()
    );
}

// --------------------------------------------------------- LegacyComparisonTests

#[test]
fn test_step_by_step_settlement_can_strand_money() {
    let mut w = build_world(None);
    let ff_luma = w.ledger.deposit_asset(LANTERN, "LUMA").unwrap();
    let mm_nimb = w.ledger.deposit_asset(KESTREL, "NIMB").unwrap();
    let plan = pay_plan(&w, 10_000, DRIFTWOOD, BTreeMap::new()).unwrap();
    let result = run_sequentially(&mut w.ledger, &plan.transaction, 6.0);
    assert!(!result.ok());
    assert_eq!(result.completed_steps, 3);
    assert_eq!(result.stuck.len(), 3);
    assert_eq!(
        w.ledger.balance(&ff_luma, FIREFLY),
        luma().to_minor_i64(790_000)
    );
    assert_eq!(w.ledger.balance(&mm_nimb, DRIFTWOOD), 0);
    assert!(result.elapsed_hours > 0.0);
    check_clean(&w.ledger);
}

// ----------------------------------------------------------- HoldAndContractTests

fn open_contract(
    w: &mut World,
    event: &str,
    days: i64,
    amount: i64,
) -> Result<ConditionalPayment, LedgerError> {
    let terms = ConditionalTerms {
        payer: FIREFLY.to_string(),
        payer_bank: LANTERN.to_string(),
        payee: MOONMOSS.to_string(),
        payee_bank: KESTREL.to_string(),
        amount: luma().to_minor_i64(amount),
        send_currency: "LUMA".to_string(),
        receive_currency: "NIMB".to_string(),
        event: event.to_string(),
        confirmer: SHIPPER.to_string(),
        deadline: w.ledger.clock.now() + Duration::days(days),
        memo: String::new(),
        metadata: BTreeMap::new(),
    };
    ConditionalPayment::open(&mut w.ledger, &w.quotes, terms)
}

#[test]
fn test_hold_blocks_double_spending() {
    let mut w = build_world(None);
    open_contract(&mut w, "ship-1", 5, 790_000).unwrap();
    let p20 = pay_plan(&w, 20_000, MOONMOSS, BTreeMap::new()).unwrap();
    assert!(matches!(
        w.ledger.execute(p20.transaction),
        Err(LedgerError::InsufficientFunds(_))
    ));
    let p10 = pay_plan(&w, 10_000, MOONMOSS, BTreeMap::new()).unwrap();
    w.ledger.execute(p10.transaction).unwrap();
    check_clean(&w.ledger);
}

#[test]
fn test_settles_when_the_agreed_confirmer_confirms() {
    let mut w = build_world(None);
    let ff_luma = w.ledger.deposit_asset(LANTERN, "LUMA").unwrap();
    let mut events = EventBoard::new();
    let mut c = open_contract(&mut w, "ship-1", 5, 50_000).unwrap();
    assert_eq!(c.poke(&mut w.ledger, &w.quotes, &events).unwrap(), State::Locked);
    events.confirm("ship-1", "someone-else", w.ledger.clock.now());
    assert_eq!(c.poke(&mut w.ledger, &w.quotes, &events).unwrap(), State::Locked);
    events.confirm("ship-1", SHIPPER, w.ledger.clock.now());
    assert_eq!(c.poke(&mut w.ledger, &w.quotes, &events).unwrap(), State::Settled);
    assert!(w.ledger.holds.is_empty());
    assert_eq!(
        w.ledger.balance(&ff_luma, FIREFLY),
        luma().to_minor_i64(750_000)
    );
    assert_eq!(c.poke(&mut w.ledger, &w.quotes, &events).unwrap(), State::Settled);
    check_clean(&w.ledger);
}

#[test]
fn test_refunds_after_the_deadline() {
    let mut w = build_world(None);
    let ff_luma = w.ledger.deposit_asset(LANTERN, "LUMA").unwrap();
    let mut events = EventBoard::new();
    let mut c = open_contract(&mut w, "ship-1", 2, 50_000).unwrap();
    w.ledger.clock.advance_days(3);
    assert_eq!(c.poke(&mut w.ledger, &w.quotes, &events).unwrap(), State::Refunded);
    assert_eq!(
        w.ledger.available(&ff_luma, FIREFLY),
        luma().to_minor_i64(800_000)
    );
    events.confirm("ship-1", SHIPPER, w.ledger.clock.now());
    assert_eq!(c.poke(&mut w.ledger, &w.quotes, &events).unwrap(), State::Refunded);
    check_clean(&w.ledger);
}

#[test]
fn test_only_payee_can_cancel() {
    let mut w = build_world(None);
    let mut c = open_contract(&mut w, "ship-1", 5, 50_000).unwrap();
    assert!(matches!(
        c.cancel(&mut w.ledger, FIREFLY),
        Err(LedgerError::ContractError(_))
    ));
    assert_eq!(c.cancel(&mut w.ledger, MOONMOSS).unwrap(), State::Refunded);
    assert!(matches!(
        c.cancel(&mut w.ledger, MOONMOSS),
        Err(LedgerError::ContractError(_))
    ));
    check_clean(&w.ledger);
}

#[test]
fn test_contract_is_checked_when_opened() {
    let mut w = build_world(None);
    let terms = ConditionalTerms {
        payer: FIREFLY.to_string(),
        payer_bank: LANTERN.to_string(),
        payee: SHADOW.to_string(),
        payee_bank: KESTREL.to_string(),
        amount: 100,
        send_currency: "LUMA".to_string(),
        receive_currency: "NIMB".to_string(),
        event: "x".to_string(),
        confirmer: SHIPPER.to_string(),
        deadline: w.ledger.clock.now() + Duration::days(1),
        memo: String::new(),
        metadata: BTreeMap::new(),
    };
    assert!(matches!(
        ConditionalPayment::open(&mut w.ledger, &w.quotes, terms),
        Err(LedgerError::ComplianceViolation(_))
    ));
    assert!(w.ledger.holds.is_empty());
    check_clean(&w.ledger);
}

// -------------------------------------------------------------------- AuditTests

#[test]
fn test_log_is_tamper_evident() {
    let mut w = build_world(None);
    let plan = pay_plan(&w, 100, MOONMOSS, BTreeMap::new()).unwrap();
    w.ledger.execute(plan.transaction).unwrap();
    let original = w.ledger.log[2].clone();
    w.ledger.log[2].memo = "changed".to_string();
    assert!(!w.ledger.verify_log());
    w.ledger.log[2] = original;
    check_clean(&w.ledger);
}

#[test]
fn test_views_redact_other_parties() {
    let mut w = build_world(None);
    let plan = pay_plan(&w, 100, MOONMOSS, BTreeMap::new()).unwrap();
    w.ledger.execute(plan.transaction).unwrap();

    let payment = w.ledger.view_for(MOONMOSS).unwrap().pop().unwrap();
    let kinds: Vec<_> = payment.legs.iter().map(|l| l.type_str()).collect();
    assert_eq!(kinds, vec!["redacted", "redacted", "redacted", "mint"]);

    let cb_view = w.ledger.view_for(CB_NIMBARA).unwrap().pop().unwrap();
    let cb_kinds: Vec<_> = cb_view.legs.iter().map(|l| l.type_str()).collect();
    assert_eq!(cb_kinds, vec!["redacted", "redacted", "transfer", "mint"]);

    let lantern = w.ledger.view_for(LANTERN).unwrap().pop().unwrap();
    let l_kinds: Vec<_> = lantern.legs.iter().map(|l| l.type_str()).collect();
    assert_eq!(l_kinds, vec!["burn", "transfer", "redacted", "redacted"]);
    check_clean(&w.ledger);
}

// --------------------------------------------------------------------- DemoTests

#[test]
fn test_demo_runs_in_both_languages() {
    for lang in ["ko", "en"] {
        let mut buf = Vec::new();
        demo::run_to_writer(lang, &mut buf).unwrap();
        let output = String::from_utf8(buf).unwrap();
        assert!(output.contains("Agorá"));
    }
}
