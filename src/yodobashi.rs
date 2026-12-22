use anyhow::{Context, Result, anyhow, bail};
use scraper::{ElementRef, Html, Selector};
use serde::Serialize;
use serde_json::Value;

use crate::{
    curl::{As, Browser},
    fetch::{FetchError, Fetcher},
    product::{self, Connector, Product, Query, SearchPage, Sort, Window},
    tickets::squash,
};

const SITE: &str = "https://www.yodobashi.com";
const NAME: &str = "Yodobashi";
const PAGE_SIZE: u32 = 48;

pub struct Yodobashi;

#[derive(Debug, Serialize)]
pub struct Stock {
    pub id: String,
    pub url: String,
    pub stores: Vec<Store>,
}

#[derive(Debug, Serialize)]
pub struct Store {
    pub name: String,
    pub prefecture: &'static str,
    pub address: Option<String>,
    pub in_stock: bool,
    /// The shop's own words: 在庫あり, 在庫残少, お取り寄せ, 在庫なし
    pub stock: String,
    pub on_display: bool,
    pub price: Option<u64>,
    pub points: Option<u64>,
    pub pickup: Option<String>,
    pub hours: Option<String>,
    pub url: String,
}

pub fn sort_param(sort: Sort) -> Result<Option<&'static str>> {
    Ok(match sort {
        Sort::Relevance => None,
        Sort::PriceAsc => Some("SELL_PRICE_ASC"),
        Sort::PriceDesc => Some("SELL_PRICE_DESC"),
        Sort::Newest => Some("NEW_ARRIVAL_RANKING"),
        Sort::Reviews => return Err(product::unsupported_sort(NAME, sort)),
    })
}

pub fn search_url(query: &Query, site_page: u32) -> Result<String> {
    let path = match site_page {
        0 | 1 => String::new(),
        n => format!("p{n}/"),
    };
    let mut url = url::Url::parse(&format!("{SITE}/{path}"))?;
    url.query_pairs_mut()
        .append_pair("word", query.text.trim())
        .extend_pairs(sort_param(query.sort)?.map(|s| ("sorttyp", s)));
    Ok(url.into())
}

pub fn product_url(id: &str) -> String {
    format!("{SITE}/product/{id}/")
}

pub fn stock_url(id: &str) -> String {
    format!("{SITE}/ws/api/ec/storestocks/?sku={id}&invisibleStoreStock=1")
}

