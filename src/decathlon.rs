use anyhow::{Context, Result, anyhow, bail};
use serde::Serialize;
use serde_json::{Value, json};

use crate::{
    fetch::{FetchError, Fetcher},
    next::{self, next_data, push_unique, text, yen},
    product::{self, Connector, Product, Query, SearchPage, Sort, Window},
};

pub const SITE: &str = "https://www.decathlon.co.jp";
const DEFAULT_LIMIT: u32 = 20;
const MAX_LIMIT: u32 = 100;
const FEW_LEFT: u64 = 3;

pub struct Decathlon;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Algolia {
    pub app_id: String,
    pub api_key: String,
    pub relevance: String,
    pub price_asc: String,
    pub price_desc: String,
    pub rating: String,
    pub newest: String,
}

impl Algolia {
    pub fn index_for(&self, sort: Sort) -> &str {
        match sort {
            Sort::Relevance => &self.relevance,
            Sort::PriceAsc => &self.price_asc,
            Sort::PriceDesc => &self.price_desc,
            Sort::Reviews => &self.rating,
            Sort::Newest => &self.newest,
        }
    }

    fn headers(&self) -> [(&str, &str); 3] {
        [
            ("Accept", "application/json"),
            ("X-Algolia-Application-Id", &self.app_id),
            ("X-Algolia-API-Key", &self.api_key),
        ]
    }
}

