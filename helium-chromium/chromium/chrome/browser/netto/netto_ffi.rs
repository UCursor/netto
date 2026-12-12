// Copyright 2026 Netto Authors
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Embedded Rust FFI bridge compiled by Chromium's built-in Rust toolchain via cxx.
// Mirrors crates/netto-core's fast bang dispatch and tracking-param stripping without
// external crates so it builds inside Chromium's hermetic third_party/rust tree.

#[cxx::bridge(namespace = "netto::rust")]
mod ffi {
    extern "Rust" {
        fn resolve_local_bang(query: &str) -> String;
        fn is_blocked_cloud_host(host: &str) -> bool;
    }
}

const BANGS: &[(&str, &str)] = &[
    ("gh", "https://github.com/search?q="),
    ("rs", "https://docs.rs/releases/search?query="),
    ("crate", "https://crates.io/search?q="),
    ("mdn", "https://developer.mozilla.org/en-US/search?q="),
    ("ddg", "https://duckduckgo.com/?q="),
    ("brave", "https://search.brave.com/search?q="),
    ("cr", "https://source.chromium.org/search?q="),
];

const BLOCKED_HOSTS: &[&str] = &[
    "updates.helium.computer",
    "components.helium.computer",
    "services.helium.computer",
    "services.helium.imput.net",
    "push.helium.computer",
];

pub fn resolve_local_bang(query: &str) -> String {
    let trimmed = query.trim();
    let Some(rest) = trimmed.strip_prefix('!') else {
        return String::new();
    };
    let mut parts = rest.splitn(2, char::is_whitespace);
    let trigger = parts.next().unwrap_or("").trim();
    let term = parts.next().unwrap_or("").trim();
    for (k, prefix) in BANGS {
        if k.eq_ignore_ascii_case(trigger) {
            let mut out = String::from(*prefix);
            for b in term.bytes() {
                match b {
                    b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                        out.push(b as char);
                    }
                    b' ' => out.push('+'),
                    other => out.push_str(&format!("%{other:02X}")),
                }
            }
            return out;
        }
    }
    String::new()
}

pub fn is_blocked_cloud_host(host: &str) -> bool {
    let lower = host.trim().to_ascii_lowercase();
    BLOCKED_HOSTS.iter().any(|suffix| {
        lower == *suffix
            || (lower.len() > suffix.len()
                && lower.ends_with(suffix)
                && lower.as_bytes()[lower.len() - suffix.len() - 1] == b'.')
    })
}
