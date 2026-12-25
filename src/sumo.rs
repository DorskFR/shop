//! Grand sumo tournaments (本場所) sold through チケット大相撲 (sumo.pia.jp), the
//! Japan Sumo Association's official channel, and チケットぴあ (t.pia.jp), which
//! shares its stock. Read-only: buying needs a login.

use std::time::Duration;

use anyhow::{Context, Result, bail};
use scraper::{ElementRef, Html, Selector};

use crate::{
    fetch::Fetcher,
    pia::{self, TicketPage},
    tickets::{
        Availability, Date, Day, Event, Resale, SaleGroup, Seat, Source, Status, halfwidth,
        scan_dates, squash, yen,
    },
};

pub const SITE: &str = "https://sumo.pia.jp";
pub const MONTHS: [u32; 6] = [1, 3, 5, 7, 9, 11];
const SAME_DAY: &str = "当日券 (same-day tickets) are sold only at the venue box office, and not at all for days that sell out in advance.";
const MATRIX: &str = "Seats marked source=summary come from the 販売状況 table, refreshed on weekdays at 11:00 and 17:00 JST only.";

pub fn info_url(month: u32) -> String {
    format!("{SITE}/sumo{month:02}.jsp")
}

pub fn buy_url(month: u32) -> String {
    format!("{SITE}/ticket{month:02}.jsp")
}

pub fn prices_url(month: u32) -> String {
    format!("{SITE}/seat{month:02}.jsp")
}

pub fn vacant_url(month: u32) -> String {
    format!("{SITE}/vacant/va{month:02}.jsp")
}

pub fn resale_url() -> String {
    format!("{SITE}/guide/resale.jsp")
}

fn names(month: u32) -> (&'static str, &'static str) {
    match month {
        1 => ("一月場所", "Hatsu basho"),
        3 => ("三月場所", "Haru basho"),
        5 => ("五月場所", "Natsu basho"),
        7 => ("七月場所", "Nagoya basho"),
        9 => ("九月場所", "Aki basho"),
        11 => ("十一月場所", "Kyushu basho"),
        _ => ("場所", "basho"),
    }
}

fn sel(s: &str) -> Selector {
    Selector::parse(s).expect("static selector")
}

fn text(e: ElementRef) -> String {
    squash(&halfwidth(&e.text().collect::<String>()))
}

fn page_text(html: &str) -> String {
    let doc = Html::parse_document(html);
    let body = doc.select(&sel("body")).next();
    body.map(text).unwrap_or_default()
}

#[derive(Debug, PartialEq, Eq)]
pub struct Schedule {
    pub start: Date,
    pub end: Date,
    pub general_sale: Option<Date>,
}

/// Every `日程：… 一般発売日：…` block in the page, in order.
pub fn parse_schedules(html: &str) -> Vec<Schedule> {
    let text = page_text(html);
    let mut out = Vec::new();
    for part in text.split("日程").skip(1) {
        let (range, sale) = part.split_once("一般発売日").unwrap_or((part, ""));
        let dates = scan_dates(range);
        let [start, end, ..] = dates[..] else {
            continue;
        };
        if end < start || end.days() - start.days() > 31 {
            continue;
        }
        let general_sale = scan_dates(sale.split("日程").next().unwrap_or_default())
            .first()
            .copied();
        out.push(Schedule {
            start,
            end,
            general_sale,
        });
    }
    out
}

#[derive(Debug)]
pub struct InfoPage {
    pub title: Option<String>,
    pub schedule: Option<Schedule>,
    pub venue: Option<String>,
}

pub fn parse_info(html: &str) -> InfoPage {
    let doc = Html::parse_document(html);
    let title = doc
        .select(&sel("h2.page_ttl"))
        .next()
        .map(text)
        .map(|t| t.trim_end_matches("チケット情報").to_string());
    let venue = doc
        .select(&sel("span"))
        .map(text)
        .find_map(|t| t.strip_prefix("会場:").map(|v| v.trim().to_string()))
        .filter(|v| !v.is_empty());
    InfoPage {
        title,
        schedule: parse_schedules(html).into_iter().next(),
        venue,
    }
}

fn event(month: u32, s: &Schedule, title: Option<String>, venue: Option<String>) -> Event {
    let (ja, en) = names(month);
    Event {
        id: format!("{}-{:02}", s.start.year, s.start.month),
        name: title.unwrap_or_else(|| format!("令和{}年{ja}", s.start.year - 2018)),
        name_en: Some(format!("{en} {}", s.start.year)),
        venue,
        start: s.start,
        end: s.end,
        general_sale: s.general_sale,
        url: info_url(month),
        buy_url: buy_url(month),
        prices_url: Some(prices_url(month)),
        availability_url: Some(vacant_url(month)),
    }
}

