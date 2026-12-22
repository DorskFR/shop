use std::borrow::Cow;

use anstream::println;
use anstyle::{AnsiColor, Style};
use shop::{
    amazon, apple, decathlon, keepa, ltike,
    product::{self, yen},
    rakuten, tickets, transit, venue, yodobashi,
};

const PRICE: Style = Style::new()
    .bold()
    .fg_color(Some(anstyle::Color::Ansi(AnsiColor::Green)));
const LIST_PRICE: Style = Style::new().dimmed().strikethrough();
const RATING: Style = Style::new().fg_color(Some(anstyle::Color::Ansi(AnsiColor::Yellow)));
const BADGE: Style = Style::new().fg_color(Some(anstyle::Color::Ansi(AnsiColor::Cyan)));
const WARN: Style = Style::new().fg_color(Some(anstyle::Color::Ansi(AnsiColor::Magenta)));
const TITLE: Style = Style::new().bold();
const DIM: Style = Style::new().dimmed();
pub const ERROR: Style = Style::new()
    .bold()
    .fg_color(Some(anstyle::Color::Ansi(AnsiColor::Red)));

fn paint(style: Style, text: &str) -> String {
    format!("{style}{}{style:#}", sanitize_display(text))
}

fn is_unsafe_display(c: char) -> bool {
    (c.is_control() && c != '\n' && c != '\t')
        || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

pub fn sanitize_display(text: &str) -> Cow<'_, str> {
    if !text.chars().any(is_unsafe_display) {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 8);
    for c in text.chars() {
        if is_unsafe_display(c) {
            out.push_str(&format!("\\u{{{:x}}}", c as u32));
        } else {
            out.push(c);
        }
    }
    Cow::Owned(out)
}

fn label(name: &str) -> String {
    paint(DIM, &format!("{name:<13}"))
}

fn stars(rating: Option<f64>, count: Option<u64>) -> String {
    stars_with(1, rating, count)
}

fn venue_stars(rating: Option<f64>, count: Option<u64>) -> String {
    stars_with(2, rating, count)
}

fn stars_with(decimals: usize, rating: Option<f64>, count: Option<u64>) -> String {
    let text = match (rating, count) {
        (Some(r), Some(c)) => format!("★{r:.decimals$} ({c})"),
        (Some(r), None) => format!("★{r:.decimals$}"),
        (None, Some(c)) => format!("({c} ratings)"),
        (None, None) => return paint(DIM, "no rating"),
    };
    paint(RATING, &text)
}

pub fn search(results: &[amazon::SearchResult]) {
    for (i, r) in results.iter().enumerate() {
        let mut head = format!(
            "{:>2}. {}  {}",
            i + 1,
            match &r.price {
                Some(p) => paint(PRICE, p),
                None => paint(DIM, "no price"),
            },
            stars(r.rating, r.rating_count)
        );
        if let Some(lp) = &r.list_price {
            head.push_str(&format!("  {}", paint(LIST_PRICE, lp)));
        }
        if r.sponsored {
            head.push_str(&format!("  {}", paint(WARN, "[sponsored]")));
        }
        for b in &r.badges {
            head.push_str(&format!("  {}", paint(BADGE, &format!("[{b}]"))));
        }
        println!("{head}");
        println!("    {}", paint(TITLE, &r.title));
        if let Some(b) = &r.bought_past_month {
            println!("    {}", sanitize_display(b));
        }
        println!("    {}", paint(DIM, &r.url));
    }
}

