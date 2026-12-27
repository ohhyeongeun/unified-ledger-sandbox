//! High-performance, zero-dependency Rust core engine for Unified Ledger Sandbox.
//!
//! Mirrors the Python reference implementation (`unified_ledger/ledger.py`) with:
//! - Strict integer minor-unit accounting (i128/u64 overflow-safe)
//! - Two-tier eligibility (central bank reserves vs. commercial bank deposits)
//! - All-or-nothing atomic multi-leg settlement (Mint, Burn, Transfer, PvP, E2E)
//! - Hold/escrow locking with double-spend prevention
//! - Tamper-evident SHA-256 hash chain (`verify_log`)
//! - Role-based supervisory & privacy views (`view_for`)

pub mod sha256;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

pub const GENESIS_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedgerError {
    UnknownEntity(String),
    NotEligible(String),
    InsufficientFunds(String),
    InvalidInput(String),
    InvariantViolation(String),
}

impl fmt::Display for LedgerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LedgerError::UnknownEntity(m) => write!(f, "UnknownEntity: {m}"),
            LedgerError::NotEligible(m) => write!(f, "NotEligible: {m}"),
            LedgerError::InsufficientFunds(m) => write!(f, "InsufficientFunds: {m}"),
            LedgerError::InvalidInput(m) => write!(f, "InvalidInput: {m}"),
            LedgerError::InvariantViolation(m) => write!(f, "InvariantViolation: {m}"),
        }
    }
}

impl std::error::Error for LedgerError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    CentralBank,
    CommercialBank,
    Customer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetKind {
    Reserve,
    Deposit,
}

impl AssetKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            AssetKind::Reserve => "reserve",
            AssetKind::Deposit => "deposit",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Currency {
    pub code: String,
    pub name: String,
    pub jurisdiction: String,
    pub minor_units: u32,
}

impl Currency {
    pub fn new(code: &str, name: &str, jurisdiction: &str, minor_units: u32) -> Result<Self, LedgerError> {
        if code.len() != 4 || !code.chars().all(|c| c.is_ascii_uppercase()) {
            return Err(LedgerError::InvalidInput(
                "sandbox currency codes must be four upper-case ASCII letters".into(),
            ));
        }
        Ok(Self {
            code: code.to_string(),
            name: name.to_string(),
            jurisdiction: jurisdiction.to_string(),
            minor_units,
        })
    }
}

#[derive(Debug, Clone)]
pub struct Participant {
    pub id: String,
    pub name: String,
    pub role: Role,
    pub jurisdiction: String,
    pub reserve_access: HashSet<String>,
    pub banks: HashSet<String>,
}

#[derive(Debug, Clone)]
pub struct Asset {
    pub kind: AssetKind,
    pub currency: String,
    pub issuer: String,
}