/// Basho known to the site: the current one per month from its info page, plus the
/// later ones the top page announces (dates and sale date only, the venue is the
/// month's usual one).
pub fn merge(top: &[Schedule], infos: &[(u32, InfoPage)]) -> Vec<Event> {
    let mut out: Vec<Event> = Vec::new();
    for (month, info) in infos {
        if let Some(s) = &info.schedule {
            out.push(event(*month, s, info.title.clone(), info.venue.clone()));
        }
    }
    for s in top {
        if out.iter().any(|e| e.start == s.start) {
            continue;
        }
        let month = s.start.month;
        let venue = infos
            .iter()
            .find(|(m, _)| *m == month)
            .and_then(|(_, i)| i.venue.clone());
        out.push(event(month, s, None, venue));
    }
    out.sort_by_key(|e| e.start);
    out
}

fn fetch_page(fetcher: &Fetcher, url: &str) -> Result<String> {
    pia::fetch(fetcher, url)
}

pub fn ticket_pia_url(month: u32) -> String {
    format!("https://w.pia.jp/t/sumo-{month:02}/")
}

pub fn list(fetcher: &Fetcher, include_past: bool) -> Result<Vec<Event>> {
    let top = parse_schedules(&fetch_page(fetcher, &format!("{SITE}/"))?);
    let mut infos = Vec::new();
    for m in MONTHS {
        infos.push((m, parse_info(&fetch_page(fetcher, &info_url(m))?)));
    }
    let mut events = merge(&top, &infos);
    if events.is_empty() {
        bail!("no basho dates on {SITE} (layout changed?)");
    }
    if !include_past {
        let today = Date::today_jst();
        events.retain(|e| e.end >= today);
    }
    Ok(events)
}

/// `2027-01`, `2027-01-20` (the basho running that day), `1`, `01`, `jan`,
/// `january`, `hatsu`; empty means the next basho that has not ended.
pub fn pick<'a>(events: &'a [Event], arg: Option<&str>) -> Result<&'a Event> {
    let Some(arg) = arg.map(str::trim).filter(|a| !a.is_empty()) else {
        return events
            .first()
            .ok_or_else(|| anyhow::anyhow!("no upcoming basho listed"));
    };
    let a = arg.to_ascii_lowercase();
    if let Some(d) = Date::parse(&a) {
        return events
            .iter()
            .find(|e| e.start <= d && d <= e.end)
            .ok_or_else(|| anyhow::anyhow!("no basho runs on {d}"));
    }
    if let Some(e) = events.iter().find(|e| e.id == a) {
        return Ok(e);
    }
    let month = match a.as_str() {
        "jan" | "january" | "hatsu" | "一月" => Some(1),
        "mar" | "march" | "haru" | "osaka" | "三月" => Some(3),
        "may" | "natsu" | "五月" => Some(5),
        "jul" | "july" | "nagoya" | "七月" => Some(7),
        "sep" | "september" | "aki" | "九月" => Some(9),
        "nov" | "november" | "kyushu" | "fukuoka" | "十一月" => Some(11),
        n => n.trim_end_matches('月').parse::<u32>().ok(),
    };
    month
        .and_then(|m| events.iter().find(|e| e.start.month == m))
        .ok_or_else(|| {
            anyhow::anyhow!(
                "unknown basho {arg:?}: use YYYY-MM, a date, a month number or a name (hatsu, haru, natsu, nagoya, aki, kyushu)"
            )
        })
}

/// Seat-group links on `ticketMM.jsp`: label and `select_type.ds` URL.
pub fn parse_buy_groups(html: &str) -> Vec<(String, String)> {
    let doc = Html::parse_document(html);
    let mut out: Vec<(String, String)> = Vec::new();
    for a in doc.select(&sel("a[href*=\"select_type.ds\"]")) {
        let href = a.value().attr("href").unwrap_or_default();
        let url = url::Url::parse(SITE)
            .and_then(|b| b.join(href))
            .map_or_else(|_| href.to_string(), String::from);
        if !out.iter().any(|(_, u)| *u == url) {
            out.push((text(a), url));
        }
    }
    out
}