pub fn item(item: &amazon::Item) {
    println!("{}", paint(TITLE, &item.title));
    println!("{}", paint(DIM, &item.url));
    if let Some(v) = &item.brand {
        println!("{}{}", label("brand"), sanitize_display(v));
    }
    if let Some(v) = &item.price {
        println!("{}{}", label("price"), paint(PRICE, v));
    }
    if let Some(v) = &item.list_price {
        println!("{}{}", label("list price"), paint(LIST_PRICE, v));
    }
    if let Some(v) = &item.availability {
        println!("{}{}", label("availability"), sanitize_display(v));
    }
    if let Some(v) = &item.seller {
        println!("{}{}", label("seller"), sanitize_display(v));
    }
    println!(
        "{}{}",
        label("rating"),
        stars(item.rating, item.rating_count)
    );
    if !item.histogram.is_empty() {
        let h: Vec<String> = item
            .histogram
            .iter()
            .map(|r| format!("{}★ {}%", r.stars, r.percent))
            .collect();
        println!("{}{}", label(""), paint(RATING, &h.join("  ")));
    }
    if !item.categories.is_empty() {
        println!(
            "{}{}",
            label("category"),
            sanitize_display(&item.categories.join(" › "))
        );
    }
    if !item.features.is_empty() {
        println!("\n{}", paint(TITLE, "features"));
        for f in &item.features {
            println!("  - {}", sanitize_display(f));
        }
    }
    if !item.details.is_empty() {
        println!("\n{}", paint(TITLE, "details"));
        for (k, v) in &item.details {
            println!("  {}: {}", paint(DIM, k), sanitize_display(v));
        }
    }
    if !item.reviews.is_empty() {
        println!(
            "\n{}",
            paint(
                DIM,
                &format!(
                    "{} top reviews (shop amazon reviews {})",
                    item.reviews.len(),
                    item.asin
                )
            )
        );
    }
}

pub fn price_chart(c: &keepa::PriceChart) {
    println!("{}", c.path);
    println!("{}", paint(DIM, &c.keepa_url));
}

pub fn reviews(item: &amazon::Item) {
    println!(
        "{}  {}",
        paint(TITLE, &item.title),
        stars(item.rating, item.rating_count)
    );
    for r in &item.reviews {
        println!();
        let rating = r
            .rating
            .map(|x| paint(RATING, &format!("★{x:.0}")))
            .unwrap_or_default();
        let verified = if r.verified {
            format!("  {}", paint(BADGE, "[verified purchase]"))
        } else {
            String::new()
        };
        println!(
            "{rating} {}{verified}",
            paint(TITLE, r.title.as_deref().unwrap_or(""))
        );
        let by: Vec<&str> = [r.author.as_deref(), r.date.as_deref(), r.variant.as_deref()]
            .into_iter()
            .flatten()
            .collect();
        println!("{}", paint(DIM, &by.join(" · ")));
        println!("{}", sanitize_display(&r.body));
        if let Some(h) = &r.helpful {
            println!("{}", paint(DIM, &format!("({h})")));
        }
    }
}

pub fn rakuten_search(res: &rakuten::SearchPage) {
    println!(
        "{}",
        paint(
            DIM,
            &format!(
                "{} results, page {}/{}",
                res.count, res.page, res.page_count
            )
        )
    );
    for (i, it) in res.items.iter().enumerate() {
        let mut head = format!(
            "{:>2}. {}  {}  {}",
            i + 1,
            price(it.price),
            rakuten_stars(it),
            sanitize_display(&it.shop)
        );
        if it.postage_included {
            head.push_str(&format!("  {}", paint(BADGE, "[送料込]")));
        }
        if !it.in_stock {
            head.push_str(&format!("  {}", paint(WARN, "[out of stock]")));
        }
        println!("{head}");
        println!("    {}", paint(TITLE, &it.name));
        println!(
            "    {}",
            paint(DIM, &format!("{}  ({})", it.url, it.item_code))
        );
    }
}

pub fn rakuten_item(it: &rakuten::Item) {
    println!("{}", paint(TITLE, &it.name));
    println!("{}", paint(DIM, &it.url));
    println!("{}{}", label("price"), price(it.price));
    println!(
        "{}{} ({})",
        label("shop"),
        sanitize_display(&it.shop),
        sanitize_display(&it.shop_code)
    );
    println!("{}{}", label("rating"), rakuten_stars(it));
    let stock = if it.in_stock {
        "yes".to_string()
    } else {
        paint(WARN, "no")
    };
    println!("{}{stock}", label("in stock"));
    println!(
        "{}{}",
        label("postage incl."),
        if it.postage_included { "yes" } else { "no" }
    );
    println!("{}{}x", label("points"), it.point_rate);
    if let Some(c) = &it.catchcopy {
        println!("\n{}", sanitize_display(c));
    }
    if let Some(c) = &it.caption {
        println!("\n{}", sanitize_display(c));
    }
}

