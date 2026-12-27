use std::collections::{BTreeMap, BTreeSet};

use crate::compliance::{Compliance, ComplianceRule, KycRule, LargeValueRule, SanctionsRule};
use crate::crossborder::QuoteBook;
use crate::ledger::{Leg, SimClock, Transaction, UnifiedLedger};
use crate::model::{Currency, Participant, Role};

// Participant ids ------------------------------------------------------------
pub const CB_LUMARIA: &str = "cb-lumaria";
pub const CB_NIMBARA: &str = "cb-nimbara";
pub const CB_ORRENIA: &str = "cb-orrenia";
pub const LANTERN: &str = "lantern-bank";
pub const KESTREL: &str = "kestrel-bank";
pub const POLARIS: &str = "polaris-bridge";
pub const VAULTLINE: &str = "vaultline-bank";
pub const FIREFLY: &str = "firefly-optics";
pub const MOONMOSS: &str = "moonmoss-textiles";
pub const DRIFTWOOD: &str = "driftwood-traders";
pub const SHADOW: &str = "shadow-shell";
pub const SHIPPER: &str = "tidewater-logistics";

pub fn luma() -> Currency {
    Currency::new("LUMA", "Lumen", "Lumaria", 2).unwrap()
}

pub fn nimb() -> Currency {
    Currency::new("NIMB", "Nimbo", "Nimbara", 0).unwrap()
}

pub fn orra() -> Currency {
    Currency::new("ORRA", "Orren", "Orrenia", 2).unwrap()
}

#[derive(Debug, Clone)]
pub struct World {
    pub ledger: UnifiedLedger,
    pub quotes: QuoteBook,
}

impl World {
    pub fn compliance(&self) -> &Compliance {
        self.ledger
            .compliance
            .as_ref()
            .expect("world always has compliance")
    }

    pub fn compliance_mut(&mut self) -> &mut Compliance {
        self.ledger
            .compliance
            .as_mut()
            .expect("world always has compliance")
    }
}

