//! Модуль приватности Aether.
//! Всё работает локально, без телеметрии и без внешних сервисов.

use tauri::Url;

/// Известные трекеры и рекламные сети (подмножество; список легко расширить).
const BLOCKED_HOSTS: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "google-analytics.com",
    "googletagmanager.com",
    "googletagservices.com",
    "adservice.google.com",
    "facebook.net",
    "connect.facebook.net",
    "analytics.twitter.com",
    "ads-twitter.com",
    "scorecardresearch.com",
    "quantserve.com",
    "hotjar.com",
    "mixpanel.com",
    "segment.io",
    "segment.com",
    "amplitude.com",
    "criteo.com",
    "criteo.net",
    "taboola.com",
    "outbrain.com",
    "adnxs.com",
    "rubiconproject.com",
    "pubmatic.com",
    "openx.net",
    "moatads.com",
    "bat.bing.com",
    "clarity.ms",
    "mc.yandex.ru",
    "an.yandex.ru",
    "top-fwz1.mail.ru",
    "counter.yadro.ru",
    "mgid.com",
    "yieldmo.com",
    "adsrvr.org",
    "demdex.net",
    "krxd.net",
    "bluekai.com",
    "fullstory.com",
    "mouseflow.com",
    "crazyegg.com",
];

/// Параметры слежения, которые вырезаются из ссылок.
const TRACKING_PARAMS: &[&str] = &[
    "fbclid", "gclid", "dclid", "msclkid", "mc_eid", "igshid", "yclid", "_ga", "_gl",
    "ref_src", "twclid", "ttclid", "wbraid", "gbraid", "mkt_tok", "srsltid", "_openstat",
];

pub const SEARCH_URL: &str = "https://duckduckgo.com/";

pub fn is_blocked(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    BLOCKED_HOSTS
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

pub fn is_local(host: &str) -> bool {
    host == "localhost"
        || host == "[::1]"
        || host.starts_with("127.")
        || host.starts_with("10.")
        || host.starts_with("192.168.")
        || host.ends_with(".local")
        || host.ends_with(".localhost")
}

/// Внутренние страницы Aether (стартовая страница и т.п.).
pub fn is_internal(url: &Url) -> bool {
    url.scheme() == "tauri"
        || url.host_str() == Some("tauri.localhost")
        || (cfg!(debug_assertions)
            && url.host_str() == Some("localhost")
            && url.port() == Some(1420))
}

/// Вырезает трекинговые параметры. None — если менять нечего.
pub fn strip_tracking(url: &Url) -> Option<Url> {
    if url.query().is_none() {
        return None;
    }
    let pairs: Vec<(String, String)> = url
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    let kept: Vec<&(String, String)> = pairs
        .iter()
        .filter(|(k, _)| {
            let k = k.to_ascii_lowercase();
            !(k.starts_with("utm_") || TRACKING_PARAMS.contains(&k.as_str()))
        })
        .collect();
    if kept.len() == pairs.len() {
        return None;
    }
    let mut out = url.clone();
    out.set_query(None);
    if !kept.is_empty() {
        out.query_pairs_mut()
            .extend_pairs(kept.iter().map(|(k, v)| (k.as_str(), v.as_str())));
    }
    Some(out)
}

/// Что делать с навигацией.
pub enum Verdict {
    Allow,
    Block,
    Redirect(Url),
}

pub fn check_navigation(url: &Url) -> Verdict {
    if is_internal(url) {
        return Verdict::Allow;
    }
    match url.scheme() {
        "about" | "data" | "blob" | "https" => {}
        "http" => {
            if let Some(host) = url.host_str() {
                if !is_local(host) {
                    // принудительный HTTPS
                    let mut up = url.clone();
                    if up.set_scheme("https").is_ok() {
                        let _ = up.set_port(None);
                        return Verdict::Redirect(up);
                    }
                }
            }
        }
        _ => return Verdict::Block, // file:, ftp:, javascript: и пр. из адресной строки/ссылок
    }
    if let Some(host) = url.host_str() {
        if is_blocked(host) {
            return Verdict::Block;
        }
    }
    if let Some(clean) = strip_tracking(url) {
        return Verdict::Redirect(clean);
    }
    Verdict::Allow
}

/// Превращает ввод из адресной строки в URL: адрес или поисковый запрос.
pub fn resolve_input(input: &str) -> Url {
    let s = input.trim();
    if let Ok(u) = Url::parse(s) {
        if matches!(u.scheme(), "http" | "https") {
            return u;
        }
    }
    let looks_like_host = !s.contains(' ')
        && (s.contains('.') || s.starts_with("localhost"))
        && !s.starts_with('.')
        && !s.ends_with('.');
    if looks_like_host {
        let host_part = s.split(['/', ':', '?']).next().unwrap_or(s);
        let scheme = if is_local(host_part) { "http" } else { "https" };
        if let Ok(u) = Url::parse(&format!("{scheme}://{s}")) {
            return u;
        }
    }
    let mut u = Url::parse(SEARCH_URL).expect("valid search url");
    u.query_pairs_mut().append_pair("q", s);
    u
}

/// Скрипт, внедряемый в каждую страницу вкладки:
/// блокировка запросов к трекерам из JS, Do-Not-Track / GPC, чистка тегов.
pub fn init_script() -> String {
    let list = serde_json::to_string(BLOCKED_HOSTS).unwrap_or_else(|_| "[]".into());
    format!(
        r#"(() => {{
  if (window.__aetherGuard) return; window.__aetherGuard = true;
  const B = {list};
  const bad = (u) => {{
    try {{ const h = new URL(u, location.href).hostname;
      return B.some(d => h === d || h.endsWith('.' + d)); }} catch (e) {{ return false; }}
  }};
  const f = window.fetch;
  if (f) window.fetch = function (i, o) {{
    const u = typeof i === 'string' ? i : (i && i.url);
    if (bad(u)) return Promise.reject(new TypeError('Blocked by Aether'));
    return f.apply(this, arguments);
  }};
  const xo = XMLHttpRequest.prototype.open;
  XMLHttpRequest.prototype.open = function (m, u) {{
    if (bad(u)) throw new DOMException('Blocked by Aether', 'NetworkError');
    return xo.apply(this, arguments);
  }};
  if (navigator.sendBeacon) {{
    const sb = navigator.sendBeacon.bind(navigator);
    navigator.sendBeacon = (u, d) => bad(u) ? false : sb(u, d);
  }}
  new MutationObserver((ms) => {{
    for (const m of ms) for (const n of m.addedNodes) {{
      if (n.nodeType === 1 && ['SCRIPT', 'IFRAME', 'IMG'].includes(n.tagName) && n.src && bad(n.src)) {{
        n.removeAttribute('src'); n.remove();
      }}
    }}
  }}).observe(document, {{ childList: true, subtree: true }});
  try {{
    Object.defineProperty(navigator, 'doNotTrack', {{ get: () => '1' }});
    Object.defineProperty(navigator, 'globalPrivacyControl', {{ get: () => true }});
  }} catch (e) {{}}
}})();"#
    )
}
