use std::ops::RangeInclusive;

use anyhow::{Result, bail};
use serde::Serialize;

use crate::fetch::Fetcher;

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Sort {
    Relevance,
    PriceAsc,
    PriceDesc,
    Reviews,
    Newest,
}

pub struct Query<'a> {
    pub text: &'a str,
    pub page: u32,
    pub limit: Option<u32>,
    pub sort: Sort,
}

#[derive(Debug, Default, Serialize)]
pub struct SearchPage {
    pub total: Option<u64>,
    pub page: u32,
    pub items: Vec<Product>,
}

#[derive(Debug, Default, Serialize)]
pub struct Product {
    pub id: String,
    pub name: String,
    pub url: String,
    pub brand: Option<String>,
    pub price: Option<u64>,
    pub list_price: Option<u64>,
    pub rating: Option<f64>,
    pub rating_count: Option<u64>,
    pub in_stock: Option<bool>,
    pub badges: Vec<String>,
    pub variants: Vec<String>,
    pub categories: Vec<String>,
    pub details: Vec<(String, String)>,
    pub description: Option<String>,
    pub image: Option<String>,
}

pub trait Connector {
    fn search(&self, fetcher: &Fetcher, query: &Query) -> Result<SearchPage>;
    fn item(&self, fetcher: &Fetcher, id_or_url: &str) -> Result<Product>;
}

pub fn unsupported_sort(shop: &str, sort: Sort) -> anyhow::Error {
    anyhow::anyhow!("{shop} search does not support --sort {sort:?}")
}

pub fn yen(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::from("￥");
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub const MAX_SITE_REQUESTS: u32 = 5;

/// The largest -n for which every page fits in `MAX_SITE_REQUESTS` requests of `size` results.
pub fn max_limit(size: u32) -> u32 {
    size.max(1) * (MAX_SITE_REQUESTS - 1)
}

/// Results `(page-1)*take+1 ..= page*take` of a list the site serves `size` at a time,
/// as the site pages `first..=last` with `skip` results dropped from the front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub first: u32,
    pub last: u32,
    pub skip: usize,
    pub take: usize,
    pub size: u32,
}

impl Window {
    pub fn new(page: u32, take: u32, size: u32) -> Window {
        let (take, size) = (u64::from(take.max(1)), u64::from(size.max(1)));
        let start = u64::from(page.max(1) - 1) * take;
        let end = start + take - 1;
        let site_page = |i: u64| u32::try_from(i / size + 1).unwrap_or(u32::MAX);
        Window {
            first: site_page(start),
            last: site_page(end),
            skip: (start % size) as usize,
            take: take as usize,
            size: size as u32,
        }
    }

    pub fn pages(&self) -> RangeInclusive<u32> {
        self.first..=self.last
    }

    /// Fetches the site pages in order, stopping after a short one (end of results).
    pub fn collect<T>(&self, mut fetch: impl FnMut(u32) -> Result<Vec<T>>) -> Result<Vec<T>> {
        let mut out = Vec::new();
        for p in self.pages() {
            let items = fetch(p)?;
            let short = items.len() < self.size as usize;
            out.extend(items);
            if short {
                break;
            }
        }
        Ok(out.into_iter().skip(self.skip).take(self.take).collect())
    }
}

pub fn window(site: &str, page: u32, limit: Option<u32>, size: u32) -> Result<Window> {
    let take = limit.unwrap_or(size);
    let max = max_limit(size);
    if take > max {
        bail!(
            "{site} search fetches {size} results per request; -n is at most {max} ({MAX_SITE_REQUESTS} requests)"
        );
    }
    Ok(Window::new(page, take, size))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(first: u32, last: u32, skip: usize, take: usize, size: u32) -> Window {
        Window {
            first,
            last,
            skip,
            take,
            size,
        }
    }

    #[test]
    fn yen_groups_thousands() {
        assert_eq!(yen(0), "￥0");
        assert_eq!(yen(980), "￥980");
        assert_eq!(yen(4980), "￥4,980");
        assert_eq!(yen(1234567), "￥1,234,567");
    }

    #[test]
    fn window_default_is_the_site_page() {
        assert_eq!(Window::new(1, 48, 48), w(1, 1, 0, 48, 48));
        assert_eq!(Window::new(3, 48, 48), w(3, 3, 0, 48, 48));
        assert_eq!(Window::new(0, 48, 48), w(1, 1, 0, 48, 48));
    }

    #[test]
    fn window_smaller_than_site_page() {
        assert_eq!(Window::new(1, 10, 48), w(1, 1, 0, 10, 48));
        assert_eq!(Window::new(2, 10, 48), w(1, 1, 10, 10, 48));
        assert_eq!(Window::new(5, 10, 48), w(1, 2, 40, 10, 48));
        assert_eq!(Window::new(6, 10, 48), w(2, 2, 2, 10, 48));
    }

    #[test]
    fn window_larger_than_site_page() {
        assert_eq!(Window::new(1, 100, 48), w(1, 3, 0, 100, 48));
        assert_eq!(Window::new(2, 100, 48), w(3, 5, 4, 100, 48));
        assert_eq!(Window::new(2, 40, 20), w(3, 4, 0, 40, 20));
    }

    #[test]
    fn window_straddles_two_site_pages() {
        assert_eq!(Window::new(2, 30, 40), w(1, 2, 30, 30, 40));
        assert_eq!(Window::new(3, 30, 40), w(2, 3, 20, 30, 40));
    }

    #[test]
    fn window_far_page_does_not_overflow() {
        let x = Window::new(u32::MAX, 192, 48);
        assert_eq!(x.first, u32::MAX);
        assert_eq!(x.last, u32::MAX);
    }

    #[test]
    fn window_never_needs_more_than_max_requests() {
        for size in [20, 40, 48, 60] {
            for page in 1..=200 {
                let x = Window::new(page, max_limit(size), size);
                assert!(x.last - x.first < MAX_SITE_REQUESTS, "{size} {page}");
            }
        }
    }

    #[test]
    fn window_rejects_limit_over_max() {
        assert!(window("iHerb", 1, Some(192), 48).is_ok());
        let e = window("iHerb", 1, Some(193), 48).unwrap_err().to_string();
        assert!(e.contains("iHerb") && e.contains("at most 192"), "{e}");
        assert_eq!(window("x", 2, None, 40).unwrap(), w(2, 2, 0, 40, 40));
    }

    #[test]
    fn collect_slices_and_stops_on_short_page() {
        let site = |p: u32| -> Result<Vec<u32>> {
            let start = (p - 1) * 10;
            Ok((start..(start + 10).min(25)).collect())
        };
        let mut asked = Vec::new();
        let got = Window::new(2, 8, 10)
            .collect(|p| {
                asked.push(p);
                site(p)
            })
            .unwrap();
        assert_eq!(got, (8..16).collect::<Vec<_>>());
        assert_eq!(asked, [1, 2]);

        let mut asked = Vec::new();
        let got = Window::new(1, 40, 10)
            .collect(|p| {
                asked.push(p);
                site(p)
            })
            .unwrap();
        assert_eq!(got, (0..25).collect::<Vec<_>>());
        assert_eq!(asked, [1, 2, 3]);
    }
}
