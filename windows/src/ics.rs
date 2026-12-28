//! Reads calendar files (iCalendar, RFC 5545): single and repeating events, moved or cancelled occurrences, and time zones.
use chrono::{DateTime, Datelike, Days, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc, Weekday};
use chrono_tz::Tz;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub title: String,
    pub location: String,
    pub start: i64, // Unix ms
    pub end: i64,
    pub all_day: bool,
}
#[derive(Default)]
pub struct Calendar {
    pub name: String,
    pub color: String,
    items: Vec<Item>,
    /// Occurrences that have their own entry: UID and original start.
    moved: HashSet<(String, i64)>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Zone {
    Local,
    Named(Tz),
}
struct Item {
    uid: String,
    title: String,
    location: String,
    start: NaiveDateTime,
    zone: Zone,
    all_day: bool,
    length: Duration, // in days for all-day events
    rule: Option<Rule>,
    extra: Vec<i64>,
    skip: HashSet<i64>,
    single: bool, // a moved occurrence of a repeating event
}

fn local_ms<T: TimeZone>(tz: &T, t: NaiveDateTime) -> i64 {
    // A time skipped by a clock change moves forward by an hour.
    let l = tz.from_local_datetime(&t);
    l.earliest().or_else(|| tz.from_local_datetime(&(t + Duration::hours(1))).earliest()).map_or_else(|| t.and_utc().timestamp_millis(), |d| d.timestamp_millis())
}
impl Zone {
    fn ms(self, t: NaiveDateTime) -> i64 {
        match self {
            Zone::Local => local_ms(&Local, t),
            Zone::Named(z) => local_ms(&z, t),
        }
    }
    fn local(self, ms: i64) -> NaiveDateTime {
        let u = DateTime::<Utc>::from_timestamp_millis(ms).unwrap_or_default();
        match self {
            Zone::Local => u.with_timezone(&Local).naive_local(),
            Zone::Named(z) => u.with_timezone(&z).naive_local(),
        }
    }
    fn find(name: &str) -> Zone {
        let n = name.trim_matches('"');
        let iana = crate::zones::WINDOWS.iter().find(|r| r.0 == n).map_or(n, |r| r.1);
        // Some calendars write a path before the name, such as /example.com/Asia/Seoul.
        let tail = iana.match_indices('/').map(|(i, _)| &iana[i + 1..]);
        std::iter::once(iana).chain(tail).find_map(|s| s.parse().ok()).map_or(Zone::Local, Zone::Named)
    }
}

struct Line {
    name: String,
    params: HashMap<String, String>,
    value: String,
}
fn lines(text: &str) -> Vec<Line> {
    let mut out: Vec<String> = Vec::new();
    for l in text.split('\n') {
        let l = l.strip_suffix('\r').unwrap_or(l);
        match (l.strip_prefix([' ', '\t']), out.last_mut()) {
            (Some(more), Some(last)) => last.push_str(more),
            _ => out.push(l.into()),
        }
    }
    out.iter().filter_map(|l| parse_line(l)).collect()
}
fn parse_line(l: &str) -> Option<Line> {
    let mut quoted = false;
    let colon = l.char_indices().find(|(_, c)| {
        quoted ^= *c == '"';
        *c == ':' && !quoted
    })?;
    let (head, value) = (&l[..colon.0], &l[colon.0 + 1..]);
    let mut parts = head.split(';');
    let name = parts.next()?.to_ascii_uppercase();
    let params = parts.filter_map(|p| p.split_once('=')).map(|(k, v)| (k.to_ascii_uppercase(), v.to_string())).collect();
    Some(Line { name, params, value: value.into() })
}
fn unescape(s: &str) -> String {
    let (mut out, mut it) = (String::new(), s.chars());
    while let Some(c) = it.next() {
        match c {
            '\\' => match it.next() {
                Some('n' | 'N') => out.push('\n'),
                Some(c) => out.push(c),
                None => {}
            },
            c => out.push(c),
        }
    }
    out.lines().next().unwrap_or("").trim().chars().take(300).collect()
}

/// A date or time value, its zone, and whether it is a date only.
fn time(l: &Line, v: &str, zones: &HashMap<String, Zone>) -> Option<(NaiveDateTime, Zone, bool)> {
    let v = v.trim();
    if v.len() == 8 {
        return Some((NaiveDate::parse_from_str(v, "%Y%m%d").ok()?.and_time(NaiveTime::MIN), Zone::Local, true));
    }
    let t = NaiveDateTime::parse_from_str(v.trim_end_matches('Z'), "%Y%m%dT%H%M%S").ok()?;
    let zone = if v.ends_with('Z') {
        Zone::Named(Tz::UTC)
    } else {
        l.params.get("TZID").map_or(Zone::Local, |n| zones.get(n).copied().unwrap_or_else(|| Zone::find(n)))
    };
    Some((t, zone, false))
}
fn duration(v: &str) -> Option<Duration> {
    let (mut n, mut total) = (0i64, Duration::zero());
    for c in v.trim_start_matches('+').trim_start_matches('P').chars() {
        match c {
            '0'..='9' => n = (n * 10 + c as i64 - 48).min(100_000_000),
            'T' => {}
            _ => {
                total += match c {
                    'W' => Duration::weeks(n.min(5000)),
                    'D' => Duration::days(n.min(40_000)),
                    'H' => Duration::hours(n),
                    'M' => Duration::minutes(n),
                    'S' => Duration::seconds(n),
                    _ => return None,
                };
                n = 0;
            }
        }
    }
    Some(total)
}

impl Calendar {
    pub fn parse(text: &str) -> Option<Calendar> {
        let all = lines(text.trim_start_matches('\u{feff}'));
        if !all.iter().any(|l| l.name == "BEGIN" && l.value.eq_ignore_ascii_case("VCALENDAR")) {
            return None;
        }
        let mut cal = Calendar::default();
        let (mut stack, mut event, mut zones, mut tzid): (Vec<String>, Vec<&Line>, HashMap<String, Zone>, String) = Default::default();
        let mut events = Vec::new();
        for l in &all {
            match l.name.as_str() {
                "BEGIN" => stack.push(l.value.to_ascii_uppercase()),
                "END" => {
                    if stack.pop().as_deref() == Some("VEVENT") {
                        events.push(std::mem::take(&mut event));
                    }
                }
                _ => match stack.last().map(String::as_str) {
                    Some("VEVENT") => event.push(l),
                    Some("VTIMEZONE") if l.name == "TZID" => tzid = l.value.clone(),
                    Some("VTIMEZONE") if l.name == "X-LIC-LOCATION" => {
                        if Zone::find(&tzid) == Zone::Local {
                            zones.insert(tzid.clone(), Zone::find(&l.value));
                        }
                    }
                    Some("VCALENDAR") if l.name == "X-WR-CALNAME" => cal.name = unescape(&l.value),
                    Some("VCALENDAR") if l.name == "X-APPLE-CALENDAR-COLOR" => {
                        let c: String = l.value.chars().take(7).collect();
                        if c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit()) {
                            cal.color = c;
                        }
                    }
                    _ => {}
                },
            }
        }
        for e in events {
            cal.add(&e, &zones);
        }
        Some(cal)
    }
    fn add(&mut self, e: &[&Line], zones: &HashMap<String, Zone>) -> Option<()> {
        let get = |n: &str| e.iter().find(|l| l.name == n).copied();
        let text = |n: &str| get(n).map(|l| unescape(&l.value)).unwrap_or_default();
        let s = get("DTSTART")?;
        let (start, zone, all_day) = time(s, &s.value, zones)?;
        let uid = text("UID");
        // Occurrences are compared by their exact time; all-day ones by their date.
        let key = |t: (NaiveDateTime, Zone, bool)| if all_day { t.0.date().and_time(NaiveTime::MIN).and_utc().timestamp_millis() } else if t.2 { zone.ms(t.0) } else { t.1.ms(t.0) };
        let recurrence = get("RECURRENCE-ID").and_then(|l| time(l, &l.value, zones));
        if let Some(r) = recurrence {
            self.moved.insert((uid.clone(), key(r)));
        }
        if text("STATUS").eq_ignore_ascii_case("CANCELLED") {
            return None;
        }
        let end = get("DTEND").and_then(|l| time(l, &l.value, zones));
        let length = match (end, get("DURATION").and_then(|l| duration(&l.value))) {
            (Some(t), _) if all_day => Duration::days((t.0.date() - start.date()).num_days().max(1)),
            (Some(t), _) => Duration::milliseconds((t.1.ms(t.0) - zone.ms(start)).max(0)),
            (None, Some(d)) if all_day => Duration::days(d.num_days().max(1)),
            (None, Some(d)) => d,
            _ if all_day => Duration::days(1),
            _ => Duration::zero(),
        };
        let dates = |n: &str| -> Vec<i64> {
            e.iter().filter(|l| l.name == n).flat_map(|l| l.value.split(',').filter_map(|v| time(l, v.split('/').next()?, zones)).map(key).collect::<Vec<_>>()).collect()
        };
        let rule = get("RRULE").filter(|_| recurrence.is_none()).and_then(|l| Rule::parse(&l.value, zone, all_day));
        self.items.push(Item {
            uid, title: text("SUMMARY"), location: text("LOCATION"), start, zone, all_day, length, rule,
            extra: dates("RDATE"), skip: dates("EXDATE").into_iter().collect(), single: recurrence.is_some(),
        });
        Some(())
    }

