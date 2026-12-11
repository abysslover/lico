//! The time of a record as seconds since the epoch. Both programs and the rate-limit answers write ISO 8601 text (`2026-11-12T09:00:00+09:00`); one parser reads all of them,
//! so that the Chats list, the follower and the quota cannot disagree about what a line says it was written at.

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m_adj = u64::from(if m > 2 { m - 3 } else { m + 9 });
    let doy = (153 * m_adj + 2) / 5 + u64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + (doe as i64) - 719_468
}

/// Seconds since the epoch of an ISO 8601 time with a date, a `T` (or `t`, or a space), a time of day, an optional fraction and an optional zone: `Z`, `+hh:mm`, `+hhmm` or `+hh`
/// (no zone is UTC). `None` for anything else, for a month outside 1..12, a day outside 1..31, an hour over 23, a minute over 59, a second over 60 or an offset with 24 hours or more or with a
/// minute over 59, and for a time that is not after 1970. A day is not checked against its month.
pub fn parse_iso8601_ts(raw: &str) -> Option<u64> {
    let s = raw.trim();
    if s.len() < 19 {
        return None;
    }
    let b = s.as_bytes();
    if b[4] != b'-' || b[7] != b'-' || !matches!(b[10], b'T' | b't' | b' ') || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let year: i64 = s.get(0..4)?.parse().ok()?;
    let month: u32 = s.get(5..7)?.parse().ok()?;
    let day: u32 = s.get(8..10)?.parse().ok()?;
    let hour: i64 = s.get(11..13)?.parse().ok()?;
    let min: i64 = s.get(14..16)?.parse().ok()?;
    let sec: i64 = s.get(17..19)?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || min > 59 || sec > 60 {
        return None;
    }
    let mut rest = s.get(19..)?;
    if let Some(after_dot) = rest.strip_prefix('.') {
        let digits = after_dot.bytes().take_while(|c| c.is_ascii_digit()).count();
        rest = after_dot.get(digits..)?;
    }
    let offset_secs: i64 = if matches!(rest, "Z" | "z" | "") {
        0
    } else {
        let sign: i64 = match rest.as_bytes().first()? {
            b'+' => 1,
            b'-' => -1,
            _ => return None,
        };
        let tz = rest.get(1..)?;
        let (oh, om): (i64, i64) = if tz.len() == 5 && tz.as_bytes()[2] == b':' {
            (tz.get(0..2)?.parse().ok()?, tz.get(3..5)?.parse().ok()?)
        } else if tz.len() == 4 {
            (tz.get(0..2)?.parse().ok()?, tz.get(2..4)?.parse().ok()?)
        } else if tz.len() == 2 {
            (tz.get(0..2)?.parse().ok()?, 0)
        } else {
            return None;
        };
        if oh > 23 || om > 59 {
            return None;
        }
        sign * (oh * 3600 + om * 60)
    };
    let ts = days_from_civil(year, month, day) * 86_400 + hour * 3600 + min * 60 + sec - offset_secs;
    (ts > 0).then_some(ts as u64)
}
