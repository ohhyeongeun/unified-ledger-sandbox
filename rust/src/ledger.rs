use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Duration, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::compliance::Compliance;
use crate::errors::LedgerError;
use crate::model::{Asset, AssetKind, Currency, Participant, Role};

pub const GENESIS_HASH: &str =
    "0000000000000000000000000000000000000000000000000000000000000000";

/// A single leg inside an atomic transaction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Leg {
    Mint {
        asset: String,
        to: String,
        amount: i128,
    },
    Burn {
        asset: String,
        holder: String,
        amount: i128,
    },
    Transfer {
        asset: String,
        frm: String,
        to: String,
        amount: i128,
    },
}

impl Leg {
    pub fn asset_id(&self) -> &str {
        match self {
            Leg::Mint { asset, .. }
            | Leg::Burn { asset, .. }
            | Leg::Transfer { asset, .. } => asset,
        }
    }

    pub fn amount(&self) -> i128 {
        match self {
            Leg::Mint { amount, .. }
            | Leg::Burn { amount, .. }
            | Leg::Transfer { amount, .. } => *amount,
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Leg::Mint { .. } => "Mint",
            Leg::Burn { .. } => "Burn",
            Leg::Transfer { .. } => "Transfer",
        }
    }
}

pub fn leg_parties(leg: &Leg) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    match leg {
        Leg::Transfer { frm, to, .. } => {
            set.insert(frm.clone());
            set.insert(to.clone());
        }
        Leg::Mint { to, .. } => {
            set.insert(to.clone());
        }
        Leg::Burn { holder, .. } => {
            set.insert(holder.clone());
        }
    }
    set
}

/// A bundle of legs that settles as one unit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transaction {
    pub legs: Vec<Leg>,
    pub authorized_by: BTreeSet<String>,
    pub kind: String,
    pub memo: String,
    pub metadata: BTreeMap<String, String>,
    pub consume_holds: Vec<String>,
    pub id: String,
}

impl Transaction {
    pub fn new(legs: Vec<Leg>, authorized_by: BTreeSet<String>) -> Self {
        Self {
            legs,
            authorized_by,
            kind: "custom".to_string(),
            memo: String::new(),
            metadata: BTreeMap::new(),
            consume_holds: Vec::new(),
            id: String::new(),
        }
    }

    pub fn with_kind(mut self, kind: impl Into<String>) -> Self {
        self.kind = kind.into();
        self
    }

    pub fn with_memo(mut self, memo: impl Into<String>) -> Self {
        self.memo = memo.into();
        self
    }

    pub fn with_metadata(mut self, metadata: BTreeMap<String, String>) -> Self {
        self.metadata = metadata;
        self
    }

    pub fn with_consume_holds(mut self, holds: Vec<String>) -> Self {
        self.consume_holds = holds;
        self
    }
}

/// An amount set aside (locked) for a later step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hold {
    pub id: String,
    pub asset: String,
    pub holder: String,
    pub amount: i128,
    pub purpose: String,
}

/// An immutable hash-chained audit log entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    pub seq: usize,
    pub timestamp: String,
    pub tx_id: String,
    pub kind: String,
    pub memo: String,
    pub legs: Vec<Leg>,
    pub parties: Vec<String>,
    pub prev_hash: String,
    pub hash: String,
}

