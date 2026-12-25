# Reference

## Commands

| Command | Output |
|---|---|
| `shop amazon search <query>` | Total (always `null`), page, items: ASIN, title, URL, price, list price, rating, rating count, "bought in past month", sponsored flag, badges, delivery, image |
| `shop amazon item <asin\|url>` | Title, brand, price, list price, availability, seller, rating, rating count, histogram, categories, bullet points, specification rows, image, top reviews |
| `shop amazon reviews <asin\|url>` | Top reviews: id, author, rating, title, date, verified purchase, variant, helpful votes, body |
| `shop amazon price <asin\|url>` | Writes Keepa's price history chart (Amazon and new offers) as a PNG; prints the path and the Keepa product page. JSON: asin, market, range, path, chart URL, Keepa URL |
| `shop rakuten search <query>` | Total count, page, page count, items: code, name, URL, price, shop, rating, rating count, stock, postage included, point rate, catch copy, caption, images |
| `shop rakuten item <shop:itemid>` | One item, same fields |
| `shop <iherb\|ikea\|nitori\|uniqlo\|cainz\|monotaro\|decathlon\|yodobashi> search <query>` | Total count, page, items: id, name, URL, brand, price, list price, rating, rating count, stock, badges, variants, image |
| `shop <iherb\|ikea\|nitori\|uniqlo\|cainz\|monotaro\|decathlon\|yodobashi> item <id\|url>` | Same fields plus categories, specification rows (`details`) and description. Cainz adds delivery and pickup stock rows; Monotaro adds order code, part number and ship lead time, or one row per variant for a product group; Decathlon lists each size with `(sold out)` or `(N left)` when 3 or fewer remain, and the other colours with their ids; Yodobashi adds points, delivery and the number of stores with stock |
| `shop yodobashi stock <id\|url>` | Per store: name, prefecture, address, `in_stock`, the shop's stock wording, on display, price, points, pickup time, hours, URL |
| `shop decathlon category <path\|url>` | Category id, name, URL, subcategories (name, path to pass back, product count), then the search fields for its products |
| `shop apple models <family>` | Models of a Mac family, cheapest first, colors merged: model id, name, base price (tax included), colors, part numbers of the stock configurations |
| `shop apple configure <family\|model\|url> [value...]` | Total price for a configuration, its min and max for the chosen chip, and every option group (chip, memory, storage, display, power adapter, keyboard, pro apps) with each choice's price delta and resulting total. Values pick options, e.g. `14inch m5pro 48gb 1tb`, or `dimension=value` such as `memory=32gb`; omitted options keep the model's defaults |
| `shop apple refurb [family]` | Apple Certified Refurbished (整備済製品): part number, name, URL, price, model, size, year, color, memory, storage, image. Family `mac` (default), `ipad`, `iphone` or a family such as `macbook-pro` |
| `shop <hotpepper\|tabelog\|tablecheck> search [query] [-a area]` | Total count, page, places: id, name, URL, genre, area, access, rating, rating count, budget, badges, image |
| `shop <hotpepper\|tabelog\|tablecheck> item <id\|url>` | Same fields plus address, hours, closed days, phone, booking URL, detail rows, menus (coupons, courses) and description |
| `shop sumo basho [--all]` | Upcoming grand sumo tournaments: id (`YYYY-MM`), name, English name, venue, first and last day, general sale date, info, buy, price and availability URLs |
| `shop sumo days [basho]` | One basho's sale state (`sale_open`, each seat group's state such as 予定枚数終了 and its sales page URL), resale opening date and rules, notes, and per day: date, weekday, day label (初日, 11日目, 千秋楽), opening time, `available`, buy URL and every seat class with price, status, source (`live` or `summary`), seat group and sales page URL |
| `shop ltike usj` | USJ passes on sale: name, from-price per age group, attractions, and the id and URL of each sales page |
| `shop ltike days <id\|url>` | Name, venue, sale periods with their state, notes, and per day: date, weekday, `available`, buy URL, status, and with `--date` the entry times with their price |
| `shop transit <from> <to>` | Resolved station names, candidate stations (name, label, code), search URL, and three routes: departure and arrival time, duration and on-board minutes, changes, IC fare, distance, fastest/cheapest/fewest-changes flags, URL, and steps: line, line colour (`#rrggbb`), direction, walk flag, from and to station with time and platform, transfer wait, intermediate stops with times, car position, note. An ambiguous name gives `ambiguous: true`, no routes and exit code 1 |
| `shop completions <bash\|zsh\|fish\|elvish\|powershell>` | Completion script on stdout |
| `shop update [--check]` | Installs the latest GitHub release after checking its SHA-256; `--check` only reports |

