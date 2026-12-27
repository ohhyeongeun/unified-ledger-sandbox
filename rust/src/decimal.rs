use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Exact base-10 fixed-point decimal (`mantissa * 10^-scale`), supporting
/// lossless FX rate arithmetic and exact minor-unit conversion without floats.
#[derive(Debug, Clone, Copy)]
pub struct Decimal {
    pub mantissa: i128,
    pub scale: u32,
}

impl Decimal {
    pub const ZERO: Self = Self {
        mantissa: 0,
        scale: 0,
    };

    pub fn new(mantissa: i128, scale: u32) -> Self {
        Self { mantissa, scale }
    }

    pub fn from_i128(v: i128) -> Self {
        Self {
            mantissa: v,
            scale: 0,
        }
    }

    pub fn is_positive(&self) -> bool {
        self.mantissa > 0
    }

    /// Normalize to a common scale for exact comparison.
    fn align(a: Self, b: Self) -> (i128, i128) {
        if a.scale == b.scale {
            (a.mantissa, b.mantissa)
        } else if a.scale < b.scale {
            let diff = b.scale - a.scale;
            (a.mantissa * 10i128.pow(diff), b.mantissa)
        } else {
            let diff = a.scale - b.scale;
            (a.mantissa, b.mantissa * 10i128.pow(diff))
        }
    }

    /// Convert to integer minor units for `minor_units` decimal places.
    /// Fails if the value has non-zero fractional digits beyond `minor_units`.
    pub fn to_minor_exact(&self, minor_units: u32) -> Result<i128, String> {
        if self.scale <= minor_units {
            let factor = 10i128.pow(minor_units - self.scale);
            self.mantissa
                .checked_mul(factor)
                .ok_or_else(|| "decimal overflow".to_string())
        } else {
            let div = 10i128.pow(self.scale - minor_units);
            if self.mantissa % div != 0 {
                return Err(format!("{self} has more decimals than {minor_units} allows"));
            }
            Ok(self.mantissa / div)
        }
    }

    /// Multiply integer `amount` (in `src_minor` minor units) by `self` (rate)
    /// and convert to `dst_minor` minor units, truncating toward zero (ROUND_DOWN
    /// for positive values).
    pub fn convert_minor_round_down(
        &self,
        amount: i128,
        src_minor: u32,
        dst_minor: u32,
    ) -> Result<i128, String> {
        // Exact value = amount * self.mantissa * 10^(dst_minor - src_minor - self.scale)
        let num = amount
            .checked_mul(self.mantissa)
            .ok_or_else(|| "conversion overflow".to_string())?;
        let shift = (dst_minor as i32) - (src_minor as i32) - (self.scale as i32);
        if shift >= 0 {
            num.checked_mul(10i128.pow(shift as u32))
                .ok_or_else(|| "conversion overflow".to_string())
        } else {
            let denom = 10i128.pow((-shift) as u32);
            Ok(num / denom)
        }
    }
}

impl PartialEq for Decimal {
    fn eq(&self, other: &Self) -> bool {
        let (a, b) = Self::align(*self, *other);
        a == b
    }
}

impl Eq for Decimal {}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Decimal {
    fn cmp(&self, other: &Self) -> Ordering {
        let (a, b) = Self::align(*self, *other);
        a.cmp(&b)
    }
}

impl FromStr for Decimal {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let s = s.trim();
        if s.is_empty() {
            return Err("empty decimal string".to_string());
        }
        let (neg, rest) = if let Some(r) = s.strip_prefix('-') {
            (true, r)
        } else if let Some(r) = s.strip_prefix('+') {
            (false, r)
        } else {
            (false, s)
        };
        let mut parts = rest.split('.');
        let int_part = parts.next().unwrap_or("");
        let frac_part = parts.next();
        if parts.next().is_some() {
            return Err(format!("invalid decimal '{s}'"));
        }
        let frac = frac_part.unwrap_or("");
        if int_part.is_empty() && frac.is_empty() {
            return Err(format!("invalid decimal '{s}'"));
        }
        if !int_part.bytes().all(|b| b.is_ascii_digit())
            || !frac.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(format!("invalid decimal '{s}'"));
        }
        let combined = format!("{int_part}{frac}");
        let mut mantissa: i128 = combined
            .parse()
            .map_err(|_| format!("decimal overflow '{s}'"))?;
        if neg {
            mantissa = -mantissa;
        }
        Ok(Self {
            mantissa,
            scale: frac.len() as u32,
        })
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.scale == 0 {
            return write!(f, "{}", self.mantissa);
        }
        let sign = if self.mantissa < 0 { "-" } else { "" };
        let abs = self.mantissa.unsigned_abs();
        let divisor = 10u128.pow(self.scale);
        let whole = abs / divisor;
        let frac = abs % divisor;
        write!(
            f,
            "{sign}{whole}.{frac:0width$}",
            width = self.scale as usize
        )
    }
}

impl Serialize for Decimal {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Decimal {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Decimal::from_str(&s).map_err(serde::de::Error::custom)
    }
}
