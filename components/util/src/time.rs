//! The time of a record as seconds since the epoch. Both programs and the rate-limit answers write ISO 8601 text (`2026-11-12T09:00:00+09:00`); one parser reads all of them,
//! so that the Chats list, the follower and the quota cannot disagree about what a line says it was written at.
//!
//! And the other way: the calendar date and time a unix time shows with an offset east of UTC (`civil`), and the offset the system has at a moment (`utc_offset`),
//! which the headers of a transfer, the status of the archive and the stamps of the window all print. They sat in the host's `transfer` until M28-P06b, which was the
//! first module that needed them; the one rule of the calendar is not a part of a module about sessions.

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

#[repr(C)]
struct Tm {
    sec: i32,
    min: i32,
    hour: i32,
    mday: i32,
    mon: i32,
    year: i32,
    wday: i32,
    yday: i32,
    isdst: i32,
    gmtoff: i64,
    zone: *const std::ffi::c_char,
}

extern "C" {
    fn localtime_r(time: *const i64, out: *mut Tm) -> *mut Tm;
}

/// Seconds east of UTC that the local time has at that moment (0 when the system cannot say).
pub fn utc_offset(secs: i64) -> i64 {
    let mut tm = Tm { sec: 0, min: 0, hour: 0, mday: 0, mon: 0, year: 0, wday: 0, yday: 0, isdst: 0, gmtoff: 0, zone: std::ptr::null() };
    if unsafe { localtime_r(&secs, &mut tm) }.is_null() {
        0
    } else {
        tm.gmtoff
    }
}

/// A calendar date and time (proleptic Gregorian, any year the arithmetic holds).
#[derive(Debug, PartialEq)]
pub struct Civil {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

/// The calendar date and time of a unix time shown with an offset east of UTC (the days-from-civil algorithm, inverted).
pub fn civil(secs: i64, offset: i64) -> Civil {
    let local = secs + offset;
    let (days, rest) = (local.div_euclid(86_400), local.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    Civil {
        year: year_of_era + era * 400 + i64::from(month <= 2),
        month: month as u32,
        day: (day_of_year - (153 * shifted + 2) / 5 + 1) as u32,
        hour: (rest / 3600) as u32,
        minute: (rest % 3600 / 60) as u32,
        second: (rest % 60) as u32,
    }
}