/// An 18-digit product number, or a URL that holds one.
pub fn parse_id(input: &str) -> Option<String> {
    input
        .split(|c: char| !c.is_ascii_digit())
        .find(|run| run.len() == 18)
        .map(str::to_string)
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

fn number(s: &str) -> Option<u64> {
    let digits: String = s
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit() || *c == ',')
        .filter(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

fn stocked(label: &str) -> Option<bool> {
    if ["在庫あり", "在庫残少"].iter().any(|s| label.contains(s)) {
        Some(true)
    } else if ["在庫なし", "販売終了", "販売を終了", "予定数", "品切"]
        .iter()
        .any(|s| label.contains(s))
    {
        Some(false)
    } else {
        None
    }
}

/// `rate4_25` in the class of a star icon.
fn rating(root: ElementRef) -> Option<f64> {
    root.select(&sel("[class*='iconStar']"))
        .flat_map(|e| e.value().classes())
        .find_map(|c| c.strip_prefix("rate")?.replace('_', ".").parse().ok())
}

pub fn parse_search(html: &str) -> Result<SearchPage> {
    let doc = Html::parse_document(html);
    let root = doc.root_element();
    let head = first(root, ".numOfSearch").ok_or_else(|| {
        anyhow!("{NAME}: the search page has no result count (layout changed, or a refusal)")
    })?;
    // the no-result page fills up with recommendations
    if root.select(&sel(".noResult")).next().is_some() {
        return Ok(SearchPage {
            total: Some(0),
            page: 1,
            items: Vec::new(),
        });
    }
    let total = head
        .rsplit_once('で')
        .and_then(|(_, count)| number(count))
        .or_else(|| number(&head));
    let items: Vec<Product> = root
        .select(&sel(".productListTile[data-sku]"))
        .filter_map(tile)
        .collect();
    if items.is_empty() {
        bail!("{NAME}: no products on the search page (layout changed?)");
    }
    Ok(SearchPage {
        total,
        page: 1,
        items,
    })
}

fn tile(el: ElementRef) -> Option<Product> {
    let id = el.value().attr("data-sku")?.to_string();
    let paragraphs = sel(".pName p");
    let mut names = el.select(&paragraphs).filter_map(text);
    let (brand, name) = match (names.next(), names.next()) {
        (Some(brand), Some(name)) => (Some(brand), name),
        (Some(name), None) => (None, name),
        _ => return None,
    };
    let mut p = Product {
        url: product_url(&id),
        price: first(el, ".productPrice").and_then(|t| number(&t)),
        rating: rating(el),
        rating_count: first(el, ".valueAvg span").and_then(|t| number(&t)),
        image: el
            .select(&sel(".pImg img"))
            .next()
            .and_then(|i| i.value().attr("src"))
            .map(str::to_string),
        id,
        name,
        brand,
        ..Product::default()
    };
    for li in el.select(&sel(".pInfo li")) {
        let Some(line) = text(li) else { continue };
        if li.select(&sel(".productPrice")).next().is_some() {
            continue;
        }
        if li.select(&sel(".goldPoint")).next().is_some() {
            p.details.push(("points".into(), points(&line)));
        } else if line.contains("お届け") {
            p.details.push(("delivery".into(), line));
        } else {
            p.in_stock = p.in_stock.or_else(|| stocked(&line));
            p.badges.push(line);
        }
    }
    if let Some(n) = first(el, ".storeStockLink").and_then(|t| number(&t)) {
        p.details.push(("stores with stock".into(), n.to_string()));
    }
    Some(p)
}

/// `118 ゴールドポイント（10％還元）` as `118（10％還元）`.
fn points(line: &str) -> String {
    line.replace("ゴールドポイント", "")
        .split_whitespace()
        .collect()
}

pub fn parse_item(html: &str, id: &str) -> Result<Product> {
    let doc = Html::parse_document(html);
    let root = doc.root_element();
    let title = root.select(&sel("#products_maintitle")).next();
    let title = title.ok_or_else(|| {
        anyhow!("{NAME}: the product page has no title (layout changed, or a refusal)")
    })?;
    let name = first(title, "[itemprop='name']")
        .or_else(|| text(title))
        .context("the product has no name")?;
    let stock = first(root, "#salesInfoTxt");
    let mut details = Vec::new();
    if let Some(n) = first(root, "#js_scl_pointValue") {
        let rate = first(root, "#js_scl_pointrate").unwrap_or_default();
        details.push(("points".into(), format!("{n}{rate}")));
    }
    if let Some(message) = first(root, "#js_scl_message") {
        let line = message.split('［').next().unwrap_or_default().trim();
        details.push(("delivery".into(), line.to_string()));
    }
    let mut label = None;
    for row in root.select(&sel("#js_specArea .specTbl tr")) {
        // the last row links to other products instead of describing this one
        if row.select(&sel(".breadcrumbs")).next().is_some() {
            continue;
        }
        label = first(row, "th").or(label);
        if let (Some(k), Some(v)) = (&label, first(row, "td")) {
            details.push((k.clone(), v));
        }
    }
    let (crumbs, label) = (sel(".breadcrumbs, .breadcrumb"), sel("[itemprop='name']"));
    let categories = root
        .select(&crumbs)
        .take(1)
        .flat_map(|b| b.select(&label))
        .filter_map(text)
        .filter(|c| c != "トップ" && c != "ヨドバシ.com")
        .collect();
    Ok(Product {
        url: product_url(id),
        id: id.to_string(),
        name,
        brand: first(title, "[itemprop='brand']"),
        price: first(root, "#js_scl_unitPrice").and_then(|t| number(&t)),
        in_stock: stock.as_deref().and_then(stocked),
        badges: stock.into_iter().collect(),
        categories,
        details,
        description: first(root, "#pinfo_productSummury"),
        image: root
            .select(&sel("#mainImg"))
            .next()
            .and_then(|i| i.value().attr("src"))
            .map(str::to_string),
        ..Product::default()
    })
}

pub fn parse_stock(body: &str, id: &str) -> Result<Stock> {
    let v: Value = serde_json::from_str(body)
        .with_context(|| format!("{NAME}: the stock answer is not JSON"))?;
    if v["status"] != "0" {
        return Err(FetchError::NotFound(format!("{NAME} product {id}")).into());
    }
    let stores = v["data"]["stores"]
        .as_array()
        .with_context(|| format!("{NAME}: the stock answer has no stores"))?;
    Ok(Stock {
        id: id.to_string(),
        url: format!("{SITE}/ec/product/stock/{id}/"),
        stores: stores.iter().filter_map(store).collect(),
    })
}

fn store(v: &Value) -> Option<Store> {
    let c = &v["common"];
    let detail = &v["details"][0];
    let string = |v: &Value| v.as_str().map(squash).filter(|s| !s.is_empty());
    let ready = &c["receiptStatus"];
    let pickup = match (string(&ready["timeMsg"]), string(&ready["msg"])) {
        (Some(when), rest) => Some(format!("{when}{}", rest.unwrap_or_default())),
        _ => string(&ready["naMsg"]),
    };
    let today = &detail["businessHours"][0];
    let clock = |v: &Value| {
        Some(format!(
            "{}:{}",
            v.as_str()?.get(..2)?,
            v.as_str()?.get(2..4)?
        ))
    };
    Some(Store {
        name: string(&detail["name"])?,
        prefecture: prefecture(c["location"]["prefectureCode"].as_str().unwrap_or("")),
        address: string(&c["location"]["address"]),
        in_stock: c["stockExists"].as_bool().unwrap_or(false),
        stock: string(&c["stockMsg"]).unwrap_or_else(|| "unknown".into()),
        on_display: c["onDisplay"].as_bool().unwrap_or(false),
        price: string(&c["price"]).and_then(|t| number(&t)),
        points: string(&c["point"]).and_then(|t| number(&t)),
        pickup,
        hours: match today["isOpen"].as_bool() {
            Some(false) => Some("closed today".into()),
            _ => clock(&today["openTime"])
                .zip(clock(&today["closeTime"]))
                .map(|(open, close)| format!("{open}-{close}")),
        },
        url: string(&c["url"])?,
    })
}

fn prefecture(code: &str) -> &'static str {
    const NAMES: [&str; 47] = [
        "北海道",
        "青森県",
        "岩手県",
        "宮城県",
        "秋田県",
        "山形県",
        "福島県",
        "茨城県",
        "栃木県",
        "群馬県",
        "埼玉県",
        "千葉県",
        "東京都",
        "神奈川県",
        "新潟県",
        "富山県",
        "石川県",
        "福井県",
        "山梨県",
        "長野県",
        "岐阜県",
        "静岡県",
        "愛知県",
        "三重県",
        "滋賀県",
        "京都府",
        "大阪府",
        "兵庫県",
        "奈良県",
        "和歌山県",
        "鳥取県",
        "島根県",
        "岡山県",
        "広島県",
        "山口県",
        "徳島県",
        "香川県",
        "愛媛県",
        "高知県",
        "福岡県",
        "佐賀県",
        "長崎県",
        "熊本県",
        "大分県",
        "宮崎県",
        "鹿児島県",
        "沖縄県",
    ];
    code.parse::<usize>()
        .ok()
        .and_then(|n| NAMES.get(n.wrapping_sub(1)))
        .copied()
        .unwrap_or("")
}

fn id_of(input: &str) -> Result<String> {
    parse_id(input).ok_or_else(|| anyhow!("not a Yodobashi product number or URL: {input}"))
}

/// Stock per store; `store` keeps the stores whose name, prefecture or address contains it.
pub fn stock(verbose: bool, id_or_url: &str, near: Option<&str>, only: bool) -> Result<Stock> {
    let id = id_of(id_or_url)?;
    let page = product_url(&id);
    let answer = Browser::new(NAME, verbose)?.get(&stock_url(&id), As::Script { from: &page })?;
    let mut stock = parse_stock(&answer.body, &id)?;
    stock.stores.retain(|s| {
        (!only || s.in_stock)
            && near.is_none_or(|n| {
                s.name.contains(n)
                    || s.prefecture.contains(n)
                    || s.address.as_deref().is_some_and(|a| a.contains(n))
            })
    });
    Ok(stock)
}

impl Connector for Yodobashi {
    fn search(&self, fetcher: &Fetcher, query: &Query) -> Result<SearchPage> {
        let w: Window = product::window(NAME, query.page, query.limit, PAGE_SIZE)?;
        let mut browser = Browser::new(NAME, fetcher.verbose)?;
        let mut total = None;
        let items = w.collect(|n| {
            let page = parse_search(&browser.get(&search_url(query, n)?, As::Page)?.body)?;
            total = total.or(page.total);
            Ok(page.items)
        })?;
        Ok(SearchPage {
            total,
            page: query.page.max(1),
            items,
        })
    }

    fn item(&self, fetcher: &Fetcher, id_or_url: &str) -> Result<Product> {
        let id = id_of(id_or_url)?;
        let page = Browser::new(NAME, fetcher.verbose)?.get(&product_url(&id), As::Page)?;
        parse_item(&page.body, &id)
    }
}
