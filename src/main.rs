use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::{CommandFactory, Parser, Subcommand};
use clap_complete::Shell;
use serde::Serialize;
use shop::{
    amazon::{self, Market},
    apple, cainz, decathlon,
    fetch::{FetchError, Fetcher},
    hotpepper, iherb, ikea, keepa, ltike, monotaro, nitori,
    product::{self, Connector},
    rakuten, sumo, tabelog, tablecheck, tickets, transit, uniqlo, venue, yodobashi,
};

mod output;
mod update;

#[derive(Parser)]
#[command(
    version,
    about = "Searches Japanese shops with pure HTTP calls. Connectors: amazon, rakuten, iherb, ikea, nitori, uniqlo, cainz, monotaro, decathlon, yodobashi, apple, hotpepper, tabelog, tablecheck, sumo, ltike, transit"
)]
struct Cli {
    #[arg(long, global = true, help = "Print JSON instead of text")]
    json: bool,
    #[arg(short, long, global = true, help = "Log requests to stderr")]
    verbose: bool,
    #[command(subcommand)]
    store: Store,
}

#[derive(Subcommand)]
enum Store {
    #[command(
        about = "Amazon (scrapes public pages; full review lists need a login and are not supported)"
    )]
    Amazon {
        #[arg(long, short, global = true, value_enum, default_value = "jp")]
        market: Market,
        #[command(subcommand)]
        cmd: AmazonCmd,
    },
    #[command(about = "Rakuten Ichiba (official API; needs RAKUTEN_APP_ID and RAKUTEN_ACCESS_KEY)")]
    Rakuten {
        #[command(subcommand)]
        cmd: RakutenCmd,
    },
    #[command(about = "iHerb Japan (jp.iherb.com)")]
    Iherb {
        #[command(subcommand)]
        cmd: ShopCmd,
    },
    #[command(about = "IKEA Japan (ikea.com/jp)")]
    Ikea {
        #[command(subcommand)]
        cmd: ShopCmd,
    },
    #[command(about = "Nitori (nitori-net.jp)")]
    Nitori {
        #[command(subcommand)]
        cmd: ShopCmd,
    },
    #[command(about = "Uniqlo Japan (uniqlo.com/jp)")]
    Uniqlo {
        #[command(subcommand)]
        cmd: ShopCmd,
    },
    #[command(about = "Cainz home center (cainz.com)")]
    Cainz {
        #[command(subcommand)]
        cmd: ShopCmd,
    },
    #[command(about = "MonotaRO tools and industrial supplies (monotaro.com)")]
    Monotaro {
        #[command(subcommand)]
        cmd: ShopCmd,
    },
    #[command(about = "Decathlon Japan sporting goods (decathlon.co.jp)")]
    Decathlon {
        #[command(subcommand)]
        cmd: DecathlonCmd,
    },
    #[command(
        about = "Apple Store Japan (apple.com/jp): Mac models, configure-to-order prices, refurbished"
    )]
    Apple {
        #[command(subcommand)]
        cmd: AppleCmd,
    },
    #[command(about = "HotPepper Beauty hair salons and barbers (beauty.hotpepper.jp)")]
    Hotpepper {
        #[command(subcommand)]
        cmd: VenueCmd,
    },
    #[command(about = "Tabelog restaurants (tabelog.com)")]
    Tabelog {
        #[command(subcommand)]
        cmd: VenueCmd,
    },
    #[command(about = "TableCheck restaurant bookings (tablecheck.com)")]
    Tablecheck {
        #[command(subcommand)]
        cmd: VenueCmd,
    },
    #[command(
        about = "Grand sumo tickets from チケット大相撲 (sumo.pia.jp): basho dates, seat availability and prices per day"
    )]
    Sumo {
        #[command(subcommand)]
        cmd: SumoCmd,
    },
    #[command(
        about = "Universal Studios Japan passes from ローチケ (l-tike.com): Express and Studio Passes, state and price per date"
    )]
    Ltike {
        #[command(subcommand)]
        cmd: LtikeCmd,
    },
    #[command(
        about = "Yodobashi (yodobashi.com): search, item, stock per store (needs the curl command)"
    )]
    Yodobashi {
        #[command(subcommand)]
        cmd: YodobashiCmd,
    },
    #[command(
        about = "Train routes from Yahoo!乗換案内 (transit.yahoo.co.jp): times, lines, colours, platforms, changes, IC fare",
        long_about = "Train routes from Yahoo!乗換案内 (transit.yahoo.co.jp): times, lines, colours, platforms, changes, IC fare.\n\nTimes are Japan time; the default is departing now. An ambiguous station name prints the candidates and exits with code 1.\n\n  shop transit 舞浜 両国\n  shop transit 舞浜 両国 --arrive 2027-01-20T11:30 --sort changes\n  shop transit 新宿 高尾 --last 2027-01-20\n  shop --json transit 東京 京都 --depart 08:00"
    )]
    Transit {
        #[arg(help = "Departure station, e.g. 舞浜")]
        from: String,
        #[arg(help = "Arrival station, e.g. 両国")]
        to: String,
        #[arg(
            long,
            group = "when",
            help = "Depart at YYYY-MM-DDTHH:MM, or HH:MM today [default: now]"
        )]
        depart: Option<String>,
        #[arg(
            long,
            group = "when",
            help = "Arrive by YYYY-MM-DDTHH:MM, or HH:MM today"
        )]
        arrive: Option<String>,
        #[arg(long, group = "when", help = "First train (始発) on YYYY-MM-DD")]
        first: Option<String>,
        #[arg(long, group = "when", help = "Last train (終電) on YYYY-MM-DD")]
        last: Option<String>,
        #[arg(long, value_enum, default_value = "fast")]
        sort: transit::Sort,
    },
    #[command(
        about = "Print a shell completion script",
        long_about = "Print a shell completion script.\n\n  bash: shop completions bash > ~/.local/share/bash-completion/completions/shop\n  zsh:  shop completions zsh > \"${fpath[1]}/_shop\"\n  fish: shop completions fish > ~/.config/fish/completions/shop.fish"
    )]
    Completions { shell: Shell },
    #[command(about = "Update shop to the latest GitHub release (checksum verified)")]
    Update {
        #[arg(long, help = "Only report whether a newer release exists")]
        check: bool,
    },
}

