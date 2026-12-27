use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::ledger::{Leg, Transaction, UnifiedLedger};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LegacyResult {
    pub completed_steps: usize,
    pub total_steps: usize,
    pub failed_reason: String,
    pub elapsed_hours: f64,
    pub stuck: Vec<Leg>,
}

impl LegacyResult {
    pub fn ok(&self) -> bool {
        self.failed_reason.is_empty()
    }
}

/// A simplified model of today's correspondent banking, for comparison.
///
/// The same legs as an atomic payment are settled one by one, each as its own
/// step, with time passing in between. If a later step fails, earlier steps
/// have already happened and funds are stranded part-way.
pub fn run_sequentially(
    ledger: &mut UnifiedLedger,
    tx: &Transaction,
    hours_per_step: f64,
) -> LegacyResult {
    let mut result = LegacyResult {
        completed_steps: 0,
        total_steps: tx.legs.len(),
        failed_reason: String::new(),
        elapsed_hours: 0.0,
        stuck: Vec::new(),
    };
    for (i, leg) in tx.legs.iter().enumerate() {
        let signer = match leg {
            Leg::Mint { asset, .. } => ledger
                .asset(asset)
                .map(|a| a.issuer.clone())
                .unwrap_or_default(),
            Leg::Burn { holder, .. } => holder.clone(),
            Leg::Transfer { frm, .. } => frm.clone(),
        };
        let mut signers = BTreeSet::new();
        signers.insert(signer);
        let step = Transaction::new(vec![leg.clone()], signers)
            .with_kind(format!("legacy_step_{}", i + 1))
            .with_memo(&tx.memo)
            .with_metadata(tx.metadata.clone());

        ledger.clock.advance_hours(hours_per_step);
        result.elapsed_hours += hours_per_step;

        if let Err(exc) = ledger.execute(step) {
            result.failed_reason = format!("step {} failed: {exc}", i + 1);
            result.stuck = tx.legs[..i].to_vec();
            return result;
        }
        result.completed_steps += 1;
    }
    result
}
