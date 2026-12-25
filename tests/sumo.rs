use shop::{
    pia::{self, TicketPage},
    sumo::{self, Sources},
    tickets::{Date, Source, Status, halfwidth, scan_dates, yen},
};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!(
        "{}/tests/fixtures/sumo/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn d(s: &str) -> Date {
    Date::parse(s).unwrap()
}

fn january() -> shop::tickets::Event {
    let infos = [(1, sumo::parse_info(&fixture("sumo01.html")))];
    sumo::merge(&[], &infos).remove(0)
}

#[test]
fn dates() {
    assert_eq!(d("2027-01-20").to_string(), "2027-01-20");
    assert_eq!(d("2027/1/20"), d("20270120"));
    assert!(Date::parse("2027-02-30").is_none());
    assert!(Date::parse("2027-13-01").is_none());
    assert_eq!(d("2027-01-20").weekday_ja(), "水");
    assert_eq!(d("2027-01-10").weekday_ja(), "日");
    assert!(d("2027-01-23").is_weekend());
    assert_eq!(d("2026-12-31").add_days(1), d("2027-01-01"));
    assert_eq!(d("2028-02-28").add_days(1), d("2028-02-29"));
    assert_eq!(Date::from_days(d("2027-01-20").days()), d("2027-01-20"));
}

#[test]
fn scans_japanese_dates() {
    assert_eq!(
        scan_dates("日程：2027年1月10日(日)～1月24日(日) 一般発売日：2026年12月5日(土)"),
        vec![d("2027-01-10"), d("2027-01-24"), d("2026-12-05")]
    );
    assert_eq!(
        scan_dates("2026年12月27日～1月5日"),
        vec![d("2026-12-27"), d("2027-01-05")]
    );
    assert_eq!(
        scan_dates("2027年5月9日(日)～5月23日(日) 一般発売日：2027年4月10日(土)"),
        vec![d("2027-05-09"), d("2027-05-23"), d("2027-04-10")]
    );
    assert_eq!(scan_dates("２０２７年１月２０日"), vec![d("2027-01-20")]);
    assert!(scan_dates("12日目までは8時45分開場").is_empty());
}

#[test]
fn text_helpers() {
    assert_eq!(
        halfwidth("４人マスＳ席　８０,０００円"),
        "4人マスS席 80,000円"
    );
    assert_eq!(yen("４人マスＳ席 80,000円 ※４名分"), Some(80000));
    assert_eq!(yen("平　日：22,500円"), Some(22500));
    assert_eq!(yen("no price"), None);
}

#[test]
fn classic_ticket_page() {
    let p = pia::parse_ticket_information(&fixture("info_masu.html")).unwrap();
    assert_eq!(
        p.title,
        "チケット大相撲(4人マス)<紙チケット> / 大相撲一月場所〈マス席〉"
    );
    assert_eq!(p.sale.as_deref(), Some("一般発売"));
    assert_eq!(p.state.as_deref(), Some("予定枚数終了"));
    assert_eq!(p.sale_start.as_deref(), Some("2026/12/5(土) 10:00 ~"));
    assert_eq!(p.performances.len(), 15);
    let first = &p.performances[0];
    assert_eq!(first.date, d("2027-01-10"));
    assert!(!first.holiday);
    assert!(p.performances[1].holiday);
    assert_eq!(first.time.as_deref(), Some("08:45"));
    assert_eq!(first.title.as_deref(), Some("初日"));
    assert_eq!(first.venue.as_deref(), Some("両国国技館 (東京都)"));
    assert_eq!(first.seats.len(), 4);
    assert_eq!(first.seats[0].name, "4人マスS席");
    assert_eq!(first.seats[0].price, Some(80000));
    assert_eq!(first.seats[0].price_text, "4人マスS席 80,000円 ※4名分");
    assert!(
        p.performances
            .iter()
            .flat_map(|p| &p.seats)
            .all(|s| s.status == Status::SoldOut)
    );
    let day11 = p
        .performances
        .iter()
        .find(|p| p.date == d("2027-01-20"))
        .unwrap();
    assert_eq!(day11.title.as_deref(), Some("11日目"));
    assert_eq!(day11.seats[0].price, Some(72000));
}

#[test]
fn classic_chairs_page() {
    let p = pia::parse_ticket_information(&fixture("info_isu.html")).unwrap();
    assert_eq!(p.performances.len(), 15);
    let names: Vec<_> = p.performances[0]
        .seats
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(names[..2], ["2階イスS席", "2階イスA席"]);
    assert!(names.contains(&"4人キッズ椅子B 引換券"));
    assert_eq!(p.performances[14].seats[0].price, Some(13000));
}

