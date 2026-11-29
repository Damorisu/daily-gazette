use std::time::{SystemTime, UNIX_EPOCH};

pub const MINUTE: i64 = 60;
pub const HOUR: i64 = 60 * MINUTE;
pub const DAY: i64 = 24 * HOUR;

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = m as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn days_in_month(y: i64, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        _ => 0,
    }
}

fn to_unix(y: i64, mo: u32, d: u32, h: u32, mi: u32, s: u32, offset: i64) -> Option<i64> {
    if !(1..=12).contains(&mo) || d == 0 || d > days_in_month(y, mo) || h > 23 || mi > 59 || s > 60
    {
        return None;
    }
    let s = s.min(59);
    Some(
        days_from_civil(y, mo, d) * DAY + (h as i64) * HOUR + (mi as i64) * MINUTE + s as i64
            - offset,
    )
}

fn num(s: &str) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

pub fn parse_rfc3339(s: &str) -> Option<i64> {
    let s = s.trim();
    if s.len() < 10 || !s.is_char_boundary(10) {
        return None;
    }
    let (date, rest) = s.split_at(10);
    let b = date.as_bytes();
    if b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let y = num(date.get(0..4)?)? as i64;
    let mo = num(date.get(5..7)?)?;
    let d = num(date.get(8..10)?)?;
    if rest.is_empty() {
        return to_unix(y, mo, d, 0, 0, 0, 0);
    }
    let rest = rest.strip_prefix(['T', 't', ' '])?;
    if rest.len() < 5 || !rest.is_char_boundary(5) {
        return None;
    }
    let h = num(rest.get(0..2)?)?;
    if rest.as_bytes()[2] != b':' {
        return None;
    }
    let mi = num(rest.get(3..5)?)?;
    let mut rest = &rest[5..];
    let mut sec = 0;
    if let Some(r) = rest.strip_prefix(':') {
        if r.len() < 2 || !r.is_char_boundary(2) {
            return None;
        }
        sec = num(&r[0..2])?;
        rest = &r[2..];
        if let Some(r) = rest.strip_prefix(['.', ',']) {
            let n = r.bytes().take_while(u8::is_ascii_digit).count();
            if n == 0 {
                return None;
            }
            rest = &r[n..];
        }
    }
    let offset = parse_numeric_zone(rest)?;
    to_unix(y, mo, d, h, mi, sec, offset)
}

fn parse_numeric_zone(z: &str) -> Option<i64> {
    let z = z.trim();
    if z.is_empty() || z.eq_ignore_ascii_case("z") {
        return Some(0);
    }
    let sign = match z.as_bytes()[0] {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let digits: String = z[1..].chars().filter(|c| *c != ':').collect();
    if digits.len() != 4 {
        return None;
    }
    let h = num(digits.get(0..2)?)? as i64;
    let m = num(digits.get(2..4)?)? as i64;
    if h > 23 || m > 59 {
        return None;
    }
    Some(sign * (h * HOUR + m * MINUTE))
}

fn month_from_name(s: &str) -> Option<u32> {
    const NAMES: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let s = s.get(..3)?.to_ascii_lowercase();
    NAMES.iter().position(|n| *n == s).map(|i| i as u32 + 1)
}

fn named_zone(z: &str) -> Option<i64> {
    let h = match z.to_ascii_uppercase().as_str() {
        "GMT" | "UT" | "UTC" | "Z" => 0,
        "EST" => -5,
        "EDT" => -4,
        "CST" => -6,
        "CDT" => -5,
        "MST" => -7,
        "MDT" => -6,
        "PST" => -8,
        "PDT" => -7,
        "KST" => 9,
        _ => return None,
    };
    Some(h * HOUR)
}

pub fn parse_rfc2822(s: &str) -> Option<i64> {
    let s = s.trim();
    let s = match s.find(',') {
        Some(i) => &s[i + 1..],
        None => s,
    };
    let mut parts = s.split_whitespace();
    let d = num(parts.next()?)?;
    let mo = month_from_name(parts.next()?)?;
    let y_raw = parts.next()?;
    let mut y = num(y_raw)? as i64;
    if y_raw.len() <= 2 {
        y += if y < 50 { 2000 } else { 1900 };
    }
    let time = parts.next()?;
    let mut t = time.split(':');
    let h = num(t.next()?)?;
    let mi = num(t.next()?)?;
    let sec = match t.next() {
        Some(x) => num(x)?,
        None => 0,
    };
    let offset = match parts.next() {
        None => 0,
        Some(z) => parse_numeric_zone(z).or_else(|| named_zone(z)).unwrap_or(0),
    };
    to_unix(y, mo, d, h, mi, sec, offset)
}

pub fn parse_any(s: &str) -> Option<i64> {
    parse_rfc3339(s).or_else(|| parse_rfc2822(s))
}

pub fn format_rfc3339(t: i64) -> String {
    let (y, m, d) = civil_from_days(t.div_euclid(DAY));
    let r = t.rem_euclid(DAY);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        r / HOUR,
        (r % HOUR) / MINUTE,
        r % MINUTE
    )
}

