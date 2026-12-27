use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::decimal::Decimal;
use crate::errors::LedgerError;
use crate::ledger::{Leg, Transaction, UnifiedLedger};

/// A correspondent bank's offer: 1 unit of `sell` buys `rate` units of `buy`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Quote {
    pub correspondent: String,
    pub sell: String,
    pub buy: String,
    pub rate: Decimal,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct QuoteBook {
    pub quotes: Vec<Quote>,
}

impl QuoteBook {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(
        &mut self,
        correspondent: impl Into<String>,
        sell: impl Into<String>,
        buy: impl Into<String>,
        rate: &str,
    ) -> Result<Quote, LedgerError> {
        let correspondent = correspondent.into();
        let sell = sell.into();
        let buy = buy.into();
        let rate = Decimal::from_str(rate)
            .map_err(|e| LedgerError::InvalidValue(format!("invalid rate '{rate}': {e}")))?;
        if rate <= Decimal::ZERO {
            return Err(LedgerError::InvalidValue(
                "rates must be positive".to_string(),
            ));
        }
        self.quotes.retain(|q| {
            !(q.correspondent == correspondent && q.sell == sell && q.buy == buy)
        });
        let quote = Quote {
            correspondent,
            sell,
            buy,
            rate,
        };
        self.quotes.push(quote.clone());
        Ok(quote)
    }

    pub fn best(&self, sell: &str, buy: &str) -> Option<Quote> {
        self.quotes
            .iter()
            .filter(|q| q.sell == sell && q.buy == buy)
            .max_by(|a, b| a.rate.cmp(&b.rate))
            .cloned()
    }

    /// Find the shortest chain of quotes from `sell` to `buy`.
    pub fn route(
        &self,
        sell: &str,
        buy: &str,
        max_hops: usize,
    ) -> Result<Vec<Quote>, LedgerError> {
        if sell == buy {
            return Ok(Vec::new());
        }
        let mut queue: VecDeque<(String, Vec<Quote>)> = VecDeque::new();
        queue.push_back((sell.to_string(), Vec::new()));
        let mut seen: BTreeSet<String> = BTreeSet::new();
        seen.insert(sell.to_string());

        let mut sorted_quotes = self.quotes.clone();
        sorted_quotes.sort_by(|a, b| b.rate.cmp(&a.rate));

        while let Some((currency, path)) = queue.pop_front() {
            if path.len() >= max_hops {
                continue;
            }
            for quote in &sorted_quotes {
                if quote.sell != currency || seen.contains(&quote.buy) {
                    continue;
                }
                let best = self
                    .best(&quote.sell, &quote.buy)
                    .expect("quote exists in book");
                let mut step = path.clone();
                step.push(best);
                if quote.buy == buy {
                    return Ok(step);
                }
                seen.insert(quote.buy.clone());
                queue.push_back((quote.buy.clone(), step));
            }
        }
        Err(LedgerError::RouteNotFound(format!(
            "no route from {sell} to {buy} within {max_hops} hops"
        )))
    }
}