fn rakuten_stars(it: &rakuten::Item) -> String {
    stars(it.rating, Some(it.rating_count).filter(|&c| c > 0))
}

pub fn products(res: &product::SearchPage) {
    if let Some(total) = res.total {
        println!(
            "{}",
            paint(DIM, &format!("{total} results, page {}", res.page))
        );
    }
    for (i, p) in res.items.iter().enumerate() {
        let mut head = format!("{:>2}. {}", i + 1, price(p.price));
        if p.rating.is_some() || p.rating_count.is_some() {
            head.push_str(&format!("  {}", stars(p.rating, p.rating_count)));
        }
        if let Some(lp) = p.list_price.filter(|lp| Some(*lp) != p.price) {
            head.push_str(&format!("  {}", paint(LIST_PRICE, &yen(lp))));
        }
        if p.in_stock == Some(false) {
            head.push_str(&format!("  {}", paint(WARN, "[out of stock]")));
        }
        for b in &p.badges {
            head.push_str(&format!("  {}", paint(BADGE, &format!("[{b}]"))));
        }
        println!("{head}");
        let name = match p.brand.as_ref().filter(|b| !p.name.starts_with(b.as_str())) {
            Some(b) => format!("{} {}", paint(DIM, b), paint(TITLE, &p.name)),
            None => paint(TITLE, &p.name),
        };
        println!("    {name}");
        if !p.details.is_empty() {
            let row: Vec<String> = p.details.iter().map(|(k, v)| format!("{k} {v}")).collect();
            println!("    {}", paint(DIM, &row.join(" · ")));
        }
        println!("    {}", paint(DIM, &p.url));
    }
}

pub fn decathlon_category(c: &decathlon::CategoryPage) {
    println!("{}", paint(TITLE, &c.name));
    println!("{}", paint(DIM, &c.url));
    for s in &c.subcategories {
        let count = s.count.map(|n| format!("  {n}")).unwrap_or_default();
        println!("  {}{}", sanitize_display(&s.path), paint(DIM, &count));
    }
    if !c.subcategories.is_empty() {
        println!();
    }
    products(&c.results);
}

pub fn product(p: &product::Product) {
    println!("{}", paint(TITLE, &p.name));
    println!("{}", paint(DIM, &p.url));
    println!("{}{}", label("id"), sanitize_display(&p.id));
    if let Some(v) = &p.brand {
        println!("{}{}", label("brand"), sanitize_display(v));
    }
    println!("{}{}", label("price"), price(p.price));
    if let Some(lp) = p.list_price.filter(|lp| Some(*lp) != p.price) {
        println!("{}{}", label("list price"), paint(LIST_PRICE, &yen(lp)));
    }
    if p.rating.is_some() || p.rating_count.is_some() {
        println!("{}{}", label("rating"), stars(p.rating, p.rating_count));
    }
    if let Some(s) = p.in_stock {
        let v = if s {
            "yes".to_string()
        } else {
            paint(WARN, "no")
        };
        println!("{}{v}", label("in stock"));
    }
    if !p.badges.is_empty() {
        println!("{}{}", label("badges"), paint(BADGE, &p.badges.join(", ")));
    }
    if !p.categories.is_empty() {
        println!(
            "{}{}",
            label("category"),
            sanitize_display(&p.categories.join(" › "))
        );
    }
    if !p.variants.is_empty() {
        println!(
            "{}{}",
            label("variants"),
            sanitize_display(&p.variants.join(", "))
        );
    }
    if !p.details.is_empty() {
        println!("\n{}", paint(TITLE, "details"));
        for (k, v) in &p.details {
            println!("  {}: {}", paint(DIM, k), sanitize_display(v));
        }
    }
    if let Some(d) = &p.description {
        println!("\n{}", sanitize_display(d));
    }
}

