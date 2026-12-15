use chrono::{DateTime, NaiveDateTime, Utc};
use chrono_tz::America::Sao_Paulo;
use chrono_tz::Tz;

/// Matches Rails `config.time_zone = "Brasilia"` (`America/Sao_Paulo`).
pub const APP_TIMEZONE: Tz = Sao_Paulo;

#[must_use]
pub fn now_brasilia() -> DateTime<Tz> {
    Utc::now().with_timezone(&APP_TIMEZONE)
}

#[must_use]
pub fn to_brasilia(utc: DateTime<Utc>) -> DateTime<Tz> {
    utc.with_timezone(&APP_TIMEZONE)
}

/// Converts a Rails `timestamp(6) without time zone` (stored in UTC) to `DateTime<Utc>`.
#[must_use]
pub fn utc_from_naive(naive: NaiveDateTime) -> DateTime<Utc> {
    naive.and_utc()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn converts_utc_naive_timestamps_to_brasilia() {
        let naive = NaiveDate::from_ymd_opt(2026, 12, 15)
            .unwrap()
            .and_hms_opt(15, 0, 0)
            .unwrap();
        let utc = utc_from_naive(naive);
        let brt = to_brasilia(utc);

        assert_eq!(brt.format("%Y-%m-%d %H:%M").to_string(), "2026-12-15 12:00");
    }
}