#[test]
fn unreadable_sales_pages_are_errors() {
    let broken = "<html><body>maintenance</body></html>";
    assert!(pia::parse_ticket_information(broken).is_err());
    let renamed = fixture("info_masu.html").replace("id=\"date_", "id=\"day_");
    assert!(pia::parse_ticket_information(&renamed).is_err());
    let withdrawn = "<html><body>現在、この発売で扱っている公演回はありません。</body></html>";
    let page = pia::parse_ticket_information(withdrawn).unwrap();
    assert!(page.performances.is_empty());

    assert!(sumo::parse_matrix(broken).is_err());
    let off_season = r#"<table class="table_scroll"><tr class="bg_gr"><th>日付</th></tr>
<tr><th colspan="2">タマリ席</th></tr></table>"#;
    assert!(sumo::parse_matrix(off_season).unwrap().dates.is_empty());

    let event = january();
    assert!(sumo::sale_groups(broken, &event, d("2026-12-05")).is_err());
    let before = sumo::sale_groups(broken, &event, d("2026-12-04")).unwrap();
    assert!(before.is_empty());
}

#[test]
fn classic_status_classes() {
    assert_eq!(pia::status("td_base_normal"), Status::Available);
    assert_eq!(pia::status("td_base_normal_s"), Status::Few);
    assert_eq!(pia::status("td_base_normal_lot"), Status::Lottery);
    assert_eq!(pia::status("td_base_normal_out"), Status::SoldOut);
    assert_eq!(pia::status("td_base_normal_no"), Status::NotOffered);
    assert_eq!(pia::status("td_base_lead"), Status::Unknown);
}

#[test]
fn y15_status_icons() {
    let icon = |m: &str| format!("ticketSelect__icon ticketSelect__icon--{m}");
    assert_eq!(
        pia::y15_status(Some(&icon("close")), "予定枚数終了"),
        Status::SoldOut
    );
    assert_eq!(pia::y15_status(Some(&icon("few")), ""), Status::Few);
    assert_eq!(
        pia::y15_status(Some("ticketSelect__icon"), "残りわずか"),
        Status::Few
    );
    assert_eq!(pia::y15_status(None, ""), Status::Available);
    assert_eq!(
        pia::y15_status(Some("ticketSelect__icon"), "謎"),
        Status::Unknown
    );
}

#[test]
fn y15_ticket_page() {
    let p = pia::parse_ticket_information(&fixture("tpia_masu1.html")).unwrap();
    assert_eq!(p.title, "大相撲一月場所〈マス席〉 | 一般発売(1人マス)");
    assert_eq!(p.sale.as_deref(), Some("一般発売"));
    assert_eq!(p.state.as_deref(), Some("予定枚数終了"));
    assert_eq!(p.sale_start.as_deref(), Some("2026/12/5(土) 10:00~"));
    assert_eq!(p.performances.len(), 15);
    let first = &p.performances[0];
    assert_eq!(first.date, d("2027-01-10"));
    assert_eq!(first.time.as_deref(), Some("08:45"));
    assert_eq!(first.title.as_deref(), Some("初日"));
    assert!(p.performances[1].holiday);
    assert_eq!(first.seats.len(), 5);
    assert_eq!(first.seats[0].name, "1人マスSS席");
    assert_eq!(first.seats[0].price, Some(24000));
    assert_eq!(first.seats[0].status, Status::SoldOut);
    let last = &p.performances[14];
    assert_eq!(last.time.as_deref(), Some("10:00"));
    assert_eq!(last.seats[0].price, Some(25000));
    assert_eq!(
        sumo::ticket_pia_group(&p.title),
        "チケットぴあ マス席 一般発売(1人マス)"
    );
}

#[test]
fn pia_links_and_busy_page() {
    let links = pia::release_links(&fixture("tpia_event.html"), pia::TICKET_PIA);
    assert_eq!(links.len(), 9);
    for (e, r) in [("2635506", "012"), ("2635506", "018"), ("2635510", "007")] {
        let u = format!("https://t.pia.jp/pia/ticketInformation.do?eventCd={e}&rlsCd={r}");
        assert!(links.contains(&u), "{u} in {links:?}");
    }
    assert!(links.iter().all(|l| !l.contains("lotRlsCd")));
    assert!(pia::is_busy(&fixture("busy.html")));
    assert!(!pia::is_busy(&fixture("ticket01.html")));
    assert_eq!(
        pia::codes("https://sumo.pia.jp/select_type.ds?eventCd=2635506&rlsCd=007"),
        Some(("2635506".into(), "007".into()))
    );
    assert_eq!(
        sumo::ticket_pia_group("大相撲一月場所〈イス席〉"),
        "チケットぴあ イス席"
    );
}