pub fn yodobashi_stock(s: &yodobashi::Stock) {
    println!("{}", paint(DIM, &s.url));
    if s.stores.is_empty() {
        println!("{}", paint(DIM, "no matching stores"));
    }
    for st in &s.stores {
        let mut head = paint(if st.in_stock { PRICE } else { WARN }, &st.stock);
        if let Some(p) = &st.pickup {
            head.push_str(&format!("  {}", sanitize_display(p)));
        }
        if st.on_display {
            head.push_str(&format!("  {}", paint(BADGE, "[on display]")));
        }
        println!("{}  {head}", paint(TITLE, &st.name));
        let facts = [
            Some(st.prefecture.to_string()).filter(|p| !p.is_empty()),
            st.price.map(yen),
            st.hours.clone(),
        ];
        let facts: Vec<String> = facts.into_iter().flatten().collect();
        println!("    {}", paint(DIM, &facts.join(" · ")));
    }
}

pub fn ltike_passes(passes: &[ltike::Pass]) {
    for p in passes {
        println!("{}", paint(TITLE, &p.name));
        let prices: Vec<String> = p
            .prices
            .iter()
            .map(|(who, n)| {
                format!(
                    "{} {}",
                    paint(DIM, who),
                    paint(PRICE, &format!("{}～", yen(*n)))
                )
            })
            .collect();
        println!("    {}", prices.join("  "));
        for a in &p.attractions {
            println!("    - {}", sanitize_display(a));
        }
        for s in &p.sales {
            let note = s.note.as_deref().unwrap_or_default();
            println!(
                "    {}  {}",
                paint(BADGE, &s.id),
                paint(DIM, &format!("{note} {}", s.url))
            );
        }
    }
}

pub fn ltike_days(p: &ltike::PassDays) {
    println!("{}", paint(TITLE, &p.name));
    println!("{}", paint(DIM, &p.url));
    for s in &p.sales {
        let period = s.period.as_deref().unwrap_or_default();
        println!(
            "{}{} → {}  {}  {}",
            label("sale"),
            s.from,
            s.to,
            sanitize_display(&s.state),
            paint(DIM, period)
        );
    }
    if p.days.is_empty() {
        println!("{}", paint(DIM, "no matching days"));
    }
    for d in &p.days {
        for s in &d.seats {
            let price = s.price.map(yen).unwrap_or_default();
            println!(
                "{} ({})  {}  {}  {}",
                d.date,
                d.weekday,
                status(s.status),
                paint(PRICE, &price),
                sanitize_display(&s.name)
            );
        }
    }
    for n in &p.notes {
        println!("{}", paint(DIM, &format!("note: {n}")));
    }
}

pub fn venues(res: &venue::SearchPage) {
    if let Some(total) = res.total {
        println!(
            "{}",
            paint(DIM, &format!("{total} results, page {}", res.page))
        );
    }
    for (i, v) in res.items.iter().enumerate() {
        let mut head = Vec::new();
        if v.rating.is_some() || v.rating_count.is_some() {
            head.push(venue_stars(v.rating, v.rating_count));
        }
        if let Some(b) = &v.budget {
            head.push(paint(PRICE, b));
        }
        for b in &v.badges {
            head.push(paint(BADGE, &format!("[{b}]")));
        }
        println!("{:>2}. {}", i + 1, head.join("  "));
        let mut name = paint(TITLE, &v.name);
        if !v.genre.is_empty() {
            name.push_str(&format!("  {}", paint(DIM, &v.genre.join(", "))));
        }
        println!("    {name}");
        if let Some(a) = v.access.as_ref().or(v.area.as_ref()) {
            println!("    {}", sanitize_display(a));
        }
        println!("    {}", paint(DIM, &v.url));
    }
}