#[derive(Subcommand)]
enum AmazonCmd {
    #[command(about = "Search products")]
    Search {
        query: Vec<String>,
        #[arg(
            long,
            default_value_t = 1,
            help = "Page of N results: results (page-1)*N+1 to page*N"
        )]
        page: u32,
        #[arg(long, value_enum, default_value = "relevance")]
        sort: amazon::Sort,
        #[arg(long, help = "Drop sponsored results")]
        no_ads: bool,
        #[arg(
            long,
            short = 'n',
            value_parser = clap::value_parser!(u32).range(1..),
            help = "Results per page, counting only Amazon's numbered (non-sponsored) results"
        )]
        limit: Option<u32>,
    },
    #[command(about = "Product details: price, seller, rating histogram, specs, top reviews")]
    Item {
        #[arg(help = "ASIN or product URL")]
        asin: String,
    },
    #[command(about = "Top reviews shown on the product page")]
    Reviews {
        #[arg(help = "ASIN or product URL")]
        asin: String,
    },
    #[command(about = "Price history chart (PNG) from Keepa, no key needed")]
    Price {
        #[arg(help = "ASIN or product URL")]
        asin: String,
        #[arg(long, default_value_t = 365, value_parser = clap::value_parser!(u32).range(1..), help = "Days of history")]
        range: u32,
        #[arg(long, default_value_t = 1200, value_parser = clap::value_parser!(u32).range(1..))]
        width: u32,
        #[arg(long, default_value_t = 350, value_parser = clap::value_parser!(u32).range(1..))]
        height: u32,
        #[arg(
            short,
            long,
            help = "Where to write the PNG [default: <asin>-<range>d.png]"
        )]
        output: Option<String>,
    },
}