    /// Events that touch the time from `from` up to `to` (Unix ms).
    pub fn events(&self, from: i64, to: i64) -> Vec<Event> {
        let mut out = Vec::new();
        for i in &self.items {
            let key = |t: NaiveDateTime| if i.all_day { t.and_utc().timestamp_millis() } else { i.zone.ms(t) };
            let mut times: Vec<NaiveDateTime> = i.extra.iter().map(|k| if i.all_day { DateTime::from_timestamp_millis(*k).unwrap_or_default().naive_utc() } else { i.zone.local(*k) }).collect();
            match &i.rule {
                Some(r) => {
                    let near = |ms: i64, d: i64| i.zone.local(ms).checked_add_signed(Duration::days(d));
                    let (Some(a), Some(b)) = (near(from, -1).and_then(|t| t.checked_sub_signed(i.length)), near(to, 1)) else { continue };
                    times.extend(r.between(i.start, a, b));
                }
                None => times.push(i.start),
            }
            times.sort();
            times.dedup();
            for t in times {
                let k = key(t);
                if i.skip.contains(&k) || (!i.single && self.moved.contains(&(i.uid.clone(), k))) {
                    continue;
                }
                let (start, end) = if i.all_day {
                    (local_ms(&Local, t), local_ms(&Local, t.checked_add_signed(i.length).unwrap_or(t)))
                } else {
                    (k, k + i.length.num_milliseconds())
                };
                if start < to && (end > from || (start == end && start >= from)) {
                    out.push(Event { title: i.title.clone(), location: i.location.clone(), start, end, all_day: i.all_day });
                }
            }
        }
        out.sort_by_key(|e| (e.start, e.end));
        out
    }
}