pub fn venue(v: &venue::Venue) {
    println!("{}", paint(TITLE, &v.name));
    println!("{}", paint(DIM, &v.url));
    println!("{}{}", label("id"), sanitize_display(&v.id));
    if !v.genre.is_empty() {
        println!(
            "{}{}",
            label("genre"),
            sanitize_display(&v.genre.join(", "))
        );
    }
    if v.rating.is_some() || v.rating_count.is_some() {
        println!(
            "{}{}",
            label("rating"),
            venue_stars(v.rating, v.rating_count)
        );
    }
    let rows = [
        ("budget", &v.budget),
        ("area", &v.area),
        ("address", &v.address),
        ("access", &v.access),
        ("hours", &v.hours),
        ("closed", &v.closed),
        ("phone", &v.phone),
        ("booking", &v.booking_url),
    ];
    for (name, value) in rows {
        if let Some(value) = value {
            let value = sanitize_display(value);
            let mut lines = value.lines();
            println!("{}{}", label(name), lines.next().unwrap_or_default());
            for l in lines {
                println!("{}{l}", label(""));
            }
        }
    }
    if !v.badges.is_empty() {
        println!("{}{}", label("badges"), paint(BADGE, &v.badges.join(", ")));
    }
    if !v.details.is_empty() {
        println!("\n{}", paint(TITLE, "details"));
        for (k, val) in &v.details {
            println!("  {}: {}", paint(DIM, k), sanitize_display(val));
        }
    }
    if !v.menus.is_empty() {
        println!("\n{}", paint(TITLE, "menus"));
        for m in &v.menus {
            let p = match (m.price, &m.price_text) {
                (Some(p), _) => paint(PRICE, &yen(p)),
                (None, Some(t)) => paint(PRICE, t),
                (None, None) => String::new(),
            };
            println!("  {p}  {}", sanitize_display(&m.name));
            if let Some(d) = &m.description {
                println!("    {}", paint(DIM, d));
            }
        }
    }
    if let Some(d) = &v.description {
        println!("\n{}", sanitize_display(d));
    }
}

pub fn apple_configuration(c: &apple::Configuration) {
    println!("{}", paint(TITLE, &c.name));
    println!("{}", paint(DIM, &c.url));
    println!("{}{}", label("model"), sanitize_display(&c.model));
    if let Some(p) = &c.part_number {
        println!("{}{}", label("part"), sanitize_display(p));
    }
    println!("{}{}", label("price"), paint(PRICE, &yen(c.price)));
    println!(
        "{}{} to {} {}",
        label("range"),
        yen(c.min_price),
        yen(c.max_price),
        paint(DIM, "(this chip)")
    );
    for g in c.options.iter().filter(|g| g.choices.len() > 1) {
        let note = g
            .note
            .as_ref()
            .map(|n| format!("  {}", paint(DIM, n)))
            .unwrap_or_default();
        println!("\n{}{note}", paint(TITLE, &g.name));
        let width = g
            .choices
            .iter()
            .map(|x| x.label.chars().count())
            .max()
            .unwrap_or(0);
        for x in &g.choices {
            let mark = if x.selected { "*" } else { " " };
            let pad = " ".repeat(width - x.label.chars().count());
            let tail = match (x.delta, x.price, &x.note) {
                (_, _, Some(n)) => paint(WARN, n),
                (Some(0), _, None) if x.selected => String::new(),
                (Some(d), Some(p), None) => {
                    format!("{:>12}  {}", signed_yen(d), paint(PRICE, &yen(p)))
                }
                _ => String::new(),
            };
            println!(
                "{}",
                format!("  {mark} {}{pad}  {tail}", sanitize_display(&x.label)).trim_end()
            );
        }
    }
}

fn signed_yen(d: i64) -> String {
    let sign = if d < 0 { "-" } else { "+" };
    format!("{sign}{}", yen(d.unsigned_abs()))
}

fn price(p: Option<u64>) -> String {
    match p {
        Some(p) => paint(PRICE, &yen(p)),
        None => paint(DIM, "no price"),
    }
}

pub fn ticket_events(events: &[tickets::Event]) {
    if events.is_empty() {
        println!("{}", paint(DIM, "no upcoming events"));
    }
    for (i, e) in events.iter().enumerate() {
        let mut head = format!("{:>2}. {}", i + 1, paint(TITLE, &e.name));
        if let Some(en) = &e.name_en {
            head.push_str(&format!("  {}", paint(DIM, en)));
        }
        println!("{head}");
        let mut line = format!("    {} → {}", e.start, e.end);
        if let Some(v) = &e.venue {
            line.push_str(&format!("  {}", sanitize_display(v)));
        }
        println!("{line}");
        if let Some(g) = e.general_sale {
            println!("    general sale {g}");
        }
        println!("    {}", paint(DIM, &format!("{}  ({})", e.buy_url, e.id)));
    }
}

