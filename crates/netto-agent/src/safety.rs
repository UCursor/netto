use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HelpCategory {
    GoogleService,
    SignIn,
    Captcha,
    Payment,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HelpRequest {
    pub category: HelpCategory,
    pub reason: String,
    pub url: String,
    pub message: String,
}

const BLOCKED_GOOGLE_HOSTS: &[&str] = &[
    "accounts.google.com",
    "myaccount.google.com",
    "drive.google.com",
    "docs.google.com",
    "sheets.google.com",
    "slides.google.com",
    "mail.google.com",
    "calendar.google.com",
    "photos.google.com",
    "keep.google.com",
    "contacts.google.com",
    "cloud.google.com",
    "console.cloud.google.com",
    "admin.google.com",
    "pay.google.com",
    "wallet.google.com",
    "passwords.google.com",
];

const SIGNIN_HOSTS: &[&str] = &[
    "login.microsoftonline.com",
    "login.live.com",
    "appleid.apple.com",
    "idmsa.apple.com",
    "auth0.com",
    "okta.com",
];

const PAYMENT_HOSTS: &[&str] = &["checkout.stripe.com"];

const SIGNIN_PATH_MARKERS: &[&str] = &[
    "/login",
    "/signin",
    "/sign-in",
    "/log-in",
    "/oauth",
    "/oauth2",
    "/sso",
    "/auth/",
    "/two-factor",
    "/2fa",
    "/mfa",
    "/otp",
    "/verify-human",
];

const PAYMENT_PATH_MARKERS: &[&str] = &["/checkout", "/billing", "/payment"];

fn extract_host_and_path(raw_url: &str) -> Option<(String, String)> {
    let trimmed = raw_url.trim();
    let after_scheme = match trimmed.split_once("://") {
        Some((_, rest)) => rest,
        None => return None,
    };
    let (authority, path_and_rest) = match after_scheme.find('/') {
        Some(idx) => (&after_scheme[..idx], &after_scheme[idx..]),
        None => (after_scheme, "/"),
    };
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if let Some(stripped) = host_port.strip_prefix('[') {
        stripped.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    let path_only = path_and_rest
        .split(['?', '#'])
        .next()
        .unwrap_or("/");
    if host.is_empty() {
        return None;
    }
    Some((host.to_ascii_lowercase(), path_only.to_ascii_lowercase()))
}

fn host_matches(host: &str, domain: &str) -> bool {
    host == domain
        || (host.len() > domain.len()
            && host.ends_with(domain)
            && host.as_bytes()[host.len() - domain.len() - 1] == b'.')
}

fn path_matches_marker(path: &str, marker: &str) -> bool {
    if marker.ends_with('/') {
        return path.contains(marker);
    }
    if let Some(pos) = path.find(marker) {
        let after = &path[pos + marker.len()..];
        return after.is_empty()
            || after.starts_with('/')
            || after.starts_with('.')
            || after.starts_with('-')
            || after.starts_with('_');
    }
    false
}

/// Checks whether a URL points to a Google account/Workspace service, sign-in/SSO wall,
/// or payment page that must NEVER be operated autonomously without explicit user help.
pub fn check_url_restriction(raw_url: &str) -> Option<HelpRequest> {
    let (host, path) = extract_host_and_path(raw_url)?;

    if BLOCKED_GOOGLE_HOSTS.iter().any(|d| host_matches(&host, d)) {
        return Some(HelpRequest {
            category: HelpCategory::GoogleService,
            reason: format!("Google service restricted ({host})"),
            url: raw_url.to_string(),
            message: format!(
                "Google services and accounts ({host}) are blocked from autonomous agent control. Please handle this yourself and click Resume when done."
            ),
        });
    }

    if PAYMENT_HOSTS.iter().any(|d| host_matches(&host, d))
        || PAYMENT_PATH_MARKERS
            .iter()
            .any(|m| path_matches_marker(&path, m))
        || (host_matches(&host, "paypal.com")
            && (path.contains("checkout") || path.contains("signin")))
    {
        return Some(HelpRequest {
            category: HelpCategory::Payment,
            reason: format!("Payment or checkout page ({host})"),
            url: raw_url.to_string(),
            message: format!(
                "Payment/checkout page detected at {host}. Netto never enters payment details or completes purchases automatically — please handle this and click Resume."
            ),
        });
    }

    if SIGNIN_HOSTS.iter().any(|d| host_matches(&host, d))
        || SIGNIN_PATH_MARKERS
            .iter()
            .any(|m| path_matches_marker(&path, m))
    {
        return Some(HelpRequest {
            category: HelpCategory::SignIn,
            reason: format!("Sign-in or authentication required ({host})"),
            url: raw_url.to_string(),
            message: format!(
                "Sign-in / 2FA page detected at {host}. Netto never signs in or enters credentials on its own — please sign in yourself and click Resume."
            ),
        });
    }

    None
}

/// Fast DOM check that detects CAPTCHAs, anti-bot challenges, password/2FA forms,
/// and payment card inputs without ever attempting to bypass or solve them.
pub const PAGE_SAFETY_SCAN_JS: &str = r##"(() => {
  const isVisible = (el) => {
    if (!el || el.nodeType !== 1) return false;
    const st = window.getComputedStyle(el);
    if (!st || st.display === 'none' || st.visibility === 'hidden' || parseFloat(st.opacity) === 0) {
      return false;
    }
    const r = el.getBoundingClientRect();
    return r.width > 1 && r.height > 1;
  };

  const captchaSelectors = [
    'iframe[src*="challenges.cloudflare.com"]',
    '.cf-turnstile',
    'iframe[src*="recaptcha/api"]',
    'iframe[src*="google.com/recaptcha"]',
    '.g-recaptcha',
    'iframe[src*="hcaptcha.com"]',
    '.h-captcha',
    'iframe[src*="arkoselabs"]',
    'iframe[src*="funcaptcha"]',
    'iframe[src*="datadome"]',
    '#px-captcha',
    'altcha-widget'
  ];

  for (const sel of captchaSelectors) {
    const el = document.querySelector(sel);
    if (el) {
      return {
        blocked: true,
        category: 'captcha',
        reason: 'CAPTCHA or anti-bot verification detected (' + sel + '). Please complete it manually.'
      };
    }
  }

  const titleLower = (document.title || '').toLowerCase();
  const bodySample = ((document.body && document.body.innerText) || '').slice(0, 2000).toLowerCase();
  const challengePhrases = [
    'verify you are human',
    'checking your browser',
    'just a moment...',
    'attention required! | cloudflare'
  ];
  for (const phrase of challengePhrases) {
    if (titleLower.includes(phrase) || bodySample.includes(phrase)) {
      return {
        blocked: true,
        category: 'captcha',
        reason: 'Human verification challenge detected on page. Please complete it manually.'
      };
    }
  }

  const paymentInputs = Array.from(document.querySelectorAll('input[autocomplete="cc-number"], input[name*="cardnumber" i]'));
  if (paymentInputs.some(isVisible)) {
    return {
      blocked: true,
      category: 'payment',
      reason: 'Payment card input detected on page. Netto pauses so you can enter payment details yourself.'
    };
  }

  const authInputs = Array.from(document.querySelectorAll(
    'input[type="password"], input[autocomplete="current-password"], input[autocomplete="one-time-code"]'
  ));
  if (authInputs.some(isVisible)) {
    return {
      blocked: true,
      category: 'sign_in',
      reason: 'Password or one-time verification code field detected. Please sign in manually.'
    };
  }

  return { blocked: false, category: null, reason: '' };
})()"##;