// MARK: Repeating events
#[derive(Clone, Copy, PartialEq, Debug)]
enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}
#[derive(Debug)]
struct Rule {
    freq: Freq,
    interval: u32,
    count: Option<u32>,
    until: Option<NaiveDateTime>, // in the event's own zone
    by_day: Vec<(i32, Weekday)>,
    by_month_day: Vec<i32>,
    by_month: Vec<u32>,
    by_year_day: Vec<i32>,
    by_pos: Vec<i32>,
    week_start: Weekday,
}
fn weekday(s: &str) -> Option<Weekday> {
    use Weekday::*;
    Some(match s { "MO" => Mon, "TU" => Tue, "WE" => Wed, "TH" => Thu, "FR" => Fri, "SA" => Sat, "SU" => Sun, _ => return None })
}
fn month_days(y: i32, m: u32) -> u32 {
    let next = if m == 12 { NaiveDate::from_ymd_opt(y + 1, 1, 1) } else { NaiveDate::from_ymd_opt(y, m + 1, 1) };
    next.and_then(|d| d.pred_opt()).map_or(28, |d| d.day())
}
impl Rule {
    /// None for rules that calendars do not normally make (hourly, week numbers); such an event is shown once.
    fn parse(v: &str, zone: Zone, all_day: bool) -> Option<Rule> {
        let p: HashMap<String, String> = v.to_ascii_uppercase().split(';').filter_map(|x| x.split_once('=')).map(|(a, b)| (a.trim().into(), b.trim().into())).collect();
        let nums = |k: &str| -> Vec<i32> { p.get(k).map(|v| v.split(',').filter_map(|n| n.parse().ok()).collect()).unwrap_or_default() };
        if ["BYWEEKNO", "BYHOUR", "BYMINUTE", "BYSECOND"].iter().any(|k| p.contains_key(*k)) {
            return None;
        }
        let until = match p.get("UNTIL") {
            Some(u) => {
                let (t, z, date) = time(&Line { name: String::new(), params: HashMap::new(), value: String::new() }, u, &HashMap::new())?;
                // A date includes that whole day.
                Some(if date { t + Duration::seconds(86_399) } else if z == Zone::Local || all_day { t } else { zone.local(z.ms(t)) })
            }
            None => None,
        };
        let by_day = p.get("BYDAY").map(|v| v.split(',').filter_map(|d| {
            let d = d.trim();
            let at = d.len().checked_sub(2)?;
            let day = weekday(d.get(at..)?)?;
            Some((if at == 0 { 0 } else { d[..at].parse().ok()? }, day))
        }).collect()).unwrap_or_default();
        Some(Rule {
            freq: match p.get("FREQ")?.as_str() { "DAILY" => Freq::Daily, "WEEKLY" => Freq::Weekly, "MONTHLY" => Freq::Monthly, "YEARLY" => Freq::Yearly, _ => return None },
            interval: p.get("INTERVAL").and_then(|v| v.parse().ok()).unwrap_or(1).clamp(1, 10_000),
            count: p.get("COUNT").and_then(|v| v.parse().ok()),
            until, by_day,
            by_month_day: nums("BYMONTHDAY"),
            by_month: nums("BYMONTH").into_iter().filter_map(|m| u32::try_from(m).ok()).collect(),
            by_year_day: nums("BYYEARDAY"),
            by_pos: nums("BYSETPOS"),
            week_start: p.get("WKST").and_then(|v| weekday(v)).unwrap_or(Weekday::Mon),
        })
    }

