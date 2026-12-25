//! Pia's sales engine (`ticketInformation.do`), behind t.pia.jp and partner sites
//! such as sumo.pia.jp. The page lists every performance of a release with each
//! seat class, its price and a live status, without a login.

use std::time::Duration;

use anyhow::{Result, bail};
use scraper::{ElementRef, Html, Selector};

use crate::{
    fetch::{FetchError, Fetcher},
    tickets::{Date, Status, halfwidth, squash, yen},
};

pub const TICKET_PIA: &str = "https://t.pia.jp/pia";

#[derive(Debug)]
pub struct TicketPage {
    pub title: String,
    pub sale: Option<String>,
    pub state: Option<String>,
    pub sale_start: Option<String>,
    pub performances: Vec<Performance>,
}

#[derive(Debug)]
pub struct Performance {
    pub date: Date,
    pub holiday: bool,
    pub time: Option<String>,
    pub title: Option<String>,
    pub venue: Option<String>,
    pub seats: Vec<PiaSeat>,
}

#[derive(Debug)]
pub struct PiaSeat {
    pub name: String,
    pub price: Option<u64>,
    pub price_text: String,
    pub status: Status,
}

pub fn info_url(origin: &str, event_cd: &str, rls_cd: &str) -> String {
    format!("{origin}/ticketInformation.do?eventCd={event_cd}&rlsCd={rls_cd}")
}

/// `select_type.ds?eventCd=…&rlsCd=…` links redirect to `ticketInformation.do`.
pub fn codes(url: &str) -> Option<(String, String)> {
    let u = url::Url::parse(url).ok()?;
    let get = |k: &str| {
        u.query_pairs()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.into_owned())
    };
    Some((get("eventCd")?, get("rlsCd")?))
}

fn sel(s: &str) -> Selector {
    Selector::parse(s).expect("static selector")
}

fn text(e: ElementRef) -> String {
    squash(&halfwidth(&e.text().collect::<String>()))
}

pub fn status(class: &str) -> Status {
    match class
        .split_whitespace()
        .find(|c| c.starts_with("td_base_normal"))
    {
        Some("td_base_normal") => Status::Available,
        Some("td_base_normal_s") => Status::Few,
        Some("td_base_normal_lot") => Status::Lottery,
        Some("td_base_normal_out") => Status::SoldOut,
        Some("td_base_normal_no") => Status::NotOffered,
        _ => Status::Unknown,
    }
}

/// `2027/ 1/10(日) 08:45 開演` into the date, whether it is a holiday and the time.
fn parse_when(s: &str) -> Option<(Date, bool, Option<String>)> {
    let s: String = halfwidth(s).split_whitespace().collect();
    let (ymd, rest) = s.split_once('(')?;
    let mut it = ymd.split('/');
    let date = Date::new(
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
    )?;
    let (dow, after) = rest.split_once(')').unwrap_or((rest, ""));
    let time = after
        .find(':')
        .and_then(|i| after.get(i.checked_sub(2)?..i + 3))
        .map(str::to_string);
    Some((date, dow.contains('祝'), time))
}

/// `４人マスＳ席 80,000円 ※４名分` into the seat name and its price.
fn split_zone(label: &str) -> (String, Option<u64>) {
    let label = squash(&halfwidth(label));
    let price = yen(&label);
    let name = match label.find('円') {
        Some(i) => {
            let head = &label[..i];
            let cut = head
                .rfind(|c: char| !(c.is_ascii_digit() || c == ','))
                .map_or(0, |j| {
                    j + head[j..].chars().next().map_or(1, char::len_utf8)
                });
            head[..cut].trim().to_string()
        }
        None => label.clone(),
    };
    (name, price)
}

/// Pia's answer for a release that has no performance to sell.
const NO_PERFORMANCE: &str = "扱っている公演回はありません";

pub fn parse_ticket_information(html: &str) -> Result<TicketPage> {
    let doc = Html::parse_document(html);
    let y15 = doc
        .select(&sel(".Y15-event-datetime-header"))
        .next()
        .is_some();
    let page = if y15 {
        parse_y15(&doc)
    } else {
        parse_classic(&doc)
    };
    if page.performances.is_empty() && !html.contains(NO_PERFORMANCE) {
        bail!("no performances in the ticket page (layout changed?)");
    }
    Ok(page)
}

fn parse_classic(doc: &Html) -> TicketPage {
    let first = |s: &str| doc.select(&sel(s)).next().map(text);
    let sale_start = doc
        .select(&sel("#sale-kind p"))
        .map(text)
        .find(|t| t.contains("発売開始"))
        .map(|t| t.trim_start_matches("発売開始:").trim().to_string());

    let mut performances: Vec<(usize, Performance)> = Vec::new();
    for label in doc.select(&sel("label[id^=\"date_\"]")) {
        let Some(idx) = label
            .value()
            .id()
            .and_then(|id| id.strip_prefix("date_")?.parse::<usize>().ok())
        else {
            continue;
        };
        let Some((date, holiday, time)) = parse_when(&text(label)) else {
            continue;
        };
        let by_id = |prefix: &str| {
            doc.select(&sel(&format!("label#{prefix}_{idx}")))
                .next()
                .map(text)
                .filter(|t| !t.is_empty())
        };
        let mut seats = Vec::new();
        for td in doc.select(&sel(&format!("td[id^=\"{idx}_\"]"))) {
            let Some(zone) = td.select(&sel("label[id^=\"zone_name_\"]")).next() else {
                continue;
            };
            let price_text = text(zone);
            let (name, price) = split_zone(&price_text);
            seats.push(PiaSeat {
                name,
                price,
                price_text,
                status: status(td.value().attr("class").unwrap_or_default()),
            });
        }
        performances.push((
            idx,
            Performance {
                date,
                holiday,
                time,
                title: by_id("title"),
                venue: by_id("space"),
                seats,
            },
        ));
    }
    performances.sort_by_key(|(i, _)| *i);

    TicketPage {
        title: first("h1").unwrap_or_default(),
        sale: first("#sale-kind h2"),
        state: first("#sale-kind th.w83").filter(|t| !t.is_empty()),
        sale_start,
        performances: performances.into_iter().map(|(_, p)| p).collect(),
    }
}

