use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;

use crate::decimal::Decimal;
use crate::errors::LedgerError;

use serde::{Deserialize, Serialize};

/// Format an integer with comma thousands separators.
pub fn format_with_commas(n: u128) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len + len / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (len - i) % 3 == 0 {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

/// A fictional currency. Codes are four letters on purpose, so they can
/// never be mistaken for a real three-letter ISO 4217 code.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Currency {
    pub code: String,
    pub name: String,
    pub jurisdiction: String,
    pub minor_units: u32,
}

impl Currency {
    pub fn new(
        code: impl Into<String>,
        name: impl Into<String>,
        jurisdiction: impl Into<String>,
        minor_units: u32,
    ) -> Result<Self, LedgerError> {
        let code = code.into();
        if code.len() != 4 || !code.chars().all(|c| c.is_ascii_uppercase()) {
            return Err(LedgerError::InvalidValue(
                "sandbox currency codes are four upper-case letters".to_string(),
            ));
        }
        Ok(Self {
            code,
            name: name.into(),
            jurisdiction: jurisdiction.into(),
            minor_units,
        })
    }

    pub fn format(&self, minor: i128) -> String {
        let sign = if minor < 0 { "-" } else { "" };
        let abs = minor.unsigned_abs();
        if self.minor_units == 0 {
            return format!("{}{} {}", sign, format_with_commas(abs), self.code);
        }
        let scale = 10u128.pow(self.minor_units);
        let whole = abs / scale;
        let frac = abs % scale;
        format!(
            "{}{}.{:0width$} {}",
            sign,
            format_with_commas(whole),
            frac,
            self.code,
            width = self.minor_units as usize
        )
    }

    /// Convert a human amount string such as `"1250"` or `"1250.50"` to minor units.
    pub fn to_minor(&self, major: &str) -> Result<i128, LedgerError> {
        let dec = Decimal::from_str(major.trim())
            .map_err(|e| LedgerError::InvalidValue(format!("invalid amount '{major}': {e}")))?;
        dec.to_minor_exact(self.minor_units).map_err(|_| {
            LedgerError::InvalidValue(format!(
                "{major} has more decimals than {} allows",
                self.code
            ))
        })
    }

    /// Convert a whole major integer amount to minor units.
    pub fn to_minor_i64(&self, major: i64) -> i128 {
        (major as i128) * 10i128.pow(self.minor_units)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    CentralBank,
    CommercialBank,
    Customer,
}

/// Anyone with an address on the ledger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Participant {
    pub id: String,
    pub name: String,
    pub role: Role,
    pub jurisdiction: String,
    pub reserve_access: BTreeSet<String>,
    pub banks: BTreeSet<String>,
}

impl Participant {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        role: Role,
        jurisdiction: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            role,
            jurisdiction: jurisdiction.into(),
            reserve_access: BTreeSet::new(),
            banks: BTreeSet::new(),
        }
    }

    pub fn with_reserve_access<I, S>(mut self, codes: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.reserve_access = codes.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_banks<I, S>(mut self, banks: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.banks = banks.into_iter().map(Into::into).collect();
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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

/// A token type on the unified ledger: what it is and who owes it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Asset {
    pub kind: AssetKind,
    pub currency: String,
    pub issuer: String,
}

impl Asset {
    pub fn new(kind: AssetKind, currency: impl Into<String>, issuer: impl Into<String>) -> Self {
        Self {
            kind,
            currency: currency.into(),
            issuer: issuer.into(),
        }
    }

    pub fn id(&self) -> String {
        format!("{}.{}@{}", self.currency, self.kind.as_str(), self.issuer)
    }
}

impl fmt::Display for Asset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.id())
    }
}