impl LogEntry {
    /// Compute canonical SHA-256 hash of all fields except `hash`.
    pub fn compute_hash(&self) -> String {
        // BTreeMap guarantees sorted keys, matching Python's json.dumps(..., sort_keys=True)
        let mut body = BTreeMap::<&str, serde_json::Value>::new();
        body.insert("kind", serde_json::json!(self.kind));
        body.insert("legs", serde_json::to_value(&self.legs).unwrap());
        body.insert("memo", serde_json::json!(self.memo));
        body.insert("parties", serde_json::json!(self.parties));
        body.insert("prev_hash", serde_json::json!(self.prev_hash));
        body.insert("seq", serde_json::json!(self.seq));
        body.insert("timestamp", serde_json::json!(self.timestamp));
        body.insert("tx_id", serde_json::json!(self.tx_id));
        let serialized = serde_json::to_string(&body).unwrap();
        let digest = Sha256::digest(serialized.as_bytes());
        hex_encode(&digest)
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

/// A leg as seen in a participant's filtered view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ViewLeg {
    Visible(Leg),
    Redacted {
        #[serde(rename = "type")]
        kind: String,
    },
}

impl ViewLeg {
    pub fn type_str(&self) -> &str {
        match self {
            ViewLeg::Visible(Leg::Mint { .. }) => "mint",
            ViewLeg::Visible(Leg::Burn { .. }) => "burn",
            ViewLeg::Visible(Leg::Transfer { .. }) => "transfer",
            ViewLeg::Redacted { .. } => "redacted",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewEntry {
    pub seq: usize,
    pub tx_id: String,
    pub kind: String,
    pub legs: Vec<ViewLeg>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BalanceSheet {
    pub reserves: BTreeMap<String, i128>,
    pub deposits_owed: BTreeMap<String, i128>,
}

/// A simulated clock. The ledger never closes, so any time is a settlement time.
#[derive(Debug, Clone)]
pub struct SimClock {
    now: DateTime<Utc>,
}

impl Default for SimClock {
    fn default() -> Self {
        // Sunday night: 2030-01-06 23:30 UTC
        Self {
            now: Utc.with_ymd_and_hms(2030, 1, 6, 23, 30, 0).unwrap(),
        }
    }
}

impl SimClock {
    pub fn new(start: DateTime<Utc>) -> Self {
        Self { now: start }
    }

    pub fn now(&self) -> DateTime<Utc> {
        self.now
    }

    pub fn advance(&mut self, delta: Duration) -> DateTime<Utc> {
        self.now += delta;
        self.now
    }

    pub fn advance_hours(&mut self, hours: f64) -> DateTime<Utc> {
        let secs = (hours * 3600.0).round() as i64;
        self.advance(Duration::seconds(secs))
    }

    pub fn advance_days(&mut self, days: i64) -> DateTime<Utc> {
        self.advance(Duration::days(days))
    }
}

/// The unified ledger: one shared record for every token in every currency.
#[derive(Debug, Clone)]
pub struct UnifiedLedger {
    pub clock: SimClock,
    pub compliance: Option<Compliance>,
    pub currencies: BTreeMap<String, Currency>,
    pub central_banks: BTreeMap<String, String>,
    pub participants: BTreeMap<String, Participant>,
    pub assets: BTreeMap<String, Asset>,
    pub balances: BTreeMap<(String, String), i128>,
    pub supply: BTreeMap<String, i128>,
    pub holds: BTreeMap<String, Hold>,
    pub log: Vec<LogEntry>,
    tx_counter: u64,
    hold_counter: u64,
}

impl UnifiedLedger {
    pub fn new(clock: Option<SimClock>, compliance: Option<Compliance>) -> Self {
        Self {
            clock: clock.unwrap_or_default(),
            compliance,
            currencies: BTreeMap::new(),
            central_banks: BTreeMap::new(),
            participants: BTreeMap::new(),
            assets: BTreeMap::new(),
            balances: BTreeMap::new(),
            supply: BTreeMap::new(),
            holds: BTreeMap::new(),
            log: Vec::new(),
            tx_counter: 0,
            hold_counter: 0,
        }
    }

    // ------------------------------------------------------------ registration

    pub fn add_currency(
        &mut self,
        currency: Currency,
        central_bank: Participant,
    ) -> Result<Asset, LedgerError> {
        if central_bank.role != Role::CentralBank {
            return Err(LedgerError::NotEligible(format!(
                "{} is not a central bank",
                central_bank.id
            )));
        }
        if self.currencies.contains_key(&currency.code) {
            return Err(LedgerError::General(format!(
                "currency {} already exists",
                currency.code
            )));
        }
        let code = currency.code.clone();
        let cb_id = central_bank.id.clone();
        self.currencies.insert(code.clone(), currency);
        self.add_participant(central_bank)?;
        self.central_banks.insert(code.clone(), cb_id.clone());
        let asset = Asset::new(AssetKind::Reserve, code, cb_id);
        self.supply.insert(asset.id(), 0);
        self.assets.insert(asset.id(), asset.clone());
        Ok(asset)
    }

    pub fn add_participant(
        &mut self,
        participant: Participant,
    ) -> Result<Participant, LedgerError> {
        if let Some(existing) = self.participants.get(&participant.id) {
            if existing == &participant {
                return Ok(participant);
            }
            return Err(LedgerError::General(format!(
                "participant {} already exists",
                participant.id
            )));
        }
        for code in &participant.reserve_access {
            if !self.currencies.contains_key(code) {
                return Err(LedgerError::UnknownEntity(format!(
                    "unknown currency {code}"
                )));
            }
        }
        for bank in &participant.banks {
            self.participant(bank)?;
        }
        self.participants
            .insert(participant.id.clone(), participant.clone());
        Ok(participant)
    }

    pub fn open_deposit_token(
        &mut self,
        bank_id: &str,
        code: &str,
    ) -> Result<Asset, LedgerError> {
        let bank = self.participant(bank_id)?;
        if bank.role != Role::CommercialBank {
            return Err(LedgerError::NotEligible(format!(
                "{bank_id} is not a commercial bank"
            )));
        }
        if !bank.reserve_access.contains(code) {
            return Err(LedgerError::NotEligible(format!(
                "{bank_id} has no {code} reserve account"
            )));
        }
        let asset = Asset::new(AssetKind::Deposit, code, bank_id);
        let id = asset.id();
        if !self.assets.contains_key(&id) {
            self.assets.insert(id.clone(), asset.clone());
            self.supply.insert(id, 0);
        }
        Ok(asset)
    }

    // ---------------------------------------------------------------- lookups

    pub fn participant(&self, pid: &str) -> Result<&Participant, LedgerError> {
        self.participants
            .get(pid)
            .ok_or_else(|| LedgerError::UnknownEntity(format!("unknown participant {pid}")))
    }

    pub fn asset(&self, asset_id: &str) -> Result<&Asset, LedgerError> {
        self.assets
            .get(asset_id)
            .ok_or_else(|| LedgerError::UnknownEntity(format!("unknown asset {asset_id}")))
    }

    pub fn reserve_asset(&self, code: &str) -> Result<String, LedgerError> {
        let cb = self
            .central_banks
            .get(code)
            .ok_or_else(|| LedgerError::UnknownEntity(format!("unknown currency {code}")))?;
        Ok(Asset::new(AssetKind::Reserve, code, cb).id())
    }

    pub fn deposit_asset(&self, bank_id: &str, code: &str) -> Result<String, LedgerError> {
        let asset_id = Asset::new(AssetKind::Deposit, code, bank_id).id();
        self.asset(&asset_id)?;
        Ok(asset_id)
    }

    pub fn balance(&self, asset_id: &str, holder: &str) -> i128 {
        *self
            .balances
            .get(&(asset_id.to_string(), holder.to_string()))
            .unwrap_or(&0)
    }

    pub fn held(&self, asset_id: &str, holder: &str, skip: &[String]) -> i128 {
        let skip_set: BTreeSet<&str> = skip.iter().map(String::as_str).collect();
        self.holds
            .values()
            .filter(|h| {
                h.asset == asset_id
                    && h.holder == holder
                    && !skip_set.contains(h.id.as_str())
            })
            .map(|h| h.amount)
            .sum()
    }

    pub fn available(&self, asset_id: &str, holder: &str) -> i128 {
        self.balance(asset_id, holder) - self.held(asset_id, holder, &[])
    }

    pub fn fmt(&self, asset_id: &str, amount: i128) -> Result<String, LedgerError> {
        let asset = self.asset(asset_id)?;
        let cur = self
            .currencies
            .get(&asset.currency)
            .ok_or_else(|| LedgerError::UnknownEntity(format!("unknown currency {}", asset.currency)))?;
        Ok(cur.format(amount))
    }

    // ------------------------------------------------------------ eligibility

    pub fn can_hold(&self, asset_id: &str, holder_id: &str) -> Result<bool, LedgerError> {
        let asset = self.asset(asset_id)?;
        let holder = self.participant(holder_id)?;
        if asset.kind == AssetKind::Reserve {
            Ok(holder.role == Role::CommercialBank
                && holder.reserve_access.contains(&asset.currency))
        } else {
            Ok(holder.role == Role::Customer && holder.banks.contains(&asset.issuer))
        }
    }

    // ------------------------------------------------------------------ holds

    pub fn place_hold(
        &mut self,
        asset_id: &str,
        holder: &str,
        amount: i128,
        purpose: impl Into<String>,
    ) -> Result<Hold, LedgerError> {
        Self::check_amount(amount)?;
        let avail = self.available(asset_id, holder);
        if avail < amount {
            return Err(LedgerError::InsufficientFunds(format!(
                "{holder} has {} available, needs {}",
                self.fmt(asset_id, avail)?,
                self.fmt(asset_id, amount)?
            )));
        }
        self.hold_counter += 1;
        let hold = Hold {
            id: format!("H{:05}", self.hold_counter),
            asset: asset_id.to_string(),
            holder: holder.to_string(),
            amount,
            purpose: purpose.into(),
        };
        self.holds.insert(hold.id.clone(), hold.clone());
        Ok(hold)
    }

    pub fn release_hold(&mut self, hold_id: &str) -> Result<Hold, LedgerError> {
        self.holds
            .remove(hold_id)
            .ok_or_else(|| LedgerError::UnknownEntity(format!("unknown hold {hold_id}")))
    }

    // -------------------------------------------------------------- execution

    pub fn validate(&mut self, tx: &Transaction) -> Result<(), LedgerError> {
        if tx.legs.is_empty() {
            return Err(LedgerError::General(
                "a transaction needs at least one leg".to_string(),
            ));
        }
        for hid in &tx.consume_holds {
            if !self.holds.contains_key(hid) {
                return Err(LedgerError::UnknownEntity(format!("unknown hold {hid}")));
            }
        }

        for leg in &tx.legs {
            let asset = self.asset(leg.asset_id())?.clone();
            Self::check_amount(leg.amount())?;
            for pid in leg_parties(leg) {
                self.participant(&pid)?;
            }
            match leg {
                Leg::Mint { to, .. } => {
                    if !tx.authorized_by.contains(&asset.issuer) {
                        return Err(LedgerError::NotEligible(format!(
                            "only {} may mint {}",
                            asset.issuer,
                            asset.id()
                        )));
                    }
                    if !self.can_hold(&asset.id(), to)? {
                        return Err(LedgerError::NotEligible(format!(
                            "{to} may not hold {}",
                            asset.id()
                        )));
                    }
                }
                Leg::Burn { holder, .. } => {
                    if !tx.authorized_by.contains(holder) {
                        return Err(LedgerError::NotEligible(format!(
                            "{holder} did not authorise burning {}",
                            asset.id()
                        )));
                    }
                }
                Leg::Transfer { frm, to, .. } => {
                    if !tx.authorized_by.contains(frm) {
                        return Err(LedgerError::NotEligible(format!(
                            "{frm} did not authorise sending {}",
                            asset.id()
                        )));
                    }
                    if frm == to {
                        return Err(LedgerError::General(
                            "a transfer needs two different parties".to_string(),
                        ));
                    }
                    if !self.can_hold(&asset.id(), to)? {
                        return Err(LedgerError::NotEligible(format!(
                            "{to} may not hold {}",
                            asset.id()
                        )));
                    }
                }
            }
        }

        if let Some(mut compliance) = self.compliance.take() {
            let res = compliance.check(tx, self);
            self.compliance = Some(compliance);
            res?;
        }

        self.apply(tx, true)
    }

    pub fn execute(&mut self, mut tx: Transaction) -> Result<LogEntry, LedgerError> {
        if tx.id.is_empty() {
            self.tx_counter += 1;
            tx.id = format!("TX{:05}", self.tx_counter);
        }
        self.validate(&tx)?;
        self.apply(&tx, false)?;
        Ok(self.append_log(&tx))
    }

    fn apply(&mut self, tx: &Transaction, dry_run: bool) -> Result<(), LedgerError> {
        let mut delta: BTreeMap<(String, String), i128> = BTreeMap::new();
        let mut supply_delta: BTreeMap<String, i128> = BTreeMap::new();

        for leg in &tx.legs {
            match leg {
                Leg::Mint { asset, to, amount } => {
                    *delta.entry((asset.clone(), to.clone())).or_insert(0) += *amount;
                    *supply_delta.entry(asset.clone()).or_insert(0) += *amount;
                }
                Leg::Burn {
                    asset,
                    holder,
                    amount,
                } => {
                    *delta.entry((asset.clone(), holder.clone())).or_insert(0) -= *amount;
                    *supply_delta.entry(asset.clone()).or_insert(0) -= *amount;
                }
                Leg::Transfer {
                    asset,
                    frm,
                    to,
                    amount,
                } => {
                    *delta.entry((asset.clone(), frm.clone())).or_insert(0) -= *amount;
                    *delta.entry((asset.clone(), to.clone())).or_insert(0) += *amount;
                }
            }
        }

        for ((asset_id, holder), &change) in &delta {
            if change >= 0 {
                continue;
            }
            let bal = self.balance(asset_id, holder);
            let after = bal + change;
            let locked = self.held(asset_id, holder, &tx.consume_holds);
            if after < locked {
                return Err(LedgerError::InsufficientFunds(format!(
                    "{holder} would need {} of {asset_id} but has {} available",
                    self.fmt(asset_id, -change)?,
                    self.fmt(asset_id, bal - locked)?
                )));
            }
        }

        if dry_run {
            return Ok(());
        }

        for (key, change) in delta {
            let new_bal = self.balances.get(&key).copied().unwrap_or(0) + change;
            if new_bal != 0 {
                self.balances.insert(key, new_bal);
            } else {
                self.balances.remove(&key);
            }
        }
        for (asset_id, change) in supply_delta {
            *self.supply.entry(asset_id).or_insert(0) += change;
        }
        for hid in &tx.consume_holds {
            self.holds.remove(hid);
        }
        Ok(())
    }

    fn check_amount(amount: i128) -> Result<(), LedgerError> {
        if amount <= 0 {
            return Err(LedgerError::General(format!(
                "amounts are positive integers in minor units, got {amount}"
            )));
        }
        Ok(())
    }

    // -------------------------------------------------------------------- log

    fn append_log(&mut self, tx: &Transaction) -> LogEntry {
        let prev_hash = self
            .log
            .last()
            .map(|e| e.hash.clone())
            .unwrap_or_else(|| GENESIS_HASH.to_string());
        let mut parties = BTreeSet::new();
        for leg in &tx.legs {
            parties.extend(leg_parties(leg));
        }
        let mut entry = LogEntry {
            seq: self.log.len(),
            timestamp: self.clock.now().to_rfc3339(),
            tx_id: tx.id.clone(),
            kind: tx.kind.clone(),
            memo: tx.memo.clone(),
            legs: tx.legs.clone(),
            parties: parties.into_iter().collect(),
            prev_hash,
            hash: String::new(),
        };
        entry.hash = entry.compute_hash();
        self.log.push(entry.clone());
        entry
    }

    /// Recompute the hash chain. Any edit to a past entry breaks it.
    pub fn verify_log(&self) -> bool {
        let mut prev = GENESIS_HASH.to_string();
        for entry in &self.log {
            if entry.prev_hash != prev {
                return false;
            }
            if entry.compute_hash() != entry.hash {
                return false;
            }
            prev = entry.hash.clone();
        }
        true
    }

    // ------------------------------------------------------------------ views

    pub fn view_for(&self, pid: &str) -> Result<Vec<ViewEntry>, LedgerError> {
        let me = self.participant(pid)?;
        let own_currency = self
            .central_banks
            .iter()
            .find_map(|(c, cb)| if cb == pid { Some(c.as_str()) } else { None });
        let mut visible = Vec::new();
        for entry in &self.log {
            let mut legs = Vec::with_capacity(entry.legs.len());
            let mut any_visible = false;
            for leg in &entry.legs {
                let parties = leg_parties(leg);
                let asset = self.asset(leg.asset_id())?;
                if parties.contains(pid)
                    || asset.issuer == pid
                    || (me.role == Role::CentralBank && own_currency == Some(asset.currency.as_str()))
                {
                    legs.push(ViewLeg::Visible(leg.clone()));
                    any_visible = true;
                } else {
                    legs.push(ViewLeg::Redacted {
                        kind: "redacted".to_string(),
                    });
                }
            }
            if any_visible {
                visible.push(ViewEntry {
                    seq: entry.seq,
                    tx_id: entry.tx_id.clone(),
                    kind: entry.kind.clone(),
                    legs,
                });
            }
        }
        Ok(visible)
    }

    // ------------------------------------------------------------- reporting

    pub fn holdings(&self, pid: &str) -> BTreeMap<String, i128> {
        self.balances
            .iter()
            .filter_map(|((a, h), &v)| {
                if h == pid {
                    Some((a.clone(), v))
                } else {
                    None
                }
            })
            .collect()
    }

    pub fn balance_sheet(&self, bank_id: &str) -> BalanceSheet {
        let mut reserves = BTreeMap::new();
        for ((a, h), &v) in &self.balances {
            if h == bank_id {
                if let Some(asset) = self.assets.get(a) {
                    if asset.kind == AssetKind::Reserve {
                        reserves.insert(asset.currency.clone(), v);
                    }
                }
            }
        }
        let mut deposits_owed = BTreeMap::new();
        for asset in self.assets.values() {
            if asset.kind == AssetKind::Deposit && asset.issuer == bank_id {
                let sup = self.supply.get(&asset.id()).copied().unwrap_or(0);
                deposits_owed.insert(asset.currency.clone(), sup);
            }
        }
        BalanceSheet {
            reserves,
            deposits_owed,
        }
    }

    /// Money is conserved: each token's supply equals the sum of its balances,
    /// and nobody's balance is negative.
    pub fn check_invariants(&self) -> Result<(), LedgerError> {
        let mut totals: BTreeMap<String, i128> =
            self.assets.keys().map(|a| (a.clone(), 0)).collect();
        for ((asset_id, holder), &value) in &self.balances {
            if value < 0 {
                return Err(LedgerError::General(format!(
                    "negative balance {holder} {asset_id}"
                )));
            }
            *totals.entry(asset_id.clone()).or_insert(0) += value;
        }
        for (asset_id, total) in totals {
            let sup = self.supply.get(&asset_id).copied().unwrap_or(0);
            if total != sup {
                return Err(LedgerError::General(format!(
                    "{asset_id}: supply {sup} != balances {total}"
                )));
            }
        }
        for hold in self.holds.values() {
            if self.balance(&hold.asset, &hold.holder) < self.held(&hold.asset, &hold.holder, &[]) {
                return Err(LedgerError::General(format!(
                    "holds exceed balance for {}",
                    hold.holder
                )));
            }
        }
        Ok(())
    }
}
