//! ローチケ (l-tike.com): Universal Studios Japan passes. Reads public pages, buys nothing.

use anyhow::{Context, Result, anyhow, bail};
use scraper::{ElementRef, Html, Selector};
use serde::Serialize;
use serde_json::Value;

use crate::{
    curl::{As, Browser},
    fetch::FetchError,
    tickets::{Date, Day, Seat, Source, Status, squash},
};

const NAME: &str = "Lawson Ticket";
const SITE: &str = "https://l-tike.com";
const EXPRESS: &str = "https://l-tike.com/leisure/usj/express_pass/";
const STUDIO: &str = "https://l-tike.com/leisure/usj/studio_pass/";
/// Each date asked for costs one request, at one request per second.
pub const MAX_DATES: usize = 10;

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Pass {
    pub name: String,
    /// From-prices per age group; the price depends on the date.
    pub prices: Vec<(String, u64)>,
    pub attractions: Vec<String>,
    pub sales: Vec<SalePage>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct SalePage {
    /// What `shop ltike days` takes
    pub id: String,
    pub note: Option<String>,
    pub url: String,
}

#[derive(Debug, Serialize)]
pub struct PassDays {
    pub id: String,
    pub name: String,
    pub venue: Option<String>,
    pub url: String,
    pub sales: Vec<Sale>,
    pub days: Vec<Day>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Sale {
    pub from: Date,
    pub to: Date,
    /// The site's own words, e.g. 発売中
    pub state: String,
    pub period: Option<String>,
    #[serde(skip)]
    form: SaleForm,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct SaleForm {
    name: String,
    venue: String,
    lcode: String,
    schedule: String,
    method: String,
    venue_code: String,
    pf_key: String,
}

/// One day of a sale's calendar.
#[derive(Debug, PartialEq, Eq)]
pub struct Slot {
    pub date: Date,
    pub time: String,
    pub status: Status,
    pub key: String,
    pub venue_code: String,
}

/// Which days to show.
#[derive(Default)]
pub struct Filter {
    pub dates: Vec<Date>,
    pub from: Option<Date>,
    pub to: Option<Date>,
    pub available: bool,
}

impl Filter {
    fn wants(&self, d: Date) -> bool {
        (self.dates.is_empty() || self.dates.contains(&d))
            && self.from.is_none_or(|f| d >= f)
            && self.to.is_none_or(|t| d <= t)
    }

    fn overlaps(&self, sale: &Sale) -> bool {
        self.from.is_none_or(|f| sale.to >= f)
            && self.to.is_none_or(|t| sale.from <= t)
            && (self.dates.is_empty()
                || self.dates.iter().any(|d| (sale.from..=sale.to).contains(d)))
    }
}

fn sel(css: &str) -> Selector {
    Selector::parse(css).expect("valid selector")
}

fn text(el: ElementRef) -> Option<String> {
    let t = squash(&el.text().collect::<String>());
    (!t.is_empty()).then_some(t)
}

fn first(root: ElementRef, css: &str) -> Option<String> {
    root.select(&sel(css)).next().and_then(text)
}

fn yen(s: &str) -> Option<u64> {
    let (_, after) = s.split_once(['￥', '¥'])?;
    let digits: String = after
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == ',')
        .filter(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// `2027/1/1(金) ～ 2027/1/31(日)`; a single day is its own end.
fn period(s: &str) -> Option<(Date, Date)> {
    let mut dates = s
        .split(|c: char| !(c.is_ascii_digit() || c == '/'))
        .filter_map(Date::parse);
    let from = dates.next()?;
    Some((from, dates.next().unwrap_or(from)))
}

/// `express4mkcth` or the L-code `50056`, or a l-tike.com URL that holds one.
pub fn parse_id(input: &str) -> Option<String> {
    let input = input.trim();
    let id = match (input.split_once("/st1/"), input.split_once("lcd=")) {
        (Some((_, rest)), _) | (_, Some((_, rest))) => rest.split(['/', '?', '&', '#']).next()?,
        _ => input,
    };
    let valid = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    valid.then(|| id.to_string())
}

fn is_lcode(id: &str) -> bool {
    id.len() == 5 && id.bytes().all(|b| b.is_ascii_digit())
}

pub fn sale_url(id: &str) -> String {
    if is_lcode(id) {
        format!("{SITE}/search/?lcd={id}")
    } else {
        format!("{SITE}/st1/{id}")
    }
}

pub fn parse_passes(html: &str) -> Vec<Pass> {
    let doc = Html::parse_document(html);
    let mut passes: Vec<Pass> = Vec::new();
    for card in doc.select(&sel(".mdc-card")) {
        let sales: Vec<SalePage> = card
            .select(&sel("a.usj_btn_microcv[href]"))
            .filter_map(|a| {
                let id = parse_id(a.value().attr("href")?)?;
                let note = a
                    .children()
                    .find_map(|n| n.value().as_text().map(|t| squash(t)));
                Some(SalePage {
                    url: sale_url(&id),
                    note: note.filter(|n| !n.is_empty()),
                    id,
                })
            })
            .collect();
        let Some(name) = first(card, ".usj_cardHeading h3").filter(|_| !sales.is_empty()) else {
            continue;
        };
        let rows = sel(".usj_ticketList_price");
        let prices = card.select(&rows).filter_map(|p| {
            Some((
                first(p, "dt")?.replace(' ', ""),
                first(p, "dd").as_deref().and_then(yen)?,
            ))
        });
        passes.push(Pass {
            prices: prices.collect(),
            attractions: card
                .select(&sel(".usj_express_attractionBlock p"))
                .filter_map(text)
                .collect(),
            sales,
            name,
        });
    }
    passes
}

/// Every pass on sale, Express Passes first.
pub fn passes(verbose: bool) -> Result<Vec<Pass>> {
    let mut browser = Browser::new(NAME, verbose)?;
    let mut all = parse_passes(&browser.get(EXPRESS, As::Page)?.body);
    all.extend(parse_passes(
        &browser.get(STUDIO, As::Link { from: EXPRESS })?.body,
    ));
    if all.is_empty() {
        bail!("{NAME}: no passes on the USJ pages (layout changed?)");
    }
    Ok(all)
}

/// `var <name>_0 = "value";` in the script of a sale row.
fn js_var(script: &str, name: &str) -> Option<String> {
    let at = script.find(&format!("var {name}_"))?;
    let value = script[at..].split_once('"')?.1;
    Some(value.split_once('"')?.0.to_string())
}

/// The sales listed on `/st1/<id>`, usually one per month.
pub fn parse_sales(html: &str) -> Result<Vec<Sale>> {
    let doc = Html::parse_document(html);
    let mut sales = Vec::new();
    let mut days = None;
    for row in doc.select(&sel("#searchDetaile tr")) {
        days = first(row, "td").as_deref().and_then(period).or(days);
        let (Some(state), Some((from, to))) = (first(row, "#r_ENTRY_STS"), days) else {
            continue;
        };
        let script: String = row.select(&sel("script")).flat_map(|s| s.text()).collect();
        let var = |name| js_var(&script, name).unwrap_or_default();
        sales.push(Sale {
            from,
            to,
            state,
            period: first(row, "#r_ENTRY_TERM"),
            form: SaleForm {
                name: var("pfName"),
                venue: var("baseVenueName"),
                lcode: var("lcode"),
                schedule: var("scheduleNo"),
                method: var("entryMthd"),
                venue_code: var("baseVenueCd"),
                pf_key: var("pfKey"),
            },
        });
    }
    if sales.is_empty() {
        bail!("{NAME}: no sale periods on the page (layout changed?)");
    }
    Ok(sales)
}

fn days_page_url(id: &str, f: &SaleForm) -> Result<String> {
    let base = format!("{SITE}/st1/{id}/Tt/Ttg050selectdayseatcount/index");
    let fields = [
        ("c_LCODE", &f.lcode),
        ("c_SCHEDULE_NO", &f.schedule),
        ("c_ENTRY_MTHD", &f.method),
        ("c_BASE_VENUE_CD", &f.venue_code),
        ("c_PF_KEY", &f.pf_key),
        ("c_PF_BASE_VENUE_NAME", &f.venue),
        ("c_PF_NAME", &f.name),
    ];
    Ok(url::Url::parse_with_params(&base, fields)?.into())
}

/// The hidden fields and addresses the page's own script uses to load the calendar.
#[derive(Debug, PartialEq, Eq)]
pub struct DaysPage {
    pub fields: Vec<(String, String)>,
    pub calendar_url: String,
    pub day_url: String,
}

pub fn parse_days_page(html: &str) -> Result<DaysPage> {
    let doc = Html::parse_document(html);
    let hidden = |css: &str| -> Vec<(String, String)> {
        doc.select(&sel(css))
            .filter_map(|i| {
                let v = i.value();
                Some((v.attr("name")?.to_string(), v.attr("value")?.to_string()))
            })
            .collect()
    };
    let fields = hidden("form[id^='saleMethod_'] input[type='hidden']");
    let address = |name: &str| {
        hidden(&format!("input[name='{name}']"))
            .into_iter()
            .map(|(_, url)| url)
            // these requests carry the session's cookies: never to another site
            .find(|url| url.starts_with("https://l-tike.com/"))
            .with_context(|| format!("{NAME}: the day page has no {name} (layout changed?)"))
    };
    if fields.is_empty() {
        bail!("{NAME}: the day page has no sale form (layout changed?)");
    }
    Ok(DaysPage {
        fields,
        calendar_url: address("c_AJAXPFDAYCALENDER_URL")?,
        day_url: address("c_AJAXPFDAYCALENDARSELECT_URL")?,
    })
}

/// The month a sale's calendar opens on, and whether other months exist.
pub fn parse_calendar(html: &str) -> Result<(Vec<Slot>, bool)> {
    let var = |name: &str| {
        let after = html.split_once(&format!("var {name}"))?.1;
        let value = after.split_once('=')?.1.split_once(';')?.0;
        Some(value.trim().trim_matches('"').to_string())
    };
    let number = |name: &str| var(name).and_then(|v| v.parse::<u32>().ok());
    let (Some(year), Some(month)) = (number("dispYear"), number("dispMonth")) else {
        bail!("{NAME}: the calendar has no month (layout changed?)");
    };
    let events = html
        .split_once("var dispEvent")
        .and_then(|(_, rest)| Some(&rest[rest.find('{')?..]))
        .and_then(|json| {
            serde_json::Deserializer::from_str(json)
                .into_iter::<serde_json::Map<String, Value>>()
                .next()?
                .ok()
        })
        .with_context(|| format!("{NAME}: the calendar has no days (layout changed?)"))?;
    let year = i32::try_from(year)?;
    let mut slots = Vec::new();
    for (day, entries) in &events {
        let Some(date) = day.parse().ok().and_then(|d| Date::new(year, month, d)) else {
            continue;
        };
        for e in entries.as_array().into_iter().flatten() {
            let string = |k: &str| e[k].as_str().unwrap_or_default().to_string();
            slots.push(Slot {
                date,
                time: string("Time").replace("--:--", ""),
                status: match e["Status"].as_str() {
                    Some("Many") => Status::Available,
                    Some("Few") => Status::Few,
                    Some("SoldOut") => Status::SoldOut,
                    Some("cancel" | "Hyphen") => Status::NotOnSale,
                    _ => Status::Unknown,
                },
                key: string("PfKey"),
                venue_code: string("BaseVenueCd"),
            });
        }
    }
    slots.sort_by_key(|s| s.date);
    let more = ["backMonthDispFlg", "nextMonthDispFlg"]
        .iter()
        .any(|f| var(f).as_deref() == Some("1"));
    Ok((slots, more))
}

/// Entry times of one day with their price.
pub fn parse_day(html: &str) -> Vec<(String, Option<u64>, Status)> {
    let doc = Html::parse_document(html);
    doc.select(&sel(".modalTicketSelectG li"))
        .filter_map(|li| {
            let class = |c: &str| li.value().classes().any(|x| x.starts_with(c));
            let status = if class("bgCircle") {
                Status::Available
            } else if class("bgTriangle") {
                Status::Few
            } else if class("bgCross") {
                Status::SoldOut
            } else if class("bgBar") {
                Status::NotOnSale
            } else {
                Status::Unknown
            };
            Some((
                crate::tickets::halfwidth(&first(li, "form p span")?),
                first(li, "small").as_deref().and_then(yen),
                status,
            ))
        })
        .collect()
}

fn day(date: Date, url: &str, seats: Vec<Seat>) -> Day {
    Day {
        date,
        weekday: date.weekday_ja(),
        label: String::new(),
        open: None,
        available: seats.iter().any(|s| s.status.buyable()),
        buy_url: url.to_string(),
        seats,
    }
}

fn seat(name: String, price: Option<u64>, status: Status) -> Seat {
    Seat {
        name,
        group: None,
        price,
        price_text: None,
        status,
        source: Source::Live,
        url: None,
    }
}

/// Days on sale of one pass: state per day, and the price of the dates asked for.
pub fn days(verbose: bool, input: &str, filter: &Filter) -> Result<PassDays> {
    let id = parse_id(input).ok_or_else(|| anyhow!("not a {NAME} pass id or URL: {input}"))?;
    if filter.dates.len() > MAX_DATES {
        bail!("at most {MAX_DATES} dates at once: each one is a request");
    }
    let mut browser = Browser::new(NAME, verbose)?;
    let mut res = if is_lcode(&id) {
        let page = browser.get(&sale_url(&id), As::Page)?;
        parse_lcode(&page.body, &id)?
    } else {
        express_days(&mut browser, &id, filter)?
    };
    res.days
        .retain(|d| filter.wants(d.date) && (!filter.available || d.available));
    res.days.sort_by_key(|d| d.date);
    Ok(res)
}

fn express_days(browser: &mut Browser, id: &str, filter: &Filter) -> Result<PassDays> {
    let url = sale_url(id);
    let sales = parse_sales(&browser.get(&url, As::Link { from: EXPRESS })?.body)?;
    let mut res = PassDays {
        id: id.to_string(),
        name: sales[0].form.name.clone(),
        venue: Some(sales[0].form.venue.clone()).filter(|v| !v.is_empty()),
        url: url.clone(),
        days: Vec::new(),
        notes: Vec::new(),
        sales,
    };
    let open = |s: &&Sale| filter.overlaps(s) && s.state.contains("発売中");
    for sale in res.sales.iter().filter(open) {
        let page_url = days_page_url(id, &sale.form)?;
        let page = parse_days_page(&browser.get(&page_url, As::Link { from: &url })?.body)?;
        let via = As::Script { from: &page_url };
        let calendar = browser.post(&page.calendar_url, via, &page.fields)?;
        let (slots, more) = parse_calendar(&calendar.body)?;
        if more {
            res.notes.push(format!(
                "the calendar of {} to {} has other months, not shown",
                sale.from, sale.to
            ));
        }
        for slot in slots.into_iter().filter(|s| filter.wants(s.date)) {
            let mut seats = Vec::new();
            if !filter.dates.is_empty() {
                let mut form = page.fields.clone();
                form.push(("selectPfKey".into(), slot.key));
                form.push(("selectBaseVenueCd".into(), slot.venue_code));
                let answer = browser.post(&page.day_url, via, &form)?;
                seats = parse_day(&answer.body)
                    .into_iter()
                    .map(|(name, price, status)| seat(name, price, status))
                    .collect();
            }
            if seats.is_empty() {
                seats.push(seat(slot.time, None, slot.status));
            }
            res.days.push(day(slot.date, &url, seats));
        }
    }
    if filter.dates.is_empty() && !res.days.is_empty() {
        res.notes
            .push("the price depends on the date: ask for one with --date".into());
    }
    Ok(res)
}

/// A search result page: the dates on sale, without a state per day.
pub fn parse_lcode(html: &str, id: &str) -> Result<PassDays> {
    let doc = Html::parse_document(html);
    let button = format!(".entryBtn[data-lcode='{id}']");
    let summary = doc
        .select(&sel(".prfSummaryItem"))
        .find(|r| r.select(&sel(&button)).next().is_some())
        .ok_or_else(|| FetchError::NotFound(format!("{NAME}: L-code {id} is not on sale")))?;
    let url = sale_url(id);
    let mut res = PassDays {
        id: id.to_string(),
        name: first(summary, ".ResultBox__title").unwrap_or_default(),
        venue: None,
        url: url.clone(),
        sales: Vec::new(),
        days: Vec::new(),
        notes: vec!["the site shows neither price nor seats per day for this pass".into()],
    };
    for row in summary.select(&sel(".prfItem")) {
        let Some(b) = row.select(&sel(&button)).next() else {
            continue;
        };
        res.venue = b.value().attr("data-basevenuename").map(squash);
        let dates: Vec<Date> = b
            .value()
            .attr("data-prfdate")
            .unwrap_or_default()
            .split(',')
            .filter_map(Date::parse)
            .collect();
        let state = first(row, ".ResultBox__status").unwrap_or_else(|| "unknown".into());
        let (Some(from), Some(to)) = (dates.iter().min(), dates.iter().max()) else {
            continue;
        };
        res.sales.push(Sale {
            from: *from,
            to: *to,
            period: first(row, "#receiptDat"),
            form: SaleForm::default(),
            state: state.clone(),
        });
        let status = if state.contains("発売中") {
            Status::Available
        } else {
            Status::NotOnSale
        };
        res.days.extend(
            dates
                .into_iter()
                .map(|d| day(d, &url, vec![seat(state.clone(), None, status)])),
        );
    }
    Ok(res)
}
