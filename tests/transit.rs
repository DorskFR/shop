use shop::{
    fetch::FetchError,
    tickets::Date,
    transit::{
        Candidate, DateTime, Query, Search, Sort, When, is_ambiguous, minutes, parse, search_url,
    },
};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/tests/fixtures/transit/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn at(s: &str) -> DateTime {
    DateTime::parse(s, Date::new(2026, 12, 10).unwrap()).unwrap()
}

fn query<'a>(from: &'a str, to: &'a str, when: When, sort: Sort) -> Query<'a> {
    Query {
        from,
        to,
        when,
        sort,
    }
}

fn maihama() -> Search {
    let q = query(
        "舞浜",
        "両国",
        When::Arrive(at("2027-01-20T11:30")),
        Sort::Changes,
    );
    parse(&fixture("maihama_ryogoku.html"), &q).unwrap()
}

#[test]
fn date_times() {
    let t = at("2027-01-20T09:05");
    assert_eq!(t.date, Date::new(2027, 1, 20).unwrap());
    assert_eq!((t.hour, t.minute), (9, 5));
    assert_eq!(at("2027-01-20 09:05"), t);
    assert_eq!(at("23:59").date, Date::new(2026, 12, 10).unwrap());
    let today = Date::new(2026, 12, 10).unwrap();
    assert!(DateTime::parse("24:00", today).is_none());
    assert!(DateTime::parse("2027-01-20", today).is_none());
    assert!(DateTime::parse("2027-02-30T10:00", today).is_none());
    assert_eq!(at("2027-01-20T09:05").to_string(), "2027-01-20 09:05");
}

#[test]
fn durations() {
    assert_eq!(minutes("45分"), Some(45));
    assert_eq!(minutes("1時間3分"), Some(63));
    assert_eq!(minutes("2時間"), Some(120));
    assert_eq!(minutes("４５分"), Some(45));
    assert_eq!(minutes("soon"), None);
}

#[test]
fn urls() {
    let q = query(
        "舞浜",
        "両国",
        When::Arrive(at("2027-01-20T11:30")),
        Sort::Changes,
    );
    assert_eq!(
        search_url(&q),
        "https://transit.yahoo.co.jp/search/result?from=%E8%88%9E%E6%B5%9C&to=%E4%B8%A1%E5%9B%BD&y=2027&m=01&d=20&hh=11&m1=3&m2=0&type=4&s=2&ticket=ic"
    );
    let q = query(
        "新宿",
        "高尾(東京都)",
        When::Depart(at("08:07")),
        Sort::Fast,
    );
    assert!(search_url(&q).ends_with("&y=2026&m=12&d=10&hh=8&m1=0&m2=7&type=1&s=0&ticket=ic"));
    let day = Date::new(2027, 1, 2).unwrap();
    let q = query("新宿", "高尾", When::LastTrain(day), Sort::Cheap);
    assert!(search_url(&q).contains("&m=01&d=02&hh=0&m1=0&m2=0&type=2&s=1&"));
    let q = query("新宿", "高尾", When::FirstTrain(day), Sort::Fast);
    assert!(search_url(&q).contains("&type=3&"));
}

#[test]
fn routes_with_a_change() {
    let res = maihama();
    assert!(!res.ambiguous);
    assert_eq!((res.from.as_str(), res.to.as_str()), ("舞浜", "両国"));
    assert_eq!(res.when, "arrive");
    assert_eq!(res.date, "2027-01-20 11:30");
    assert_eq!(res.to_candidates.len(), 4);
    assert_eq!(res.to_candidates[1].name, "両国(都営線)");
    assert_eq!(res.routes.len(), 3);

    let r = &res.routes[0];
    assert_eq!(
        (r.departure.as_str(), r.arrival.as_str()),
        ("10:42", "11:27")
    );
    assert_eq!(r.duration_minutes, Some(45));
    assert_eq!(r.on_board_minutes, Some(36));
    assert_eq!(r.changes, 1);
    assert_eq!(r.fare, Some(341));
    assert!(r.cheapest && r.fewest_changes && !r.fastest);
    assert!(r.url.starts_with(&res.url) && r.url.ends_with("#route01"));
    assert_eq!(r.steps.len(), 2);

    let s = &r.steps[0];
    assert_eq!(s.line, "JR武蔵野線");
    assert_eq!(s.direction.as_deref(), Some("府中本町行"));
    assert_eq!(s.color.as_deref(), Some("#dc3255"));
    assert!(!s.walk);
    assert_eq!(s.from.station, "舞浜");
    assert_eq!(s.from.time.as_deref(), Some("10:42"));
    assert_eq!(s.from.platform.as_deref(), Some("1番線"));
    assert_eq!(s.to.station, "西船橋");
    assert_eq!(s.to.time.as_deref(), Some("10:54"));
    assert_eq!(s.to.platform.as_deref(), Some("10番線"));
    assert_eq!(s.wait_minutes, None);
    assert_eq!(s.stop_count, 2);
    assert_eq!(s.stops[0].station, "新浦安");
    assert_eq!(s.stops[0].time.as_deref(), Some("10:45"));
    assert_eq!(s.car_position.as_deref(), Some("[10両] 中 後"));

    let s = &r.steps[1];
    assert_eq!(s.line, "JR総武線");
    assert_eq!(s.direction.as_deref(), Some("三鷹行"));
    assert_eq!(s.color.as_deref(), Some("#ffde00"));
    assert_eq!(s.from.time.as_deref(), Some("11:03"));
    assert_eq!(s.from.platform.as_deref(), Some("3・4番線"));
    assert_eq!(s.wait_minutes, Some(9));
    assert_eq!(s.to.station, "両国");
    assert_eq!(s.to.time.as_deref(), Some("11:27"));
    assert_eq!(s.stop_count, 8);

    let r = &res.routes[2];
    assert_eq!(r.changes, 2);
    assert_eq!(r.fare, Some(586));
    assert!(r.fastest);
    let lines: Vec<&str> = r.steps.iter().map(|s| s.line.as_str()).collect();
    assert_eq!(lines, ["JR京葉線快速", "東京メトロ日比谷線", "JR総武線"]);
    assert_eq!(r.steps[1].color.as_deref(), Some("#a59c95"));
}

