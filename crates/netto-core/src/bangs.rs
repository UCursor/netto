/// Fast zero-allocation developer & privacy bang router (e.g. `!gh tokio`, `!rs vec`).
/// Built to replace slow JS/remote bang lookups with instant local Rust dispatch.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BangMatch {
    pub trigger: &'static str,
    pub name: &'static str,
    pub url: String,
}

struct BangEntry {
    trigger: &'static str,
    name: &'static str,
    template: &'static str,
}

const BANGS: &[BangEntry] = &[
    BangEntry { trigger: "gh", name: "GitHub", template: "https://github.com/search?q={q}" },
    BangEntry { trigger: "rs", name: "docs.rs", template: "https://docs.rs/releases/search?query={q}" },
    BangEntry { trigger: "crate", name: "crates.io", template: "https://crates.io/search?q={q}" },
    BangEntry { trigger: "mdn", name: "MDN Web Docs", template: "https://developer.mozilla.org/en-US/search?q={q}" },
    BangEntry { trigger: "npm", name: "npm", template: "https://www.npmjs.com/search?q={q}" },
    BangEntry { trigger: "py", name: "PyPI", template: "https://pypi.org/search/?q={q}" },
    BangEntry { trigger: "ddg", name: "DuckDuckGo", template: "https://duckduckgo.com/?q={q}" },
    BangEntry { trigger: "kagi", name: "Kagi", template: "https://kagi.com/search?q={q}" },
    BangEntry { trigger: "brave", name: "Brave Search", template: "https://search.brave.com/search?q={q}" },
    BangEntry { trigger: "g", name: "Google", template: "https://www.google.com/search?q={q}" },
    BangEntry { trigger: "yt", name: "YouTube", template: "https://www.youtube.com/results?search_query={q}" },
    BangEntry { trigger: "w", name: "Wikipedia", template: "https://en.wikipedia.org/w/index.php?search={q}" },
    BangEntry { trigger: "r", name: "Reddit", template: "https://www.reddit.com/search/?q={q}" },
    BangEntry { trigger: "so", name: "Stack Overflow", template: "https://stackoverflow.com/search?q={q}" },
    BangEntry { trigger: "hn", name: "Hacker News", template: "https://hn.algolia.com/?q={q}" },
    BangEntry { trigger: "arch", name: "Arch Wiki", template: "https://wiki.archlinux.org/index.php?search={q}" },
    BangEntry { trigger: "caniuse", name: "Can I use", template: "https://caniuse.com/?search={q}" },
    BangEntry { trigger: "cr", name: "Chromium Source", template: "https://source.chromium.org/search?q={q}" },
    BangEntry { trigger: "netto", name: "Netto Settings", template: "netto://{q}" },
];

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push('+'),
            other => {
                use std::fmt::Write;
                let _ = write!(out, "%{other:02X}");
            }
        }
    }
    out
}

/// Resolves leading (`!gh rust`) or trailing (`rust !gh`) bang queries locally.
pub fn resolve_bang(input: &str) -> Option<BangMatch> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }

    let (trigger_raw, query) = if let Some(rest) = trimmed.strip_prefix('!') {
        let mut parts = rest.splitn(2, char::is_whitespace);
        let trig = parts.next()?.trim();
        let q = parts.next().unwrap_or("").trim();
        (trig, q)
    } else if let Some((head, tail)) = trimmed.rsplit_once(' ') {
        if let Some(trig) = tail.strip_prefix('!') {
            (trig.trim(), head.trim())
        } else {
            return None;
        }
    } else {
        return None;
    };

    if trigger_raw.is_empty() {
        return None;
    }

    let entry = BANGS
        .iter()
        .find(|b| b.trigger.eq_ignore_ascii_case(trigger_raw))?;

    let encoded = if entry.trigger == "netto" {
        if query.is_empty() {
            "settings".to_string()
        } else {
            query.to_string()
        }
    } else {
        percent_encode(query)
    };

    Some(BangMatch {
        trigger: entry.trigger,
        name: entry.name,
        url: entry.template.replace("{q}", &encoded),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_leading_and_trailing_bangs() {
        let a = resolve_bang("!gh netto browser").expect("gh bang");
        assert_eq!(a.url, "https://github.com/search?q=netto+browser");

        let b = resolve_bang("tokio runtime !rs").expect("rs bang");
        assert_eq!(b.url, "https://docs.rs/releases/search?query=tokio+runtime");

        let c = resolve_bang("!netto setup").expect("netto internal");
        assert_eq!(c.url, "netto://setup");

        assert!(resolve_bang("plain search query").is_none());
    }
}
