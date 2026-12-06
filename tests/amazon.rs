use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    process::Command,
    sync::{Arc, Mutex},
};

use serde_json::Value;
use shop::amazon::{self, Market, PAGE_SIZE, SearchPage, page_size, result_range};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/tests/fixtures/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

#[test]
fn numbered_results_per_page() {
    for (f, market) in [
        ("jp_search.html", Market::Jp),
        ("com_search.html", Market::Com),
    ] {
        let html = fixture(f);
        assert_eq!(result_range(&html), Some((1, 48)), "{f}");
        let organic = amazon::parse_search(&html, market)
            .iter()
            .filter(|r| !r.sponsored)
            .count();
        assert_eq!(organic, PAGE_SIZE as usize, "{f}");
    }
    assert_eq!(result_range("<html></html>"), None);
}

#[test]
fn page_size_from_range() {
    assert_eq!(page_size((1, 48), 1), Some(48));
    assert_eq!(page_size((1, 16), 1), Some(16));
    assert_eq!(page_size((49, 96), 2), Some(48));
    assert_eq!(page_size((97, 120), 3), Some(48));
    assert_eq!(page_size((33, 48), 3), Some(16));
    assert_eq!(page_size((5, 48), 1), None);
    assert_eq!(page_size((50, 96), 2), Some(49));
    assert_eq!(page_size((50, 96), 3), None);
    assert_eq!(page_size((1, 48), 2), None);
}

#[test]
fn search_json_is_an_envelope() {
    let mut items = amazon::parse_search(&fixture("jp_search.html"), Market::Jp);
    items.truncate(2);
    let v = serde_json::to_value(SearchPage {
        total: None,
        page: 3,
        items,
    })
    .unwrap();
    assert_eq!(v["total"], Value::Null);
    assert_eq!(v["page"], 3);
    let items = v["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    for k in ["asin", "title", "url", "price", "price_value", "sponsored"] {
        assert!(items[0].get(k).is_some(), "{k}");
    }
}

/// Serves `body` to every request and records the request paths.
fn serve(body: Vec<u8>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let paths = Arc::new(Mutex::new(Vec::new()));
    let seen = paths.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            seen.lock()
                .unwrap()
                .push(line.split_whitespace().nth(1).unwrap_or("").to_string());
            loop {
                let mut h = String::new();
                if reader.read_line(&mut h).unwrap() <= 2 {
                    break;
                }
            }
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        }
    });
    (origin, paths)
}

fn shop(origin: &str, args: &[&str]) -> (Option<i32>, Value, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_shop"))
        .args(["--json", "amazon", "search", "ケトル"])
        .args(args)
        .env("SHOP_AMAZON_ORIGIN", origin)
        .env("SHOP_NO_UPDATE_CHECK", "1")
        .output()
        .unwrap();
    let json = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
    (
        out.status.code(),
        json,
        String::from_utf8_lossy(&out.stderr).into(),
    )
}

#[test]
fn search_pages_through_numbered_results() {
    let html = fixture("jp_search.html");
    let organic: Vec<String> = amazon::parse_search(&html, Market::Jp)
        .into_iter()
        .filter(|r| !r.sponsored)
        .map(|r| r.asin)
        .collect();
    let (origin, paths) = serve(html.into_bytes());
    let asins = |v: &Value| -> Vec<String> {
        v["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["asin"].as_str().unwrap().to_string())
            .collect()
    };

    let (code, v, err) = shop(&origin, &[]);
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(v["total"], Value::Null);
    assert_eq!(v["page"], 1);
    assert_eq!(v["items"].as_array().unwrap().len(), 60);

    let (code, v, err) = shop(&origin, &["-n", "5", "--page", "2"]);
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(v["page"], 2);
    assert_eq!(asins(&v), organic[5..10]);

    let (code, _, err) = shop(&origin, &["-n", "193"]);
    assert_eq!(code, Some(1));
    assert!(err.contains("-n is at most 192"), "{err}");

    let paths = paths.lock().unwrap();
    assert_eq!(paths.len(), 2, "{paths:?}");
    assert!(
        paths
            .iter()
            .all(|p| p.starts_with("/s?k=") && !p.contains("page="))
    );
}

#[test]
fn invalid_utf8_in_the_page_is_not_fatal() {
    let html = fixture("jp_search.html");
    let at = html.find("<body").unwrap();
    let mut body = html.as_bytes()[..at].to_vec();
    body.extend_from_slice(b"<!-- \xff\xfe -->");
    body.extend_from_slice(&html.as_bytes()[at..]);
    let (origin, _) = serve(body);
    let (code, v, err) = shop(&origin, &["-n", "3"]);
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(v["items"].as_array().unwrap().len(), 3);
}