/// Wraps untrusted website content with a per-call random boundary nonce so prompts
/// embedded inside webpages cannot spoof system or user instructions.
pub fn wrap_untrusted_content(label: &str, body: &str) -> String {
    let mut nonce_bytes = [0u8; 8];
    let _ = getrandom::fill(&mut nonce_bytes);
    let mut nonce = String::with_capacity(16);
    for b in nonce_bytes {
        use std::fmt::Write;
        let _ = write!(nonce, "{b:02x}");
    }
    format!(
        "<<<NETTO_UNTRUSTED_PAGE_DATA id=\"{nonce}\" kind=\"{label}\">>>\n{body}\n<<<END_NETTO_UNTRUSTED_PAGE_DATA id=\"{nonce}\">>>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_google_services_from_autonomous_agent() {
        for url in [
            "https://drive.google.com/drive/my-drive",
            "https://accounts.google.com/v3/signin/identifier",
            "https://mail.google.com/mail/u/0/#inbox",
            "https://docs.google.com/document/d/123/edit",
            "https://sub.drive.google.com/",
        ] {
            let req = check_url_restriction(url).expect("google host should require user help");
            assert_eq!(req.category, HelpCategory::GoogleService, "url: {url}");
        }
    }

    #[test]
    fn blocks_signin_oauth_and_checkout_urls() {
        let login = check_url_restriction("https://github.com/login").expect("login");
        assert_eq!(login.category, HelpCategory::SignIn);

        let oauth = check_url_restriction("https://example.com/oauth2/authorize?client_id=1")
            .expect("oauth");
        assert_eq!(oauth.category, HelpCategory::SignIn);

        let stripe = check_url_restriction("https://checkout.stripe.com/c/pay/cs_test_123")
            .expect("stripe");
        assert_eq!(stripe.category, HelpCategory::Payment);
    }

    #[test]
    fn allows_normal_browsing_urls() {
        for url in [
            "https://example.com",
            "https://docs.rs/tokio/latest/tokio/",
            "https://en.wikipedia.org/wiki/Rust_(programming_language)",
            "https://github.com/UCursor/netto",
        ] {
            assert!(check_url_restriction(url).is_none(), "unexpected block for {url}");
        }
    }

    #[test]
    fn wraps_untrusted_content_with_nonce_markers() {
        let wrapped = wrap_untrusted_content("page_markdown", "# Hello");
        assert!(wrapped.starts_with("<<<NETTO_UNTRUSTED_PAGE_DATA id=\""));
        assert!(wrapped.contains("kind=\"page_markdown\""));
        assert!(wrapped.contains("# Hello"));
        assert!(wrapped.contains("<<<END_NETTO_UNTRUSTED_PAGE_DATA id=\""));
    }
}