fn cols(s: &str) -> usize {
    s.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum()
}

fn status(s: tickets::Status) -> String {
    let text = format!("{} {}", s.mark(), s.label());
    match s {
        tickets::Status::Available | tickets::Status::Few | tickets::Status::Lottery => {
            paint(PRICE, &text)
        }
        tickets::Status::SoldOut => paint(WARN, &text),
        _ => paint(DIM, &text),
    }
}

pub fn ticket_availability(a: &tickets::Availability) {
    let e = &a.event;
    let mut head = paint(TITLE, &e.name);
    if let Some(en) = &e.name_en {
        head.push_str(&format!("  {}", paint(DIM, en)));
    }
    println!("{head}");
    let mut when = format!("{} → {}", e.start, e.end);
    if let Some(v) = &e.venue {
        when.push_str(&format!("  {}", sanitize_display(v)));
    }
    println!("{}{when}", label("dates"));
    if let Some(g) = e.general_sale {
        println!("{}{g}", label("general sale"));
    }
    println!(
        "{}{}",
        label("sale open"),
        if a.sale_open { "yes" } else { "no" }
    );
    println!("{}{}", label("buy"), sanitize_display(&e.buy_url));
    for g in &a.groups {
        let state = g.state.as_deref().unwrap_or("on sale");
        println!(
            "{}{}  {}\n{}{}",
            label("group"),
            sanitize_display(&g.name),
            paint(if g.state.is_some() { WARN } else { PRICE }, state),
            label(""),
            paint(DIM, &g.url)
        );
    }
    if let Some(r) = &a.resale {
        let from = r.opens.map(|d| format!("from {d}  ")).unwrap_or_default();
        println!("{}{from}{}", label("resale"), paint(DIM, &r.url));
    }
    if a.days.is_empty() {
        println!("\n{}", paint(DIM, "no matching days"));
    }
    for d in &a.days {
        let mut line = format!(
            "\n{} ({}) {}",
            paint(TITLE, &d.date.to_string()),
            d.weekday,
            sanitize_display(&d.label)
        );
        if let Some(o) = &d.open {
            line.push_str(&format!("  open {}", sanitize_display(o)));
        }
        line.push_str("  ");
        line.push_str(&if d.available {
            paint(PRICE, "seats available")
        } else if d.seats.iter().any(|s| s.status == tickets::Status::SoldOut) {
            paint(WARN, "sold out")
        } else {
            paint(DIM, "no seats on sale")
        });
        println!("{line}");
        let width = d.seats.iter().map(|s| cols(&s.name)).max().unwrap_or(0);
        for s in &d.seats {
            let price = s.price.map(yen).unwrap_or_default();
            let pad = " ".repeat(width.saturating_sub(cols(&s.name)));
            let src = match s.source {
                tickets::Source::Live => s.group.clone().unwrap_or_default(),
                tickets::Source::Summary => "summary table".to_string(),
            };
            println!(
                "  {}{pad}  {:>9}  {}  {}",
                sanitize_display(&s.name),
                price,
                status(s.status),
                paint(DIM, &src)
            );
        }
    }
    if !a.notes.is_empty() {
        println!();
        for n in &a.notes {
            println!("{}", paint(DIM, &format!("note: {n}")));
        }
    }
}

fn line_style(hex: Option<&str>) -> Style {
    let rgb = hex
        .and_then(|h| u32::from_str_radix(h.trim_start_matches('#'), 16).ok())
        .map(|n| anstyle::RgbColor((n >> 16) as u8, (n >> 8) as u8, n as u8));
    match rgb {
        Some(c) => Style::new().bold().fg_color(Some(c.into())),
        None => DIM,
    }
}