    /// Start times from `a` to `b`. Everything here is in the event's own zone.
    fn between(&self, start: NaiveDateTime, a: NaiveDateTime, b: NaiveDateTime) -> Vec<NaiveDateTime> {
        let (first, time) = (start.date(), start.time());
        let week0 = first - Days::new(first.weekday().days_since(self.week_start) as u64);
        let months0 = first.year() as i64 * 12 + first.month0() as i64;
        // Without COUNT, earlier periods do not matter, so skip them.
        let step = self.interval as i64;
        let ahead = (a.date() - first).num_days().max(0);
        let first_period = if self.count.is_some() { 0 } else {
            (match self.freq { Freq::Daily => ahead, Freq::Weekly => ahead / 7, Freq::Monthly => ahead / 31, Freq::Yearly => ahead / 366 } / step - 1).max(0)
        };
        let (mut out, mut made) = (Vec::new(), 0u32);
        // The limit keeps a rule that never matches, such as 30 February, from running forever.
        for n in first_period..first_period + 200_000 {
            let k = n * step;
            let days: Option<(NaiveDate, Vec<NaiveDate>)> = (|| Some(match self.freq {
                Freq::Daily => { let d = first.checked_add_days(Days::new(k as u64))?; (d, self.day(d)) }
                Freq::Weekly => { let w = week0.checked_add_days(Days::new(k as u64 * 7))?; (w, self.week(w, first.weekday())) }
                Freq::Monthly => {
                    let m = months0 + k;
                    let (y, m) = (i32::try_from(m.div_euclid(12)).ok()?, m.rem_euclid(12) as u32 + 1);
                    (NaiveDate::from_ymd_opt(y, m, 1)?, self.month(y, m, first.day()))
                }
                Freq::Yearly => { let y = i32::try_from(first.year() as i64 + k).ok()?; (NaiveDate::from_ymd_opt(y, 1, 1)?, self.year(y, first)) }
            }))();
            let Some((begin, mut days)) = days else { break };
            if begin > b.date() || self.until.is_some_and(|u| begin > u.date()) {
                break;
            }
            days.sort();
            days.dedup();
            if !self.by_pos.is_empty() {
                let len = days.len() as i32;
                let mut keep: Vec<_> = self.by_pos.iter().filter_map(|p| days.get(usize::try_from(if *p > 0 { p - 1 } else { len + p }).ok()?).copied()).collect();
                keep.sort();
                keep.dedup();
                days = keep;
            }
            for d in days {
                let t = d.and_time(time);
                if t < start {
                    continue;
                }
                if self.until.is_some_and(|u| t > u) || self.count.is_some_and(|c| made >= c) {
                    return out;
                }
                made += 1;
                if t >= a && t <= b {
                    out.push(t);
                }
            }
        }
        out
    }
    fn month_ok(&self, d: NaiveDate) -> bool {
        self.by_month.is_empty() || self.by_month.contains(&d.month())
    }
    fn month_day_ok(&self, d: NaiveDate) -> bool {
        let len = month_days(d.year(), d.month()) as i32;
        self.by_month_day.is_empty() || self.by_month_day.iter().any(|n| *n == d.day() as i32 || len + n + 1 == d.day() as i32)
    }
    fn year_day_ok(&self, d: NaiveDate) -> bool {
        let len = if d.leap_year() { 366 } else { 365 };
        self.by_year_day.is_empty() || self.by_year_day.iter().any(|n| *n == d.ordinal() as i32 || len + n + 1 == d.ordinal() as i32)
    }
    fn weekday_ok(&self, d: NaiveDate) -> bool {
        self.by_day.is_empty() || self.by_day.iter().any(|x| x.1 == d.weekday())
    }
    fn day(&self, d: NaiveDate) -> Vec<NaiveDate> {
        if self.month_ok(d) && self.month_day_ok(d) && self.year_day_ok(d) && self.weekday_ok(d) { vec![d] } else { vec![] }
    }
    fn week(&self, w: NaiveDate, own: Weekday) -> Vec<NaiveDate> {
        w.iter_days().take(7).filter(|d| self.month_ok(*d) && if self.by_day.is_empty() { d.weekday() == own } else { self.weekday_ok(*d) }).collect()
    }
    /// Days in a range picked by BYDAY, where 2MO is the second Monday of the range and -1FR its last Friday.
    fn weekdays(&self, from: NaiveDate, len: u32) -> Vec<NaiveDate> {
        from.iter_days().take(len as usize).enumerate().filter(|(i, d)| {
            let (nth, last) = (*i as i32 / 7 + 1, -((len as i32 - 1 - *i as i32) / 7 + 1));
            self.by_day.iter().any(|(n, w)| *w == d.weekday() && (*n == 0 || *n == nth || *n == last))
        }).map(|x| x.1).collect()
    }
    fn month(&self, y: i32, m: u32, own: u32) -> Vec<NaiveDate> {
        if !self.by_month.is_empty() && !self.by_month.contains(&m) {
            return vec![];
        }
        let Some(from) = NaiveDate::from_ymd_opt(y, m, 1) else { return vec![] };
        let len = month_days(y, m);
        if !self.by_day.is_empty() {
            return self.weekdays(from, len).into_iter().filter(|d| self.month_day_ok(*d)).collect();
        }
        if !self.by_month_day.is_empty() {
            return from.iter_days().take(len as usize).filter(|d| self.month_day_ok(*d)).collect();
        }
        NaiveDate::from_ymd_opt(y, m, own).into_iter().collect()
    }
    fn year(&self, y: i32, first: NaiveDate) -> Vec<NaiveDate> {
        let Some(from) = NaiveDate::from_ymd_opt(y, 1, 1) else { return vec![] };
        let len = if from.leap_year() { 366 } else { 365 };
        if !self.by_year_day.is_empty() {
            return from.iter_days().take(len as usize).filter(|d| self.year_day_ok(*d) && self.month_ok(*d) && self.weekday_ok(*d) && self.month_day_ok(*d)).collect();
        }
        if self.by_month.is_empty() && !self.by_day.is_empty() {
            return self.weekdays(from, len).into_iter().filter(|d| self.month_day_ok(*d)).collect();
        }
        if self.by_month.is_empty() && self.by_month_day.is_empty() {
            return NaiveDate::from_ymd_opt(y, first.month(), first.day()).into_iter().collect();
        }
        let months: Vec<u32> = if self.by_month.is_empty() { (1..=12).collect() } else { self.by_month.clone() };
        months.into_iter().flat_map(|m| self.month(y, m, first.day())).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cal(body: &str) -> Calendar {
        Calendar::parse(&format!("BEGIN:VCALENDAR\r\nX-WR-CALNAME:일\r\n 정\r\n{}\r\nEND:VCALENDAR", body.replace('\n', "\r\n"))).unwrap()
    }
    fn ms(s: &str) -> i64 {
        DateTime::parse_from_rfc3339(s).unwrap().timestamp_millis()
    }
    fn starts(c: &Calendar, a: &str, b: &str) -> Vec<i64> {
        c.events(ms(a), ms(b)).iter().map(|e| e.start).collect()
    }
    #[test]
    fn reads_text_zones_and_lengths() {
        let c = cal("BEGIN:VEVENT\nUID:1\nSUMMARY:점심\\, 회의\nLOCATION:1층\\n안내\nDTSTART;TZID=Korea Standard Time:20270104T120000\nDURATION:PT1H30M\nBEGIN:VALARM\nSUMMARY:x\nEND:VALARM\nEND:VEVENT");
        assert_eq!(c.name, "일정");
        assert_eq!(c.events(0, 4_000_000_000_000), vec![Event { title: "점심, 회의".into(), location: "1층".into(), start: ms("2027-01-04T12:00:00+09:00"), end: ms("2027-01-04T13:30:00+09:00"), all_day: false }]);
        assert!(Calendar::parse("<html>sign in</html>").is_none());
    }
    #[test]
    fn repeats_with_changes() {
        let c = cal("BEGIN:VEVENT\nUID:a\nSUMMARY:Standup\nDTSTART;TZID=America/New_York:20270301T090000\nDTEND;TZID=America/New_York:20270301T091500\nRRULE:FREQ=WEEKLY;BYDAY=MO\nEXDATE;TZID=America/New_York:20270308T090000\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nSUMMARY:Moved\nRECURRENCE-ID;TZID=America/New_York:20270315T090000\nDTSTART;TZID=America/New_York:20270316T100000\nDTEND;TZID=America/New_York:20270316T101500\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nSTATUS:CANCELLED\nRECURRENCE-ID:20270322T130000Z\nDTSTART:20270322T130000Z\nEND:VEVENT");
        // The clocks change on 14 March, and 9:00 stays 9:00.
        assert_eq!(starts(&c, "2027-03-01T00:00:00Z", "2027-04-01T00:00:00Z"), [ms("2027-03-01T14:00:00Z"), ms("2027-03-16T14:00:00Z"), ms("2027-03-29T13:00:00Z")]);
    }
    #[test]
    fn all_day_events_follow_this_computer() {
        let c = cal("BEGIN:VEVENT\nUID:b\nSUMMARY:Trip\nDTSTART;VALUE=DATE:20270105\nDTEND;VALUE=DATE:20270108\nRRULE:FREQ=YEARLY;UNTIL=20290105\nEXDATE;VALUE=DATE:20280105\nEND:VEVENT");
        let e = c.events(0, 4_000_000_000_000);
        assert_eq!(e.len(), 2);
        assert!(e.iter().all(|e| e.all_day && e.end - e.start == 3 * 86_400_000));
        assert_eq!(e[0].start, local_ms(&Local, NaiveDate::from_ymd_opt(2027, 1, 5).unwrap().and_time(NaiveTime::MIN)));
    }
    #[test]
    fn long_events_and_edges() {
        let c = cal("BEGIN:VEVENT\nUID:c\nDTSTART:20270101T000000Z\nDTEND:20270111T000000Z\nRRULE:FREQ=MONTHLY;COUNT=2\nEND:VEVENT");
        assert_eq!(starts(&c, "2027-01-10T00:00:00Z", "2027-01-12T00:00:00Z").len(), 1);
        assert_eq!(starts(&c, "2027-01-11T00:00:00Z", "2027-01-12T00:00:00Z").len(), 0);
        assert_eq!(starts(&c, "2027-02-01T00:00:00Z", "2028-01-12T00:00:00Z").len(), 1);
    }
    #[test]
    fn impossible_rules_end() {
        let c = cal("BEGIN:VEVENT\nUID:d\nDTSTART:20270101T000000Z\nRRULE:FREQ=MONTHLY;BYMONTH=2;BYMONTHDAY=30;COUNT=3\nEND:VEVENT\nBEGIN:VEVENT\nUID:e\nDTSTART:99990101T000000Z\nRRULE:FREQ=YEARLY;INTERVAL=9999\nEND:VEVENT");
        assert!(starts(&c, "2027-01-01T00:00:00Z", "2030-01-01T00:00:00Z").is_empty());
    }
    /// Rules and expected dates made by tests/rules.py with python-dateutil.
    #[test]
    fn agrees_with_dateutil() {
        let mut n = 0;
        for l in include_str!("../tests/rules.txt").lines() {
            let f: Vec<&str> = l.split('|').collect();
            let t = |s: &str| NaiveDateTime::parse_from_str(s, "%Y%m%dT%H%M%S").unwrap();
            let r = Rule::parse(f[1], Zone::Named(Tz::UTC), false).unwrap();
            let got: Vec<String> = r.between(t(f[0]), t(f[2]), t(f[3])).iter().map(|d| d.format("%Y%m%d").to_string()).collect();
            assert_eq!(got.join(","), f[4], "{l}");
            n += 1;
        }
        assert!(n > 1000);
    }
}