#[derive(Debug, Serialize)]
pub struct Subcategory {
    pub name: String,
    pub path: String,
    pub count: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct CategoryPage {
    pub id: String,
    pub name: String,
    pub url: String,
    pub subcategories: Vec<Subcategory>,
    #[serde(flatten)]
    pub results: SearchPage,
}

#[derive(Debug)]
pub struct CategoryInfo {
    pub id: String,
    pub name: String,
    pub url: String,
    pub subcategories: Vec<Subcategory>,
}

pub fn parse_config(html: &str) -> Result<Algolia> {
    let data = next_data(html).context("Decathlon: no __NEXT_DATA__ on the page")?;
    let rc = &data["runtimeConfig"];
    let get = |k: &str| {
        text(&rc[format!("NEXT_PUBLIC_ALGOLIA_{k}")])
            .with_context(|| format!("Decathlon: NEXT_PUBLIC_ALGOLIA_{k} missing from the page"))
    };
    let relevance = get("DEFAULT_INDEX")?;
    let or_default = |k: &str| get(k).unwrap_or_else(|_| relevance.clone());
    Ok(Algolia {
        app_id: get("APP_ID")?,
        api_key: get("APP_KEY")?,
        price_asc: or_default("PRICE_ASCENDING_INDEX"),
        price_desc: or_default("PRICE_DESCENDING_INDEX"),
        rating: or_default("RATING_DESCENDING_INDEX"),
        newest: or_default("CREATED_DATE_DESCENDING_INDEX"),
        relevance,
    })
}

pub fn search_window(query: &Query) -> Result<Window> {
    let size = query.limit.map_or(DEFAULT_LIMIT, |n| n.min(MAX_LIMIT));
    product::window("Decathlon", query.page, query.limit, size)
}

pub fn search_url(
    cfg: &Algolia,
    query: &Query,
    category: Option<&str>,
    site_page: u32,
    size: u32,
) -> Result<String> {
    let mut url = url::Url::parse(&format!(
        "https://{}-dsn.algolia.net/1/indexes/{}",
        cfg.app_id.to_ascii_lowercase(),
        cfg.index_for(query.sort)
    ))
    .context("building URL")?;
    {
        let mut q = url.query_pairs_mut();
        q.append_pair("query", query.text.trim())
            .append_pair("hitsPerPage", &size.to_string())
            .append_pair("page", &(site_page.max(1) - 1).to_string());
        if let Some(id) = category {
            q.append_pair(
                "facetFilters",
                &json!([format!("categoryIds:{id}")]).to_string(),
            );
        }
    }
    Ok(url.into())
}

pub fn search_urls(cfg: &Algolia, query: &Query, category: Option<&str>) -> Result<Vec<String>> {
    let w = search_window(query)?;
    w.pages()
        .map(|p| search_url(cfg, query, category, p, w.size))
        .collect()
}

pub fn site_url(path: &str) -> String {
    if path.starts_with("http") {
        path.to_string()
    } else {
        format!("{SITE}/{}", path.trim_start_matches('/'))
    }
}

pub fn product_url(id: &str) -> String {
    format!("{SITE}/p/{id}.html")
}

pub fn parse_id(input: &str) -> Option<String> {
    let input = input.trim();
    let candidate = match input.find("/p/") {
        Some(i) => {
            let rest = input[i + 3..].split(['?', '#']).next().unwrap_or("");
            let rest = rest.trim_end_matches('/');
            let rest = rest.strip_suffix(".html").unwrap_or(rest);
            rest.rsplit('-').next().unwrap_or("")
        }
        None => input,
    };
    (!candidate.is_empty()
        && candidate.len() <= 12
        && candidate.bytes().all(|b| b.is_ascii_digit()))
    .then(|| candidate.to_string())
}

pub fn category_url(input: &str) -> Result<String> {
    let input = input.trim();
    let path = match input.find("/c/") {
        Some(i) => &input[i + 3..],
        None if input.contains("://") => bail!("not a Decathlon category URL: {input}"),
        None => input.trim_start_matches('/'),
    };
    let path = path
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .trim_matches('/');
    let path = path.strip_suffix(".html").unwrap_or(path);
    if path.is_empty() {
        bail!("not a Decathlon category path or URL: {input}");
    }
    let url = url::Url::parse(&format!("{SITE}/c/{path}.html"))
        .with_context(|| format!("not a Decathlon category path or URL: {input}"))?;
    Ok(url.into())
}

fn price_pair(price: Option<u64>, reference: Option<u64>) -> (Option<u64>, Option<u64>) {
    (price, reference.filter(|r| price.is_some_and(|p| *r > p)))
}

fn discount(v: &Value) -> Option<String> {
    let pct = next::num(v)?;
    (pct >= 1.0).then(|| format!("-{}%", pct.round() as u64))
}

fn stickers(v: &Value, badges: &mut Vec<String>) {
    for s in v.as_array().into_iter().flatten() {
        if let Some(n) = text(&s["name"]) {
            push_unique(badges, n);
        }
    }
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(text)
        .collect()
}

fn color_name(v: &Value) -> Option<String> {
    let parts: Vec<&str> = v
        .as_str()?
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty() && !p.chars().all(|c| c == '-'))
        .collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

fn parse_hit(h: &Value) -> Option<Product> {
    let id = text(&h["objectID"]).or_else(|| text(&h["modelId"]))?;
    let (price, list_price) = price_pair(yen(&h["price"]), yen(&h["priceBeforeDiscount"]));
    let count = h["count"].as_u64();
    let mut badges = Vec::new();
    if let Some(d) = discount(&h["percentage"]) {
        badges.push(d);
    }
    stickers(&h["sticker_ja"], &mut badges);
    if let Some(stock) = text(&h["stock"]["definition"]).filter(|s| s != "Available") {
        push_unique(&mut badges, stock);
    }
    let mut variants = Vec::new();
    if let Some(c) = color_name(&h["colorName_ja"]) {
        variants.push(format!("color: {c}"));
    }
    let sizes = strings(&h["size_ja"]);
    if !sizes.is_empty() {
        variants.push(format!("sizes: {}", sizes.join(", ")));
    }
    Some(Product {
        url: text(&h["url_ja"]).map_or_else(|| product_url(&id), |u| site_url(&u)),
        name: text(&h["name_ja"])?,
        brand: text(&h["brand"]),
        price,
        list_price,
        rating: next::rating(&h["rating"], count),
        rating_count: count,
        in_stock: h["available"].as_bool(),
        badges,
        variants,
        image: text(&h["smallUrl"]),
        id,
        ..Product::default()
    })
}

pub fn parse_search(body: &str) -> Result<SearchPage> {
    let v: Value = serde_json::from_str(body)
        .map_err(|_| FetchError::Blocked("Decathlon search: response was not JSON".into()))?;
    let Some(hits) = v["hits"].as_array() else {
        bail!(
            "Decathlon search error: {}",
            text(&v["message"]).unwrap_or_else(|| "no hits in the response".into())
        );
    };
    Ok(SearchPage {
        total: v["nbHits"].as_u64(),
        page: v["page"].as_u64().map_or(1, |p| p as u32 + 1),
        items: hits.iter().filter_map(parse_hit).collect(),
    })
}

fn page_props(html: &str) -> Result<Value> {
    let mut data = next_data(html).context("Decathlon: no __NEXT_DATA__ on the page")?;
    Ok(data["props"]["pageProps"].take())
}

pub fn parse_category(html: &str) -> Result<CategoryInfo> {
    let pp = page_props(html)?;
    let c = &pp["category"];
    let Some(id) = text(&c["id"]).or_else(|| text(&pp["categoryId"])) else {
        return Err(FetchError::NotFound("Decathlon category".into()).into());
    };
    let path = text(&c["url"]).unwrap_or_default();
    let subcategories = c["childrens"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let url = text(&s["url"])?;
            let path = url.trim_start_matches('/');
            Some(Subcategory {
                name: text(&s["name"])?,
                path: path.strip_suffix(".html").unwrap_or(path).to_string(),
                count: s["numberOfProducts"].as_u64(),
            })
        })
        .collect();
    Ok(CategoryInfo {
        name: text(&c["name"]).unwrap_or_else(|| id.clone()),
        url: format!("{SITE}/c{path}"),
        id,
        subcategories,
    })
}