/// [`parse_buy_groups`], but a page without a group is an error while the sale is on.
pub fn sale_groups(html: &str, event: &Event, today: Date) -> Result<Vec<(String, String)>> {
    let groups = parse_buy_groups(html);
    let on_sale = event.general_sale.is_some_and(|g| g <= today) && today <= event.end;
    if groups.is_empty() && on_sale {
        bail!(
            "{}: no seat groups although the general sale is open (layout changed?)",
            event.buy_url
        );
    }
    Ok(groups)
}

#[derive(Debug)]
pub struct PriceRow {
    pub name: String,
    pub tiers: Vec<(String, u64)>,
}

/// `seatMM.jsp`: each seat class with its 平日 / 土日祝 / 14日目・千秋楽 prices.
pub fn parse_prices(html: &str) -> Vec<PriceRow> {
    let doc = Html::parse_document(html);
    let mut out = Vec::new();
    for tr in doc.select(&sel("tr")) {
        let (Some(name), Some(price)) = (
            tr.select(&sel("td.seat_name")).next(),
            tr.select(&sel("td.seat_price")).next(),
        ) else {
            continue;
        };
        let mut tiers = Vec::new();
        for line in price.text() {
            let line = halfwidth(line);
            let Some((tier, rest)) = line.split_once('：').or_else(|| line.split_once(':')) else {
                continue;
            };
            if let Some(p) = yen(rest) {
                tiers.push((tier.split_whitespace().collect::<String>(), p));
            }
        }
        out.push(PriceRow {
            name: text(name),
            tiers,
        });
    }
    out
}

fn tier_price(row: &PriceRow, last_days: bool, weekend: bool) -> Option<u64> {
    let find = |keys: &[&str]| {
        keys.iter()
            .find_map(|k| row.tiers.iter().find(|(t, _)| t == k).map(|(_, p)| *p))
    };
    let p = if last_days {
        find(&["14日目・千秋楽", "土日祝", "全日程"])
    } else if weekend {
        find(&["土日祝", "祝日", "全日程"])
    } else {
        find(&["平日", "全日程"])
    };
    p.or_else(|| row.tiers.first().map(|(_, p)| *p))
}

#[derive(Debug)]
pub struct Matrix {
    pub title: String,
    pub dates: Vec<(u32, u32, bool)>,
    pub rows: Vec<MatrixRow>,
}

#[derive(Debug)]
pub struct MatrixRow {
    pub name: String,
    pub cells: Vec<(Status, Option<String>)>,
}

fn matrix_status(class: &str) -> Option<Status> {
    match class {
        "maru" => Some(Status::Available),
        "sankaku" => Some(Status::Few),
        "batsu" => Some(Status::SoldOut),
        "dash" => Some(Status::NotOnSale),
        _ => None,
    }
}

/// `vacant/vaMM.jsp`: the day × seat-class summary table, without days between two basho.
pub fn parse_matrix(html: &str) -> Result<Matrix> {
    let doc = Html::parse_document(html);
    let table = doc
        .select(&sel("table.table_scroll"))
        .next()
        .context("no seat summary table in the page (layout changed?)")?;
    let title = doc
        .select(&sel("h2, h3, p"))
        .map(text)
        .find(|t| t.contains("令和") && t.contains("場所"))
        .unwrap_or_default();
    let mut dates = Vec::new();
    if let Some(tr) = table.select(&sel("tr.bg_gr")).next() {
        for td in tr.select(&sel("td")) {
            let t: String = text(td).split_whitespace().collect();
            if let Some((m, rest)) = t.split_once('/') {
                let d: String = rest.chars().take_while(char::is_ascii_digit).collect();
                if let (Ok(m), Ok(d)) = (m.parse(), d.parse()) {
                    dates.push((m, d, t.contains('祝')));
                }
            }
        }
    }
    let mut rows = Vec::new();
    let (mut group, mut left) = (None::<String>, 0usize);
    for tr in table.select(&sel("tr")) {
        let cells: Vec<_> = tr
            .select(&sel("td"))
            .filter_map(|td| {
                let st = matrix_status(td.value().attr("class")?)?;
                let href = td
                    .select(&sel("a"))
                    .next()
                    .and_then(|a| a.value().attr("href"))
                    .map(str::to_string);
                Some((st, href))
            })
            .collect();
        if cells.is_empty() {
            continue;
        }
        let ths: Vec<_> = tr.select(&sel("th")).collect();
        let name = match ths.as_slice() {
            [g, n] => {
                let span: usize = g
                    .value()
                    .attr("rowspan")
                    .and_then(|r| r.parse().ok())
                    .unwrap_or(1);
                group = Some(text(*g));
                left = span.saturating_sub(1);
                text(*n)
            }
            [n] if n.value().attr("colspan").is_some() => {
                group = None;
                left = 0;
                text(*n)
            }
            [n] => {
                let name = text(*n);
                if left == 0 {
                    group = None;
                } else {
                    left -= 1;
                }
                name
            }
            _ => continue,
        };
        let name = match &group {
            Some(g) if name.starts_with("マス") && g.ends_with("人用") => {
                format!("{}{name}", g.trim_end_matches('用'))
            }
            _ => name,
        };
        rows.push(MatrixRow { name, cells });
    }
    Ok(Matrix { title, dates, rows })
}

