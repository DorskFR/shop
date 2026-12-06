//! Train routes from Yahoo!乗換案内 (transit.yahoo.co.jp), read from the
//! `__NEXT_DATA__` JSON of the search result page.

use anyhow::{Context, Result, bail};
use scraper::{Html, Selector};
use serde::Serialize;
use serde_json::Value;

use crate::{
    fetch::{FetchError, Fetcher},
    tickets::{Date, halfwidth},
};

pub const SITE: &str = "https://transit.yahoo.co.jp";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    Fast,
    Changes,
    Cheap,
}

impl Sort {
    pub fn code(self) -> u8 {
        match self {
            Sort::Fast => 0,
            Sort::Cheap => 1,
            Sort::Changes => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateTime {
    pub date: Date,
    pub hour: u32,
    pub minute: u32,
}

impl DateTime {
    pub fn now_jst() -> Self {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64)
            + 9 * 3600;
        let mins = secs.rem_euclid(86_400) / 60;
        Self {
            date: Date::from_days(secs.div_euclid(86_400)),
            hour: (mins / 60) as u32,
            minute: (mins % 60) as u32,
        }
    }

    /// `YYYY-MM-DDTHH:MM`, `YYYY-MM-DD HH:MM`, or `HH:MM` on `today`.
    pub fn parse(s: &str, today: Date) -> Option<Self> {
        let s = s.trim();
        let (date, time) = match s.split_once(['T', ' ']) {
            Some((d, t)) => (Date::parse(d)?, t.trim()),
            None => (today, s),
        };
        let (h, m) = time.split_once(':')?;
        let (hour, minute) = (h.parse().ok()?, m.parse().ok()?);
        (hour < 24 && minute < 60).then_some(Self { date, hour, minute })
    }
}

impl std::fmt::Display for DateTime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {:02}:{:02}", self.date, self.hour, self.minute)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Depart(DateTime),
    Arrive(DateTime),
    FirstTrain(Date),
    LastTrain(Date),
}

impl When {
    fn code(self) -> u8 {
        match self {
            When::Depart(_) => 1,
            When::LastTrain(_) => 2,
            When::FirstTrain(_) => 3,
            When::Arrive(_) => 4,
        }
    }

    fn at(self) -> DateTime {
        match self {
            When::Depart(t) | When::Arrive(t) => t,
            When::FirstTrain(date) | When::LastTrain(date) => DateTime {
                date,
                hour: 0,
                minute: 0,
            },
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            When::Depart(_) => "depart",
            When::Arrive(_) => "arrive",
            When::FirstTrain(_) => "first_train",
            When::LastTrain(_) => "last_train",
        }
    }
}

pub struct Query<'a> {
    pub from: &'a str,
    pub to: &'a str,
    pub when: When,
    pub sort: Sort,
}

pub fn search_url(q: &Query) -> String {
    let t = q.when.at();
    let mut u = url::Url::parse(&format!("{SITE}/search/result")).expect("static url");
    u.query_pairs_mut()
        .append_pair("from", q.from)
        .append_pair("to", q.to)
        .append_pair("y", &t.date.year.to_string())
        .append_pair("m", &format!("{:02}", t.date.month))
        .append_pair("d", &format!("{:02}", t.date.day))
        .append_pair("hh", &t.hour.to_string())
        .append_pair("m1", &(t.minute / 10).to_string())
        .append_pair("m2", &(t.minute % 10).to_string())
        .append_pair("type", &q.when.code().to_string())
        .append_pair("s", &q.sort.code().to_string())
        .append_pair("ticket", "ic");
    u.to_string()
}

#[derive(Debug, Serialize)]
pub struct Search {
    pub from: String,
    pub to: String,
    pub when: &'static str,
    pub date: String,
    pub sort: Sort,
    pub url: String,
    pub ambiguous: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub from_candidates: Vec<Candidate>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub to_candidates: Vec<Candidate>,
    pub routes: Vec<Route>,
}