fn props<'a>(p: &'a Value, kind: &'a str) -> impl Iterator<Item = &'a Value> + 'a {
    p["aditionnalProperties"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(move |a| a["propertyID"].as_str() == Some(kind))
}

fn prop_values(p: &Value, kind: &str) -> Vec<String> {
    let mut out = Vec::new();
    for a in props(p, kind) {
        if let Some(v) = text(&a["value"]) {
            push_unique(&mut out, v);
        }
    }
    out
}

fn add_detail(details: &mut Vec<(String, String)>, key: &str, value: String) {
    match details.iter_mut().find(|(k, _)| k == key) {
        Some((_, v)) => {
            if !v.split(", ").any(|x| x == value) {
                v.push_str(", ");
                v.push_str(&value);
            }
        }
        None => details.push((key.to_string(), value)),
    }
}

fn details(p: &Value) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let types = prop_values(p, "PRODUCT_TYPE");
    if !types.is_empty() {
        out.push(("種類".into(), types.join(", ")));
    }
    let gender = prop_values(p, "GENDER");
    if !gender.is_empty() {
        out.push(("対象".into(), gender.join(", ")));
    }
    for a in p["aditionnalProperties"].as_array().into_iter().flatten() {
        let id = a["propertyID"].as_str().unwrap_or("");
        if !id.starts_with("CHARACTERISTIC_") {
            continue;
        }
        if let (Some(k), Some(v)) = (text(&a["name"]), text(&a["value"])) {
            add_detail(&mut out, &k, v);
        }
    }
    for a in props(p, "PRODUCT_ADVANTAGE") {
        for c in a["childrenIds"].as_array().into_iter().flatten() {
            if let (Some(k), Some(v)) = (text(&c["name"]), text(&c["value"])) {
                add_detail(&mut out, &k, v);
            }
        }
    }
    let components = prop_values(p, "COMPONENT");
    if !components.is_empty() {
        out.push(("素材".into(), components.join(" / ")));
    }
    let first = &p["items"][0];
    if let Some(w) = next::num(&first["weight"]).filter(|w| *w > 0.0) {
        let unit = text(&first["unitValue"]).unwrap_or_else(|| "kg".into());
        out.push(("重量".into(), format!("{w} {unit}")));
    }
    if let Some(g) = prop_values(p, "GLOBAL_GUARANTEE")
        .into_iter()
        .find(|g| g.bytes().all(|b| b.is_ascii_digit()))
    {
        out.push(("保証".into(), format!("{g}年")));
    }
    if let Some(jan) = prop_values(p, "PRIMARY_GTIN13").into_iter().next() {
        out.push(("JAN".into(), jan));
    }
    out
}