#[derive(Subcommand)]
enum RakutenCmd {
    #[command(about = "Search items")]
    Search {
        query: Vec<String>,
        #[arg(long, default_value_t = 1)]
        page: u32,
        #[arg(
            long,
            short = 'n',
            default_value_t = 30,
            help = "Results per page (max 30)"
        )]
        limit: u32,
        #[arg(long, value_enum)]
        sort: Option<rakuten::Sort>,
        #[arg(long)]
        min_price: Option<u64>,
        #[arg(long)]
        max_price: Option<u64>,
        #[arg(long, help = "Only items in stock")]
        in_stock: bool,
    },
    #[command(about = "Look up one item by item code (shop:itemid)")]
    Item { item_code: String },
}

#[derive(Subcommand)]
enum ShopCmd {
    #[command(about = "Search products")]
    Search {
        query: Vec<String>,
        #[arg(
            long,
            default_value_t = 1,
            help = "Page of N results: results (page-1)*N+1 to page*N"
        )]
        page: u32,
        #[arg(
            long,
            short = 'n',
            value_parser = clap::value_parser!(u32).range(1..),
            help = "Results per page [default: the site's page size]"
        )]
        limit: Option<u32>,
        #[arg(long, value_enum, default_value = "relevance")]
        sort: product::Sort,
    },
    #[command(about = "Product details")]
    Item {
        #[arg(help = "Product id or URL")]
        id: String,
    },
}

#[derive(Subcommand)]
enum DecathlonCmd {
    #[command(flatten)]
    Shop(ShopCmd),
    #[command(
        about = "Products of a category, with its subcategories",
        long_about = "Products of a category, with its subcategories.\n\n  shop decathlon category スキー・スノーボード\n  shop decathlon category スキー・スノーボード/ゴーグル・ヘルメット・プロテクター --sort price-asc\n  shop decathlon category https://www.decathlon.co.jp/c/スキー・スノーボード/バッグ.html"
    )]
    Category {
        #[arg(help = "Category path such as スキー・スノーボード/バッグ, or a /c/ URL")]
        path: String,
        #[arg(
            long,
            default_value_t = 1,
            help = "Page of N results: results (page-1)*N+1 to page*N"
        )]
        page: u32,
        #[arg(
            long,
            short = 'n',
            value_parser = clap::value_parser!(u32).range(1..),
            help = "Results per page [default: the site's page size]"
        )]
        limit: Option<u32>,
        #[arg(long, value_enum, default_value = "relevance")]
        sort: product::Sort,
    },
}

#[derive(Subcommand)]
enum AppleCmd {
    #[command(about = "Buyable models of a Mac family with their base price (tax included)")]
    Models {
        #[arg(help = "macbook-air, macbook-pro, macbook-neo, imac, mac-mini, mac-studio")]
        family: String,
        #[arg(long, short = 'n', help = "Show at most N results")]
        limit: Option<usize>,
    },
    #[command(
        about = "Configure-to-order options with price deltas, the total and the min/max for the chip",
        long_about = "Configure-to-order options with price deltas, the total and the min/max for the chip.\n\n  shop apple configure macbook-pro 14inch m5pro 48gb\n  shop apple configure macbook-pro/14inch-silver-standard-m6-12-12 memory=32gb"
    )]
    Configure {
        #[arg(help = "Family, model id from `shop apple models`, or model URL")]
        model: String,
        #[arg(help = "Values to select, e.g. 16inch m5max 64gb 2tb, or dimension=value")]
        options: Vec<String>,
    },
    #[command(about = "Apple Certified Refurbished (整備済製品) listings")]
    Refurb {
        #[arg(help = "mac (default), ipad, iphone, or a family such as macbook-pro")]
        family: Option<String>,
        #[arg(long, short = 'n', help = "Show at most N results")]
        limit: Option<usize>,
    },
}

