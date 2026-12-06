use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::{Command, Output};

use shop::{fetch::FetchError, rakuten};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/tests/fixtures/rakuten/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn fetch_error(r: anyhow::Result<impl std::fmt::Debug>) -> FetchError {
    let e = r.unwrap_err();
    match e.downcast_ref::<FetchError>() {
        Some(FetchError::Blocked(w)) => FetchError::Blocked(w.clone()),
        Some(FetchError::NotFound(w)) => FetchError::NotFound(w.clone()),
        None => panic!("not a FetchError: {e:#}"),
    }
}

fn serve_once(status: u16, body: String) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let (mut sock, _) = listener.accept().unwrap();
        let mut req = Vec::new();
        let mut buf = [0u8; 1024];
        while !req.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = sock.read(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            req.extend_from_slice(&buf[..n]);
        }
        let head = format!(
            "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        sock.write_all(head.as_bytes()).unwrap();
        sock.write_all(body.as_bytes()).unwrap();
    });
    format!("http://{addr}/")
}

fn run_shop(status: u16, body: String, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_shop"))
        .args(args)
        .env("SHOP_RAKUTEN_ENDPOINT", serve_once(status, body))
        .env("RAKUTEN_APP_ID", "test-app")
        .env("RAKUTEN_ACCESS_KEY", "test-key")
        .env("SHOP_NO_UPDATE_CHECK", "1")
        .output()
        .unwrap()
}

#[test]
fn rakuten_url() {
    let creds = rakuten::Credentials {
        app_id: "APP".into(),
        access_key: "KEY".into(),
        referer: None,
    };
    let q = rakuten::Query {
        keyword: Some("イヤホン"),
        page: 2,
        hits: 50,
        sort: Some(rakuten::Sort::PriceAsc),
        min_price: Some(1000),
        in_stock: true,
        ..Default::default()
    };
    let url = rakuten::build_url(&creds, &q).unwrap();
    assert!(url.starts_with(rakuten::ENDPOINT));
    for part in [
        "applicationId=APP",
        "formatVersion=2",
        "page=2",
        "hits=30",
        "sort=%2BitemPrice",
        "minPrice=1000",
        "availability=1",
    ] {
        assert!(url.contains(part), "{url} lacks {part}");
    }
    assert!(
        !url.contains("KEY"),
        "access key must travel in a header, not the URL"
    );
}

#[test]
fn parses_both_formats() {
    let p = rakuten::parse_response(200, &fixture("search_v2.json")).unwrap();
    assert_eq!((p.count, p.page, p.page_count), (3, 1, 1));
    let a = &p.items[0];
    assert_eq!(a.price, Some(1980));
    assert_eq!(a.rating, Some(4.25));
    assert!(a.in_stock && a.postage_included);
    assert_eq!(a.catchcopy, None);
    assert_eq!(
        a.images,
        vec!["https://thumbnail.image.rakuten.co.jp/a.jpg"]
    );
    let b = &p.items[1];
    assert_eq!((b.price, b.rating), (Some(3500), Some(3.5)));
    assert!(!b.in_stock && !b.postage_included);

    let p = rakuten::parse_response(200, &fixture("search_v1.json")).unwrap();
    assert_eq!(p.items[0].name, "X");
    assert_eq!(p.items[0].images, vec!["https://t/x.jpg"]);
}

#[test]
fn unreviewed_item_has_no_rating_and_unparseable_price_is_none() {
    let p = rakuten::parse_response(200, &fixture("search_v2.json")).unwrap();
    let c = &p.items[2];
    assert_eq!((c.price, c.rating, c.rating_count), (None, None, 0));
    let p = rakuten::parse_response(200, &fixture("search_v1.json")).unwrap();
    assert_eq!(p.items[0].rating, None);
}

#[test]
fn api_errors_stay_plain() {
    let e = rakuten::parse_response(
        403,
        r#"{"errors":{"errorCode":403,"errorMessage":"Invalid Access Key"}}"#,
    )
    .unwrap_err();
    assert!(e.downcast_ref::<FetchError>().is_none());
    assert!(e.to_string().contains("Invalid Access Key"));
    let e = rakuten::parse_response(
        400,
        r#"{"error":"wrong_parameter","error_description":"specify valid applicationId"}"#,
    )
    .unwrap_err();
    assert!(e.downcast_ref::<FetchError>().is_none());
    assert!(e.to_string().contains("specify valid applicationId"));
}

#[test]
fn rate_limit_is_blocked() {
    for (status, body) in [
        (429, fixture("rate_limited.json")),
        (200, fixture("rate_limited.json")),
        (400, fixture("too_many_requests.json")),
        (503, "<html>maintenance</html>".to_string()),
        (
            403,
            r#"{"errors":{"errorCode":429,"errorMessage":"Too many"}}"#.to_string(),
        ),
    ] {
        match fetch_error(rakuten::parse_response(status, &body)) {
            FetchError::Blocked(why) => assert!(why.contains("rate limit"), "{status}: {why}"),
            other => panic!("{status}: {other}"),
        }
    }
    let FetchError::Blocked(why) =
        fetch_error(rakuten::parse_response(429, &fixture("rate_limited.json")))
    else {
        unreachable!()
    };
    assert!(why.contains("Try again in 1 seconds"), "{why}");
}

#[test]
fn missing_item_is_not_found() {
    let page = rakuten::parse_response(200, &fixture("empty.json")).unwrap();
    assert!(matches!(
        fetch_error(rakuten::first_item(page, "shop:missing")),
        FetchError::NotFound(w) if w.contains("shop:missing")
    ));
    let page = rakuten::parse_response(200, &fixture("search_v1.json")).unwrap();
    assert_eq!(rakuten::first_item(page, "x").unwrap().name, "X");
}

#[test]
fn cli_rate_limit_exits_3() {
    let out = run_shop(
        429,
        fixture("rate_limited.json"),
        &["rakuten", "search", "x"],
    );
    assert_eq!(out.status.code(), Some(3), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("rate limit"));
}

#[test]
fn cli_missing_item_exits_4() {
    let out = run_shop(
        200,
        fixture("empty.json"),
        &["rakuten", "item", "shop:missing"],
    );
    assert_eq!(out.status.code(), Some(4), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("shop:missing"));
}

#[test]
fn cli_json_reports_null_for_missing_rating_and_price() {
    let out = run_shop(
        200,
        fixture("search_v2.json"),
        &["--json", "rakuten", "search", "x"],
    );
    assert!(out.status.success(), "{out:?}");
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let c = &v["items"][2];
    assert!(c["price"].is_null() && c["rating"].is_null(), "{c}");
    assert_eq!(c["rating_count"], 0);
    assert!(c["name"].as_str().unwrap().contains('\x1b'));
}

#[test]
fn cli_text_escapes_controls_and_shows_unknowns() {
    let out = run_shop(200, fixture("search_v2.json"), &["rakuten", "search", "x"]);
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(!text.contains('\x1b') && !text.contains('\x07'), "{text}");
    assert!(
        text.contains(r"イヤホン C\u{1b}]8;;https://evil.example\u{7}"),
        "{text}"
    );
    assert!(text.contains(" 1. ￥1,980  ★4.2 (120)  Shop A"), "{text}");
    assert!(text.contains(" 3. no price  no rating  "), "{text}");
}