impl Search {
    pub fn ambiguous_inputs<'a>(&'a self, q: &Query<'a>) -> Vec<(&'a str, &'a [Candidate])> {
        [
            (q.from, self.from_candidates.as_slice()),
            (q.to, self.to_candidates.as_slice()),
        ]
        .into_iter()
        .filter(|(input, c)| is_ambiguous(input, c))
        .collect()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Candidate {
    pub name: String,
    pub label: String,
    pub code: String,
}

#[derive(Debug, Serialize)]
pub struct Route {
    pub number: usize,
    pub departure: String,
    pub arrival: String,
    pub duration_minutes: Option<u32>,
    pub on_board_minutes: Option<u32>,
    pub changes: u32,
    pub fare: Option<u64>,
    pub distance: Option<String>,
    pub fastest: bool,
    pub cheapest: bool,
    pub fewest_changes: bool,
    pub url: String,
    pub steps: Vec<Step>,
}

#[derive(Debug, Serialize)]
pub struct Step {
    pub line: String,
    pub walk: bool,
    pub color: Option<String>,
    pub direction: Option<String>,
    pub from: Stop,
    pub to: Stop,
    pub wait_minutes: Option<u32>,
    pub stop_count: usize,
    pub stops: Vec<Stop>,
    pub car_position: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Stop {
    pub station: String,
    pub time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
}

pub fn is_ambiguous(input: &str, candidates: &[Candidate]) -> bool {
    let input = input.trim();
    candidates.len() > 1
        && !candidates.iter().any(|c| {
            c.name == input || c.label == input || c.label.strip_suffix('駅') == Some(input)
        })
}

pub fn next_data(html: &str) -> Option<Value> {
    let doc = Html::parse_document(html);
    let sel = Selector::parse("script#__NEXT_DATA__").expect("static selector");
    let script = doc.select(&sel).next()?;
    serde_json::from_str(&script.text().collect::<String>()).ok()
}

fn s(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// `45分`, `1時間3分`, `2時間`.
pub fn minutes(text: &str) -> Option<u32> {
    let text = halfwidth(text);
    let (h, rest) = match text.split_once("時間") {
        Some((h, rest)) => (h.trim().parse::<u32>().ok()?, rest),
        None => (0, text.as_str()),
    };
    let m = match rest.trim().strip_suffix('分') {
        Some(m) => m.trim().parse::<u32>().ok()?,
        None if rest.trim().is_empty() && h > 0 => 0,
        None => return None,
    };
    Some(h * 60 + m)
}

fn clock(t: &str) -> Option<u32> {
    let (h, m) = t.split_once(':')?;
    Some(h.parse::<u32>().ok()? * 60 + m.parse::<u32>().ok()?)
}

fn gap(from: Option<&str>, to: Option<&str>) -> Option<u32> {
    let (a, b) = (clock(from?)?, clock(to?)?);
    Some((b + 24 * 60 - a) % (24 * 60))
}

fn candidates(v: &Value) -> Vec<Candidate> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            Some(Candidate {
                name: s(&c["name"])?,
                label: s(&c["label"]).unwrap_or_default(),
                code: s(&c["code"]).unwrap_or_default(),
            })
        })
        .collect()
}

fn platform(v: &Value) -> Option<String> {
    let parts: Vec<&str> = v.as_array()?.iter().filter_map(Value::as_str).collect();
    let first = parts.first()?.trim();
    (!first.is_empty() && first != "情報なし").then(|| parts.concat())
}

fn times(edge: &Value) -> (Option<String>, Option<String>) {
    let (mut arr, mut dep) = (None, None);
    for t in edge["timeInfo"].as_array().into_iter().flatten() {
        let time = s(&t["time"]);
        match t["type"].as_u64() {
            Some(1) => dep = time,
            Some(2 | 5) => arr = time,
            _ => {
                arr = time.clone();
                dep = time;
            }
        }
    }
    (arr, dep)
}

fn color(edge: &Value) -> Option<String> {
    let c = s(&edge["accessInfo"]["color"])?;
    let hex = c.trim_start_matches('#');
    (hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| format!("#{}", hex.to_ascii_lowercase()))
}

fn steps(edges: &[Value]) -> Vec<Step> {
    edges
        .windows(2)
        .map(|w| {
            let (e, next) = (&w[0], &w[1]);
            let (arrived, departs) = times(e);
            let (reached, _) = times(next);
            let walk = e["accessInfo"]["type"].as_u64() == Some(1);
            let rail = s(&e["railName"]).map(|r| halfwidth(&r)).unwrap_or_default();
            let line = s(&e["railNameExcludingDestination"])
                .map(|r| halfwidth(&r))
                .unwrap_or_else(|| rail.clone());
            let riding = &e["ridingPositionInfo"];
            let stops: Vec<Stop> = e["stopStationList"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|st| {
                    Some(Stop {
                        station: s(&st["name"])?,
                        time: s(&st["departureTime"]),
                        platform: None,
                    })
                })
                .collect();
            let first = e["indexType"].as_u64() == Some(0);
            Step {
                walk,
                color: if walk { None } else { color(e) },
                direction: s(&e["destination"]).map(|d| halfwidth(&d)),
                from: Stop {
                    station: s(&e["stationName"]).unwrap_or_default(),
                    time: departs.clone(),
                    platform: platform(&riding["departure"]),
                },
                to: Stop {
                    station: s(&next["stationName"]).unwrap_or_default(),
                    time: reached,
                    platform: platform(&riding["arrival"]),
                },
                wait_minutes: if first {
                    None
                } else {
                    gap(arrived.as_deref(), departs.as_deref())
                },
                stop_count: stops.len(),
                stops,
                car_position: riding["position"]
                    .as_array()
                    .and_then(|p| p.iter().find_map(s))
                    .map(|p| halfwidth(&p)),
                note: s(&e["preCautionalComment"]).map(|n| halfwidth(&n)),
                line,
            }
        })
        .collect()
}