/// Convert minor units of `quote.sell` into minor units of `quote.buy`,
/// rounding down so the correspondent never pays out more than it quoted.
pub fn convert(
    ledger: &UnifiedLedger,
    amount: i128,
    quote: &Quote,
) -> Result<i128, LedgerError> {
    let src = ledger
        .currencies
        .get(&quote.sell)
        .ok_or_else(|| LedgerError::UnknownEntity(format!("unknown currency {}", quote.sell)))?;
    let dst = ledger
        .currencies
        .get(&quote.buy)
        .ok_or_else(|| LedgerError::UnknownEntity(format!("unknown currency {}", quote.buy)))?;
    let out = quote
        .rate
        .convert_minor_round_down(amount, src.minor_units, dst.minor_units)
        .map_err(LedgerError::General)?;
    if out <= 0 {
        return Err(LedgerError::General(
            "amount too small to convert".to_string(),
        ));
    }
    Ok(out)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaymentPlan {
    pub transaction: Transaction,
    pub route: Vec<Quote>,
    pub sent: i128,
    pub received: i128,
    pub send_currency: String,
    pub receive_currency: String,
}

impl PaymentPlan {
    pub fn describe(&self, ledger: &UnifiedLedger) -> Vec<String> {
        let mut lines = Vec::with_capacity(self.transaction.legs.len());
        for leg in &self.transaction.legs {
            let amount = ledger
                .fmt(leg.asset_id(), leg.amount())
                .unwrap_or_else(|_| leg.amount().to_string());
            match leg {
                Leg::Burn { asset, holder, .. } => {
                    lines.push(format!("burn     {amount:>22}  {asset} held by {holder}"));
                }
                Leg::Mint { asset, to, .. } => {
                    lines.push(format!("mint     {amount:>22}  {asset} to {to}"));
                }
                Leg::Transfer { asset, frm, to, .. } => {
                    lines.push(format!("transfer {amount:>22}  {asset} {frm} -> {to}"));
                }
            }
        }
        lines
    }
}

#[derive(Debug, Clone)]
pub struct CrossBorderParams {
    pub payer: String,
    pub payer_bank: String,
    pub payee: String,
    pub payee_bank: String,
    pub amount: i128,
    pub send_currency: String,
    pub receive_currency: String,
    pub memo: String,
    pub metadata: BTreeMap<String, String>,
    pub consume_holds: Vec<String>,
    pub max_hops: usize,
}

impl CrossBorderParams {
    pub fn new(
        payer: impl Into<String>,
        payer_bank: impl Into<String>,
        payee: impl Into<String>,
        payee_bank: impl Into<String>,
        amount: i128,
        send_currency: impl Into<String>,
        receive_currency: impl Into<String>,
    ) -> Self {
        Self {
            payer: payer.into(),
            payer_bank: payer_bank.into(),
            payee: payee.into(),
            payee_bank: payee_bank.into(),
            amount,
            send_currency: send_currency.into(),
            receive_currency: receive_currency.into(),
            memo: String::new(),
            metadata: BTreeMap::new(),
            consume_holds: Vec::new(),
            max_hops: 2,
        }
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

    pub fn with_max_hops(mut self, max_hops: usize) -> Self {
        self.max_hops = max_hops;
        self
    }
}

pub fn plan_cross_border_payment(
    ledger: &UnifiedLedger,
    quotes: &QuoteBook,
    params: CrossBorderParams,
) -> Result<PaymentPlan, LedgerError> {
    let route = quotes.route(
        &params.send_currency,
        &params.receive_currency,
        params.max_hops,
    )?;
    let mut legs = vec![Leg::Burn {
        asset: ledger.deposit_asset(&params.payer_bank, &params.send_currency)?,
        holder: params.payer.clone(),
        amount: params.amount,
    }];
    let mut signers = BTreeSet::new();
    signers.insert(params.payer.clone());
    signers.insert(params.payer_bank.clone());

    let mut holder = params.payer_bank.clone();
    let mut currency = params.send_currency.clone();
    let mut value = params.amount;

    for quote in &route {
        if holder != quote.correspondent {
            legs.push(Leg::Transfer {
                asset: ledger.reserve_asset(&currency)?,
                frm: holder.clone(),
                to: quote.correspondent.clone(),
                amount: value,
            });
        }
        holder = quote.correspondent.clone();
        signers.insert(holder.clone());
        value = convert(ledger, value, quote)?;
        currency = quote.buy.clone();
    }
    if holder != params.payee_bank {
        legs.push(Leg::Transfer {
            asset: ledger.reserve_asset(&currency)?,
            frm: holder,
            to: params.payee_bank.clone(),
            amount: value,
        });
    }
    legs.push(Leg::Mint {
        asset: ledger.deposit_asset(&params.payee_bank, &params.receive_currency)?,
        to: params.payee.clone(),
        amount: value,
    });
    signers.insert(params.payee_bank.clone());

    let kind = if route.is_empty() {
        "domestic_payment"
    } else {
        "cross_border_payment"
    };
    let tx = Transaction::new(legs, signers)
        .with_kind(kind)
        .with_memo(params.memo)
        .with_metadata(params.metadata)
        .with_consume_holds(params.consume_holds);

    Ok(PaymentPlan {
        transaction: tx,
        route,
        sent: params.amount,
        received: value,
        send_currency: params.send_currency,
        receive_currency: params.receive_currency,
    })
}

/// Payment versus payment: bank A pays reserves in one currency and bank B
/// pays reserves in another, at the same instant.
pub fn plan_pvp(
    ledger: &UnifiedLedger,
    bank_a: &str,
    currency_a: &str,
    amount_a: i128,
    bank_b: &str,
    currency_b: &str,
    amount_b: i128,
    memo: impl Into<String>,
) -> Result<Transaction, LedgerError> {
    let mut signers = BTreeSet::new();
    signers.insert(bank_a.to_string());
    signers.insert(bank_b.to_string());
    Ok(Transaction::new(
        vec![
            Leg::Transfer {
                asset: ledger.reserve_asset(currency_a)?,
                frm: bank_a.to_string(),
                to: bank_b.to_string(),
                amount: amount_a,
            },
            Leg::Transfer {
                asset: ledger.reserve_asset(currency_b)?,
                frm: bank_b.to_string(),
                to: bank_a.to_string(),
                amount: amount_b,
            },
        ],
        signers,
    )
    .with_kind("pvp_fx")
    .with_memo(memo))
}
