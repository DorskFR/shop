use std::collections::HashMap;

use shop::{
    decathlon::{
        Algolia, availability_request, category_url, parse_category, parse_config, parse_id,
        parse_item, parse_search, search_urls, search_window,
    },
    fetch::FetchError,
    product::{Query, Sort},
};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/tests/fixtures/decathlon/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn query(text: &str, page: u32, limit: Option<u32>, sort: Sort) -> Query<'_> {
    Query {
        text,
        page,
        limit,
        sort,
    }
}

fn config() -> Algolia {
    parse_config(&fixture("search_page.html")).unwrap()
}

fn params(url: &str) -> HashMap<String, String> {
    url::Url::parse(url)
        .unwrap()
        .query_pairs()
        .into_owned()
        .collect()
}

#[test]
fn config_from_runtime_config() {
    let c = config();
    assert_eq!(c.app_id, "WEX3YVW5MJ");
    assert_eq!(c.api_key.len(), 32);
    assert_eq!(c.index_for(Sort::Relevance), "prod_pim_v1_index");
    assert_eq!(c.index_for(Sort::PriceAsc), "prod_pim_v1_index_price_asc");
    assert_eq!(c.index_for(Sort::PriceDesc), "prod_pim_v1_index_price_desc");
    assert_eq!(c.index_for(Sort::Reviews), "prod_pim_v1_index_rating_desc");
    assert_eq!(
        c.index_for(Sort::Newest),
        "prod_pim_v1_index_created_date_desc"
    );
    assert_eq!(parse_config(&fixture("item.html")).unwrap(), c);
    assert!(parse_config("<html></html>").is_err());
}

#[test]
fn search_items() {
    let r = parse_search(&fixture("search.json")).unwrap();
    assert_eq!(r.total, Some(43));
    assert_eq!(r.page, 1);
    assert_eq!(r.items.len(), 5);
    let a = &r.items[0];
    assert_eq!(a.id, "8505627");
    assert_eq!(
        a.name,
        "WEDZE (ウェッゼ) スキー・スノーボード キッズ・大人用 ゴーグル 全天候型 G 500 I"
    );
    assert!(a.url.starts_with("https://www.decathlon.co.jp/p/"));
    assert!(a.url.ends_with("-8505627.html"));
    assert_eq!(a.brand.as_deref(), Some("WEDZE"));
    assert_eq!(a.price, Some(10900));
    assert_eq!(a.list_price, None);
    assert_eq!(a.rating, Some(4.77));
    assert_eq!(a.rating_count, Some(835));
    assert_eq!(a.in_stock, Some(true));
    assert_eq!(a.badges, ["NEW"]);
    assert_eq!(a.variants, ["color: グラファイトブラック", "sizes: S, L"]);
    assert!(
        a.image
            .as_deref()
            .unwrap()
            .starts_with("https://contents.mediadecathlon.com/")
    );

    assert_eq!(r.items[1].variants, ["sizes: S, L"]);
    assert_eq!(r.items[2].variants[0], "color: ブラック");
    let sale = &r.items[3];
    assert_eq!(sale.price, Some(7490));
    assert_eq!(sale.list_price, Some(14900));
    assert_eq!(sale.badges, ["-50%", "Sale"]);
}

#[test]
fn search_stock_badge_and_unrated() {
    let mut v: serde_json::Value = serde_json::from_str(&fixture("search.json")).unwrap();
    v["hits"][0]["stock"]["definition"] = "Last pieces".into();
    v["hits"][0]["count"] = 0.into();
    v["hits"][0]["rating"] = 0.0.into();
    v["hits"][1]["available"] = false.into();
    let r = parse_search(&v.to_string()).unwrap();
    assert_eq!(r.items[0].badges, ["NEW", "Last pieces"]);
    assert_eq!(r.items[0].rating, None);
    assert_eq!(r.items[1].in_stock, Some(false));
}

