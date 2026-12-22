#![cfg(unix)]

use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

use shop::{
    curl::{As, Browser},
    fetch::FetchError,
};

/// A stand-in for curl that writes its arguments, one per line, next to itself.
fn fake(name: &str, ending: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("shop-fake-curl-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("curl");
    let script =
        format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$(dirname \"$0\")/args\"\n{ending}\n");
    fs::write(&path, script).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn args(program: &std::path::Path) -> Vec<String> {
    let text = fs::read_to_string(program.with_file_name("args")).unwrap();
    text.lines().map(str::to_string).collect()
}

#[test]
fn values_reach_curl_as_single_arguments() {
    let program = fake("args", "printf 'line one\\nline two\\n200'");
    let mut b = Browser::with_program("Test", false, program.clone()).unwrap();
    let url = "https://example.com/?q=$(touch x);`id`";
    let form = [("name".to_string(), "@/etc/passwd & $HOME".to_string())];
    let from = "https://example.com/page?a=1";
    let r = b.post(url, As::Script { from }, &form).unwrap();
    assert_eq!((r.status, r.body.as_str()), (200, "line one\nline two"));
    let args = args(&program);
    assert_eq!(args[0], "-q", "a ~/.curlrc must be ignored");
    assert_eq!(args[args.len() - 2..], ["--url", url]);
    let at = args.iter().position(|a| a == "--data-raw").unwrap();
    assert_eq!(args[at + 1], "name=%40%2Fetc%2Fpasswd+%26+%24HOME");
    for wanted in [
        "--http2",
        "=https",
        "Origin: https://example.com",
        "Referer: https://example.com/page?a=1",
        "Sec-Fetch-Mode: cors",
    ] {
        assert!(args.iter().any(|a| a == wanted), "{wanted}");
    }
}

#[test]
fn a_missing_curl_says_so() {
    let mut b = Browser::with_program("Test", false, "/nonexistent/curl".into()).unwrap();
    let e = b.get("https://example.com/", As::Page).err().unwrap();
    assert!(e.to_string().contains("install curl"), "{e}");
}

#[test]
fn refusals_and_missing_pages_have_their_own_errors() {
    let run = |name: &str, ending: &str| {
        let mut b = Browser::with_program("Test", false, fake(name, ending)).unwrap();
        b.get("https://example.com/", As::Page).err().unwrap()
    };
    for (name, ending) in [
        ("403", "printf 'no\\n403'"),
        ("stall", "exit 28"),
        ("reset", "exit 92"),
    ] {
        let e = run(name, ending);
        assert!(
            matches!(e.downcast_ref::<FetchError>(), Some(FetchError::Blocked(_))),
            "{name}: {e}"
        );
    }
    let gone = run("404", "printf 'no\\n404'");
    assert!(matches!(
        gone.downcast_ref::<FetchError>(),
        Some(FetchError::NotFound(_))
    ));
    let old = run(
        "old",
        "echo 'the installed libcurl version does not support this' >&2; exit 2",
    );
    assert!(old.to_string().contains("HTTP/2"), "{old}");
}
