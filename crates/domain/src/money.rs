use serde::{Deserialize, Serialize};
use std::fmt;
use ts_rs::TS;

use crate::error::DomainError;

/// Monetary amount stored strictly as signed integer cents (`i64`).
///
/// Never uses floating-point arithmetic. PostgreSQL money columns in `db/structure.sql`
/// are `integer` (`i32`), so [`Cents::to_i32_checked`] and `From<i32>` bridge the DB boundary.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize, TS,
)]
#[serde(transparent)]
#[ts(export)]
pub struct Cents(#[ts(type = "number")] i64);

impl Cents {
    pub const ZERO: Self = Self(0);

    #[must_use]
    pub const fn new(raw: i64) -> Self {
        Self(raw)
    }

    #[must_use]
    pub const fn as_i64(self) -> i64 {
        self.0
    }

    pub fn to_i32_checked(self) -> Result<i32, DomainError> {
        i32::try_from(self.0).map_err(|_| DomainError::ArithmeticOverflow {
            operation: "cents_to_i32",
        })
    }

    #[must_use]
    pub const fn is_zero(self) -> bool {
        self.0 == 0
    }

    #[must_use]
    pub const fn is_positive(self) -> bool {
        self.0 > 0
    }

    #[must_use]
    pub const fn is_negative(self) -> bool {
        self.0 < 0
    }

    pub fn checked_add(self, rhs: Self) -> Result<Self, DomainError> {
        self.0
            .checked_add(rhs.0)
            .map(Self)
            .ok_or(DomainError::ArithmeticOverflow { operation: "add" })
    }

    pub fn checked_sub(self, rhs: Self) -> Result<Self, DomainError> {
        self.0
            .checked_sub(rhs.0)
            .map(Self)
            .ok_or(DomainError::ArithmeticOverflow { operation: "sub" })
    }

    pub fn checked_mul(self, factor: i64) -> Result<Self, DomainError> {
        self.0
            .checked_mul(factor)
            .map(Self)
            .ok_or(DomainError::ArithmeticOverflow { operation: "mul" })
    }

    pub fn checked_neg(self) -> Result<Self, DomainError> {
        self.0
            .checked_neg()
            .map(Self)
            .ok_or(DomainError::ArithmeticOverflow { operation: "neg" })
    }

    pub fn checked_abs(self) -> Result<Self, DomainError> {
        self.0
            .checked_abs()
            .map(Self)
            .ok_or(DomainError::ArithmeticOverflow { operation: "abs" })
    }
}

impl From<i32> for Cents {
    fn from(value: i32) -> Self {
        Self(i64::from(value))
    }
}

impl TryFrom<Cents> for i32 {
    type Error = DomainError;

    fn try_from(value: Cents) -> Result<Self, Self::Error> {
        value.to_i32_checked()
    }
}

impl fmt::Display for Cents {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let abs = self.0.unsigned_abs();
        let whole = abs / 100;
        let frac = abs % 100;
        write!(f, "{sign}{whole}.{frac:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checked_arithmetic_handles_normal_and_overflow_cases() {
        let a = Cents::new(12_345);
        let b = Cents::new(655);

        assert_eq!(a.checked_add(b).unwrap(), Cents::new(13_000));
        assert_eq!(a.checked_sub(b).unwrap(), Cents::new(11_690));
        assert_eq!(Cents::new(500).checked_mul(3).unwrap(), Cents::new(1_500));
        assert_eq!(Cents::new(-500).checked_abs().unwrap(), Cents::new(500));
        assert_eq!(Cents::new(500).checked_neg().unwrap(), Cents::new(-500));

        assert!(matches!(
            Cents::new(i64::MAX).checked_add(Cents::new(1)),
            Err(DomainError::ArithmeticOverflow { operation: "add" })
        ));
        assert!(matches!(
            Cents::new(i64::MIN).checked_neg(),
            Err(DomainError::ArithmeticOverflow { operation: "neg" })
        ));
    }

    #[test]
    fn postgres_i32_conversion_checks_bounds() {
        let from_pg = Cents::from(199_999_i32);
        assert_eq!(from_pg.to_i32_checked().unwrap(), 199_999);

        let too_large = Cents::new(i64::from(i32::MAX) + 1);
        assert!(matches!(
            i32::try_from(too_large),
            Err(DomainError::ArithmeticOverflow {
                operation: "cents_to_i32"
            })
        ));
    }

    #[test]
    fn display_and_serde_avoid_floats() {
        assert_eq!(Cents::ZERO.to_string(), "0.00");
        assert_eq!(Cents::new(5).to_string(), "0.05");
        assert_eq!(Cents::new(-1050).to_string(), "-10.50");
        assert_eq!(
            Cents::new(i64::MIN).to_string(),
            "-92233720368547758.08"
        );

        let json = serde_json::to_string(&Cents::new(4299)).unwrap();
        assert_eq!(json, "4299");
        let parsed: Cents = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, Cents::new(4299));
    }
}
