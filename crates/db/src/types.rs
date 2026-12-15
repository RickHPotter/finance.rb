use chrono::{DateTime, NaiveDateTime, Utc};
use finance_domain::{Cents, DomainError, utc_from_naive};

#[must_use]
pub fn cents_from_pg(raw: i32) -> Cents {
    Cents::from(raw)
}

pub fn cents_to_pg(cents: Cents) -> Result<i32, DomainError> {
    cents.to_i32_checked()
}

#[must_use]
pub fn timestamp_from_pg(naive: NaiveDateTime) -> DateTime<Utc> {
    utc_from_naive(naive)
}

#[must_use]
pub fn timestamp_to_pg(utc: DateTime<Utc>) -> NaiveDateTime {
    utc.naive_utc()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn converts_pg_integer_cents_and_timestamps_round_trip() {
        let cents = cents_from_pg(-45_990);
        assert_eq!(cents, Cents::new(-45_990));
        assert_eq!(cents_to_pg(cents).unwrap(), -45_990);

        let naive = NaiveDate::from_ymd_opt(2026, 12, 15)
            .unwrap()
            .and_hms_opt(10, 30, 0)
            .unwrap();
        let utc = timestamp_from_pg(naive);
        assert_eq!(timestamp_to_pg(utc), naive);
    }
}