fn route(number: usize, f: &Value, base: &str) -> Route {
    let sum = &f["summaryInfo"];
    let edges = f["edgeInfoList"].as_array().cloned().unwrap_or_default();
    let flag = |k: &str| sum[k].as_bool().unwrap_or(false);
    Route {
        number,
        departure: s(&sum["departureTime"]).unwrap_or_default(),
        arrival: s(&sum["arrivalTime"]).unwrap_or_default(),
        duration_minutes: s(&sum["totalTime"]).and_then(|t| minutes(&t)),
        on_board_minutes: s(&sum["timeOnBoard"]).and_then(|t| minutes(&t)),
        changes: s(&sum["transferCount"])
            .and_then(|c| c.parse().ok())
            .unwrap_or(0),
        fare: s(&sum["totalPrice"]).and_then(|p| p.replace(',', "").parse().ok()),
        distance: s(&sum["distance"]),
        fastest: flag("isFast"),
        cheapest: flag("isCheap"),
        fewest_changes: flag("isEasy"),
        url: format!("{base}#route{number:02}"),
        steps: steps(&edges),
    }
}

pub fn is_error_page(html: &str) -> bool {
    html.contains("障害が発生しているため")
}

pub fn parse(html: &str, q: &Query) -> Result<Search> {
    if is_error_page(html) {
        return Err(FetchError::Blocked("Yahoo!乗換案内: error page".into()).into());
    }
    let data = next_data(html).context("no __NEXT_DATA__ on the Yahoo!乗換案内 page")?;
    let navi = &data["props"]["pageProps"]["naviSearchParam"];
    if navi.is_null() {
        return Err(FetchError::NotFound(format!(
            "Yahoo!乗換案内 has no station matching {} or {}",
            q.from, q.to
        ))
        .into());
    }
    let others = &navi["otherQueryInfo"];
    let from_candidates = candidates(&others["fromList"]);
    let to_candidates = candidates(&others["toList"]);
    let ambiguous = is_ambiguous(q.from, &from_candidates) || is_ambiguous(q.to, &to_candidates);
    let url = search_url(q);
    let routes = if ambiguous {
        Vec::new()
    } else {
        navi["featureInfoList"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .map(|(i, f)| route(i + 1, f, &url))
            .collect()
    };
    let display = &navi["displayInfo"];
    let resolved = |key: &str, input: &str| {
        s(&display[key])
            .filter(|_| !ambiguous)
            .unwrap_or_else(|| input.to_string())
    };
    Ok(Search {
        from: resolved("fromName", q.from),
        to: resolved("toName", q.to),
        when: q.when.label(),
        date: match q.when {
            When::Depart(t) | When::Arrive(t) => t.to_string(),
            When::FirstTrain(d) | When::LastTrain(d) => d.to_string(),
        },
        sort: q.sort,
        url,
        ambiguous,
        from_candidates,
        to_candidates,
        routes,
    })
}

pub fn search(fetcher: &Fetcher, q: &Query) -> Result<Search> {
    let url = search_url(q);
    let r = fetcher.get(&url, &[("Accept-Language", "ja")])?;
    match r.status {
        403 | 429 | 503 => {
            return Err(FetchError::Blocked(format!("Yahoo!乗換案内: HTTP {}", r.status)).into());
        }
        s if s >= 400 => bail!("Yahoo!乗換案内: HTTP {s}"),
        _ => {}
    }
    let res = parse(&r.body, q)?;
    if !res.ambiguous && res.routes.is_empty() {
        return Err(FetchError::NotFound(format!("route from {} to {}", q.from, q.to)).into());
    }
    Ok(res)
}
