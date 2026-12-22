use shop::{
    fetch::FetchError,
    ltike::{
        parse_calendar, parse_day, parse_days_page, parse_id, parse_lcode, parse_passes,
        parse_sales, sale_url,
    },
    tickets::{Date, Status},
};

fn fixture(name: &str) -> String {
    let dir = env!("CARGO_MANIFEST_DIR");
    std::fs::read_to_string(format!("{dir}/tests/fixtures/ltike/{name}")).unwrap()
}

fn date(s: &str) -> Date {
    Date::parse(s).unwrap()
}

#[test]
fn passes_with_their_price_attractions_and_sale_pages() {
    let express = parse_passes(&fixture("express.html"));
    assert_eq!(express.len(), 2);
    assert_eq!(
        express[0].name,
        "ユニバーサル・エクスプレス・パス 7 ～トロッコ＆セレクション～"
    );
    assert_eq!(
        express[0].prices,
        [("大人・子ども・シニア共通".to_string(), 14_100)]
    );
    assert!(express[0].attractions[0].contains("ドンキーコング"));
    assert_eq!(express[0].sales[0].id, "express7dkcrse");

    let studio = parse_passes(&fixture("studio.html"));
    assert_eq!(studio[0].name, "1デイ・スタジオ・パス（1日券）");
    let prices: Vec<u64> = studio[0].prices.iter().map(|(_, n)| *n).collect();
    assert_eq!(prices, [8400, 5500, 7600]);
    let ids: Vec<&str> = studio[0].sales.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["50051", "50056"]);
    assert_eq!(
        studio[0].sales[1].note.as_deref(),
        Some("Lコード：50056（2027年1月1日入場分より）")
    );
}

#[test]
fn sales_calendar_and_price_of_a_day() {
    let sales = parse_sales(&fixture("sales.html")).unwrap();
    assert_eq!(sales.len(), 2);
    assert_eq!(
        (sales[1].from, sales[1].to),
        (date("2027-01-01"), date("2027-01-31"))
    );
    assert_eq!(sales[1].state, "発売中");

    let page = parse_days_page(&fixture("days_page.html")).unwrap();
    assert!(page.calendar_url.ends_with("/ajaxpfdaycalender"));
    assert!(page.day_url.ends_with("/ajaxpfdaycalendarselect"));
    assert!(
        page.fields
            .contains(&("c_LCODE_HIDDEN".into(), "50045".into()))
    );

    let (slots, more) = parse_calendar(&fixture("calendar.html")).unwrap();
    assert!(!more);
    assert_eq!(slots.len(), 31);
    assert_eq!(
        (slots[0].date, slots[0].status),
        (date("2027-01-01"), Status::SoldOut)
    );
    assert_eq!(slots[1].status, Status::Few);
    assert_eq!(slots[20].status, Status::Available);
    assert_eq!(slots[20].key, "20261028000002323947");

    let day = parse_day(&fixture("day.html"));
    assert_eq!(
        day,
        [(
            "15:00エリア入場".to_string(),
            Some(14_800),
            Status::Available
        )]
    );
}

#[test]
fn a_page_cannot_send_the_session_to_another_site() {
    let moved = fixture("days_page.html").replace("https://l-tike.com/", "https://evil.example/");
    assert!(parse_days_page(&moved).is_err());
}

#[test]
fn a_changed_page_is_an_error_and_not_an_empty_answer() {
    assert!(parse_sales("<html></html>").is_err());
    assert!(parse_days_page("<html></html>").is_err());
    assert!(parse_calendar("<html></html>").is_err());
}

#[test]
fn studio_pass_dates_come_from_the_search_page() {
    let res = parse_lcode(&fixture("lcode.html"), "50056").unwrap();
    assert_eq!(res.name, "１デイ・スタジオ・パス");
    assert_eq!(res.sales[0].state, "発売中");
    assert_eq!(
        (res.sales[0].from, res.sales[0].to),
        (date("2027-01-01"), date("2027-02-22"))
    );
    assert_eq!(res.days.len(), 4);
    let unknown = parse_lcode(&fixture("lcode.html"), "50099").unwrap_err();
    assert!(matches!(
        unknown.downcast_ref::<FetchError>(),
        Some(FetchError::NotFound(_))
    ));
}

#[test]
fn ids_and_urls() {
    assert_eq!(parse_id("express4mkcth").as_deref(), Some("express4mkcth"));
    let url = "https://l-tike.com/st1/express4mkcth/sitetop";
    assert_eq!(parse_id(url).as_deref(), Some("express4mkcth"));
    assert_eq!(
        parse_id("https://l-tike.com/search/?lcd=50056").as_deref(),
        Some("50056")
    );
    assert_eq!(parse_id("../x"), None);
    assert_eq!(sale_url("50056"), "https://l-tike.com/search/?lcd=50056");
    assert_eq!(
        sale_url("express4mkcth"),
        "https://l-tike.com/st1/express4mkcth"
    );
}