/// Seat status on the t.pia.jp layout: the icon modifier, then its text. A seat
/// button without an icon is on sale.
pub fn y15_status(class: Option<&str>, label: &str) -> Status {
    let modifier = class
        .unwrap_or_default()
        .split_whitespace()
        .find_map(|c| c.strip_prefix("ticketSelect__icon--"));
    match (modifier, label) {
        (_, l) if l.contains("残りわずか") => Status::Few,
        (_, l) if l.contains("抽選") => Status::Lottery,
        (Some("few"), _) => Status::Few,
        (Some("close"), _) => Status::SoldOut,
        (None, "") => Status::Available,
        (_, l) if l.contains("空席あり") || l.contains("発売中") => Status::Available,
        _ => Status::Unknown,
    }
}

fn parse_y15(doc: &Html) -> TicketPage {
    let first = |s: &str| doc.select(&sel(s)).next().map(text);
    let sale_start = doc.select(&sel("dl.dataList")).find_map(|dl| {
        let dt = dl.select(&sel("dt")).next().map(text)?;
        (dt == "発売開始").then(|| dl.select(&sel("dd")).next().map(text))?
    });
    let mut performances = Vec::new();
    for section in doc.select(&sel("div.Y15-regular-section")) {
        let within = |s: &str| section.select(&sel(s)).next();
        let Some((date, holiday, _)) = within(".Y15-event-date").and_then(|e| parse_when(&text(e)))
        else {
            continue;
        };
        let time = within(".Y15-event-time")
            .map(text)
            .and_then(|t| t.split_whitespace().next().map(str::to_string));
        let title = within(".Y15-event-description").and_then(|d| {
            d.text()
                .map(str::trim)
                .find(|t| !t.is_empty())
                .map(halfwidth)
        });
        let venue = within(".Y15-event-site-place")
            .map(text)
            .map(|v| v.trim_start_matches("会場:").trim().to_string());
        let mut seats = Vec::new();
        for cell in section.select(&sel(".Y15-seet-info")) {
            let Some(label) = cell.select(&sel(".ticketSelect__text")).next() else {
                continue;
            };
            let icon = cell.select(&sel(".ticketSelect__icon")).next();
            let price_text = text(label);
            let (name, price) = split_zone(&price_text);
            seats.push(PiaSeat {
                name,
                price,
                price_text,
                status: y15_status(
                    icon.and_then(|i| i.value().attr("class")),
                    &icon.map(text).unwrap_or_default(),
                ),
            });
        }
        performances.push(Performance {
            date,
            holiday,
            time,
            title,
            venue,
            seats,
        });
    }
    TicketPage {
        title: first("h1.rsTitle__text").unwrap_or_default(),
        sale: first(".textLabel--title"),
        state: first(".textLabel--spBlock").filter(|t| !t.is_empty()),
        sale_start,
        performances,
    }
}

const BUSY: &str = "アクセスが集中しております";

pub fn is_busy(html: &str) -> bool {
    html.len() < 4096 && html.contains(BUSY)
}

/// Every `ticketInformation.do?eventCd=…&rlsCd=…` link on an event page.
pub fn release_links(html: &str, origin: &str) -> Vec<String> {
    let doc = Html::parse_document(html);
    let mut out: Vec<String> = Vec::new();
    for a in doc.select(&sel("a[href*=\"ticketInformation.do\"]")) {
        let href = a.value().attr("href").unwrap_or_default();
        if let Some((e, r)) = codes(&absolute(href, origin)) {
            let u = info_url(origin, &e, &r);
            if !out.contains(&u) {
                out.push(u);
            }
        }
    }
    out
}

fn absolute(href: &str, origin: &str) -> String {
    url::Url::parse(origin)
        .and_then(|b| b.join(href))
        .map_or_else(|_| href.to_string(), String::from)
}

/// GET a Pia page, retrying while Pia serves its "too busy" page.
pub fn fetch(fetcher: &Fetcher, url: &str) -> Result<String> {
    let mut wait = Duration::from_secs(3);
    for _ in 0..4 {
        let resp = fetcher.get(url, &[("Accept-Language", "ja")])?;
        match resp.status {
            404 => return Err(FetchError::NotFound(url.to_string()).into()),
            403 => return Err(FetchError::Blocked(format!("Pia: HTTP {}", resp.status)).into()),
            429 | 503 => {}
            s if s >= 400 => bail!("{url}: HTTP {s}"),
            _ if !is_busy(&resp.body) => return Ok(resp.body),
            _ => {}
        }
        if fetcher.verbose {
            eprintln!("shop: Pia is busy, retrying in {}s", wait.as_secs());
        }
        std::thread::sleep(wait);
        wait *= 2;
    }
    Err(FetchError::Blocked(format!("Pia: {BUSY} ({url})")).into())
}
