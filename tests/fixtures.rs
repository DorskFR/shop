use shop::amazon::{self, Market, PageKind, classify};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/tests/fixtures/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

#[test]
fn jp_search() {
    let r = amazon::parse_search(&fixture("jp_search.html"), Market::Jp);
    assert_eq!(r.len(), 60);
    assert!(r.iter().all(|x| x.asin.len() == 10 && !x.title.is_empty()));
    assert!(r.iter().filter(|x| x.price_value.is_some()).count() >= 55);
    assert!(r.iter().any(|x| x.sponsored) && r.iter().any(|x| !x.sponsored));
    let aokimi = r
        .iter()
        .find(|x| x.asin == "B0CT857V89" && !x.sponsored)
        .unwrap();
    assert_eq!(aokimi.price.as_deref(), Some("￥1,963"));
    assert_eq!(aokimi.price_value, Some(1963.0));
    assert_eq!(aokimi.list_price.as_deref(), Some("￥3,276"));
    assert_eq!(aokimi.rating, Some(4.3));
    assert_eq!(aokimi.rating_count, Some(5930));
    assert_eq!(aokimi.url, "https://www.amazon.co.jp/dp/B0CT857V89");
    assert!(
        aokimi
            .bought_past_month
            .as_deref()
            .unwrap()
            .contains("購入")
    );
    assert!(aokimi.badges.iter().any(|b| b == "タイムセール"));
}

#[test]
fn com_search() {
    let r = amazon::parse_search(&fixture("com_search.html"), Market::Com);
    assert_eq!(r.len(), 60);
    let first = &r[0];
    assert_eq!(first.asin, "B0CT857V89");
    assert!(first.sponsored);
    assert_eq!(first.rating, Some(4.3));
    assert!(first.rating_count.unwrap() > 5000);
    assert!(first.badges.iter().any(|b| b == "Amazon's Choice"));
    assert_eq!(first.url, "https://www.amazon.com/dp/B0CT857V89");
}

#[test]
fn jp_item() {
    let i = amazon::parse_item(&fixture("jp_item.html"), Market::Jp, "B0CT857V89");
    assert!(i.title.contains("AOKIMI"));
    assert_eq!(i.price.as_deref(), Some("￥1,963"));
    assert_eq!(i.list_price.as_deref(), Some("￥3,276"));
    assert_eq!(i.availability.as_deref(), Some("在庫あり。"));
    assert_eq!(i.seller.as_deref(), Some("WFQStore"));
    assert_eq!(i.rating, Some(4.3));
    assert_eq!(i.rating_count, Some(5930));
    let h: Vec<(u8, u8)> = i.histogram.iter().map(|r| (r.stars, r.percent)).collect();
    assert_eq!(h, vec![(5, 72), (4, 10), (3, 7), (2, 3), (1, 8)]);
    assert_eq!(i.categories.last().map(String::as_str), Some("イヤホン"));
    assert_eq!(i.features.len(), 6);
    assert!(i.details.iter().any(|(k, v)| k == "型番" && v == "V12-BS"));
    assert!(!i.details.iter().any(|(k, _)| k == "おすすめ度"));
    assert_eq!(i.reviews.len(), 8);
    let r = &i.reviews[0];
    assert_eq!(r.id.as_deref(), Some("R228ECR6VUBYHX"));
    assert_eq!(r.rating, Some(5.0));
    assert_eq!(
        r.title.as_deref(),
        Some("コスパ最高！音質も大満足のイヤホンです")
    );
    assert!(r.verified);
    assert_eq!(r.variant.as_deref(), Some("色: ホワイト-V12"));
    assert!(r.body.starts_with("価格が手頃"));
    assert!(
        i.reviews
            .iter()
            .all(|r| !r.body.is_empty() && r.rating.is_some())
    );
}

#[test]
fn jp_item_out_of_stock() {
    let i = amazon::parse_item(&fixture("jp_item_oos.html"), Market::Jp, "B0D1XD1ZV3");
    assert!(i.title.starts_with("Apple AirPods Pro"));
    assert_eq!(i.price, None);
    assert_eq!(i.availability.as_deref(), Some("現在在庫切れです。"));
    assert_eq!(i.rating_count, Some(46510));
    assert_eq!(i.histogram.len(), 5);
    assert_eq!(i.reviews.len(), 5);
}

#[test]
fn page_classification() {
    assert_eq!(
        classify(&fixture("blocked_captcha.html")),
        PageKind::Blocked("captcha")
    );
    assert_eq!(
        classify(&fixture("blocked_503.html")),
        PageKind::Blocked("error page (503)")
    );
    assert_eq!(classify(&fixture("com_notfound.html")), PageKind::NotFound);
    for f in [
        "jp_search.html",
        "com_search.html",
        "jp_item.html",
        "jp_item_oos.html",
    ] {
        assert_eq!(classify(&fixture(f)), PageKind::Ok, "{f}");
    }
}