pub fn build_world(clock: Option<SimClock>) -> World {
    let cur_luma = luma();
    let cur_nimb = nimb();
    let cur_orra = orra();

    let mut thresholds = BTreeMap::new();
    thresholds.insert("LUMA".to_string(), cur_luma.to_minor_i64(1_000_000));
    thresholds.insert("NIMB".to_string(), cur_nimb.to_minor_i64(150_000_000));

    let mut kyc = KycRule::new();
    for cid in [FIREFLY, MOONMOSS, SHADOW] {
        kyc.verify(cid);
    }

    let compliance = Compliance::new(vec![
        ComplianceRule::Kyc(kyc),
        ComplianceRule::Sanctions(SanctionsRule::new([SHADOW])),
        ComplianceRule::LargeValue(LargeValueRule::new(thresholds)),
    ]);

    let mut ledger = UnifiedLedger::new(clock, Some(compliance));

    for (currency, cb_id, cb_name) in [
        (cur_luma.clone(), CB_LUMARIA, "Central Bank of Lumaria"),
        (cur_nimb.clone(), CB_NIMBARA, "Central Bank of Nimbara"),
        (cur_orra.clone(), CB_ORRENIA, "Central Bank of Orrenia"),
    ] {
        let jur = currency.jurisdiction.clone();
        ledger
            .add_currency(
                currency,
                Participant::new(cb_id, cb_name, Role::CentralBank, jur),
            )
            .unwrap();
    }

    let banks = [
        Participant::new(LANTERN, "Lantern Bank", Role::CommercialBank, "Lumaria")
            .with_reserve_access(["LUMA"]),
        Participant::new(KESTREL, "Kestrel Bank", Role::CommercialBank, "Nimbara")
            .with_reserve_access(["NIMB"]),
        Participant::new(
            POLARIS,
            "Polaris Bridge Bank",
            Role::CommercialBank,
            "Lumaria",
        )
        .with_reserve_access(["LUMA", "NIMB", "ORRA"]),
        Participant::new(
            VAULTLINE,
            "Vaultline Bank",
            Role::CommercialBank,
            "Orrenia",
        )
        .with_reserve_access(["ORRA", "NIMB"]),
    ];

    for bank in banks {
        let id = bank.id.clone();
        let access: Vec<String> = bank.reserve_access.iter().cloned().collect();
        ledger.add_participant(bank).unwrap();
        for code in access {
            ledger.open_deposit_token(&id, &code).unwrap();
        }
    }

    let customers = [
        Participant::new(FIREFLY, "Firefly Optics", Role::Customer, "Lumaria")
            .with_banks([LANTERN]),
        Participant::new(MOONMOSS, "Moonmoss Textiles", Role::Customer, "Nimbara")
            .with_banks([KESTREL]),
        Participant::new(DRIFTWOOD, "Driftwood Traders", Role::Customer, "Nimbara")
            .with_banks([KESTREL]),
        Participant::new(SHADOW, "Shadow Shell Co.", Role::Customer, "Nimbara")
            .with_banks([KESTREL]),
    ];
    for customer in customers {
        ledger.add_participant(customer).unwrap();
    }

    let seed_reserves = [
        (CB_LUMARIA, "LUMA", LANTERN, cur_luma.to_minor_i64(5_000_000)),
        (CB_LUMARIA, "LUMA", POLARIS, cur_luma.to_minor_i64(20_000_000)),
        (CB_NIMBARA, "NIMB", KESTREL, cur_nimb.to_minor_i64(900_000_000)),
        (CB_NIMBARA, "NIMB", POLARIS, cur_nimb.to_minor_i64(3_000_000_000)),
        (CB_NIMBARA, "NIMB", VAULTLINE, cur_nimb.to_minor_i64(2_000_000_000)),
        (CB_ORRENIA, "ORRA", POLARIS, cur_orra.to_minor_i64(10_000_000)),
        (CB_ORRENIA, "ORRA", VAULTLINE, cur_orra.to_minor_i64(10_000_000)),
    ];
    for (cb, code, bank, amount) in seed_reserves {
        let mut auth = BTreeSet::new();
        auth.insert(cb.to_string());
        let asset = ledger.reserve_asset(code).unwrap();
        ledger
            .execute(
                Transaction::new(
                    vec![Leg::Mint {
                        asset,
                        to: bank.to_string(),
                        amount,
                    }],
                    auth,
                )
                .with_kind("reserve_supply"),
            )
            .unwrap();
    }

    // Banks lend to their customers, which creates deposits.
    {
        let mut auth = BTreeSet::new();
        auth.insert(LANTERN.to_string());
        let asset = ledger.deposit_asset(LANTERN, "LUMA").unwrap();
        ledger
            .execute(
                Transaction::new(
                    vec![Leg::Mint {
                        asset,
                        to: FIREFLY.to_string(),
                        amount: cur_luma.to_minor_i64(800_000),
                    }],
                    auth,
                )
                .with_kind("loan"),
            )
            .unwrap();
    }
    {
        let mut auth = BTreeSet::new();
        auth.insert(KESTREL.to_string());
        let asset = ledger.deposit_asset(KESTREL, "NIMB").unwrap();
        ledger
            .execute(
                Transaction::new(
                    vec![Leg::Mint {
                        asset,
                        to: MOONMOSS.to_string(),
                        amount: cur_nimb.to_minor_i64(20_000_000),
                    }],
                    auth,
                )
                .with_kind("loan"),
            )
            .unwrap();
    }

    let mut quotes = QuoteBook::new();
    quotes.add(POLARIS, "LUMA", "NIMB", "148.20").unwrap();
    quotes.add(POLARIS, "NIMB", "LUMA", "0.006710").unwrap();
    quotes.add(POLARIS, "LUMA", "ORRA", "0.9150").unwrap();
    quotes.add(VAULTLINE, "ORRA", "NIMB", "161.40").unwrap();

    World { ledger, quotes }
}
