use chrono::{
    DateTime, Datelike, Duration, Local, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, TimeZone,
    Timelike,
};

const FORMAT_ERR: &str = "Format waktu tidak dikenal. Pakai HH:MM, 2026-11-27T09:00, atau +30m / +2h";
const PAST_ERR: &str = "Waktu itu sudah lewat";

const DAYS: [&str; 7] = ["Min", "Sen", "Sel", "Rab", "Kam", "Jum", "Sab"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
];

/// Resolve a wall-clock time. A time inside a DST gap does not exist: shift
/// forward to the first valid instant after the gap.
fn resolve_local(
    naive: NaiveDateTime,
    f: impl Fn(NaiveDateTime) -> LocalResult<DateTime<Local>>,
) -> Option<DateTime<Local>> {
    if let Some(d) = f(naive).earliest() {
        return Some(d);
    }
    [30, 60, 90, 120, 180]
        .into_iter()
        .find_map(|m| f(naive + Duration::minutes(m)).earliest())
}

fn local(naive: NaiveDateTime) -> Result<DateTime<Local>, String> {
    resolve_local(naive, |n| Local.from_local_datetime(&n)).ok_or_else(|| FORMAT_ERR.to_string())
}

/// `+30m`, `+2h`, `+1h30m`
fn parse_relative(rest: &str) -> Option<Duration> {
    if rest.is_empty() {
        return None;
    }
    let mut total = Duration::zero();
    let mut digits = String::new();
    let mut seen_h = false;
    let mut seen_m = false;
    for c in rest.chars() {
        match c {
            '0'..='9' => digits.push(c),
            'h' | 'm' => {
                let n: i64 = digits.parse().ok()?;
                digits.clear();
                if c == 'h' {
                    if seen_h || seen_m {
                        return None;
                    }
                    seen_h = true;
                    total += Duration::try_hours(n)?;
                } else {
                    if seen_m {
                        return None;
                    }
                    seen_m = true;
                    total += Duration::try_minutes(n)?;
                }
            }
            _ => return None,
        }
    }
    if !digits.is_empty() || total <= Duration::zero() {
        return None;
    }
    Some(total)
}

fn parse_clock(input: &str) -> Option<NaiveTime> {
    let (h, m) = input.split_once(':')?;
    if h.is_empty() || h.len() > 2 || m.len() != 2 {
        return None;
    }
    NaiveTime::from_hms_opt(h.parse().ok()?, m.parse().ok()?, 0)
}

pub fn parse_when(input: &str, now: DateTime<Local>) -> Result<DateTime<Local>, String> {
    let s = input.trim();
    if let Some(rest) = s.strip_prefix('+') {
        let d = parse_relative(rest).ok_or_else(|| FORMAT_ERR.to_string())?;
        return now.checked_add_signed(d).ok_or_else(|| FORMAT_ERR.to_string());
    }
    if let Some(time) = parse_clock(s) {
        let today = local(now.date_naive().and_time(time))?;
        let now_minute = now.with_second(0).and_then(|d| d.with_nanosecond(0)).unwrap_or(now);
        if today >= now_minute {
            return Ok(today);
        }
        let next: NaiveDate = now
            .date_naive()
            .succ_opt()
            .ok_or_else(|| FORMAT_ERR.to_string())?;
        return local(next.and_time(time));
    }
    let naive = NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M")
        .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S"))
        .map_err(|_| FORMAT_ERR.to_string())?;
    let at = local(naive)?;
    if at < now {
        return Err(PAST_ERR.to_string());
    }
    Ok(at)
}

pub fn format_id(dt: &DateTime<Local>) -> String {
    format!(
        "{} {} {} {}",
        DAYS[dt.weekday().num_days_from_sunday() as usize],
        dt.day(),
        MONTHS[dt.month0() as usize],
        dt.format("%H:%M")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn t(s: &str) -> DateTime<Local> {
        Local
            .from_local_datetime(&NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M").unwrap())
            .unwrap()
    }

    #[test]
    fn parses_formats() {
        let now = t("2026-11-27T10:00");
        assert_eq!(parse_when("09:00", now).unwrap(), t("2026-11-28T09:00"));
        assert_eq!(parse_when("10:30", now).unwrap(), t("2026-11-27T10:30"));
        assert_eq!(parse_when("+30m", now).unwrap(), t("2026-11-27T10:30"));
        assert_eq!(parse_when("+2h", now).unwrap(), t("2026-11-27T12:00"));
        assert_eq!(parse_when("+1h30m", now).unwrap(), t("2026-11-27T11:30"));
        assert_eq!(parse_when("2026-11-28T09:00", now).unwrap(), t("2026-11-28T09:00"));
        assert_eq!(parse_when("2026-11-26T09:00", now).unwrap_err(), "Waktu itu sudah lewat");
        assert!(parse_when("besok pagi", now).is_err());
        assert!(parse_when("+", now).is_err());
        assert!(parse_when("+30", now).is_err());
        assert!(parse_when("25:00", now).is_err());
    }

    #[test]
    fn same_minute_means_today() {
        let now = Local
            .from_local_datetime(&NaiveDateTime::parse_from_str("2026-11-27T10:00:30", "%Y-%m-%dT%H:%M:%S").unwrap())
            .unwrap();
        assert_eq!(parse_when("10:00", now).unwrap(), t("2026-11-27T10:00"));
        assert_eq!(parse_when("09:59", now).unwrap(), t("2026-11-28T09:59"));
    }

    #[test]
    fn dst_gap_shifts_forward() {
        let gap = |n: NaiveDateTime| {
            if n.hour() == 2 { LocalResult::None } else { Local.from_local_datetime(&n) }
        };
        let naive = NaiveDateTime::parse_from_str("2026-11-27T02:30", "%Y-%m-%dT%H:%M").unwrap();
        assert_eq!(resolve_local(naive, gap).unwrap(), t("2026-11-27T03:00"));
        let ok = NaiveDateTime::parse_from_str("2026-11-27T05:00", "%Y-%m-%dT%H:%M").unwrap();
        assert_eq!(resolve_local(ok, gap).unwrap(), t("2026-11-27T05:00"));
    }

    #[test]
    fn formats_indonesian() {
        assert_eq!(format_id(&t("2026-11-27T09:00")), "Jum 27 Nov 09:00");
    }
}