#[derive(Subcommand)]
enum VenueCmd {
    #[command(about = "Search places")]
    Search {
        query: Vec<String>,
        #[arg(long, short, help = "Area, station or prefecture, e.g. 渋谷")]
        area: Option<String>,
        #[arg(
            long,
            default_value_t = 1,
            help = "Page of N results: results (page-1)*N+1 to page*N"
        )]
        page: u32,
        #[arg(
            long,
            short = 'n',
            value_parser = clap::value_parser!(u32).range(1..),
            help = "Results per page [default: the site's page size]"
        )]
        limit: Option<u32>,
        #[arg(long, value_enum, default_value = "relevance")]
        sort: venue::Sort,
    },
    #[command(about = "Place details: rating, access, hours, budget, menus")]
    Item {
        #[arg(help = "Place id or URL")]
        id: String,
    },
}

#[derive(Subcommand)]
enum SumoCmd {
    #[command(about = "Upcoming basho with dates, venue and general sale date")]
    Basho {
        #[arg(long, help = "Include basho that have ended")]
        all: bool,
    },
    #[command(
        about = "Seat availability and price per day of a basho, with the sales page URL",
        long_about = "Seat availability and price per day of a basho, with the sales page URL.\n\nStatus is live from each seat group's sales page; seat classes only listed in the 販売状況 table (refreshed weekdays 11:00/17:00) are marked summary. Buying needs a login, so nothing is bought or reserved.\n\n  shop sumo days                      # next basho\n  shop sumo days hatsu --date 2027-01-20\n  shop sumo days 2027-01 --from 2027-01-10 --to 2027-01-15 --available\n  shop --json sumo days 2027-01 --seat マス"
    )]
    Days {
        #[arg(
            help = "Basho: YYYY-MM, a date it runs on, a month (1, jan) or a name (hatsu, haru, natsu, nagoya, aki, kyushu) [default: next]"
        )]
        basho: Option<String>,
        #[arg(
            long,
            short,
            value_delimiter = ',',
            help = "Only these days (YYYY-MM-DD), repeatable or comma separated"
        )]
        date: Vec<String>,
        #[arg(long, help = "Only days on or after YYYY-MM-DD")]
        from: Option<String>,
        #[arg(long, help = "Only days on or before YYYY-MM-DD")]
        to: Option<String>,
        #[arg(
            long,
            short,
            help = "Only seats whose name contains this text, e.g. マス, イス, 4人"
        )]
        seat: Option<String>,
        #[arg(
            long,
            help = "Only seats that can be bought (available, few left, lottery)"
        )]
        available: bool,
        #[arg(
            long,
            help = "Skip チケットぴあ (t.pia.jp), which is paced to avoid its busy page and adds ~20s"
        )]
        no_ticket_pia: bool,
    },
}

#[derive(Subcommand)]
enum YodobashiCmd {
    #[command(flatten)]
    Shop(ShopCmd),
    #[command(
        about = "Stock, pickup time and price in each store",
        long_about = "Stock, pickup time and price in each store.\n\n  shop yodobashi stock 100000001009510449 --store 新宿\n  shop yodobashi stock 100000001009510449 --store 東京都 --available"
    )]
    Stock {
        #[arg(help = "18-digit product number or URL")]
        id: String,
        #[arg(
            long,
            short,
            help = "Only stores whose name, prefecture or address contains this text"
        )]
        store: Option<String>,
        #[arg(long, help = "Only stores that have it in stock")]
        available: bool,
    },
}