fn description(p: &Value) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    for v in [text(&p["description"])]
        .into_iter()
        .chain(prop_values(p, "CATCH_LINE").into_iter().map(Some))
        .flatten()
    {
        push_unique(&mut parts, v);
    }
    for a in props(p, "TECHNICAL_INFO") {
        if let (Some(k), Some(v)) = (text(&a["name"]), text(&a["value"])) {
            parts.push(format!("【{k}】{v}"));
        }
    }
    let joined = parts
        .iter()
        .flat_map(|s| s.lines())
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    Some(joined).filter(|s| !s.is_empty())
}

pub fn availability_request(html: &str) -> Option<String> {
    let pp = page_props(html).ok()?;
    let items: Vec<Value> = pp["product"]["items"]
        .as_array()?
        .iter()
        .filter_map(|i| {
            Some(json!({
                "fulfiller_id": text(&i["originId"])?,
                "sku_id": text(&i["skuId"])?,
                "option_id": text(&i["optionId"])?,
            }))
        })
        .collect();
    (!items.is_empty()).then(|| {
        json!({
            "items": items,
            "fulfillment_types": ["USER_DELIVERY"],
            "location_context": {"country": "JP"},
        })
        .to_string()
    })
}

fn quantities(body: &str) -> Option<Vec<(String, u64)>> {
    let v: Value = serde_json::from_str(body).ok()?;
    let mut out = Vec::new();
    for sku in v.as_array()? {
        for a in sku["availabilities"].as_array().into_iter().flatten() {
            for o in a["options"].as_array().into_iter().flatten() {
                if let Some(id) = text(&o["option_id"]) {
                    out.push((id, o["quantity"].as_u64().unwrap_or(0)));
                }
            }
        }
    }
    Some(out)
}

fn sizes(p: &Value, stock: Option<&[(String, u64)]>) -> (Vec<String>, Option<bool>) {
    let mut out = Vec::new();
    let mut any = false;
    for i in p["items"].as_array().into_iter().flatten() {
        let Some(size) = text(&i["size"]) else {
            continue;
        };
        let disabled = i["desactivated"].as_bool() == Some(true);
        let qty = match (stock, text(&i["optionId"])) {
            (Some(s), Some(o)) => Some(
                s.iter()
                    .filter(|(id, _)| *id == o)
                    .map(|(_, q)| *q)
                    .sum::<u64>(),
            ),
            _ => None,
        };
        let qty = if disabled { Some(0) } else { qty };
        any |= qty.is_some_and(|q| q > 0);
        out.push(match qty {
            Some(0) => format!("{size} (sold out)"),
            Some(q) if q <= FEW_LEFT => format!("{size} ({q} left)"),
            _ => size,
        });
    }
    (out, stock.map(|_| any))
}