#[test]
fn basho_schedule() {
    let top = sumo::parse_schedules(&fixture("top.html"));
    assert_eq!(top.len(), 5);
    assert_eq!(top[0].start, d("2027-03-14"));
    assert_eq!(top[0].end, d("2027-03-28"));
    assert_eq!(top[0].general_sale, Some(d("2027-02-06")));
    assert_eq!(top[4].start, d("2027-11-14"));
    assert_eq!(top[4].general_sale, Some(d("2027-09-18")));

    let jan = sumo::parse_info(&fixture("sumo01.html"));
    assert_eq!(jan.title.as_deref(), Some("令和9年一月場所"));
    assert_eq!(jan.venue.as_deref(), Some("両国国技館"));
    let s = jan.schedule.as_ref().unwrap();
    assert_eq!((s.start, s.end), (d("2027-01-10"), d("2027-01-24")));
    assert_eq!(s.general_sale, Some(d("2026-12-05")));

    let mar = sumo::parse_info(&fixture("sumo03.html"));
    assert_eq!(
        mar.venue.as_deref(),
        Some("エディオンアリーナ大阪(大阪府立体育会館)")
    );

    let events = sumo::merge(&top, &[(1, jan), (3, mar)]);
    let ids: Vec<_> = events.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "2026-03", "2027-01", "2027-03", "2027-05", "2027-07", "2027-09", "2027-11"
        ]
    );
    let haru = events.iter().find(|e| e.id == "2027-03").unwrap();
    assert_eq!(haru.name, "令和9年三月場所");
    assert_eq!(haru.name_en.as_deref(), Some("Haru basho 2027"));
    assert_eq!(
        haru.venue.as_deref(),
        Some("エディオンアリーナ大阪(大阪府立体育会館)")
    );
    assert_eq!(haru.buy_url, "https://sumo.pia.jp/ticket03.jsp");
    let hatsu = events.iter().find(|e| e.id == "2027-01").unwrap();
    assert_eq!(hatsu.name, "令和9年一月場所");
    assert_eq!(
        hatsu.availability_url.as_deref(),
        Some("https://sumo.pia.jp/vacant/va01.jsp")
    );

    let upcoming: Vec<_> = events
        .into_iter()
        .filter(|e| e.end >= d("2026-12-05"))
        .collect();
    for arg in [
        None,
        Some("hatsu"),
        Some("1"),
        Some("01"),
        Some("jan"),
        Some("2027-01"),
        Some("2027-01-20"),
    ] {
        assert_eq!(sumo::pick(&upcoming, arg).unwrap().id, "2027-01", "{arg:?}");
    }
    assert_eq!(sumo::pick(&upcoming, Some("kyushu")).unwrap().id, "2027-11");
    assert!(sumo::pick(&upcoming, Some("2027-02-01")).is_err());
    assert!(sumo::pick(&upcoming, Some("winter")).is_err());
}

#[test]
fn buy_groups_and_prices() {
    let groups = sumo::parse_buy_groups(&fixture("ticket01.html"));
    assert_eq!(groups.len(), 8);
    assert_eq!(groups[0].0, "タマリ席(QRチケット)");
    assert_eq!(
        groups[0].1,
        "https://sumo.pia.jp/select_type.ds?eventCd=2635513&rlsCd=004"
    );

    let prices = sumo::parse_prices(&fixture("seat01.html"));
    let row = |n: &str| prices.iter().find(|p| p.name == n).unwrap();
    assert_eq!(
        row("1人マスSS席").tiers,
        [
            ("平日".to_string(), 22500),
            ("土日祝".to_string(), 24000),
            ("14日目・千秋楽".to_string(), 25000)
        ]
    );
    assert_eq!(row("2人マスB席").tiers[1], ("土日祝".to_string(), 25000));
    assert_eq!(
        row("6人キッズ桝C 引換券").tiers,
        [("全日程".to_string(), 45000)]
    );
}

