use shop::{
    fetch::FetchError,
    product::{Query, Sort},
    yodobashi::{parse_id, parse_item, parse_search, parse_stock, search_url},
};

fn fixture(name: &str) -> String {
    let dir = env!("CARGO_MANIFEST_DIR");
    std::fs::read_to_string(format!("{dir}/tests/fixtures/yodobashi/{name}")).unwrap()
}

fn detail<'a>(details: &'a [(String, String)], key: &str) -> Option<&'a str> {
    let row = details.iter().find(|(k, _)| k == key)?;
    Some(&row.1)
}

#[test]
fn search_reads_price_points_stock_and_rating() {
    let page = parse_search(&fixture("search.html")).unwrap();
    assert_eq!(page.total, Some(19862));
    assert_eq!(page.items.len(), 4);
    let cable = &page.items[2];
    assert_eq!(cable.id, "100000001008662525");
    assert_eq!(
        cable.url,
        "https://www.yodobashi.com/product/100000001008662525/"
    );
    assert_eq!(cable.brand.as_deref(), Some("エレコム ELECOM"));
    assert!(cable.name.starts_with("USB Type-C to Type-Cケーブル 1m"));
    assert_eq!(cable.price, Some(1180));
    assert_eq!((cable.rating, cable.rating_count), (Some(5.0), Some(20)));
    assert_eq!(cable.in_stock, Some(true));
    assert_eq!(cable.badges, ["在庫残少 ご注文はお早めに！"]);
    assert_eq!(detail(&cable.details, "points"), Some("118（10％還元）"));
    assert_eq!(detail(&cable.details, "stores with stock"), Some("20"));
    assert!(
        detail(&cable.details, "delivery")
            .unwrap()
            .contains("お届け")
    );

    let store_only = &page.items[3];
    assert_eq!((store_only.price, store_only.in_stock), (None, None));
    assert!(store_only.badges[0].starts_with("店頭でのみ販売しています"));
}

#[test]
fn a_search_without_results_drops_the_recommendations() {
    let page = parse_search(&fixture("search_none.html")).unwrap();
    assert_eq!(page.total, Some(0));
    assert!(page.items.is_empty());
    assert!(parse_search("<html><title>blocked</title></html>").is_err());
}

#[test]
fn item_reads_specs_and_delivery() {
    let p = parse_item(&fixture("item.html"), "100000001009510449").unwrap();
    assert_eq!(p.brand.as_deref(), Some("明治 meiji ほほえみ"));
    assert!(p.name.starts_with("明治ほほえみ らくらくキューブ 1620g"));
    assert_eq!((p.price, p.in_stock), (Some(6070), Some(true)));
    assert_eq!(detail(&p.details, "points"), Some("607（10％還元）"));
    assert_eq!(detail(&p.details, "対象年齢"), Some("0ヶ月から"));
    let nutrition = p.details.iter().filter(|(k, _)| k == "栄養成分表示");
    assert_eq!(nutrition.count(), 5, "rows under one heading keep it");
    assert!(p.details.iter().all(|(_, v)| !v.contains("探す")));
    let delivery = detail(&p.details, "delivery").unwrap();
    assert!(delivery.ends_with("お届けします。"), "{delivery}");
    assert_eq!(p.categories[0], "ベビー・おもちゃ・ホビー");
    assert!(p.image.unwrap().starts_with("https://image.yodobashi.com/"));
}

#[test]
fn stock_per_store() {
    let s = parse_stock(&fixture("stock.json"), "100000001008339730").unwrap();
    let akiba = &s.stores[1];
    assert_eq!(akiba.name, "ヨドバシカメラ マルチメディアAkiba");
    assert_eq!(akiba.prefecture, "東京都");
    assert!(akiba.in_stock);
    assert!(
        akiba
            .pickup
            .as_deref()
            .unwrap()
            .ends_with("ご用意いたします")
    );
    assert!(akiba.hours.as_deref().unwrap().contains(':'));
    let out: Vec<_> = s.stores.iter().filter(|s| !s.in_stock).collect();
    assert_eq!(out.len(), 2);
    assert_eq!(out[0].stock, "在庫なし");
    assert_eq!(out[1].stock, "お取り寄せ");

    let unknown = parse_stock(r#"{"status":"2"}"#, "1").unwrap_err();
    assert!(matches!(
        unknown.downcast_ref::<FetchError>(),
        Some(FetchError::NotFound(_))
    ));
}

#[test]
fn urls_and_ids() {
    let query = |text, sort| Query {
        text,
        page: 1,
        limit: None,
        sort,
    };
    assert_eq!(
        search_url(&query("a&b c", Sort::PriceAsc), 1).unwrap(),
        "https://www.yodobashi.com/?word=a%26b+c&sorttyp=SELL_PRICE_ASC"
    );
    assert_eq!(
        search_url(&query("x", Sort::Relevance), 3).unwrap(),
        "https://www.yodobashi.com/p3/?word=x"
    );
    assert!(search_url(&query("x", Sort::Reviews), 1).is_err());
    let id = Some("100000001009510449".to_string());
    assert_eq!(parse_id("100000001009510449"), id);
    assert_eq!(
        parse_id("https://www.yodobashi.com/product/100000001009510449/?a=1"),
        id
    );
    assert_eq!(parse_id("https://www.yodobashi.com/product/12/"), None);
    assert_eq!(parse_id("--config=x"), None);
}