#[derive(Subcommand)]
enum LtikeCmd {
    #[command(about = "Passes on sale: from-price per age group, attractions, id for `days`")]
    Usj,
    #[command(
        about = "Days on sale of one pass, with the state per day and the price of the dates asked for",
        long_about = "Days on sale of one pass, with the state per day and the price of the dates asked for.\n\n  shop ltike days express4mkcth\n  shop ltike days express4mkcth --date 2027-01-20,2027-01-21\n  shop --json ltike days express7dkcrse --from 2027-01-10 --available\n\nStudio Passes only show the days on sale: the site has no price or seats per day for them."
    )]
    Days {
        #[arg(help = "Pass id from `shop ltike usj`, or its URL")]
        pass: String,
        #[arg(
            long,
            short,
            value_delimiter = ',',
            help = "Only these days (YYYY-MM-DD), with their price; at most 10, repeatable or comma separated"
        )]
        date: Vec<String>,
        #[arg(long, help = "Only days on or after YYYY-MM-DD")]
        from: Option<String>,
        #[arg(long, help = "Only days on or before YYYY-MM-DD")]
        to: Option<String>,
        #[arg(long, help = "Only days that can be bought")]
        available: bool,
    },
}

#[cfg(unix)]
fn reset_sigpipe() {
    unsafe extern "C" {
        fn signal(signum: i32, handler: usize) -> usize;
    }
    const SIGPIPE: i32 = 13;
    const SIG_DFL: usize = 0;
    unsafe {
        signal(SIGPIPE, SIG_DFL);
    }
}

#[cfg(not(unix))]
fn reset_sigpipe() {}

fn main() -> ExitCode {
    reset_sigpipe();
    let cli = Cli::parse();
    let notify =
        !cli.json && !matches!(cli.store, Store::Completions { .. } | Store::Update { .. });
    let result = run(cli);
    if notify {
        update::notice();
    }
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let red = output::ERROR;
            anstream::eprintln!("{red}shop:{red:#} {e:#}");
            match e.downcast_ref::<FetchError>() {
                Some(FetchError::Blocked(_)) => ExitCode::from(3),
                Some(FetchError::NotFound(_)) => ExitCode::from(4),
                None => ExitCode::FAILURE,
            }
        }
    }
}