/// Name used to match the same seat class across pages.
pub fn seat_key(name: &str) -> String {
    let s: String = halfwidth(name)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let s = s.strip_prefix("2階").unwrap_or(&s).replace("付き", "付");
    let s = match s.find('席') {
        Some(i) => &s[..i],
        None => s.split('(').next().unwrap_or(&s),
    };
    s.to_string()
}

fn day_label(n: usize, total: usize) -> String {
    match n {
        1 => "初日".to_string(),
        n if n == total => "千秋楽".to_string(),
        8 if total == 15 => "中日".to_string(),
        n => format!("{n}日目"),
    }
}

fn reiwa_year(title: &str) -> Option<i32> {
    let t = halfwidth(title);
    let rest = &t[t.find("令和")? + "令和".len()..];
    let n: String = rest
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    n.parse::<i32>().ok().map(|y| y + 2018)
}

/// First Monday after the general sale. A Monday holiday would push it a day; holidays are not tracked.
pub fn resale_opens(general_sale: Date) -> Date {
    let wd = general_sale.weekday();
    let ahead = (8 - wd) % 7;
    general_sale.add_days(if ahead == 0 { 7 } else { ahead } as i64)
}

pub struct Sources<'a> {
    pub groups: &'a [(String, String, TicketPage)],
    pub matrix: Option<&'a Matrix>,
    pub prices: &'a [PriceRow],
}

pub fn build(event: &Event, src: &Sources, today: Date) -> Availability {
    let total = (event.end.days() - event.start.days() + 1).max(1) as usize;
    let matrix = src.matrix.filter(|m| {
        reiwa_year(&m.title).is_none_or(|y| y == event.start.year)
            && m.dates
                .first()
                .is_some_and(|(mo, d, _)| (*mo, *d) == (event.start.month, event.start.day))
    });
    let in_event = |d: Date| event.start <= d && d <= event.end;
    let live: Vec<_> = src
        .groups
        .iter()
        .filter(|(_, _, p)| p.performances.iter().any(|p| in_event(p.date)))
        .collect();

    let mut days = Vec::new();
    for i in 0..total {
        let date = event.start.add_days(i as i64);
        let n = i + 1;
        let mut seats = Vec::new();
        let mut open = None;
        let mut holiday = false;
        for (group, url, page) in &live {
            let Some(perf) = page.performances.iter().find(|p| p.date == date) else {
                continue;
            };
            open = open.or_else(|| perf.time.clone());
            holiday |= perf.holiday;
            for s in &perf.seats {
                seats.push(Seat {
                    name: s.name.clone(),
                    group: Some(group.clone()),
                    price: s.price,
                    price_text: Some(s.price_text.clone()),
                    status: s.status,
                    source: Source::Live,
                    url: Some(url.clone()),
                });
            }
        }
        if let Some(m) = matrix {
            holiday |= m.dates.get(i).is_some_and(|(_, _, h)| *h);
            let last_days = n + 1 >= total;
            for row in &m.rows {
                let key = seat_key(&row.name);
                if seats.iter().any(|s| seat_key(&s.name) == key) {
                    continue;
                }
                let Some((status, href)) = row.cells.get(i) else {
                    continue;
                };
                let price = src
                    .prices
                    .iter()
                    .find(|p| seat_key(&p.name) == key)
                    .and_then(|p| tier_price(p, last_days, holiday || date.is_weekend()));
                seats.push(Seat {
                    name: row.name.clone(),
                    group: None,
                    price,
                    price_text: None,
                    status: *status,
                    source: Source::Summary,
                    url: href.clone().or_else(|| event.availability_url.clone()),
                });
            }
        }
        days.push(Day {
            date,
            weekday: date.weekday_ja(),
            label: day_label(n, total),
            open,
            available: seats.iter().any(|s| s.status.buyable()),
            buy_url: event.buy_url.clone(),
            seats,
        });
    }

    let groups = live
        .iter()
        .map(|(name, url, page)| SaleGroup {
            name: name.clone(),
            url: url.clone(),
            sale: page.sale.clone(),
            state: page.state.clone(),
            sale_start: page.sale_start.clone(),
        })
        .collect();
    let sale_open =
        !live.is_empty() && event.general_sale.is_none_or(|g| g <= today) && today <= event.end;
    let mut notes = Vec::new();
    if live.is_empty() {
        notes.push(match event.general_sale {
            Some(g) if g > today => {
                format!("General sale opens {g}; seat status is not published before that.")
            }
            _ => "The seller lists no seat groups for this basho yet.".to_string(),
        });
    }
    notes.push(
        "Buying needs a free チケット大相撲 or チケットぴあ login; the URLs lead to the public sales pages."
            .to_string(),
    );
    if days
        .iter()
        .any(|d| d.seats.iter().any(|s| s.source == Source::Summary))
    {
        notes.push(MATRIX.to_string());
    }
    notes.push(SAME_DAY.to_string());

    Availability {
        event: event.clone(),
        sale_open,
        login_required_to_buy: true,
        groups,
        resale: Some(Resale {
            opens: event.general_sale.map(resale_opens),
            url: resale_url(),
            rules: "Official 定価リセール: face value plus the seller's fees, first come first served, credit card only, login needed. Listings appear on each group's sales page under リセール情報.".to_string(),
        }),
        notes,
        days,
    }
}

