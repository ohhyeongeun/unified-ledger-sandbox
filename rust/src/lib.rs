//! Unified Ledger Sandbox (Rust).
//!
//! An unofficial, educational simulation inspired by the public description of
//! Project Agorá. All currencies, banks and firms are fictional.

pub mod compliance;
pub mod contracts;
pub mod crossborder;
pub mod decimal;
pub mod demo;
pub mod errors;
pub mod ledger;
pub mod legacy;
pub mod model;
pub mod world;

pub use compliance::{Compliance, ComplianceRule, KycRule, LargeValueRule, SanctionsRule};
pub use contracts::{ConditionalPayment, ConditionalTerms, EventBoard, State};
pub use crossborder::{
    convert, plan_cross_border_payment, plan_pvp, CrossBorderParams, PaymentPlan, Quote, QuoteBook,
};
pub use errors::LedgerError;
pub use ledger::{
    leg_parties, BalanceSheet, Hold, Leg, LogEntry, SimClock, Transaction, UnifiedLedger,
    ViewEntry, ViewLeg, GENESIS_HASH,
};
pub use legacy::{run_sequentially, LegacyResult};
pub use model::{Asset, AssetKind, Currency, Participant, Role};