fn run(cli: Cli) -> Result<()> {
    let json = cli.json;
    match cli.store {
        Store::Completions { shell } => {
            let mut cmd = Cli::command();
            let name = cmd.get_name().to_string();
            clap_complete::generate(shell, &mut cmd, name, &mut std::io::stdout());
            Ok(())
        }
        Store::Update { check } => update::run(check),
        Store::Amazon { market, cmd } => {
            let fetcher = Fetcher::new(cli.verbose);
            match cmd {
                AmazonCmd::Search {
                    query,
                    page,
                    sort,
                    no_ads,
                    limit,
                } => {
                    let query = join_query(&query)?;
                    let res = amazon::search(&fetcher, market, &query, page, sort, limit, no_ads)?;
                    emit(json, &res, || output::search(&res.items))
                }
                AmazonCmd::Item { asin } => {
                    let item = fetch_item(&fetcher, market, &asin)?;
                    emit(json, &item, || output::item(&item))
                }
                AmazonCmd::Reviews { asin } => {
                    let item = fetch_item(&fetcher, market, &asin)?;
                    emit(json, &item.reviews, || output::reviews(&item))
                }
                AmazonCmd::Price {
                    asin,
                    range,
                    width,
                    height,
                    output,
                } => {
                    let (asin, market) = resolve_asin(market, &asin)?;
                    let opts = keepa::ChartOptions {
                        range,
                        width,
                        height,
                    };
                    let png = keepa::fetch_chart(&fetcher, market, &asin, opts)?;
                    let path = output.unwrap_or_else(|| keepa::default_path(&asin, range));
                    std::fs::write(&path, &png).with_context(|| format!("writing {path}"))?;
                    let chart = keepa::PriceChart {
                        chart_url: keepa::chart_url(market, &asin, opts),
                        keepa_url: keepa::product_url(market, &asin),
                        asin,
                        market,
                        range,
                        path,
                    };
                    emit(json, &chart, || output::price_chart(&chart))
                }
            }
        }
        Store::Iherb { cmd } => run_shop(&iherb::Iherb, cmd, json, cli.verbose),
        Store::Ikea { cmd } => run_shop(&ikea::Ikea, cmd, json, cli.verbose),
        Store::Nitori { cmd } => run_shop(&nitori::Nitori, cmd, json, cli.verbose),
        Store::Uniqlo { cmd } => run_shop(&uniqlo::Uniqlo, cmd, json, cli.verbose),
        Store::Cainz { cmd } => run_shop(&cainz::Cainz, cmd, json, cli.verbose),
        Store::Monotaro { cmd } => run_shop(&monotaro::Monotaro, cmd, json, cli.verbose),
        Store::Decathlon { cmd } => match cmd {
            DecathlonCmd::Shop(cmd) => run_shop(&decathlon::Decathlon, cmd, json, cli.verbose),
            DecathlonCmd::Category {
                path,
                page,
                limit,
                sort,
            } => {
                let q = product::Query {
                    text: "",
                    page,
                    limit,
                    sort,
                };
                let res = decathlon::category(&Fetcher::new(cli.verbose), &path, &q)?;
                emit(json, &res, || output::decathlon_category(&res))
            }
        },
        Store::Apple { cmd } => run_apple(cmd, json, cli.verbose),
        Store::Hotpepper { cmd } => run_venue(&hotpepper::HotPepper, cmd, json, cli.verbose),
        Store::Tabelog { cmd } => run_venue(&tabelog::Tabelog, cmd, json, cli.verbose),
        Store::Tablecheck { cmd } => run_venue(&tablecheck::TableCheck, cmd, json, cli.verbose),
        Store::Sumo { cmd } => run_sumo(cmd, json, cli.verbose),
        Store::Ltike { cmd } => run_ltike(cmd, json, cli.verbose),
        Store::Yodobashi { cmd } => match cmd {
            YodobashiCmd::Shop(cmd) => run_shop(&yodobashi::Yodobashi, cmd, json, cli.verbose),
            YodobashiCmd::Stock {
                id,
                store,
                available,
            } => {
                let res = yodobashi::stock(cli.verbose, &id, store.as_deref(), available)?;
                emit(json, &res, || output::yodobashi_stock(&res))
            }
        },
        Store::Transit {
            from,
            to,
            depart,
            arrive,
            first,
            last,
            sort,
        } => {
            let now = transit::DateTime::now_jst();
            let at = |s: &str| {
                transit::DateTime::parse(s, now.date)
                    .with_context(|| format!("not a YYYY-MM-DDTHH:MM or HH:MM time: {s}"))
            };
            let day = |s: &str| {
                tickets::Date::parse(s).with_context(|| format!("not a YYYY-MM-DD date: {s}"))
            };
            let when = match (depart, arrive, first, last) {
                (_, Some(a), _, _) => transit::When::Arrive(at(&a)?),
                (_, _, Some(f), _) => transit::When::FirstTrain(day(&f)?),
                (_, _, _, Some(l)) => transit::When::LastTrain(day(&l)?),
                (Some(d), _, _, _) => transit::When::Depart(at(&d)?),
                _ => transit::When::Depart(now),
            };
            let (from, to) = (from.trim(), to.trim());
            if from.is_empty() || to.is_empty() {
                bail!("missing station name");
            }
            let q = transit::Query {
                from,
                to,
                when,
                sort,
            };
            let res = transit::search(&Fetcher::new(cli.verbose), &q)?;
            let ambiguous = res.ambiguous_inputs(&q);
            emit(json, &res, || output::transit(&res, &ambiguous))?;
            if res.ambiguous {
                let names: Vec<&str> = ambiguous.iter().map(|(n, _)| *n).collect();
                bail!(
                    "ambiguous station name: {}; pass one of the candidates",
                    names.join(", ")
                );
            }
            Ok(())
        }
        Store::Rakuten { cmd } => {
            let fetcher = Fetcher::new(cli.verbose);
            let creds = rakuten_credentials()?;
            match cmd {
                RakutenCmd::Search {
                    query,
                    page,
                    limit,
                    sort,
                    min_price,
                    max_price,
                    in_stock,
                } => {
                    let query = join_query(&query)?;
                    let q = rakuten::Query {
                        keyword: Some(&query),
                        page,
                        hits: limit,
                        sort,
                        min_price,
                        max_price,
                        in_stock,
                        ..Default::default()
                    };
                    let res = rakuten::search(&fetcher, &creds, &q)?;
                    emit(json, &res, || output::rakuten_search(&res))
                }
                RakutenCmd::Item { item_code } => {
                    let q = rakuten::Query {
                        item_code: Some(&item_code),
                        hits: 1,
                        ..Default::default()
                    };
                    let res = rakuten::search(&fetcher, &creds, &q)?;
                    let item = rakuten::first_item(res, &item_code)?;
                    emit(json, &item, || output::rakuten_item(&item))
                }
            }
        }
    }
}