## Options

| Option | Scope | Effect |
|---|---|---|
| `--json` | all | JSON on stdout instead of text |
| `-v`, `--verbose` | all | Requests and HTTP status on stderr |
| `-m`, `--market jp\|com` | amazon | Marketplace, default `jp`. A product URL selects its own marketplace |
| `--page P` | search, decathlon category | Page of N results (N from `-n`): results (P-1)×N+1 to P×N of the site's list. See [Paging](#paging) |
| `--sort` | amazon search | `relevance`, `price-asc`, `price-desc`, `reviews`, `newest` |
| `--no-ads` | amazon search | Drop sponsored results (with `-n` they are already left out) |
| `--range N` | amazon price | Days of history, default 365 |
| `--width`, `--height` | amazon price | Chart size in pixels, default 1200x350 |
| `-o`, `--output PATH` | amazon price | PNG path, default `<asin>-<range>d.png` in the current directory |
| `-n N` | search | Results per page; default the site's own page size. Each connector's maximum is in [Paging](#paging). Rakuten: results per page, default and max 30 |
| `-n N` | apple models, refurb | Keep the first N results |
| `--sort` | rakuten search | `standard`, `price-asc`, `price-desc`, `reviews`, `rating`, `newest` |
| `--min-price`, `--max-price` | rakuten search | Price range in yen |
| `--sort` | iherb, ikea, nitori, uniqlo search | `relevance`, `price-asc`, `price-desc`, `reviews`, `newest` |
| `--sort` | cainz search | `relevance`, `price-asc`, `price-desc` |
| `--sort` | decathlon search, category | `relevance`, `price-asc`, `price-desc`, `reviews` (rating), `newest` |
| `--sort` | yodobashi search | `relevance`, `price-asc`, `price-desc`, `newest` |
| `-s`, `--store TEXT` | yodobashi stock | Only stores whose name, prefecture or address contains TEXT |
| `--available` | yodobashi stock | Only stores that have it in stock |
| `--sort` | monotaro search | `relevance`, `price-asc`, `price-desc`, `reviews` (review count) |
| `-a`, `--area` | hotpepper, tabelog, tablecheck search | Area, station or prefecture, e.g. `渋谷` |
| `--sort` | hotpepper, tabelog, tablecheck search | `relevance`, `rating`, `reviews`, `newest`; each site supports a subset |
| `--in-stock` | rakuten search | Only items in stock |
| `--all` | sumo basho | Include basho that have ended |
| `-d`, `--date YYYY-MM-DD` | sumo days | Only these days; repeat or separate with commas |
| `--from`, `--to` | sumo days | Only days in this range |
| `-s`, `--seat TEXT` | sumo days | Only seat classes whose name contains TEXT (`マス`, `イス`, `4人マス`, `タマリ`); full-width letters match. A day's `available` then covers only these |
| `--available` | sumo days | Only seats with status `available`, `few` or `lottery`, and only days that have one |
| `-d`, `--date YYYY-MM-DD` | ltike days | Only these days, with their price; at most 10, one request each |
| `--from`, `--to`, `--available` | ltike days | Only days in this range, only days that can be bought |
| `--depart` | transit | Depart at `YYYY-MM-DDTHH:MM` or `HH:MM` today, Japan time; default now |
| `--arrive` | transit | Arrive by `YYYY-MM-DDTHH:MM` or `HH:MM` today |
| `--first`, `--last` | transit | First (始発) or last (終電) train on `YYYY-MM-DD` |
| `--sort` | transit | `fast` (到着時刻順, default), `changes` (乗換回数順), `cheap` (料金の安い順) |
| `--no-ticket-pia` | sumo days | Skip チケットぴあ, which is paced (2 s between requests) to avoid its busy page |

### Paging

`--page P -n N` returns results (P-1)×N+1 to P×N, so paging with the same `-n` never skips or repeats a result. Without `-n`, N is the site's page size and a page is one request. Otherwise the connector fetches the site pages that cover the window, in order, and stops at the first short page (end of results). A window may take at most 5 site requests, so `-n` has a maximum; a larger `-n` is an error (exit code 1), never silently cut. `total` is the count the site reports.

| Connector | Site page (default N) | Max `-n` |
|---|---|---|
| `amazon` | 48 numbered results; without `-n`, the page as the site shows it, sponsored results included | 192 |
| `iherb` | 48 | 192 |
| `ikea` | 24 | 500, and P×N at most 500 |
| `nitori` | 24; one request up to 60 | 240 |
| `uniqlo` | 36; one request up to 100 | 400 |
| `cainz` | 40 or 80 | 320 |
| `monotaro` | 40 | 160 |
| `decathlon` | 20; one request up to 100 | 400 |
| `yodobashi` | 48 | 192 |
| `hotpepper` | 20 | 80 |
| `tabelog` | 20 | 80 |
| `tablecheck` | 20 | 80; a name search returns at most 20 in total (P×N at most 20) |
| `rakuten` | 30 (`-n` is the API's page size) | 30 |

Amazon numbers its results (`1-48件`) without the sponsored ones, so with `-n` only numbered results are counted and returned. Amazon list layouts (16 per page) are detected from that header; their max `-n` is 64.

## Output

Text output is colored when stdout is a terminal. `NO_COLOR=1`, a pipe or `--json` turn color off. Control characters and bidi overrides in shop data are shown as visible `\u{…}` escapes in text output; `--json` keeps the raw strings.

| Variable | Effect |
|---|---|
| `NO_COLOR` | Disables color |
| `SHOP_NO_UPDATE_CHECK=1` | Disables the daily "newer release available" notice |

## Exit codes

| Code | Meaning |
|---|---|
| 0 | OK |
| 1 | Error: bad input, API error, page layout not recognised |
| 3 | Blocked: captcha, 503 or challenge page |
| 4 | Page not found, or a refusal disguised as one (`amazon price`: Keepa has no data for the ASIN) |

A malformed id is bad input (1); an id the shop does not know is not found (4). An unknown `--area` exits 4. Rakuten exits 3 when the API rate-limits (HTTP 429/503 or `too_many_requests`) and 4 when `rakuten item` matches nothing. iHerb retries 403, 429 and challenge pages up to 4 times with backoff (0.5 s, 1 s, 2 s plus jitter, or `Retry-After`), a 429 only once, then exits 3.

## Rakuten API

Endpoint `https://openapi.rakuten.co.jp/ichibams/api/IchibaItem/Search/20260701`, `formatVersion=2`. Limits: about one request per second per app, 30 items per page, 3,000 results per query.

## Keepa chart

`amazon price` downloads `https://graph.keepa.com/pricehistory.png?asin=<ASIN>&domain=<co.jp|com>&range=<days>&amazon=1&new=1&width=<w>&height=<h>`, which needs no key. A non-200 status or a body that is not a PNG is an error; HTTP 403, 429 and 503 exit with code 3.

## Shop endpoints

| Connector | Search | Item | IDs accepted |
|---|---|---|---|
| `iherb` | `jp.iherb.com/search` HTML, 48 per page | `catalog.app.iherb.com/product/<id>` JSON | `70316`, `jp.iherb.com/pr/<slug>/<id>` |
| `ikea` | `sik.search.blue.cdtapps.com/jp/ja/search-result-page` JSON; no offset, so it fetches P×N results (at most 500) and keeps the last N | `ikea.com/jp/ja/p/-<id>/` JSON-LD and HTML, stock from `api.salesitem.ingka.com` | `40432112`, `404.321.12`, `s49434096`, product URL |
| `nitori` | `nitori-net.jp/occ/v2/nitorinet/nitori/products/search` JSON, `currentPage`/`pageSize`, up to 60 per request | `.../products/<code>` JSON | `8761161s`, `nitori-net.jp/ec/product/<code>/` |
| `cainz` | `cainz.com/search/?q=` page, Next.js server payload, 40 per page, or 80 (`displaySize=80`) when that takes fewer requests | `cainz.com/g/<jan>.html` server payload and JSON-LD, stock from the page | `4549509677048`, product URL |
| `monotaro` | `monotaro.com/s/?q=` page, Next.js server payload, 40 product groups per page; no match is HTTP 404 | `monotaro.com/g/<group>/` or `/p/<4>/<4>/` server payload and JSON-LD | group `00005028`, order code `02196704`, group or item URL |
| `uniqlo` | `uniqlo.com/jp/api/commerce/v5/ja/products` JSON, `limit`/`offset`, up to 100 per request | `.../products/<id>/price-groups/<pg>/details` and `/l2s` stock JSON | `E465185-000`, `465185`, product URL |
| `decathlon` | The Algolia index the site searches (`<app>-dsn.algolia.net/1/indexes/<index>`, `hitsPerPage`/`page`, up to 100 per request); app id, public search key and the per-sort index names are read from the `runtimeConfig` of `decathlon.co.jp/search?query=` on each run. `category` reads the category id and subcategories from `decathlon.co.jp/c/<path>.html` and filters the index by `categoryIds` | `decathlon.co.jp/p/<id>.html` `__NEXT_DATA__`, per-size stock from `POST /api/fulfiller/itemAvailability` (home delivery) | `8505627`, product URL |
| `yodobashi` | `yodobashi.com/p<page>/?word=` HTML, 48 per page | `yodobashi.com/product/<id>/` HTML, stores from `yodobashi.com/ws/api/ec/storestocks/?sku=<id>` JSON | `100000001009510449`, product URL |

`yodobashi` and `ltike` only answer HTTP/2 clients that send a browser's headers, so `shop` runs the system `curl` for them: one request per second, cookies in a private temporary directory that is removed at the end. A refusal (403, 429, 503, no answer or a reset stream) exits with code 3 and is not retried; without `curl` they exit with code 1.

Prices are integers in yen. `price` is what the shop charges now; `list_price` is set only when the shop shows a higher regular price. Cainz and Monotaro prices include tax. When a Nitori product or a Monotaro product group has variants at different prices, a badge shows the range, e.g. `￥2,990～￥6,490`. Nitori `price` is the price the site lists for the product (its default variant), not necessarily the cheapest; Monotaro group `price` is the cheapest variant on the page. Rakuten `price` and `rating` are `null` when unknown (rating is `null` for items with no reviews).

`in_stock` is `true` or `false` when the shop gives a flag and `null` when it gives none: Cainz `selectable`, Monotaro `canOrder`, Uniqlo `sales`, iHerb out-of-stock flag, IKEA stock API, Decathlon `available` in search and per-size stock in `item`. Nitori search has no stock data, so it is always `null`.

## Apple endpoints

| Command | Source |
|---|---|
| `models` | `apple.com/jp/shop/buy-mac/<family>` page, `PRODUCT_SELECTION_BOOTSTRAP` (models, dimensions, base prices) |
| `configure` | The buy page (or the model URL's page) for the dimensions, then the configurator JSON `apple.com/jp/shop/api/cto/update-config?collection=<collection>&sv.<dimension>=<value>...&sections=...`, which returns each option's price delta and the selected kit's total. A rejected selection is retried without the chosen options to say which value the chip does not support |
| `refurb` | `apple.com/jp/shop/refurbished/<mac\|ipad\|iphone>[/<family>]` page, `REFURB_GRID_BOOTSTRAP`, filtered by the page's model filter |

Model ids are `<family>/<price key>`, e.g. `macbook-pro/14inch-silver-standard-m5pro-15-16`. `min_price` and `max_price` add the cheapest and dearest choice of every priced group except the chip. Apple prices include tax. An unknown family is HTTP 404 (exit code 4).

## Place endpoints

| Connector | Search | Item | IDs accepted |
|---|---|---|---|
| `hotpepper` | `beauty.hotpepper.jp/CSP/bt/salonSearch/search/` HTML, 20 per page; `--area` joins the free word; only `relevance` sort | `beauty.hotpepper.jp/slnH<id>/` HTML and JSON-LD, coupons and menus from `/coupon/` | `H000419288`, salon or booking URL |
| `tabelog` | `tabelog.com/rst/rstsearch` HTML; `--area` resolved through the site's suggest API; sorts `rating`, `reviews`, `newest` (new openings) | Restaurant page HTML and JSON-LD, courses from the top page | `13003367`, `tokyo/A1303/A130301/13003367`, restaurant URL |
| `tablecheck` | TableCheck search API (the key the web app ships), `hits`/`offset`, 20 per call; a cuisine word searches by cuisine, other text by name; only `relevance` sort | `tablecheck.com/ja/<slug>` embedded app state, courses included | `sushi-ojima`, shop or reserve URL |

Ratings: Tabelog scores out of 5 with two decimals, HotPepper Beauty review averages (search pages only carry the review count), TableCheck has none. `budget` is the price text the site shows (cut price, lunch and dinner ranges). Menu `price` is in yen, `price_text` keeps the site's wording.

## Ticket endpoints

`sumo` reads public pages only: no login, no form submission, nothing reserved.

| Page | Used for |
|---|---|
| `sumo.pia.jp/` | Dates and general sale dates of later basho |
| `sumo.pia.jp/sumoMM.jsp` (MM = 01, 03, 05, 07, 09, 11) | The month's current basho: name, dates, venue, general sale date |
| `sumo.pia.jp/ticketMM.jsp` | Seat groups and their `select_type.ds?eventCd=…&rlsCd=…` links |
| `sumo.pia.jp/ticketInformation.do?eventCd=…&rlsCd=…` | Live status and price of each seat class for every day of the basho (チケット大相撲) |
| `w.pia.jp/t/sumo-MM/` → `t.pia.jp/pia/ticketInformation.do?…` | The same for チケットぴあ, which also sells 1人, 2人 and 3人マス. Releases sold only in セブン-イレブン stores carry no status and are skipped |
| `sumo.pia.jp/vacant/vaMM.jsp` | 販売状況 summary table, refreshed weekdays 11:00 and 17:00 JST; used only for seat classes no live page lists (`source: summary`) |
| `sumo.pia.jp/seatMM.jsp` | Prices of summary-only seats: 平日, 土日祝 or 14日目・千秋楽 tier |

`ltike` reads the public sales pages of ローチケ and buys nothing:

| Page | Used for |
|---|---|
| `l-tike.com/leisure/usj/express_pass/`, `/studio_pass/` | Passes, from-prices, attractions, ids |
| `l-tike.com/st1/<id>` | Sale periods of an Express Pass |
| The calendar request of its day page | State per day; with `--date`, one more request per day for entry times and prices |
| `l-tike.com/search/?lcd=<L-code>` | Days on sale of a Studio Pass, without a price or seats per day |

Seat status values:

| Status | Live page | Summary table |
|---|---|---|
| `available` | `td_base_normal`, or a t.pia.jp seat without an icon | ○ (`maru`) |
| `few` | `td_base_normal_s`, `ticketSelect__icon--few` | △ (`sankaku`) |
| `lottery` | `td_base_normal_lot` | |
| `sold_out` | `td_base_normal_out`, `ticketSelect__icon--close` | × (`batsu`) |
| `not_offered` | `td_base_normal_no` | |
| `not_on_sale` | | — (`dash`), before the general sale |
| `unknown` | anything else | |

Pia answers bursts with HTTP 429 and an 「アクセスが集中しております」 page; `shop` retries with backoff (3, 6, 12 s) and exits with code 3 if it persists. Buying, the 定価リセール listings and resale alerts need a login, so the URLs point at the public sales pages. Resale trading opens on the first Monday after the general sale. A sales page or summary table that cannot be read is an error (exit code 1), never "no seats".

## Transit endpoint

`transit` reads `transit.yahoo.co.jp/search/result?from=…&to=…&y=YYYY&m=MM&d=DD&hh=H&m1=<minute tens>&m2=<minute units>&type=…&s=…&ticket=ic`, the same URL it prints, and parses the page's `__NEXT_DATA__` JSON (`naviSearchParam`).

| Parameter | Values |
|---|---|
| `type` | 1 depart, 4 arrive, 3 first train, 2 last train |
| `s` | 0 arrival time, 1 fare, 2 changes |

Yahoo silently picks the first station when a name matches several (`otherQueryInfo.fromList`/`toList`); `shop` treats a name as ambiguous unless it equals a candidate's name or label, and then lists the candidates instead of routes. A route URL ends in `#routeNN`. An unknown station redirects to the top page (exit code 4); Yahoo's 障害 error page exits with code 3.

## Limitations

- Amazon shows full review lists only to signed-in users, so `reviews` returns the 5 to 13 top reviews from the product page.
- amazon.com refuses plain HTTP from Japanese IPs. `-m com` exits with code 3 there.
- iHerb search sometimes gets a Cloudflare challenge; `shop` retries, then exits with code 3. iHerb items have no variants.
- Nitori answers in 8 to 10 seconds per request and reports no list price or item stock.
- IKEA search has no offset, so page N fetches N pages of results. Stock is country-wide, not per store.
- Cainz store stock is for the default pickup store the site picks; choosing a store needs a login. Cainz has no `reviews` or `newest` sort.
- Monotaro search lists product groups; `item` on a group shows up to 50 variants with their order codes and part numbers. For a larger group a badge says `first 50 of N variants only`: price and range cover those 50, and `in_stock` is `null` when none of them can be ordered. Monotaro has no `newest` sort.
- Apple `models` and `configure` cover Mac families (macbook-air, macbook-pro, macbook-neo, imac, mac-mini, mac-studio); iPad and iPhone buy pages use another layout. `refurb` covers mac, ipad and iphone.
- Decathlon search and category list only what the site's search index holds, fewer than the category page's product count. Stock is per size for home delivery; store stock is not read. `--sort reviews` sorts by rating.
- DCM (dcm-ekurashi.com) is not supported: DCM Online is suspended for a security inspection and every page redirects to a maintenance notice.
- Yodobashi and ローチケ refuse clients at will; a refusal exits with code 3. `ltike days` shows one calendar month per sale period and says so when there are more.
- Bic Camera is not supported: it answers search requests with 403.
- Muji is not supported: muji.com does not answer plain HTTP clients.
- `price` saves Keepa's chart image only. Numeric price history needs a paid Keepa API key.
- Scraping is against Amazon's conditions of use. Heavy use gets the IP challenged (exit code 3).
- Rakuten returns review averages and counts, not review text.
- `transit` returns the first three routes Yahoo!乗換案内 shows, with IC fares. Yahoo pages cannot be embedded and have no image or API endpoint.
- `sumo` never buys or reserves: purchases, 定価リセール listings and resale alerts need a login, so it prints the public sales page URLs. Seat status is per seat class, not per seat. チケットぴあ requests are paced, so `sumo days` takes about 30 seconds (`--no-ticket-pia` skips it).

## Example: train route

```console
$ shop transit 舞浜 両国 --arrive 2027-01-20T11:30 --sort changes
舞浜 → 両国  arrive by 2027-01-20 11:30  sorted fewest changes
両国: also 両国(都営線), 川根両国, 両国リバーセンター(水上バス)

Route 1  10:42 → 11:27  45 min (36 on board)  1 change  ￥341 IC  [楽 fewest changes]  [安 cheapest]
        10:42  舞浜    1番線
               ┃ JR武蔵野線 府中本町行  #dc3255  2 stops  [10両] 中 後
  10:54 11:03  西船橋  10番線 → 3・4番線  wait 9 min
               ┃ JR総武線 三鷹行  #ffde00  8 stops
  11:27        両国    1番線
```

In a terminal each line is drawn in its colour. An ambiguous name such as `ディズニー` prints the candidate stations and exits with code 1.