#[test]
fn direct_route() {
    let q = query(
        "ベイサイド",
        "東京ディズニーランド・ステーション",
        When::Depart(at("2026-12-10T10:00")),
        Sort::Fast,
    );
    let res = parse(&fixture("direct.html"), &q).unwrap();
    assert!(!res.ambiguous);
    assert_eq!(res.from, "ベイサイド・ステーション");
    let r = &res.routes[0];
    assert_eq!(r.changes, 0);
    assert_eq!(r.fare, Some(300));
    assert_eq!(r.duration_minutes, Some(9));
    assert_eq!(r.steps.len(), 1);
    let s = &r.steps[0];
    assert_eq!(s.line, "ディズニーリゾートライン");
    assert_eq!(s.color.as_deref(), Some("#4c86bc"));
    assert_eq!(s.from.platform, None);
    assert_eq!(s.to.time.as_deref(), Some("10:12"));
    assert_eq!(s.note.as_deref(), Some("3〜6分間隔で運転"));
}

#[test]
fn ambiguous_name_lists_candidates() {
    let html = fixture("ambiguous.html");
    let when = When::Depart(at("2026-12-10T10:00"));
    let q = query("ディズニー", "両国", when, Sort::Fast);
    let res = parse(&html, &q).unwrap();
    assert!(res.ambiguous);
    assert!(res.routes.is_empty());
    assert_eq!(res.from, "ディズニー");
    let names: Vec<&str> = res
        .from_candidates
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "東京ディズニーランド・ステーション",
            "東京ディズニーシー・ステーション"
        ]
    );
    let flagged = res.ambiguous_inputs(&q);
    assert_eq!(flagged.len(), 1);
    assert_eq!(flagged[0].0, "ディズニー");

    let q = query(
        "東京ディズニーランド・ステーション",
        "両国",
        when,
        Sort::Fast,
    );
    let res = parse(&html, &q).unwrap();
    assert!(!res.ambiguous);
    assert_eq!(res.routes.len(), 3);
    let walk = &res.routes[0].steps[1];
    assert!(walk.walk);
    assert_eq!(walk.line, "徒歩");
    assert_eq!(walk.color, None);
    assert_eq!(walk.from.station, "リゾートゲートウェイ・ステーション");
    assert_eq!(walk.from.time.as_deref(), Some("10:12"));
    assert_eq!(walk.wait_minutes, Some(2));
    assert_eq!(walk.to.station, "舞浜");
    let last = res.routes[1].steps.last().unwrap();
    assert!(last.walk);
    assert_eq!(last.to.station, "両国");
    assert_eq!(last.to.time.as_deref(), Some("11:03"));
}

#[test]
fn exact_candidate_is_not_ambiguous() {
    let c = |name: &str, label: &str| Candidate {
        name: name.into(),
        label: label.into(),
        code: String::new(),
    };
    let list = [c("両国", "両国駅"), c("両国(都営線)", "両国(都営線)駅")];
    assert!(!is_ambiguous("両国", &list));
    assert!(!is_ambiguous("両国駅", &list));
    assert!(!is_ambiguous("両国(都営線)", &list));
    assert!(is_ambiguous("りょうごく", &list));
    assert!(!is_ambiguous("りょうごく", &list[..1]));
}

#[test]
fn error_and_unknown_pages() {
    let q = query("ぬぬぬ", "両国", When::Depart(at("10:00")), Sort::Fast);
    let err = parse(
        "<html><body>障害が発生しているため、ご利用いただけません</body></html>",
        &q,
    )
    .unwrap_err();
    assert!(matches!(
        err.downcast_ref::<FetchError>(),
        Some(FetchError::Blocked(_))
    ));
    let top = r#"<html><script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{}}}</script></html>"#;
    let err = parse(top, &q).unwrap_err();
    assert!(matches!(
        err.downcast_ref::<FetchError>(),
        Some(FetchError::NotFound(_))
    ));
    assert!(parse("<html></html>", &q).is_err());
}