#[test]
fn summary_matrix() {
    let m = sumo::parse_matrix(&fixture("va01.html")).unwrap();
    assert!(m.title.contains("令和9年"));
    assert_eq!(m.dates.len(), 15);
    assert_eq!(m.dates[0], (1, 10, false));
    assert_eq!(m.dates[1], (1, 11, true));
    assert_eq!(m.rows.len(), 28);
    let names: Vec<_> = m.rows.iter().map(|r| r.name.as_str()).collect();
    for n in [
        "タマリ席",
        "1人マスSS席",
        "2人マスC席",
        "4人マスS席",
        "5人マスB席",
        "6人キッズ桝C引換券",
        "イスS席",
        "お~いお茶1本飲めマスC席",
    ] {
        assert!(names.contains(&n), "{n} in {names:?}");
    }
    assert!(m.rows.iter().all(|r| r.cells.len() == 15));
    assert!(
        m.rows
            .iter()
            .flat_map(|r| &r.cells)
            .all(|(s, _)| *s == Status::NotOnSale)
    );
}

#[test]
fn seat_keys_match_across_pages() {
    let k = sumo::seat_key;
    assert_eq!(k("2階イスS席"), k("イスS席"));
    assert_eq!(k("2階イスD席 大人"), k("イスD席(大人/子供)"));
    assert_eq!(k("４人マスＳ席"), k("4人マスS席"));
    assert_eq!(
        k("赤ちゃん抱っこ撮影付4人マスC"),
        k("赤ちゃん抱っこ撮影付き4人マスC席")
    );
    assert_eq!(k("6人キッズ桝C 引換券"), k("6人キッズ桝C引換券"));
    assert_ne!(k("4人マスS席"), k("1人マスS席"));
}

#[test]
fn resale_opens_the_monday_after_general_sale() {
    assert_eq!(sumo::resale_opens(d("2026-12-05")), d("2026-12-07"));
    assert_eq!(sumo::resale_opens(d("2027-02-06")), d("2027-02-08"));
    assert_eq!(sumo::resale_opens(d("2027-02-08")), d("2027-02-15"));
}

fn sources() -> (
    Vec<(String, String, TicketPage)>,
    sumo::Matrix,
    Vec<sumo::PriceRow>,
) {
    let groups = vec![
        (
            "4人マス席(紙チケット)".to_string(),
            "https://sumo.pia.jp/ticketInformation.do?eventCd=2635506&rlsCd=007".to_string(),
            pia::parse_ticket_information(&fixture("info_masu.html")).unwrap(),
        ),
        (
            "チケットぴあ マス席 一般発売(1人マス)".to_string(),
            "https://t.pia.jp/pia/ticketInformation.do?eventCd=2635506&rlsCd=012".to_string(),
            pia::parse_ticket_information(&fixture("tpia_masu1.html")).unwrap(),
        ),
    ];
    (
        groups,
        sumo::parse_matrix(&fixture("va01.html")).unwrap(),
        sumo::parse_prices(&fixture("seat01.html")),
    )
}

#[test]
fn builds_days_from_live_pages_and_summary() {
    let event = january();
    let (groups, matrix, prices) = sources();
    let a = sumo::build(
        &event,
        &Sources {
            groups: &groups,
            matrix: Some(&matrix),
            prices: &prices,
        },
        d("2026-12-05"),
    );
    assert!(a.sale_open);
    assert!(a.login_required_to_buy);
    assert_eq!(a.groups.len(), 2);
    assert_eq!(a.groups[0].state.as_deref(), Some("予定枚数終了"));
    assert_eq!(a.resale.as_ref().unwrap().opens, Some(d("2026-12-07")));
    assert_eq!(a.days.len(), 15);
    let labels: Vec<_> = a.days.iter().map(|d| d.label.as_str()).collect();
    assert_eq!(
        (labels[0], labels[7], labels[10], labels[14]),
        ("初日", "中日", "11日目", "千秋楽")
    );

    let day = |s: &str| a.days.iter().find(|x| x.date == d(s)).unwrap();
    let wed = day("2027-01-20");
    assert_eq!(wed.weekday, "水");
    assert_eq!(wed.open.as_deref(), Some("08:45"));
    assert!(!wed.available);
    assert_eq!(wed.buy_url, "https://sumo.pia.jp/ticket01.jsp");
    let seat = |dd: &shop::tickets::Day, n: &str, src: Source| {
        dd.seats
            .iter()
            .find(|s| s.name == n && s.source == src)
            .unwrap_or_else(|| panic!("{n} {src:?}"))
            .price
    };
    assert_eq!(seat(wed, "4人マスS席", Source::Live), Some(72000));
    assert_eq!(seat(wed, "1人マスSS席", Source::Live), Some(22500));
    assert_eq!(seat(wed, "タマリ席", Source::Summary), Some(25000));
    assert_eq!(seat(wed, "2人マスB席", Source::Summary), Some(22000));
    assert!(
        !wed.seats
            .iter()
            .any(|s| s.source == Source::Summary && s.name == "4人マスS席")
    );
    assert_eq!(
        seat(day("2027-01-11"), "2人マスB席", Source::Summary),
        Some(25000)
    );
    assert_eq!(
        seat(day("2027-01-23"), "2人マスB席", Source::Summary),
        Some(28000)
    );
    let tamari = wed.seats.iter().find(|s| s.name == "タマリ席").unwrap();
    assert_eq!(tamari.status, Status::NotOnSale);
    assert_eq!(
        tamari.url.as_deref(),
        Some("https://sumo.pia.jp/vacant/va01.jsp")
    );
    assert!(a.notes.iter().any(|n| n.contains("11:00 and 17:00")));
}