fn run_shop(shop: &dyn Connector, cmd: ShopCmd, json: bool, verbose: bool) -> Result<()> {
    let fetcher = Fetcher::new(verbose);
    match cmd {
        ShopCmd::Search {
            query,
            page,
            limit,
            sort,
        } => {
            let text = join_query(&query)?;
            let q = product::Query {
                text: &text,
                page,
                limit,
                sort,
            };
            let res = shop.search(&fetcher, &q)?;
            emit(json, &res, || output::products(&res))
        }
        ShopCmd::Item { id } => {
            let p = shop.item(&fetcher, &id)?;
            emit(json, &p, || output::product(&p))
        }
    }
}

fn run_apple(cmd: AppleCmd, json: bool, verbose: bool) -> Result<()> {
    let fetcher = Fetcher::new(verbose);
    match cmd {
        AppleCmd::Models { family, limit } => {
            let catalog = apple::fetch_catalog(&fetcher, &apple::family_slug(&family)?)?;
            let mut res = apple::models(&catalog);
            if let Some(n) = limit {
                res.items.truncate(n);
            }
            emit(json, &res, || output::products(&res))
        }
        AppleCmd::Configure { model, options } => {
            let c = apple::configure(&fetcher, &model, &options)?;
            emit(json, &c, || output::apple_configuration(&c))
        }
        AppleCmd::Refurb { family, limit } => {
            let mut res = apple::fetch_refurb(&fetcher, family.as_deref())?;
            if let Some(n) = limit {
                res.items.truncate(n);
            }
            emit(json, &res, || output::products(&res))
        }
    }
}

fn run_venue(site: &dyn venue::Connector, cmd: VenueCmd, json: bool, verbose: bool) -> Result<()> {
    let fetcher = Fetcher::new(verbose);
    match cmd {
        VenueCmd::Search {
            query,
            area,
            page,
            limit,
            sort,
        } => {
            let text = query.join(" ");
            if text.trim().is_empty() && area.as_deref().is_none_or(|a| a.trim().is_empty()) {
                bail!("missing search query or --area");
            }
            let q = venue::Query {
                text: text.trim(),
                area: area.as_deref().map(str::trim).filter(|a| !a.is_empty()),
                page,
                limit,
                sort,
            };
            let res = site.search(&fetcher, &q)?;
            emit(json, &res, || output::venues(&res))
        }
        VenueCmd::Item { id } => {
            let v = site.item(&fetcher, &id)?;
            emit(json, &v, || output::venue(&v))
        }
    }
}

fn parse_date(s: &str) -> Result<tickets::Date> {
    tickets::Date::parse(s).with_context(|| format!("not a YYYY-MM-DD date: {s}"))
}