pub fn format_date(t: i64, offset: i64) -> String {
    let (y, m, d) = civil_from_days((t + offset).div_euclid(DAY));
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_round_trip() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11017);
        for z in [-800_000, -1, 0, 1, 11016, 20_000, 2_000_000] {
            let (y, m, d) = civil_from_days(z);
            assert_eq!(days_from_civil(y, m, d), z);
        }
    }

    #[test]
    fn rfc3339_variants() {
        let base = 1_795_928_400;
        assert_eq!(parse_rfc3339("2026-11-29T05:00:00Z"), Some(base));
        assert_eq!(parse_rfc3339("2026-11-29T05:00:00.000Z"), Some(base));
        assert_eq!(parse_rfc3339("2026-11-29T14:00:00+09:00"), Some(base));
        assert_eq!(parse_rfc3339("2026-11-29T00:00:00-0500"), Some(base));
        assert_eq!(parse_rfc3339("2026-11-29T05:00Z"), Some(base));
        assert_eq!(parse_rfc3339("2026-11-29"), Some(base - 5 * HOUR));
        assert_eq!(parse_rfc3339("2026-02-30T00:00:00Z"), None);
        assert_eq!(parse_rfc3339("2026-11-29T25:00:00Z"), None);
        assert_eq!(parse_rfc3339("not a date"), None);
        assert_eq!(parse_rfc3339("2026-11-29T05:00:00 garbage"), None);
    }

    #[test]
    fn rfc2822_variants() {
        let base = 1_795_928_400;
        assert_eq!(parse_rfc2822("Sun, 29 Nov 2026 05:00:00 +0000"), Some(base));
        assert_eq!(parse_rfc2822("Sun, 29 Nov 2026 00:00:00 -0500"), Some(base));
        assert_eq!(parse_rfc2822("29 Nov 2026 05:00 GMT"), Some(base));
        assert_eq!(parse_rfc2822("Sun, 29 Nov 26 00:00:00 EST"), Some(base));
        assert_eq!(
            parse_rfc2822("Fri, 27 Nov 2026 00:00:00 GMT"),
            Some(base - 2 * DAY - 5 * HOUR)
        );
        assert_eq!(parse_rfc2822("Sun, 29 Foo 2026 05:00:00 +0000"), None);
    }

    #[test]
    fn rejects_multibyte_numeric_fields() {
        for bad in [
            "202é-11-29",
            "2026-11-29T0é:00Z",
            "2026-11-29T00:00+0가",
            "2026-11-29T00:00+가0",
        ] {
            assert_eq!(parse_rfc3339(bad), None, "{bad}");
        }
        assert_eq!(parse_rfc2822("29 Nov 2026 00:00 +0가"), Some(1_795_910_400));
    }

    #[test]
    fn formats() {
        assert_eq!(format_rfc3339(1_795_928_400), "2026-11-29T05:00:00Z");
        assert_eq!(format_rfc3339(-1), "1969-12-31T23:59:59Z");
        assert_eq!(
            format_date(1_795_928_400 + 15 * HOUR, 9 * HOUR),
            "2026-11-30"
        );
    }
}
