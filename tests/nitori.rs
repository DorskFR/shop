use shop::{
    fetch::FetchError,
    nitori::{
        self, Verdict, classify_response, parse_id, parse_item, parse_search, search_urls,
        search_window,
    },
    product::{Query, Sort},
};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/tests/fixtures/nitori/{name}",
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

#[test]
fn search_fixture() {
    let page = parse_search(&fixture("search.json")).unwrap();
    assert_eq!(page.total, Some(260));
    assert_eq!(page.page, 1);
    assert_eq!(page.items.len(), 3);
    let first = &page.items[0];
    assert_eq!(first.id, "2115100135618s");
    assert_eq!(
        first.url,
        "https://www.nitori-net.jp/ec/product/2115100135618s/"
    );
    assert!(first.name.starts_with("吸湿発熱 2枚合わせ毛布"));
    assert_eq!(first.brand.as_deref(), Some("ニトリ"));
    assert_eq!(first.price, Some(2990));
    assert_eq!(first.rating, Some(4.62));
    assert_eq!(first.rating_count, Some(39));
    assert_eq!(
        first.badges,
        ["一部値下げ", "2026年モデル", "￥2,990～￥6,490"]
    );
    assert!(
        first
            .image
            .as_deref()
            .unwrap()
            .ends_with("2115100135618s00.jpg?ts=20261102091211675")
    );
    assert_eq!(page.items[1].price, Some(4990));
    assert_eq!(page.items[2].rating_count, Some(16));
}

#[test]
fn search_error_is_reported() {
    let err = parse_search(r#"{"errors":[{"message":"boom","type":"FlexibleSearchError"}]}"#)
        .unwrap_err();
    assert!(err.to_string().contains("boom"));
    assert!(parse_search("<html>maintenance</html>").is_err());
    assert!(parse_search("{}").unwrap().items.is_empty());
}

#[test]
fn item_counter() {
    let p = parse_item(&fixture("item_counter.json")).unwrap();
    assert_eq!(p.id, "2110100000300s");
    assert_eq!(p.name, "セラミック天板 バーカウンター (幅150cm GY)");
    assert_eq!(
        p.url,
        "https://www.nitori-net.jp/ec/product/2110100000300s/"
    );
    assert_eq!(p.brand.as_deref(), Some("ニトリ"));
    assert_eq!(p.price, Some(64990));
    assert_eq!(p.rating, Some(2.0));
    assert_eq!(p.rating_count, Some(1));
    assert_eq!(
        p.variants,
        [
            "カラー: グレー",
            "カラー: ライトグレー",
            "カラー: ナチュラル"
        ]
    );
    assert_eq!(
        p.categories,
        ["テーブル", "カウンターテーブル・バーカウンター"]
    );
    assert!(p.details.contains(&(
        "素材".to_string(),
        "天板：セラミック/他：繊維板".to_string()
    )));
    assert!(
        p.details
            .contains(&("保証期間".to_string(), "5年".to_string()))
    );
    let d = p.description.unwrap();
    assert!(d.starts_with("●天板と側面は石目柄のグレー色"));
    assert!(!d.contains('<') && !d.contains("※使用している小物等は演出品です。\n\n"));
    assert!(p.image.unwrap().contains("211010000031701.jpg"));
}

#[test]
fn item_sale_and_variants() {
    let p = parse_item(&fixture("item_sale.json")).unwrap();
    assert_eq!(p.price, Some(6291));
    assert_eq!(p.badges, ["期間限定価格"]);
    assert_eq!(p.categories, ["テーブル", "折りたたみテーブル"]);

    let p = parse_item(&fixture("item_dining.json")).unwrap();
    assert_eq!(p.id, "2190100002979s");
    assert_eq!(p.price, Some(64990));
    assert_eq!(p.rating_count, Some(42));
    assert_eq!(
        p.categories,
        ["テーブル", "ダイニングテーブル", "ダイニングテーブル4人用"]
    );
    assert!(p.variants.contains(&"サイズ: 幅165cm".to_string()));
    assert!(
        p.variants
            .contains(&"カラー: ミドルブラウン/グレー".to_string())
    );
}

#[test]
fn item_not_found() {
    let body = r#"{"errors":[{"message":"No Base Product found for code '1'","type":"UnknownIdentifierError"}]}"#;
    let err = parse_item(body).unwrap_err();
    assert!(matches!(
        err.downcast_ref::<FetchError>(),
        Some(FetchError::NotFound(_))
    ));
    assert!(parse_item("{}").is_err());
    assert!(parse_item("not json").is_err());
}

#[test]
fn ids_and_urls() {
    assert_eq!(
        parse_id("2110100000300s").as_deref(),
        Some("2110100000300s")
    );
    assert_eq!(parse_id(" 8761161 ").as_deref(), Some("8761161"));
    assert_eq!(
        parse_id("https://www.nitori-net.jp/ec/product/5620871-5620872s/?foo=1").as_deref(),
        Some("5620871-5620872s")
    );
    assert_eq!(
        parse_id("https://www.nitori-net.jp/ec/product/2190100002979s").as_deref(),
        Some("2190100002979s")
    );
    assert_eq!(parse_id(""), None);
    assert_eq!(parse_id("../../etc"), None);
    assert_eq!(parse_id("abc"), None);
    assert_eq!(
        nitori::product_url("8761161s"),
        "https://www.nitori-net.jp/ec/product/8761161s/"
    );
}

#[test]
fn search_url_params() {
    let urls = search_urls(&query("毛布 冬", 3, Some(10), Sort::PriceAsc)).unwrap();
    assert_eq!(urls.len(), 1);
    let u = url::Url::parse(&urls[0]).unwrap();
    let get = |k: &str| {
        u.query_pairs()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.to_string())
    };
    assert_eq!(u.path(), "/occ/v2/nitorinet/nitori/products/search");
    assert_eq!(get("query").as_deref(), Some("毛布 冬"));
    assert_eq!(get("sort").as_deref(), Some("price-asc"));
    assert_eq!(get("currentPage").as_deref(), Some("2"));
    assert_eq!(get("pageSize").as_deref(), Some("10"));
    assert_eq!(get("curr").as_deref(), Some("JPY"));
}