/// Keeps the seat classes whose name contains `seat` and, with `buyable`, only seats
/// on sale and days that have one. A day's `available` then speaks of what is left.
pub fn filter_seats(days: &mut Vec<Day>, seat: Option<&str>, buyable: bool) {
    let seat = seat.map(seat_key);
    for d in days.iter_mut() {
        d.seats.retain(|s| {
            (!buyable || s.status.buyable())
                && seat
                    .as_ref()
                    .is_none_or(|k| seat_key(&s.name).contains(k.as_str()))
        });
        d.available = d.seats.iter().any(|s| s.status.buyable());
    }
    if buyable {
        days.retain(|d| !d.seats.is_empty());
    }
}

/// `大相撲一月場所〈マス席〉 | 一般発売（１人マス）` into `チケットぴあ マス席 一般発売(1人マス)`.
pub fn ticket_pia_group(title: &str) -> String {
    let t = halfwidth(title);
    let kind = t.split_once('〈').and_then(|(_, r)| r.split_once('〉'));
    let tail = match (t.rsplit_once('|'), kind) {
        (Some((_, tail)), _) => tail.trim(),
        (None, Some((_, after))) => after.trim(),
        (None, None) => t.trim(),
    };
    [Some("チケットぴあ"), kind.map(|(k, _)| k), Some(tail)]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn availability(fetcher: &Fetcher, event: &Event, ticket_pia: bool) -> Result<Availability> {
    let month = event.start.month;
    let today = Date::today_jst();
    let links = sale_groups(&fetch_page(fetcher, &event.buy_url)?, event, today)?;
    let mut groups = Vec::new();
    for (name, link) in links {
        let url = match pia::codes(&link) {
            Some((e, r)) => pia::info_url(SITE, &e, &r),
            None => link,
        };
        let page = pia::parse_ticket_information(&fetch_page(fetcher, &url)?)
            .with_context(|| format!("{name}: {url}"))?;
        groups.push((name, url, page));
    }
    if ticket_pia {
        let event_page = fetch_page(fetcher, &ticket_pia_url(month))?;
        for url in pia::release_links(&event_page, pia::TICKET_PIA) {
            std::thread::sleep(Duration::from_secs(2));
            let page = pia::parse_ticket_information(&fetch_page(fetcher, &url)?)
                .with_context(|| url.clone())?;
            if page.performances.iter().all(|p| p.seats.is_empty()) {
                continue;
            }
            groups.push((ticket_pia_group(&page.title), url, page));
        }
    }
    let matrix = parse_matrix(&fetch_page(fetcher, &vacant_url(month))?)
        .with_context(|| vacant_url(month))?;
    let prices = parse_prices(&fetch_page(fetcher, &prices_url(month))?);
    Ok(build(
        event,
        &Sources {
            groups: &groups,
            matrix: Some(&matrix),
            prices: &prices,
        },
        today,
    ))
}
