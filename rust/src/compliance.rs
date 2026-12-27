use std::collections::{BTreeMap, BTreeSet};

use crate::errors::LedgerError;
use crate::ledger::{leg_parties, Leg, Transaction, UnifiedLedger};
use crate::model::Role;

/// Every customer in a transaction must have been verified by its bank.
#[derive(Debug, Clone, Default)]
pub struct KycRule {
    pub verified: BTreeSet<String>,
}

impl KycRule {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn verify(&mut self, customer_id: impl Into<String>) {
        self.verified.insert(customer_id.into());
    }

    pub fn check(&self, tx: &Transaction, ledger: &UnifiedLedger) -> Vec<String> {
        let mut problems = BTreeSet::new();
        for leg in &tx.legs {
            for pid in leg_parties(leg) {
                if let Ok(p) = ledger.participant(&pid) {
                    if p.role == Role::Customer && !self.verified.contains(&pid) {
                        problems.insert(format!("{pid} has not passed KYC"));
                    }
                }
            }
        }
        problems.into_iter().collect()
    }
}

/// No party may be on the (fictional) sanctions list.
#[derive(Debug, Clone, Default)]
pub struct SanctionsRule {
    pub listed: BTreeSet<String>,
}

impl SanctionsRule {
    pub fn new<I, S>(listed: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            listed: listed.into_iter().map(Into::into).collect(),
        }
    }

    pub fn check(&self, tx: &Transaction, _ledger: &UnifiedLedger) -> Vec<String> {
        let mut parties = BTreeSet::new();
        for leg in &tx.legs {
            parties.extend(leg_parties(leg));
        }
        parties
            .intersection(&self.listed)
            .map(|pid| format!("{pid} is on the sanctions list"))
            .collect()
    }
}

/// Payments at or above a threshold must state their purpose.
///
/// Only customer payments count: money leaving someone (transfers and burns)
/// in a transaction that involves a customer.
#[derive(Debug, Clone, Default)]
pub struct LargeValueRule {
    pub thresholds: BTreeMap<String, i128>,
}

impl LargeValueRule {
    pub fn new(thresholds: BTreeMap<String, i128>) -> Self {
        Self { thresholds }
    }

    pub fn check(&self, tx: &Transaction, ledger: &UnifiedLedger) -> Vec<String> {
        let mut problems = Vec::new();
        if tx
            .metadata
            .get("purpose")
            .is_some_and(|v| !v.is_empty())
        {
            return problems;
        }
        let mut parties = BTreeSet::new();
        for leg in &tx.legs {
            parties.extend(leg_parties(leg));
        }
        let involves_customer = parties
            .iter()
            .any(|p| ledger.participant(p).is_ok_and(|part| part.role == Role::Customer));
        if !involves_customer {
            return problems;
        }
        for leg in &tx.legs {
            let (asset_id, amount) = match leg {
                Leg::Transfer { asset, amount, .. } | Leg::Burn { asset, amount, .. } => {
                    (asset, *amount)
                }
                Leg::Mint { .. } => continue,
            };
            if let Ok(asset) = ledger.asset(asset_id) {
                if let Some(&limit) = self.thresholds.get(&asset.currency) {
                    if amount >= limit {
                        let formatted_amt = ledger
                            .fmt(asset_id, amount)
                            .unwrap_or_else(|_| amount.to_string());
                        let formatted_lim = ledger
                            .currencies
                            .get(&asset.currency)
                            .map(|c| c.format(limit))
                            .unwrap_or_else(|| limit.to_string());
                        problems.push(format!(
                            "{formatted_amt} needs a stated purpose (threshold {formatted_lim})"
                        ));
                    }
                }
            }
        }
        problems
    }
}

#[derive(Debug, Clone)]
pub enum ComplianceRule {
    Kyc(KycRule),
    Sanctions(SanctionsRule),
    LargeValue(LargeValueRule),
}

impl ComplianceRule {
    pub fn name(&self) -> &'static str {
        match self {
            ComplianceRule::Kyc(_) => "kyc",
            ComplianceRule::Sanctions(_) => "sanctions",
            ComplianceRule::LargeValue(_) => "large_value",
        }
    }

    pub fn check(&self, tx: &Transaction, ledger: &UnifiedLedger) -> Vec<String> {
        match self {
            ComplianceRule::Kyc(r) => r.check(tx, ledger),
            ComplianceRule::Sanctions(r) => r.check(tx, ledger),
            ComplianceRule::LargeValue(r) => r.check(tx, ledger),
        }
    }
}

/// Runs every rule and rejects the transaction if any rule objects.
#[derive(Debug, Clone, Default)]
pub struct Compliance {
    pub rules: Vec<ComplianceRule>,
    pub screened: usize,
}

impl Compliance {
    pub fn new(rules: Vec<ComplianceRule>) -> Self {
        Self { rules, screened: 0 }
    }

    pub fn add(&mut self, rule: ComplianceRule) {
        self.rules.push(rule);
    }

    pub fn kyc_mut(&mut self) -> Option<&mut KycRule> {
        self.rules.iter_mut().find_map(|r| match r {
            ComplianceRule::Kyc(k) => Some(k),
            _ => None,
        })
    }

    pub fn sanctions_mut(&mut self) -> Option<&mut SanctionsRule> {
        self.rules.iter_mut().find_map(|r| match r {
            ComplianceRule::Sanctions(s) => Some(s),
            _ => None,
        })
    }

    pub fn check(&mut self, tx: &Transaction, ledger: &UnifiedLedger) -> Result<(), LedgerError> {
        self.screened += 1;
        let mut problems = Vec::new();
        for rule in &self.rules {
            for p in rule.check(tx, ledger) {
                problems.push(format!("[{}] {p}", rule.name()));
            }
        }
        if !problems.is_empty() {
            return Err(LedgerError::ComplianceViolation(problems));
        }
        Ok(())
    }
}