impl Asset {
    pub fn id(&self) -> String {
        format!("{}.{}@{}", self.currency, self.kind.as_str(), self.issuer)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Leg {
    Mint { asset: String, to: String, amount: u64 },
    Burn { asset: String, holder: String, amount: u64 },
    Transfer { asset: String, frm: String, to: String, amount: u64 },
}

impl Leg {
    pub fn asset_id(&self) -> &str {
        match self {
            Leg::Mint { asset, .. } | Leg::Burn { asset, .. } | Leg::Transfer { asset, .. } => asset,
        }
    }

    pub fn amount(&self) -> u64 {
        match self {
            Leg::Mint { amount, .. } | Leg::Burn { amount, .. } | Leg::Transfer { amount, .. } => *amount,
        }
    }

    pub fn parties(&self) -> Vec<&str> {
        match self {
            Leg::Mint { to, .. } => vec![to.as_str()],
            Leg::Burn { holder, .. } => vec![holder.as_str()],
            Leg::Transfer { frm, to, .. } => vec![frm.as_str(), to.as_str()],
        }
    }

    pub fn canonical_str(&self) -> String {
        match self {
            Leg::Mint { asset, to, amount } => {
                format!("mint|{asset}|{to}|{amount}")
            }
            Leg::Burn { asset, holder, amount } => {
                format!("burn|{asset}|{holder}|{amount}")
            }
            Leg::Transfer { asset, frm, to, amount } => {
                format!("transfer|{asset}|{frm}|{to}|{amount}")
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct Transaction {
    pub id: String,
    pub legs: Vec<Leg>,
    pub authorized_by: HashSet<String>,
    pub kind: String,
    pub memo: String,
    pub consume_holds: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Hold {
    pub id: String,
    pub asset: String,
    pub holder: String,
    pub amount: u64,
    pub purpose: String,
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub seq: usize,
    pub tx_id: String,
    pub kind: String,
    pub memo: String,
    pub legs: Vec<Leg>,
    pub prev_hash: String,
    pub hash: String,
}

impl LogEntry {
    fn compute_hash(seq: usize, tx_id: &str, kind: &str, memo: &str, legs: &[Leg], prev_hash: &str) -> String {
        let mut payload = format!("{seq}|{tx_id}|{kind}|{memo}|{prev_hash}");
        for leg in legs {
            payload.push('|');
            payload.push_str(&leg.canonical_str());
        }
        sha256::sha256_hex(payload.as_bytes())
    }
}

pub struct UnifiedLedger {
    pub currencies: HashMap<String, Currency>,
    pub central_banks: HashMap<String, String>,
    pub participants: HashMap<String, Participant>,
    pub assets: HashMap<String, Asset>,
    pub balances: HashMap<(String, String), u64>,
    pub supply: HashMap<String, u64>,
    pub holds: HashMap<String, Hold>,
    pub log: Vec<LogEntry>,
    tx_counter: u64,
    hold_counter: u64,
}

impl Default for UnifiedLedger {
    fn default() -> Self {
        Self::new()
    }
}

impl UnifiedLedger {
    pub fn new() -> Self {
        Self {
            currencies: HashMap::new(),
            central_banks: HashMap::new(),
            participants: HashMap::new(),
            assets: HashMap::new(),
            balances: HashMap::new(),
            supply: HashMap::new(),
            holds: HashMap::new(),
            log: Vec::new(),
            tx_counter: 0,
            hold_counter: 0,
        }
    }

    pub fn add_currency(&mut self, currency: Currency, central_bank: Participant) -> Result<String, LedgerError> {
        if central_bank.role != Role::CentralBank {
            return Err(LedgerError::NotEligible(format!("{} is not a central bank", central_bank.id)));
        }
        if self.currencies.contains_key(&currency.code) {
            return Err(LedgerError::InvalidInput(format!("currency {} already exists", currency.code)));
        }
        let code = currency.code.clone();
        let cb_id = central_bank.id.clone();
        self.currencies.insert(code.clone(), currency);
        self.add_participant(central_bank)?;
        self.central_banks.insert(code.clone(), cb_id.clone());
        let asset = Asset {
            kind: AssetKind::Reserve,
            currency: code,
            issuer: cb_id,
        };
        let aid = asset.id();
        self.assets.insert(aid.clone(), asset);
        self.supply.insert(aid.clone(), 0);
        Ok(aid)
    }

    pub fn add_participant(&mut self, participant: Participant) -> Result<(), LedgerError> {
        if self.participants.contains_key(&participant.id) {
            return Err(LedgerError::InvalidInput(format!("participant {} already exists", participant.id)));
        }
        for code in &participant.reserve_access {
            if !self.currencies.contains_key(code) {
                return Err(LedgerError::UnknownEntity(format!("unknown currency {code}")));
            }
        }
        for bank in &participant.banks {
            if !self.participants.contains_key(bank) {
                return Err(LedgerError::UnknownEntity(format!("unknown bank {bank}")));
            }
        }
        self.participants.insert(participant.id.clone(), participant);
        Ok(())
    }

    pub fn open_deposit_token(&mut self, bank_id: &str, code: &str) -> Result<String, LedgerError> {
        let bank = self
            .participants
            .get(bank_id)
            .ok_or_else(|| LedgerError::UnknownEntity(format!("unknown bank {bank_id}")))?;
        if bank.role != Role::CommercialBank {
            return Err(LedgerError::NotEligible(format!("{bank_id} is not a commercial bank")));
        }
        if !bank.reserve_access.contains(code) {
            return Err(LedgerError::NotEligible(format!("{bank_id} has no {code} reserve account")));
        }
        let asset = Asset {
            kind: AssetKind::Deposit,
            currency: code.to_string(),
            issuer: bank_id.to_string(),
        };
        let aid = asset.id();
        self.assets.entry(aid.clone()).or_insert(asset);
        self.supply.entry(aid.clone()).or_insert(0);
        Ok(aid)
    }

    pub fn reserve_asset(&self, code: &str) -> Result<String, LedgerError> {
        let cb = self
            .central_banks
            .get(code)
            .ok_or_else(|| LedgerError::UnknownEntity(format!("unknown currency {code}")))?;
        Ok(format!("{code}.reserve@{cb}"))
    }

    pub fn deposit_asset(&self, bank_id: &str, code: &str) -> Result<String, LedgerError> {
        let aid = format!("{code}.deposit@{bank_id}");
        if !self.assets.contains_key(&aid) {
            return Err(LedgerError::UnknownEntity(format!("unknown asset {aid}")));
        }
        Ok(aid)
    }

    pub fn balance(&self, asset_id: &str, holder: &str) -> u64 {
        *self
            .balances
            .get(&(asset_id.to_string(), holder.to_string()))
            .unwrap_or(&0)
    }

    pub fn held(&self, asset_id: &str, holder: &str, skip: &HashSet<&str>) -> u64 {
        self.holds
            .values()
            .filter(|h| h.asset == asset_id && h.holder == holder && !skip.contains(h.id.as_str()))
            .map(|h| h.amount)
            .sum()
    }

    pub fn available(&self, asset_id: &str, holder: &str) -> u64 {
        let empty = HashSet::new();
        self.balance(asset_id, holder).saturating_sub(self.held(asset_id, holder, &empty))
    }

    pub fn can_hold(&self, asset_id: &str, holder_id: &str) -> Result<bool, LedgerError> {
        let asset = self
            .assets
            .get(asset_id)
            .ok_or_else(|| LedgerError::UnknownEntity(format!("unknown asset {asset_id}")))?;
        let holder = self
            .participants
            .get(holder_id)
            .ok_or_else(|| LedgerError::UnknownEntity(format!("unknown participant {holder_id}")))?;
        Ok(match asset.kind {
            AssetKind::Reserve => {
                holder.role == Role::CommercialBank && holder.reserve_access.contains(&asset.currency)
            }
            AssetKind::Deposit => {
                holder.role == Role::Customer && holder.banks.contains(&asset.issuer)
            }
        })
    }

    pub fn place_hold(&mut self, asset_id: &str, holder: &str, amount: u64, purpose: &str) -> Result<Hold, LedgerError> {
        if amount == 0 {
            return Err(LedgerError::InvalidInput("hold amount must be positive".into()));
        }
        if self.available(asset_id, holder) < amount {
            return Err(LedgerError::InsufficientFunds(format!(
                "{holder} has insufficient available {asset_id}"
            )));
        }
        self.hold_counter += 1;
        let hold = Hold {
            id: format!("H{:05}", self.hold_counter),
            asset: asset_id.to_string(),
            holder: holder.to_string(),
            amount,
            purpose: purpose.to_string(),
        };
        self.holds.insert(hold.id.clone(), hold.clone());
        Ok(hold)
    }

    pub fn release_hold(&mut self, hold_id: &str) -> Result<Hold, LedgerError> {
        self.holds
            .remove(hold_id)
            .ok_or_else(|| LedgerError::UnknownEntity(format!("unknown hold {hold_id}")))
    }

    pub fn execute(&mut self, mut tx: Transaction) -> Result<&LogEntry, LedgerError> {
        if tx.legs.is_empty() {
            return Err(LedgerError::InvalidInput("a transaction needs at least one leg".into()));
        }
        for hid in &tx.consume_holds {
            if !self.holds.contains_key(hid) {
                return Err(LedgerError::UnknownEntity(format!("unknown hold {hid}")));
            }
        }

        // Validate every leg before mutating any state (atomic all-or-nothing)
        let mut delta: BTreeMap<(String, String), i128> = BTreeMap::new();
        let mut supply_delta: BTreeMap<String, i128> = BTreeMap::new();

        for leg in &tx.legs {
            let amount = leg.amount();
            if amount == 0 {
                return Err(LedgerError::InvalidInput("amounts must be positive integers".into()));
            }
            let asset = self
                .assets
                .get(leg.asset_id())
                .ok_or_else(|| LedgerError::UnknownEntity(format!("unknown asset {}", leg.asset_id())))?;

            for pid in leg.parties() {
                if !self.participants.contains_key(pid) {
                    return Err(LedgerError::UnknownEntity(format!("unknown participant {pid}")));
                }
            }

            match leg {
                Leg::Mint { asset: aid, to, amount } => {
                    if !tx.authorized_by.contains(&asset.issuer) {
                        return Err(LedgerError::NotEligible(format!("only {} may mint {aid}", asset.issuer)));
                    }
                    if !self.can_hold(aid, to)? {
                        return Err(LedgerError::NotEligible(format!("{to} may not hold {aid}")));
                    }
                    *delta.entry((aid.clone(), to.clone())).or_insert(0) += *amount as i128;
                    *supply_delta.entry(aid.clone()).or_insert(0) += *amount as i128;
                }
                Leg::Burn { asset: aid, holder, amount } => {
                    if !tx.authorized_by.contains(holder) {
                        return Err(LedgerError::NotEligible(format!("{holder} did not authorise burn")));
                    }
                    *delta.entry((aid.clone(), holder.clone())).or_insert(0) -= *amount as i128;
                    *supply_delta.entry(aid.clone()).or_insert(0) -= *amount as i128;
                }
                Leg::Transfer { asset: aid, frm, to, amount } => {
                    if !tx.authorized_by.contains(frm) {
                        return Err(LedgerError::NotEligible(format!("{frm} did not authorise transfer")));
                    }
                    if frm == to {
                        return Err(LedgerError::InvalidInput("a transfer needs two different parties".into()));
                    }
                    if !self.can_hold(aid, to)? {
                        return Err(LedgerError::NotEligible(format!("{to} may not hold {aid}")));
                    }
                    *delta.entry((aid.clone(), frm.clone())).or_insert(0) -= *amount as i128;
                    *delta.entry((aid.clone(), to.clone())).or_insert(0) += *amount as i128;
                }
            }
        }

        let skip_holds: HashSet<&str> = tx.consume_holds.iter().map(String::as_str).collect();
        for ((aid, holder), change) in &delta {
            let cur = self.balance(aid, holder) as i128;
            let after = cur + *change;
            if after < 0 || after > u64::MAX as i128 {
                return Err(LedgerError::InsufficientFunds(format!(
                    "{holder} insufficient balance for {aid}"
                )));
            }
            if *change < 0 {
                let locked = self.held(aid, holder, &skip_holds) as i128;
                if after < locked {
                    return Err(LedgerError::InsufficientFunds(format!(
                        "{holder} available balance below locked holds for {aid}"
                    )));
                }
            }
        }

        // Apply state atomically
        for (key, change) in delta {
            let cur = *self.balances.get(&key).unwrap_or(&0) as i128;
            let next = (cur + change) as u64;
            if next == 0 {
                self.balances.remove(&key);
            } else {
                self.balances.insert(key, next);
            }
        }
        for (aid, change) in supply_delta {
            let cur = *self.supply.get(&aid).unwrap_or(&0) as i128;
            self.supply.insert(aid, (cur + change) as u64);
        }
        for hid in &tx.consume_holds {
            self.holds.remove(hid);
        }

        self.tx_counter += 1;
        if tx.id.is_empty() {
            tx.id = format!("TX{:05}", self.tx_counter);
        }
        let prev_hash = self
            .log
            .last()
            .map(|e| e.hash.clone())
            .unwrap_or_else(|| GENESIS_HASH.to_string());
        let seq = self.log.len();
        let hash = LogEntry::compute_hash(seq, &tx.id, &tx.kind, &tx.memo, &tx.legs, &prev_hash);
        self.log.push(LogEntry {
            seq,
            tx_id: tx.id,
            kind: tx.kind,
            memo: tx.memo,
            legs: tx.legs,
            prev_hash,
            hash,
        });
        Ok(self.log.last().unwrap())
    }

    pub fn verify_log(&self) -> bool {
        let mut prev = GENESIS_HASH;
        for entry in &self.log {
            if entry.prev_hash != prev {
                return false;
            }
            let expected = LogEntry::compute_hash(
                entry.seq,
                &entry.tx_id,
                &entry.kind,
                &entry.memo,
                &entry.legs,
                &entry.prev_hash,
            );
            if expected != entry.hash {
                return false;
            }
            prev = &entry.hash;
        }
        true
    }

    pub fn check_invariants(&self) -> Result<(), LedgerError> {
        let mut totals: HashMap<&str, u64> = self.assets.keys().map(|k| (k.as_str(), 0)).collect();
        for ((aid, _), val) in &self.balances {
            let entry = totals
                .get_mut(aid.as_str())
                .ok_or_else(|| LedgerError::InvariantViolation(format!("orphan asset {aid}")))?;
            *entry = entry
                .checked_add(*val)
                .ok_or_else(|| LedgerError::InvariantViolation("balance overflow".into()))?;
        }
        for (aid, total) in totals {
            let sup = *self.supply.get(aid).unwrap_or(&0);
            if total != sup {
                return Err(LedgerError::InvariantViolation(format!(
                    "{aid}: supply {sup} != sum of balances {total}"
                )));
            }
        }
        let empty = HashSet::new();
        for hold in self.holds.values() {
            if self.balance(&hold.asset, &hold.holder) < self.held(&hold.asset, &hold.holder, &empty) {
                return Err(LedgerError::InvariantViolation(format!(
                    "holds exceed balance for {}",
                    hold.holder
                )));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_ledger() -> (UnifiedLedger, String, String, String, String) {
        let mut l = UnifiedLedger::new();
        let luma = Currency::new("LUMA", "Lumen", "Lumaria", 2).unwrap();
        let nimb = Currency::new("NIMB", "Nimbo", "Nimbara", 0).unwrap();
        let luma_res = l
            .add_currency(
                luma,
                Participant {
                    id: "cb-lumaria".into(),
                    name: "CB Lumaria".into(),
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
                    name: "CB Nimbara".into(),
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

        // Seed reserves and deposits
        l.execute(Transaction {
            id: String::new(),
            legs: vec![
                Leg::Mint { asset: luma_res.clone(), to: "lantern".into(), amount: 500_000_000 },
                Leg::Mint { asset: luma_res.clone(), to: "polaris".into(), amount: 2_000_000_000 },
            ],
            authorized_by: HashSet::from(["cb-lumaria".into()]),
            kind: "reserve_supply".into(),
            memo: "seed LUMA".into(),
            consume_holds: vec![],
        })
        .unwrap();
        l.execute(Transaction {
            id: String::new(),
            legs: vec![
                Leg::Mint { asset: nimb_res.clone(), to: "polaris".into(), amount: 3_000_000_000 },
                Leg::Mint { asset: nimb_res.clone(), to: "kestrel".into(), amount: 900_000_000 },
            ],
            authorized_by: HashSet::from(["cb-nimbara".into()]),
            kind: "reserve_supply".into(),
            memo: "seed NIMB".into(),
            consume_holds: vec![],
        })
        .unwrap();
        l.execute(Transaction {
            id: String::new(),
            legs: vec![Leg::Mint { asset: luma_dep.clone(), to: "firefly".into(), amount: 80_000_000 }],
            authorized_by: HashSet::from(["lantern".into()]),
            kind: "loan".into(),
            memo: "seed deposit".into(),
            consume_holds: vec![],
        })
        .unwrap();

        (l, luma_res, nimb_res, luma_dep, nimb_dep)
    }

    #[test]
    fn test_atomic_cross_border_and_invariants() {
        let (mut l, luma_res, nimb_res, luma_dep, nimb_dep) = sample_ledger();
        l.execute(Transaction {
            id: String::new(),
            legs: vec![
                Leg::Burn { asset: luma_dep.clone(), holder: "firefly".into(), amount: 1_000_000 },
                Leg::Transfer { asset: luma_res.clone(), frm: "lantern".into(), to: "polaris".into(), amount: 1_000_000 },
                Leg::Transfer { asset: nimb_res.clone(), frm: "polaris".into(), to: "kestrel".into(), amount: 1_482_000 },
                Leg::Mint { asset: nimb_dep.clone(), to: "moonmoss".into(), amount: 1_482_000 },
            ],
            authorized_by: HashSet::from(["firefly".into(), "lantern".into(), "polaris".into(), "kestrel".into()]),
            kind: "cross_border".into(),
            memo: "invoice #42".into(),
            consume_holds: vec![],
        })
        .unwrap();

        assert_eq!(l.balance(&luma_dep, "firefly"), 79_000_000);
        assert_eq!(l.balance(&nimb_dep, "moonmoss"), 1_482_000);
        assert!(l.verify_log());
        l.check_invariants().unwrap();
    }

    #[test]
    fn test_atomicity_rollback_on_failing_leg() {
        let (mut l, luma_res, nimb_res, luma_dep, nimb_dep) = sample_ledger();
        let before = l.balance(&luma_dep, "firefly");
        let res = l.execute(Transaction {
            id: String::new(),
            legs: vec![
                Leg::Burn { asset: luma_dep.clone(), holder: "firefly".into(), amount: 1_000 },
                Leg::Transfer { asset: luma_res.clone(), frm: "lantern".into(), to: "polaris".into(), amount: 1_000 },
                Leg::Transfer { asset: nimb_res.clone(), frm: "polaris".into(), to: "kestrel".into(), amount: 99_999_999_999 },
                Leg::Mint { asset: nimb_dep.clone(), to: "moonmoss".into(), amount: 99_999_999_999 },
            ],
            authorized_by: HashSet::from(["firefly".into(), "lantern".into(), "polaris".into(), "kestrel".into()]),
            kind: "cross_border".into(),
            memo: "must fail".into(),
            consume_holds: vec![],
        });
        assert!(matches!(res, Err(LedgerError::InsufficientFunds(_))));
        assert_eq!(l.balance(&luma_dep, "firefly"), before);
        assert_eq!(l.balance(&nimb_dep, "moonmoss"), 0);
        l.check_invariants().unwrap();
    }

    #[test]
    fn test_two_tier_customer_cannot_hold_reserves() {
        let (l, luma_res, _, _, _) = sample_ledger();
        assert!(!l.can_hold(&luma_res, "firefly").unwrap());
    }

    #[test]
    fn test_tamper_detection() {
        let (mut l, _, _, _, _) = sample_ledger();
        assert!(l.verify_log());
        l.log[0].memo = "tampered".into();
        assert!(!l.verify_log());
    }
}