#[test]
fn search_empty_and_errors() {
    let r = parse_search(&fixture("search_empty.json")).unwrap();
    assert_eq!(r.total, Some(0));
    assert!(r.items.is_empty());
    let e = parse_search(r#"{"message":"Invalid Application-ID or API key","status":403}"#)
        .unwrap_err()
        .to_string();
    assert!(e.contains("Invalid Application-ID"), "{e}");
    let e = parse_search("<html>blocked</html>").unwrap_err();
    assert!(matches!(
        e.downcast_ref::<FetchError>(),
        Some(FetchError::Blocked(_))
    ));
    assert!(
        parse_search(r#"{"hits":[1,null,{}],"nbHits":3}"#)
            .unwrap()
            .items
            .is_empty()
    );
}

#[test]
fn search_url_params() {
    let c = config();
    let urls = search_urls(&c, &query("ゴーグル", 3, Some(10), Sort::PriceAsc), None).unwrap();
    assert_eq!(urls.len(), 1);
    let u = url::Url::parse(&urls[0]).unwrap();
    assert_eq!(u.host_str(), Some("wex3yvw5mj-dsn.algolia.net"));
    assert_eq!(u.path(), "/1/indexes/prod_pim_v1_index_price_asc");
    let p = params(&urls[0]);
    assert_eq!(p["query"], "ゴーグル");
    assert_eq!(p["hitsPerPage"], "10");
    assert_eq!(p["page"], "2");
    assert!(!p.contains_key("facetFilters"));
    assert!(!urls[0].contains(&c.api_key), "the key goes in a header");

    let urls = search_urls(&c, &query("", 1, None, Sort::Relevance), Some("abc-123")).unwrap();
    let p = params(&urls[0]);
    assert_eq!(p["facetFilters"], r#"["categoryIds:abc-123"]"#);
    assert_eq!(p["hitsPerPage"], "20");
}

#[test]
fn paging_windows() {
    let c = config();
    let pages = |page, limit| -> Vec<(String, String)> {
        search_urls(&c, &query("x", page, limit, Sort::Relevance), None)
            .unwrap()
            .iter()
            .map(|u| {
                let p = params(u);
                (p["page"].clone(), p["hitsPerPage"].clone())
            })
            .collect()
    };
    let s = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(pages(1, None), [s("0", "20")]);
    assert_eq!(pages(2, None), [s("1", "20")]);
    assert_eq!(pages(2, Some(5)), [s("1", "5")]);
    assert_eq!(pages(2, Some(150)), [s("1", "100"), s("2", "100")]);
    let w = search_window(&query("x", 2, Some(150), Sort::Relevance)).unwrap();
    assert_eq!((w.skip, w.take), (50, 150));
    let e = search_window(&query("x", 1, Some(401), Sort::Relevance))
        .unwrap_err()
        .to_string();
    assert!(e.contains("Decathlon") && e.contains("at most 400"), "{e}");
}

#[test]
fn ids() {
    let ok = |s: &str| parse_id(s).unwrap();
    assert_eq!(ok("8505627"), "8505627");
    assert_eq!(ok(" 8505627 "), "8505627");
    assert_eq!(
        ok(
            "https://www.decathlon.co.jp/p/ウェッゼ-スキー・スノーボード-キッズ・大人用-ゴーグル-全天候型-500-8505627.html"
        ),
        "8505627"
    );
    assert_eq!(
        ok("https://www.decathlon.co.jp/p/%E3%82%A6-500-8505627.html?x=1#r"),
        "8505627"
    );
    assert_eq!(ok("/p/8881425.html"), "8881425");
    assert!(parse_id("goggles").is_none());
    assert!(parse_id("").is_none());
    assert!(parse_id("https://www.decathlon.co.jp/c/スキー.html").is_none());
}

#[test]
fn category_urls() {
    let full = "https://www.decathlon.co.jp/c/%E3%82%B9%E3%82%AD%E3%83%BC.html";
    assert_eq!(category_url("スキー").unwrap(), full);
    assert_eq!(category_url("/c/スキー.html").unwrap(), full);
    assert_eq!(category_url(full).unwrap(), full);
    assert_eq!(
        category_url("https://www.decathlon.co.jp/c/スキー.html?page=2").unwrap(),
        full
    );
    assert_eq!(
        category_url("スキー/バッグ").unwrap(),
        "https://www.decathlon.co.jp/c/%E3%82%B9%E3%82%AD%E3%83%BC/%E3%83%90%E3%83%83%E3%82%B0.html"
    );
    assert!(category_url("").is_err());
    assert!(category_url("https://example.com/x.html").is_err());
}

#[test]
fn category_page() {
    let c = parse_category(&fixture("category.html")).unwrap();
    assert_eq!(c.id, "6867a18d-84d3-4a04-b83f-bb0e1a805b25");
    assert_eq!(c.name, "スキー・スノーボード");
    assert_eq!(
        c.url,
        "https://www.decathlon.co.jp/c/スキー・スノーボード.html"
    );
    assert_eq!(c.subcategories.len(), 8);
    let s = &c.subcategories[0];
    assert_eq!(s.name, "メンズウェア");
    assert_eq!(s.path, "スキー・スノーボード/メンズウェア");
    assert_eq!(s.count, Some(140));
    assert!(parse_config(&fixture("category.html")).is_ok());
    let e = parse_category(&fixture("search_page.html")).unwrap_err();
    assert!(matches!(
        e.downcast_ref::<FetchError>(),
        Some(FetchError::NotFound(_))
    ));
}

#[test]
fn item_with_stock() {
    let p = parse_item(&fixture("item.html"), Some(&fixture("availability.json"))).unwrap();
    assert_eq!(p.id, "8881425");
    assert_eq!(
        p.name,
        "登山・スノーハイキング メンズ ロングパンツ ウォーム 撥水加工 SH500 -11℃"
    );
    assert!(p.url.ends_with("-8881425.html"));
    assert_eq!(p.brand.as_deref(), Some("QUECHUA"));
    assert_eq!(p.price, Some(11900));
    assert_eq!(p.list_price, None);
    assert_eq!(p.rating, Some(4.78));
    assert_eq!(p.rating_count, Some(7144));
    assert_eq!(p.in_stock, Some(true));
    assert_eq!(p.badges, ["NEW"]);
    assert_eq!(
        p.categories,
        ["スポーツ", "登山・ハイキング", "メンズ", "ボトムス"]
    );
    assert_eq!(
        p.variants[0],
        "ブラック: S / W30 L31 | M / W32 L31 | M/L / W33 L31. | L / W34 L32 | XL / W37 L32 (sold out) | XL/2XL/W39 L32. (1 left) | 2XL / W41 L32 (sold out)"
    );
    assert_eq!(p.variants[1], "ブロンズ カーキ グリーン (8582604)");
    let d: HashMap<_, _> = p.details.iter().cloned().collect();
    assert_eq!(d["種類"], "ロングパンツ");
    assert_eq!(d["季節"], "冬, 秋");
    assert!(d["素材"].starts_with("主な生地: "));
    assert_eq!(d["重量"], "0.5 kg");
    assert_eq!(d["保証"], "2年");
    assert_eq!(d["JAN"], "3608391173944");
    let desc = p.description.unwrap();
    assert!(desc.starts_with("寒い日の雪が積もったエリア"));
    assert!(desc.contains("【撥水性とお手入れの方法】"));
    assert!(
        p.image
            .unwrap()
            .starts_with("https://contents.mediadecathlon.com/")
    );
}

#[test]
fn item_without_or_out_of_stock() {
    let p = parse_item(&fixture("item.html"), None).unwrap();
    assert_eq!(p.in_stock, None);
    assert!(p.variants[0].starts_with("ブラック: S / W30 L31 | M / W32 L31"));
    assert!(!p.variants[0].contains("sold out"));
    let p = parse_item(&fixture("item.html"), Some("[]")).unwrap();
    assert_eq!(p.in_stock, Some(false));
    assert_eq!(p.variants[0].matches("(sold out)").count(), 7);
    let p = parse_item(&fixture("item.html"), Some("not json")).unwrap();
    assert_eq!(p.in_stock, None);
}

#[test]
fn item_discount() {
    let html = fixture("item.html").replace(
        r#""price":{"currency":"JPY","percentage":0,"referenceValue":11900,"value":11900}"#,
        r#""price":{"currency":"JPY","percentage":30,"referenceValue":11900,"value":8330}"#,
    );
    let p = parse_item(&html, None).unwrap();
    assert_eq!(p.price, Some(8330));
    assert_eq!(p.list_price, Some(11900));
    assert_eq!(p.badges, ["-30%", "NEW"]);
}

#[test]
fn availability_body() {
    let body = availability_request(&fixture("item.html")).unwrap();
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["items"].as_array().unwrap().len(), 7);
    assert_eq!(v["items"][0]["fulfiller_id"], "dkt-fulfiller-jp");
    assert_eq!(v["items"][0]["option_id"], "5189936");
    assert_eq!(v["location_context"]["country"], "JP");
    assert!(availability_request("<html></html>").is_none());
}

#[test]
fn item_not_found() {
    let e = parse_item(&fixture("search_page.html"), None).unwrap_err();
    assert!(matches!(
        e.downcast_ref::<FetchError>(),
        Some(FetchError::NotFound(_))
    ));
    assert!(parse_item("<html></html>", None).is_err());
}