fn pad(s: &str, width: usize) -> String {
    format!(
        "{}{}",
        sanitize_display(s),
        " ".repeat(width.saturating_sub(cols(s)))
    )
}

fn candidates(input: &str, list: &[transit::Candidate]) {
    println!("{} {}", paint(WARN, "ambiguous:"), paint(TITLE, input));
    for c in list {
        println!("  {}  {}", sanitize_display(&c.name), paint(DIM, &c.label));
    }
}

pub fn transit(res: &transit::Search, ambiguous: &[(&str, &[transit::Candidate])]) {
    if res.ambiguous {
        for (input, list) in ambiguous {
            candidates(input, list);
        }
        println!(
            "{}",
            paint(DIM, "pass one of these names exactly as FROM or TO")
        );
        return;
    }
    let when = match res.when {
        "arrive" => "arrive by",
        "first_train" => "first train",
        "last_train" => "last train",
        _ => "depart",
    };
    let sort = match res.sort {
        transit::Sort::Fast => "fastest",
        transit::Sort::Changes => "fewest changes",
        transit::Sort::Cheap => "cheapest",
    };
    println!(
        "{}  {}",
        paint(TITLE, &format!("{} → {}", res.from, res.to)),
        paint(DIM, &format!("{when} {}  sorted {sort}", res.date))
    );
    for (name, list) in [
        (&res.from, &res.from_candidates),
        (&res.to, &res.to_candidates),
    ] {
        let others: Vec<&str> = list
            .iter()
            .map(|c| c.name.as_str())
            .filter(|n| n != name)
            .collect();
        if !others.is_empty() {
            println!(
                "{}",
                paint(DIM, &format!("{name}: also {}", others.join(", ")))
            );
        }
    }
    for r in &res.routes {
        let mut head = format!(
            "\n{}  {}",
            paint(TITLE, &format!("Route {}", r.number)),
            paint(TITLE, &format!("{} → {}", r.departure, r.arrival))
        );
        if let Some(d) = r.duration_minutes {
            head.push_str(&format!("  {d} min"));
        }
        if let Some(b) = r.on_board_minutes {
            head.push_str(&paint(DIM, &format!(" ({b} on board)")));
        }
        head.push_str(&format!(
            "  {} change{}",
            r.changes,
            if r.changes == 1 { "" } else { "s" }
        ));
        if let Some(f) = r.fare {
            head.push_str(&format!("  {} IC", paint(PRICE, &yen(f))));
        }
        for (on, badge) in [
            (r.fastest, "早 fastest"),
            (r.fewest_changes, "楽 fewest changes"),
            (r.cheapest, "安 cheapest"),
        ] {
            if on {
                head.push_str(&format!("  {}", paint(BADGE, &format!("[{badge}]"))));
            }
        }
        println!("{head}");
        let width = r
            .steps
            .iter()
            .flat_map(|s| [cols(&s.from.station), cols(&s.to.station)])
            .max()
            .unwrap_or(0);
        let mut arrived: Option<&transit::Stop> = None;
        for s in &r.steps {
            let arr = arrived.and_then(|a| a.time.as_deref()).unwrap_or("     ");
            let dep = s.from.time.as_deref().unwrap_or("     ");
            let mut row = format!(
                "  {} {}  {}",
                sanitize_display(arr),
                sanitize_display(dep),
                pad(&s.from.station, width)
            );
            let platforms = match (
                arrived.and_then(|a| a.platform.as_deref()),
                &s.from.platform,
            ) {
                (Some(a), Some(d)) if a != d => format!("{a} → {d}"),
                (_, Some(d)) => d.clone(),
                (Some(a), None) => a.to_string(),
                (None, None) => String::new(),
            };
            if !platforms.is_empty() {
                row.push_str(&format!("  {}", sanitize_display(&platforms)));
            }
            let mut row = row.trim_end().to_string();
            if let Some(w) = s.wait_minutes {
                row.push_str(&paint(DIM, &format!("  wait {w} min")));
            }
            println!("{row}");
            let style = line_style(s.color.as_deref());
            let mut line = format!(
                "{}{} {}",
                " ".repeat(15),
                paint(style, if s.walk { "┊" } else { "┃" }),
                paint(style, &s.line)
            );
            if let Some(d) = &s.direction {
                line.push_str(&format!(" {}", sanitize_display(d)));
            }
            if let Some(c) = &s.color {
                line.push_str(&format!("  {}", paint(DIM, c)));
            }
            if s.stop_count > 0 {
                line.push_str(&paint(
                    DIM,
                    &format!(
                        "  {} stop{}",
                        s.stop_count,
                        if s.stop_count == 1 { "" } else { "s" }
                    ),
                ));
            }
            if let Some(p) = &s.car_position {
                line.push_str(&paint(DIM, &format!("  {p}")));
            }
            if let Some(n) = &s.note {
                line.push_str(&paint(DIM, &format!("  {n}")));
            }
            println!("{line}");
            arrived = Some(&s.to);
        }
        if let Some(last) = arrived {
            let mut row = format!(
                "  {}        {}",
                sanitize_display(last.time.as_deref().unwrap_or("     ")),
                pad(&last.station, width)
            );
            if let Some(p) = &last.platform {
                row.push_str(&format!("  {}", sanitize_display(p)));
            }
            println!("{}", row.trim_end());
        }
        println!("  {}", paint(DIM, &r.url));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn line_colour_is_truecolour() {
        let s = super::paint(super::line_style(Some("#dc3255")), "JR");
        assert!(s.contains("38;2;220;50;85"));
        assert_eq!(super::line_style(None), super::DIM);
        assert_eq!(super::line_style(Some("nothex")), super::DIM);
    }

    #[test]
    fn paint_wraps_in_ansi() {
        let s = super::paint(super::PRICE, "￥1");
        assert!(s.starts_with("\x1b[") && s.ends_with("\x1b[0m"));
        assert_eq!(anstream::adapter::strip_str(&s).to_string(), "￥1");
    }

    #[test]
    fn sanitize_escapes_terminal_controls() {
        use super::sanitize_display as clean;
        assert_eq!(
            clean("\x1b]52;c;ZXZpbA==\x07ok"),
            "\\u{1b}]52;c;ZXZpbA==\\u{7}ok"
        );
        assert_eq!(clean("a\u{9b}31mb\u{7f}"), "a\\u{9b}31mb\\u{7f}");
        assert_eq!(
            clean("\u{202e}gpj.exe\u{2066}x\u{2069}"),
            "\\u{202e}gpj.exe\\u{2066}x\\u{2069}"
        );
        assert_eq!(
            clean("line1\n\tline2 イヤホン ★"),
            "line1\n\tline2 イヤホン ★"
        );
        assert!(matches!(clean("plain"), std::borrow::Cow::Borrowed(_)));
    }

    #[test]
    fn paint_sanitizes_its_text() {
        let s = super::paint(super::TITLE, "x\x1b[2Jy");
        assert_eq!(s.matches('\x1b').count(), 2);
        assert_eq!(anstream::adapter::strip_str(&s).to_string(), "x\\u{1b}[2Jy");
    }

    #[test]
    fn rakuten_missing_values_render_as_unknown() {
        let it = shop::rakuten::Item {
            item_code: "s:1".into(),
            name: "n".into(),
            url: "u".into(),
            price: None,
            shop: "s".into(),
            shop_code: "s".into(),
            rating: None,
            rating_count: 0,
            in_stock: true,
            postage_included: false,
            point_rate: 1,
            catchcopy: None,
            caption: None,
            images: vec![],
        };
        let plain = |s: String| anstream::adapter::strip_str(&s).to_string();
        assert_eq!(plain(super::price(it.price)), "no price");
        assert_eq!(plain(super::rakuten_stars(&it)), "no rating");
        let rated = shop::rakuten::Item {
            price: Some(1980),
            rating: Some(4.3),
            rating_count: 12,
            ..it
        };
        assert_eq!(plain(super::price(rated.price)), "￥1,980");
        assert_eq!(plain(super::rakuten_stars(&rated)), "★4.3 (12)");
    }
}