pub fn parse_item(html: &str, availability: Option<&str>) -> Result<Product> {
    let pp = page_props(html)?;
    let p = &pp["product"];
    let Some(id) = text(&p["modelId"]).or_else(|| text(&pp["modelId"])) else {
        return Err(FetchError::NotFound("Decathlon product".into()).into());
    };
    let name = text(&p["name"])
        .or_else(|| text(&pp["modelName"]))
        .context("Decathlon: product has no name (layout changed?)")?;
    let (price, list_price) = price_pair(
        yen(&p["price"]["value"]),
        yen(&p["price"]["referenceValue"]),
    );
    let count = p["count"].as_u64();

    let mut badges = Vec::new();
    if let Some(d) = discount(&p["price"]["percentage"]) {
        badges.push(d);
    }
    stickers(&p["sticker"], &mut badges);

    let stock = availability.and_then(quantities);
    let (size_list, in_stock) = sizes(p, stock.as_deref());
    let mut variants = Vec::new();
    let color = color_name(&p["variant"]);
    match (&color, size_list.is_empty()) {
        (Some(c), false) => variants.push(format!("{c}: {}", size_list.join(" | "))),
        (Some(c), true) => variants.push(c.clone()),
        (None, false) => variants.push(format!("sizes: {}", size_list.join(" | "))),
        (None, true) => {}
    }
    for m in p["linkedModels"].as_array().into_iter().flatten() {
        if let Some(mid) = text(&m["modelId"]).filter(|m| *m != id) {
            let label = color_name(&m["variant"])
                .or_else(|| text(&m["hexaVariant"]).or_else(|| text(&m["color"])));
            variants.push(match label {
                Some(l) => format!("{l} ({mid})"),
                None => mid,
            });
        }
    }

    let categories = pp["breadcrumbs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|b| text(&b["name"]))
        .collect();
    let image = text(&pp["signKitImageUrl"]).or_else(|| text(&p["items"][0]["images"][0]["url"]));
    Ok(Product {
        url: text(&p["url"]).map_or_else(|| product_url(&id), |u| site_url(&u)),
        name,
        brand: text(&p["brand"]["name"]),
        price,
        list_price,
        rating: next::rating(&p["rating"], count),
        rating_count: count,
        in_stock,
        badges,
        variants,
        categories,
        details: details(p),
        description: description(p),
        image,
        id,
    })
}

fn fetch_page(fetcher: &Fetcher, url: &str, what: &str) -> Result<String> {
    let r = fetcher.get(
        url,
        &[
            (
                "Accept",
                "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
            ),
            ("Accept-Language", "ja,en;q=0.8"),
        ],
    )?;
    match r.status {
        404 | 410 => Err(FetchError::NotFound(format!("Decathlon {what}")).into()),
        403 | 429 | 503 => {
            Err(FetchError::Blocked(format!("Decathlon: HTTP {} on {what}", r.status)).into())
        }
        s if s >= 400 => bail!("Decathlon {what} returned HTTP {s}"),
        _ => Ok(r.body),
    }
}

fn fetch_hits(fetcher: &Fetcher, cfg: &Algolia, url: &str) -> Result<SearchPage> {
    let r = fetcher.get(url, &cfg.headers())?;
    match r.status {
        429 => Err(FetchError::Blocked("Decathlon search: HTTP 429".into()).into()),
        _ => parse_search(&r.body),
    }
}

fn run_search(
    fetcher: &Fetcher,
    cfg: &Algolia,
    query: &Query,
    category: Option<&str>,
) -> Result<SearchPage> {
    let w = search_window(query)?;
    let mut total = None;
    let items = w.collect(|p| {
        let page = fetch_hits(fetcher, cfg, &search_url(cfg, query, category, p, w.size)?)?;
        total = total.or(page.total);
        Ok(page.items)
    })?;
    Ok(SearchPage {
        total,
        page: query.page.max(1),
        items,
    })
}

pub fn category(fetcher: &Fetcher, input: &str, query: &Query) -> Result<CategoryPage> {
    let url = category_url(input)?;
    let html = fetch_page(fetcher, &url, "category")?;
    let info = parse_category(&html)?;
    let cfg = parse_config(&html)?;
    let results = run_search(fetcher, &cfg, query, Some(&info.id))?;
    Ok(CategoryPage {
        id: info.id,
        name: info.name,
        url: info.url,
        subcategories: info.subcategories,
        results,
    })
}

impl Connector for Decathlon {
    fn search(&self, fetcher: &Fetcher, query: &Query) -> Result<SearchPage> {
        search_window(query)?;
        let mut page = url::Url::parse(&format!("{SITE}/search"))?;
        page.query_pairs_mut()
            .append_pair("query", query.text.trim());
        let cfg = parse_config(&fetch_page(fetcher, page.as_str(), "search page")?)?;
        run_search(fetcher, &cfg, query, None)
    }

    fn item(&self, fetcher: &Fetcher, id_or_url: &str) -> Result<Product> {
        let id = parse_id(id_or_url)
            .ok_or_else(|| anyhow!("not a Decathlon product id or URL: {id_or_url}"))?;
        let html = fetch_page(fetcher, &product_url(&id), &format!("product {id}"))?;
        let stock = availability_request(&html).and_then(|body| {
            let r = fetcher
                .post(
                    &format!("{SITE}/api/fulfiller/itemAvailability"),
                    &[
                        ("Accept", "application/json"),
                        ("Content-Type", "application/json"),
                    ],
                    &body,
                )
                .ok()?;
            (r.status == 200).then_some(r.body)
        });
        parse_item(&html, stock.as_deref())
    }
}