fn run_ltike(cmd: LtikeCmd, json: bool, verbose: bool) -> Result<()> {
    match cmd {
        LtikeCmd::Usj => {
            let passes = ltike::passes(verbose)?;
            emit(json, &passes, || output::ltike_passes(&passes))
        }
        LtikeCmd::Days {
            pass,
            date,
            from,
            to,
            available,
        } => {
            let filter = ltike::Filter {
                dates: date.iter().map(|d| parse_date(d)).collect::<Result<_>>()?,
                from: from.as_deref().map(parse_date).transpose()?,
                to: to.as_deref().map(parse_date).transpose()?,
                available,
            };
            let res = ltike::days(verbose, &pass, &filter)?;
            emit(json, &res, || output::ltike_days(&res))
        }
    }
}

fn run_sumo(cmd: SumoCmd, json: bool, verbose: bool) -> Result<()> {
    let fetcher = Fetcher::new(verbose);
    match cmd {
        SumoCmd::Basho { all } => {
            let events = sumo::list(&fetcher, all)?;
            emit(json, &events, || output::ticket_events(&events))
        }
        SumoCmd::Days {
            basho,
            date,
            from,
            to,
            seat,
            available,
            no_ticket_pia,
        } => {
            let dates = date
                .iter()
                .map(|d| parse_date(d))
                .collect::<Result<Vec<_>>>()?;
            let from = from.as_deref().map(parse_date).transpose()?;
            let to = to.as_deref().map(parse_date).transpose()?;
            let events = sumo::list(&fetcher, false)?;
            let event = sumo::pick(&events, basho.as_deref())?;
            for d in &dates {
                if *d < event.start || *d > event.end {
                    bail!(
                        "{} runs {} to {}; {d} is not one of its days",
                        event.name,
                        event.start,
                        event.end
                    );
                }
            }
            let mut res = sumo::availability(&fetcher, event, !no_ticket_pia)?;
            res.days.retain(|d| {
                (dates.is_empty() || dates.contains(&d.date))
                    && from.is_none_or(|f| d.date >= f)
                    && to.is_none_or(|t| d.date <= t)
            });
            let seat = seat.map(|s| sumo::seat_key(&s));
            for d in &mut res.days {
                d.seats.retain(|s| {
                    (!available || s.status.buyable())
                        && seat
                            .as_ref()
                            .is_none_or(|k| sumo::seat_key(&s.name).contains(k.as_str()))
                });
            }
            if available {
                res.days.retain(|d| !d.seats.is_empty());
            }
            emit(json, &res, || output::ticket_availability(&res))
        }
    }
}

fn join_query(parts: &[String]) -> Result<String> {
    let q = parts.join(" ");
    if q.trim().is_empty() {
        bail!("missing search query");
    }
    Ok(q)
}

fn resolve_asin(market: Market, input: &str) -> Result<(String, Market)> {
    let (asin, url_market) = amazon::parse_asin(input)
        .with_context(|| format!("not an ASIN or Amazon product URL: {input}"))?;
    Ok((asin, url_market.unwrap_or(market)))
}

fn fetch_item(fetcher: &Fetcher, market: Market, input: &str) -> Result<amazon::Item> {
    let (asin, market) = resolve_asin(market, input)?;
    let html = fetcher.amazon(&market.product_url(&asin), market)?;
    let item = amazon::parse_item(&html, market, &asin);
    if item.title.is_empty() {
        bail!("could not find a product title on the page (layout changed?)");
    }
    Ok(item)
}

fn rakuten_credentials() -> Result<rakuten::Credentials> {
    let get = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
    let (Some(app_id), Some(access_key)) = (get("RAKUTEN_APP_ID"), get("RAKUTEN_ACCESS_KEY"))
    else {
        bail!(
            "set RAKUTEN_APP_ID and RAKUTEN_ACCESS_KEY (free: register an app at https://webservice.rakuten.co.jp/app/create)"
        );
    };
    Ok(rakuten::Credentials {
        app_id,
        access_key,
        referer: get("RAKUTEN_REFERER"),
    })
}

fn emit<T: Serialize>(json: bool, value: &T, text: impl FnOnce()) -> Result<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(value)?);
    } else {
        text();
    }
    Ok(())
}