#[test]
fn sort_mapping() {
    assert_eq!(nitori::sort_param(Sort::Relevance), "relevance");
    assert_eq!(nitori::sort_param(Sort::PriceDesc), "price-desc");
    assert_eq!(nitori::sort_param(Sort::Reviews), "ratingCount-desc");
    assert_eq!(nitori::sort_param(Sort::Newest), "effective_date-desc");
    let u = &search_urls(&query("a:b", 0, None, Sort::Relevance)).unwrap()[0];
    assert!(u.contains("currentPage=0") && u.contains("query=a+b"));
}

fn pages(text: &str, page: u32, limit: Option<u32>) -> Vec<(String, String)> {
    search_urls(&query(text, page, limit, Sort::Relevance))
        .unwrap()
        .iter()
        .map(|u| {
            let u = url::Url::parse(u).unwrap();
            let get = |k: &str| u.query_pairs().find(|(n, _)| n == k).unwrap().1.to_string();
            (get("currentPage"), get("pageSize"))
        })
        .collect()
}

#[test]
fn limit_is_the_page_size() {
    let s = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(pages("ソファ", 1, None), [s("0", "24")]);
    assert_eq!(pages("ソファ", 2, None), [s("1", "24")]);
    assert_eq!(pages("ソファ", 2, Some(10)), [s("1", "10")]);
    assert_eq!(pages("ソファ", 3, Some(60)), [s("2", "60")]);
    assert_eq!(
        pages("ソファ", 2, Some(100)),
        [s("1", "60"), s("2", "60"), s("3", "60")]
    );
    assert_eq!(
        search_window(&query("ソファ", 2, Some(100), Sort::Relevance))
            .unwrap()
            .skip,
        40
    );
}

#[test]
fn limit_over_four_api_pages_is_an_error() {
    assert_eq!(pages("ソファ", 2, Some(230)).len(), 5);
    let e = search_urls(&query("ソファ", 1, Some(241), Sort::Relevance))
        .unwrap_err()
        .to_string();
    assert!(e.contains("Nitori") && e.contains("at most 240"), "{e}");
}

#[test]
fn search_does_not_claim_stock() {
    let page = parse_search(&fixture("search.json")).unwrap();
    assert!(page.items.iter().all(|i| i.in_stock.is_none()));
}

#[test]
fn search_price_range_badge() {
    let page = parse_search(&fixture("search.json")).unwrap();
    assert!(
        page.items[1]
            .badges
            .contains(&"￥4,990～￥8,490".to_string())
    );
    let flat = r#"{"products":[{"code":"a","name":"A","priceRange":
        {"minPrice":{"value":1000.0},"maxPrice":{"value":1000.0}}}]}"#;
    let page = parse_search(flat).unwrap();
    assert!(page.items[0].badges.is_empty());
}

#[test]
fn classify_blocked_statuses() {
    assert!(matches!(
        classify_response(429, "<html>"),
        Verdict::Blocked(_)
    ));
    assert!(matches!(classify_response(403, "{}"), Verdict::Blocked(_)));
    assert!(matches!(
        classify_response(503, "<html>"),
        Verdict::Retry(503)
    ));
}

#[test]
fn classify_http_errors() {
    assert!(matches!(
        classify_response(404, "<html>nope</html>"),
        Verdict::Fail(404)
    ));
    assert!(matches!(classify_response(400, "bad"), Verdict::Fail(400)));
    assert!(matches!(
        classify_response(400, r#"{"errors":[{"type":"UnknownIdentifierError"}]}"#),
        Verdict::Body
    ));
    assert!(matches!(
        classify_response(200, r#"{"products":[]}"#),
        Verdict::Body
    ));
    assert!(matches!(
        classify_response(200, "<html>"),
        Verdict::Blocked(_)
    ));
}
