use serde::{Serialize, Serializer};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

const WEEKDAYS: [&str; 7] = ["日", "月", "火", "水", "木", "金", "土"];

impl Date {
    pub fn new(year: i32, month: u32, day: u32) -> Option<Self> {
        let d = Self { year, month, day };
        ((1..=12).contains(&month) && day >= 1 && Self::from_days(d.days()) == d).then_some(d)
    }

    /// `YYYY-MM-DD`, `YYYY/MM/DD` or `YYYYMMDD`.
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        let parts: Vec<&str> = s.split(['-', '/']).collect();
        let (y, m, d) = match parts.as_slice() {
            [y, m, d] => (*y, *m, *d),
            [ymd] if ymd.len() == 8 => (&ymd[..4], &ymd[4..6], &ymd[6..]),
            _ => return None,
        };
        Self::new(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?)
    }

    pub fn today_jst() -> Self {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        Self::from_days((secs + 9 * 3600).div_euclid(86_400))
    }

    /// Days since 1970-01-01.
    pub fn days(self) -> i64 {
        let y = i64::from(self.year) - i64::from(self.month <= 2);
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let m = i64::from(self.month);
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(self.day) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    pub fn from_days(z: i64) -> Self {
        let z = z + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
        Self { year, month, day }
    }

    pub fn add_days(self, n: i64) -> Self {
        Self::from_days(self.days() + n)
    }

    /// 0 = Sunday.
    pub fn weekday(self) -> usize {
        (self.days() + 4).rem_euclid(7) as usize
    }

    pub fn weekday_ja(self) -> &'static str {
        WEEKDAYS[self.weekday()]
    }

    pub fn is_weekend(self) -> bool {
        matches!(self.weekday(), 0 | 6)
    }
}

impl std::fmt::Display for Date {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

impl Serialize for Date {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Available,
    Few,
    Lottery,
    SoldOut,
    NotOffered,
    NotOnSale,
    Unknown,
}

impl Status {
    pub fn buyable(self) -> bool {
        matches!(self, Status::Available | Status::Few | Status::Lottery)
    }

    pub fn mark(self) -> &'static str {
        match self {
            Status::Available => "○",
            Status::Few => "△",
            Status::Lottery => "抽",
            Status::SoldOut => "×",
            Status::NotOffered => "—",
            Status::NotOnSale => "-",
            Status::Unknown => "?",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Status::Available => "available",
            Status::Few => "few left",
            Status::Lottery => "lottery",
            Status::SoldOut => "sold out",
            Status::NotOffered => "not offered",
            Status::NotOnSale => "not on sale",
            Status::Unknown => "unknown",
        }
    }
}

/// Where a seat status came from: the live sales page, or a summary table the
/// seller refreshes on a schedule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Live,
    Summary,
}

/// A run of dated performances: a tournament, a concert tour, an exhibition.
#[derive(Debug, Clone, Serialize)]
pub struct Event {
    pub id: String,
    pub name: String,
    pub name_en: Option<String>,
    pub venue: Option<String>,
    pub start: Date,
    pub end: Date,
    pub general_sale: Option<Date>,
    pub url: String,
    pub buy_url: String,
    pub prices_url: Option<String>,
    pub availability_url: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SaleGroup {
    pub name: String,
    pub url: String,
    pub sale: Option<String>,
    pub state: Option<String>,
    pub sale_start: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Seat {
    pub name: String,
    pub group: Option<String>,
    pub price: Option<u64>,
    pub price_text: Option<String>,
    pub status: Status,
    pub source: Source,
    pub url: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Day {
    pub date: Date,
    pub weekday: &'static str,
    pub label: String,
    pub open: Option<String>,
    pub available: bool,
    pub buy_url: String,
    pub seats: Vec<Seat>,
}

#[derive(Debug, Serialize)]
pub struct Availability {
    pub event: Event,
    pub sale_open: bool,
    pub login_required_to_buy: bool,
    pub groups: Vec<SaleGroup>,
    pub resale: Option<Resale>,
    pub notes: Vec<String>,
    pub days: Vec<Day>,
}

#[derive(Debug, Serialize)]
pub struct Resale {
    pub opens: Option<Date>,
    pub url: String,
    pub rules: String,
}

/// Full-width ASCII and the ideographic space to their ASCII forms.
pub fn halfwidth(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '\u{3000}' | '\u{00A0}' => ' ',
            _ => c,
        })
        .collect()
}

pub fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Every `[YYYY年]M月D日` date in `text`, in order. Dates without a year take the
/// previous year seen, moved forward when the month wraps.
pub fn scan_dates(text: &str) -> Vec<Date> {
    let text = halfwidth(text);
    let mut out: Vec<Date> = Vec::new();
    let (mut year, mut month): (Option<i32>, Option<u32>) = (None, None);
    let mut explicit = false;
    let mut num = String::new();
    for c in text.chars() {
        if c.is_ascii_digit() {
            num.push(c);
            continue;
        }
        let n: Option<u32> = num.parse().ok();
        num.clear();
        match (c, n) {
            ('年', Some(n)) => {
                year = Some(n as i32);
                explicit = true;
                month = None;
            }
            ('月', Some(n)) => month = Some(n),
            ('日', Some(n)) => {
                if let (Some(y), Some(m)) = (year, month) {
                    let y = match out.last() {
                        Some(p) if !explicit && m < p.month => y + 1,
                        _ => y,
                    };
                    if let Some(d) = Date::new(y, m, n) {
                        year = Some(d.year);
                        out.push(d);
                    }
                }
                explicit = false;
                month = None;
            }
            _ => {}
        }
    }
    out
}

/// First amount followed by 円 in `text`, e.g. `80,000円`.
pub fn yen(text: &str) -> Option<u64> {
    let text = halfwidth(text);
    let i = text.find('円')?;
    let digits: String = text[..i]
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit() || *c == ',')
        .filter(char::is_ascii_digit)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    digits.parse().ok()
}