#[test]
fn before_general_sale() {
    let event = january();
    let a = sumo::build(
        &event,
        &Sources {
            groups: &[],
            matrix: None,
            prices: &[],
        },
        d("2026-11-30"),
    );
    assert!(!a.sale_open);
    assert_eq!(a.days.len(), 15);
    assert!(a.days.iter().all(|d| d.seats.is_empty() && !d.available));
    assert!(a.notes[0].contains("General sale opens 2026-12-05"));
}

#[test]
fn stale_pages_for_another_basho_are_ignored() {
    let mut event = january();
    event.start = d("2028-01-09");
    event.end = d("2028-01-23");
    let (groups, matrix, prices) = sources();
    let a = sumo::build(
        &event,
        &Sources {
            groups: &groups,
            matrix: Some(&matrix),
            prices: &prices,
        },
        d("2027-12-01"),
    );
    assert!(a.groups.is_empty());
    assert!(a.days.iter().all(|d| d.seats.is_empty()));
}

#[test]
fn open_seats_are_available() {
    let html = r##"<html><body><div id="sale-kind"><table><tr><th><h2>一般発売</h2></th><th class="w83">発売中</th></tr></table></div>
<table>
<tr><th><label id="date_0">2027/ 1/20(水)&nbsp; 08:45&nbsp;開演</label></th>
<td class="td_base_lead"><label id="title_0">11日目</label></td></tr>
<tr>
<td class="td_base_normal" id="0_0"><a href="#"><strong><label id="zone_name_0_0">４人マスＳ席 72,000円 ※４名分</label></strong></a></td>
<td class="td_base_normal_s" id="0_1"><a href="#"><strong><label id="zone_name_0_1">４人マスＡ席 60,000円 ※４名分</label></strong></a></td>
<td class="td_base_normal_out" id="0_2"><span><strong><label id="zone_name_0_2">４人マスＢ席 44,000円 ※４名分</label></strong></span></td>
</tr></table></body></html>"##;
    let page = pia::parse_ticket_information(html).unwrap();
    assert_eq!(page.state.as_deref(), Some("発売中"));
    let st: Vec<_> = page.performances[0]
        .seats
        .iter()
        .map(|s| s.status)
        .collect();
    assert_eq!(st, [Status::Available, Status::Few, Status::SoldOut]);

    let event = january();
    let groups = vec![("4人マス席".to_string(), "u".to_string(), page)];
    let a = sumo::build(
        &event,
        &Sources {
            groups: &groups,
            matrix: None,
            prices: &[],
        },
        d("2026-12-06"),
    );
    let wed = a.days.iter().find(|x| x.date == d("2027-01-20")).unwrap();
    assert!(wed.available);
    assert!(!a.days[0].available);
    assert!(!a.notes.iter().any(|n| n.contains("11:00 and 17:00")));

    let filtered = |seat: &str, buyable: bool| {
        let mut days = sumo::build(
            &event,
            &Sources {
                groups: &groups,
                matrix: None,
                prices: &[],
            },
            d("2026-12-06"),
        )
        .days;
        sumo::filter_seats(&mut days, Some(seat), buyable);
        days
    };
    for (seat, rows, available) in [
        ("4人マスS", 1, true),
        ("4人マスB", 1, false),
        ("4人マス", 3, true),
        ("タマリ", 0, false),
    ] {
        let days = filtered(seat, false);
        let wed = days.iter().find(|x| x.date == d("2027-01-20")).unwrap();
        assert_eq!(
            (wed.seats.len(), wed.available),
            (rows, available),
            "{seat}"
        );
    }
    assert_eq!(filtered("4人マスS", true).len(), 1);
    assert!(filtered("4人マスB", true).is_empty());
}
