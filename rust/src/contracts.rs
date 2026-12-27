use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::crossborder::{plan_cross_border_payment, CrossBorderParams, PaymentPlan, QuoteBook};
use crate::errors::LedgerError;
use crate::ledger::UnifiedLedger;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventRecord {
    pub by: String,
    pub at: DateTime<Utc>,
}

/// Where confirmers record that something happened.
#[derive(Debug, Clone, Default)]
pub struct EventBoard {
    pub events: BTreeMap<String, EventRecord>,
}

impl EventBoard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn confirm(&mut self, event: impl Into<String>, by: impl Into<String>, at: DateTime<Utc>) {
        self.events.insert(
            event.into(),
            EventRecord {
                by: by.into(),
                at,
            },
        );
    }

    pub fn confirmed_by(&self, event: &str) -> Option<&str> {
        self.events.get(event).map(|r| r.by.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Locked,
    Settled,
    Refunded,
}

impl State {
    pub fn as_str(&self) -> &'static str {
        match self {
            State::Locked => "locked",
            State::Settled => "settled",
            State::Refunded => "refunded",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ConditionalTerms {
    pub payer: String,
    pub payer_bank: String,
    pub payee: String,
    pub payee_bank: String,
    pub amount: i128,
    pub send_currency: String,
    pub receive_currency: String,
    pub event: String,
    pub confirmer: String,
    pub deadline: DateTime<Utc>,
    pub memo: String,
    pub metadata: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct ConditionalPayment {
    pub terms: ConditionalTerms,
    pub state: State,
    pub hold_id: String,
    pub settled_tx: String,
}

impl ConditionalPayment {
    pub fn open(
        ledger: &mut UnifiedLedger,
        quotes: &QuoteBook,
        terms: ConditionalTerms,
    ) -> Result<Self, LedgerError> {
        let mut contract = Self {
            terms,
            state: State::Locked,
            hold_id: String::new(),
            settled_tx: String::new(),
        };
        let plan = contract.plan(ledger, quotes, Vec::new())?;
        ledger.validate(&plan.transaction)?;
        let dep_asset = ledger.deposit_asset(&contract.terms.payer_bank, &contract.terms.send_currency)?;
        let hold = ledger.place_hold(
            &dep_asset,
            &contract.terms.payer,
            contract.terms.amount,
            format!("conditional payment on '{}'", contract.terms.event),
        )?;
        contract.hold_id = hold.id;
        Ok(contract)
    }

    fn plan(
        &self,
        ledger: &UnifiedLedger,
        quotes: &QuoteBook,
        consume: Vec<String>,
    ) -> Result<PaymentPlan, LedgerError> {
        let mut meta = self.terms.metadata.clone();
        meta.insert("condition".to_string(), self.terms.event.clone());
        let params = CrossBorderParams::new(
            &self.terms.payer,
            &self.terms.payer_bank,
            &self.terms.payee,
            &self.terms.payee_bank,
            self.terms.amount,
            &self.terms.send_currency,
            &self.terms.receive_currency,
        )
        .with_memo(&self.terms.memo)
        .with_metadata(meta)
        .with_consume_holds(consume);
        plan_cross_border_payment(ledger, quotes, params)
    }

    /// Run the contract's rules once. Anyone may call this; the rules decide what happens.
    pub fn poke(
        &mut self,
        ledger: &mut UnifiedLedger,
        quotes: &QuoteBook,
        events: &EventBoard,
    ) -> Result<State, LedgerError> {
        if self.state != State::Locked {
            return Ok(self.state);
        }
        let now = ledger.clock.now();
        if events.confirmed_by(&self.terms.event) == Some(self.terms.confirmer.as_str()) {
            let plan = self.plan(ledger, quotes, vec![self.hold_id.clone()])?;
            let entry = ledger.execute(plan.transaction)?;
            self.settled_tx = entry.tx_id;
            self.state = State::Settled;
        } else if now >= self.terms.deadline {
            ledger.release_hold(&self.hold_id)?;
            self.state = State::Refunded;
        }
        Ok(self.state)
    }

    pub fn cancel(
        &mut self,
        ledger: &mut UnifiedLedger,
        by: &str,
    ) -> Result<State, LedgerError> {
        if self.state != State::Locked {
            return Err(LedgerError::ContractError(
                "only a locked payment can be cancelled".to_string(),
            ));
        }
        if by != self.terms.payee {
            return Err(LedgerError::ContractError(
                "only the payee may let the payer off early".to_string(),
            ));
        }
        ledger.release_hold(&self.hold_id)?;
        self.state = State::REFUNDED_STATE();
        Ok(self.state)
    }
}

impl State {
    #[allow(non_snake_case)]
    const fn REFUNDED_STATE() -> Self {
        State::Refunded
    }
}
