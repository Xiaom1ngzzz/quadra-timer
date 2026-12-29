use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};

pub fn now_utc() -> DateTime<Utc> {
    Utc::now()
}

pub fn to_rfc3339(dt: DateTime<Utc>) -> String {
    dt.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub fn parse_rfc3339(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|dt| dt.with_timezone(&Utc))
}

pub fn clamp_offset(offset: i32) -> i32 {
    offset.clamp(-14 * 60, 14 * 60)
}

pub fn local_datetime(now: DateTime<Utc>, offset_min: i32) -> DateTime<Utc> {
    now + Duration::minutes(i64::from(offset_min))
}

pub fn local_date(now: DateTime<Utc>, offset_min: i32) -> NaiveDate {
    local_datetime(now, offset_min).date_naive()
}

pub fn local_midnight_utc(date: NaiveDate, offset_min: i32) -> DateTime<Utc> {
    let naive = date.and_hms_opt(0, 0, 0).expect("midnight");
    Utc.from_utc_datetime(&naive) - Duration::minutes(i64::from(offset_min))
}

pub fn overlap_seconds(
    started_at: DateTime<Utc>,
    ended_at: Option<DateTime<Utc>>,
    window_start: Option<DateTime<Utc>>,
    window_end: DateTime<Utc>,
) -> i64 {
    let end = ended_at.unwrap_or(window_end).min(window_end);
    let start = match window_start {
        Some(bound) => started_at.max(bound),
        None => started_at,
    };
    (end - start).num_seconds().max(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlap_clips_to_window() {
        let start = parse_rfc3339("2026-12-28T23:00:00.000Z").unwrap();
        let end = parse_rfc3339("2026-12-29T01:00:00.000Z").unwrap();
        let window_start = parse_rfc3339("2026-12-29T00:00:00.000Z").unwrap();
        let window_end = parse_rfc3339("2026-12-29T02:00:00.000Z").unwrap();
        assert_eq!(
            overlap_seconds(start, Some(end), Some(window_start), window_end),
            3600
        );
    }

    #[test]
    fn shanghai_midnight_is_previous_utc_afternoon() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();
        let midnight = local_midnight_utc(date, 480);
        assert_eq!(to_rfc3339(midnight), "2026-12-28T16:00:00.000Z");
    }
}
