//! Shops that only answer HTTP/2 with a browser's headers, reached through the system `curl`.

use std::{
    io::ErrorKind,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, bail};

use crate::fetch::{FetchError, Response, USER_AGENT};

const PACE: Duration = Duration::from_secs(1);

/// What asks for the resource: the address bar, a link, or a script on the page `from`.
#[derive(Clone, Copy)]
pub enum As<'a> {
    Page,
    Link { from: &'a str },
    Script { from: &'a str },
}

/// A browser-like session with one shop: its cookies, and at most one request per second.
pub struct Browser {
    shop: &'static str,
    program: PathBuf,
    verbose: bool,
    dir: PathBuf,
    last: Option<Instant>,
}

impl Browser {
    pub fn new(shop: &'static str, verbose: bool) -> Result<Self> {
        Self::with_program(shop, verbose, "curl".into())
    }

    pub fn with_program(shop: &'static str, verbose: bool, program: PathBuf) -> Result<Self> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("shop-{}-{n}", std::process::id()));
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder
            .create(&dir)
            .with_context(|| format!("creating {}", dir.display()))?;
        Ok(Self {
            shop,
            program,
            verbose,
            dir,
            last: None,
        })
    }

    pub fn get(&mut self, url: &str, via: As) -> Result<Response> {
        self.send(url, via, None)
    }

    pub fn post(&mut self, url: &str, via: As, form: &[(String, String)]) -> Result<Response> {
        let body = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(form)
            .finish();
        self.send(url, via, Some(&body))
    }

    fn send(&mut self, url: &str, via: As, form: Option<&str>) -> Result<Response> {
        let method = if form.is_some() { "POST" } else { "GET" };
        if let Some(rest) = self.last.and_then(|t| PACE.checked_sub(t.elapsed())) {
            std::thread::sleep(rest);
        }
        if self.verbose {
            eprintln!("shop: {method} {url} (curl)");
        }
        let jar = self.dir.join("cookies");
        let mut cmd = Command::new(&self.program);
        // -q first: a ~/.curlrc must not change the request
        cmd.args(["-q", "--silent", "--show-error", "--http2", "--compressed"])
            .args([
                "--globoff",
                "--max-time",
                "30",
                "--max-filesize",
                "33554432",
            ])
            .args(["--proto", "=https", "--proto-redir", "=https"])
            .args(["--location", "--max-redirs", "5"])
            .arg("--cookie")
            .arg(&jar)
            .arg("--cookie-jar")
            .arg(&jar)
            .args(["--write-out", "\n%{http_code}"]);
        for (name, value) in headers(via) {
            cmd.arg("--header").arg(format!("{name}: {value}"));
        }
        if let Some(body) = form {
            cmd.args(["--data-raw", body]);
        }
        cmd.args(["--url", url]);
        let out = cmd.output().map_err(|e| match e.kind() {
            ErrorKind::NotFound => anyhow!(
                "{} only answers HTTP/2, which shop does through the `curl` command: install curl",
                self.shop
            ),
            _ => anyhow!(e).context("running curl"),
        })?;
        self.last = Some(Instant::now());
        if !out.status.success() {
            return Err(self.failure(out.status.code(), &String::from_utf8_lossy(&out.stderr)));
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let (body, status) = text.rsplit_once('\n').context("curl gave no status")?;
        let status: u16 = status.trim().parse().context("curl gave no status")?;
        if self.verbose {
            eprintln!("shop: HTTP {status}, {} bytes", body.len());
        }
        match status {
            403 | 429 | 503 => {
                Err(FetchError::Blocked(format!("{}: HTTP {status}", self.shop)).into())
            }
            404 | 410 => Err(FetchError::NotFound(url.to_string()).into()),
            400.. => bail!("{}: HTTP {status}", self.shop),
            _ => Ok(Response {
                status,
                retry_after: None,
                body: body.to_string(),
            }),
        }
    }

    fn failure(&self, code: Option<i32>, stderr: &str) -> anyhow::Error {
        let shop = self.shop;
        match code {
            // unsupported option or feature
            Some(2 | 4) => anyhow!(
                "{shop} only answers HTTP/2, which this curl cannot do: {}",
                stderr.trim()
            ),
            // timeout, empty reply, receive error, HTTP/2 stream reset: how these shops refuse
            Some(28 | 52 | 56 | 92) => FetchError::Blocked(format!(
                "{shop}: no answer (it refuses this client, or curl is older than OpenSSL 3.5)"
            ))
            .into(),
            _ => anyhow!("{shop}: {}", stderr.trim()),
        }
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Chrome's headers in Chrome's order: an incomplete set gets no answer.
fn headers(via: As) -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = vec![
        (
            "sec-ch-ua",
            r#""Chromium";v="142", "Google Chrome";v="142", "Not_A Brand";v="99""#.into(),
        ),
        ("sec-ch-ua-mobile", "?0".into()),
        ("sec-ch-ua-platform", r#""Linux""#.into()),
    ];
    let mut add = |name, value: &str| out.push((name, value.to_string()));
    let from = match via {
        As::Script { from } => {
            add("User-Agent", USER_AGENT);
            add("Accept", "*/*");
            add("X-Requested-With", "XMLHttpRequest");
            add("Origin", &origin(from));
            add("Sec-Fetch-Site", "same-origin");
            add("Sec-Fetch-Mode", "cors");
            add("Sec-Fetch-Dest", "empty");
            Some(from)
        }
        As::Page | As::Link { .. } => {
            let from = match via {
                As::Link { from } => Some(from),
                _ => None,
            };
            add("Upgrade-Insecure-Requests", "1");
            add("User-Agent", USER_AGENT);
            add(
                "Accept",
                "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8,application/signed-exchange;v=b3;q=0.7",
            );
            let site = if from.is_some() {
                "same-origin"
            } else {
                "none"
            };
            add("Sec-Fetch-Site", site);
            add("Sec-Fetch-Mode", "navigate");
            add("Sec-Fetch-User", "?1");
            add("Sec-Fetch-Dest", "document");
            from
        }
    };
    if let Some(from) = from {
        add("Referer", from);
    }
    add("Accept-Language", "ja,en-US;q=0.9,en;q=0.8");
    out
}

fn origin(url: &str) -> String {
    url::Url::parse(url).map_or_else(|_| url.to_string(), |u| u.origin().ascii_serialization())
}
