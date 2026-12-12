use url::Url;

const TRACKING_PARAMS: &[&str] = &[
    "fbclid",
    "gclid",
    "dclid",
    "gbraid",
    "wbraid",
    "msclkid",
    "yclid",
    "igshid",
    "mc_cid",
    "mc_eid",
    "mkt_tok",
    "_hsenc",
    "_hsmi",
    "vero_id",
    "spm",
    "si",
    "utm_source",
    "utm_medium",
    "utm_campaign",
    "utm_term",
    "utm_content",
    "utm_id",
];

/// Strips common cross-site tracking parameters while preserving functional query params.
pub fn strip_tracking_params(raw_url: &str) -> String {
    let Ok(mut parsed) = Url::parse(raw_url) else {
        return raw_url.to_string();
    };
    if parsed.query().is_none() {
        return raw_url.to_string();
    }

    let kept: Vec<(String, String)> = parsed
        .query_pairs()
        .filter(|(k, _)| {
            let lower = k.to_ascii_lowercase();
            !TRACKING_PARAMS.iter().any(|p| *p == lower)
        })
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();

    if kept.is_empty() {
        parsed.set_query(None);
    } else {
        let mut ser = parsed.query_pairs_mut();
        ser.clear();
        for (k, v) in kept {
            ser.append_pair(&k, &v);
        }
    }
    parsed.to_string()
}

/// Fast local domain blocklist matcher for telemetry/Helium-cloud decoupling.
#[derive(Debug, Default)]
pub struct PrivacyFilter {
    blocked_suffixes: Vec<String>,
}

impl PrivacyFilter {
    pub fn netto_default() -> Self {
        Self::from_domains(&[
            "updates.helium.computer",
            "components.helium.computer",
            "services.helium.computer",
            "doubleclick.net",
            "google-analytics.com",
            "googletagmanager.com",
            "connect.facebook.net",
            "bat.bing.com",
        ])
    }

    pub fn from_domains(domains: &[&str]) -> Self {
        Self {
            blocked_suffixes: domains
                .iter()
                .map(|d| d.trim().trim_start_matches('.').to_ascii_lowercase())
                .filter(|d| !d.is_empty())
                .collect(),
        }
    }

    pub fn should_block_url(&self, raw_url: &str) -> bool {
        let Ok(parsed) = Url::parse(raw_url) else {
            return false;
        };
        let Some(host) = parsed.host_str() else {
            return false;
        };
        let host_lower = host.to_ascii_lowercase();
        self.blocked_suffixes.iter().any(|suffix| {
            host_lower == *suffix
                || (host_lower.len() > suffix.len()
                    && host_lower.ends_with(suffix)
                    && host_lower.as_bytes()[host_lower.len() - suffix.len() - 1] == b'.')
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_trackers_keeps_real_params() {
        let clean = strip_tracking_params(
            "https://example.com/article?id=42&utm_source=x&fbclid=abc123&page=2",
        );
        assert_eq!(clean, "https://example.com/article?id=42&page=2");

        let bare = strip_tracking_params("https://example.com/?gclid=999");
        assert_eq!(bare, "https://example.com/");
    }

    #[test]
    fn blocks_helium_cloud_and_subdomains_without_false_positives() {
        let filter = PrivacyFilter::netto_default();
        assert!(filter.should_block_url("https://updates.helium.computer/win/appcast.xml"));
        assert!(filter.should_block_url("https://sub.google-analytics.com/collect"));
        assert!(!filter.should_block_url("https://notdoubleclick.net/app"));
        assert!(!filter.should_block_url("https://github.com/UCursor/netto"));
    }
}
