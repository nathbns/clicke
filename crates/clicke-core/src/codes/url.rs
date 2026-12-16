//! The part of Foundation's `URL` and `URLComponents` that reading codes needs, in pure Rust.
//!
//! Parses like `URL(string:)` on macOS 14 and later: RFC 3986 components, characters that
//! aren't allowed in a component are percent-encoded (UTF-8) instead of failing, and a host with
//! non-ASCII letters comes back in punycode (`https://аpple.com` → `https://xn--pple-43d.com`), so
//! look-alike hosts are visible. A host with characters no host can have (`<`, a space…) fails.

use std::fmt;

/// A parsed URL. Components are kept percent-encoded, as `URL` keeps them.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Url {
    serialization: String,
    scheme: Option<String>,
    authority: Option<Authority>,
    path: String,
    query: Option<String>,
    fragment: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Authority {
    user: Option<String>,
    password: Option<String>,
    /// As written (IPv6 literals keep their brackets), punycode for non-ASCII names.
    host: String,
    /// What `url.host()` returns: as written, or for a non-ASCII name its IDNA form (lowercased)
    /// percent-encoded (`%D0%B0pple.com`), without the brackets of an IPv6 literal.
    encoded_host: String,
    port: Option<String>,
}

/// A `name=value` pair of a query, percent-decoded (`URLQueryItem`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryItem {
    pub name: String,
    /// `None` for a name without `=`.
    pub value: Option<String>,
}

/// Which characters a component keeps as they are.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Component {
    UserInfo,
    /// An ASCII registered name.
    Host,
    Path,
    Query,
    Fragment,
    /// A query item's name or value (`URLComponents.queryItems`): `&` and `=` are encoded too.
    QueryItem,
}

fn is_unreserved(b: u8) -> bool { b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') }
fn is_sub_delim(b: u8) -> bool { matches!(b, b'!' | b'$' | b'&' | b'\'' | b'(' | b')' | b'*' | b'+' | b',' | b';' | b'=') }

fn allowed(b: u8, component: Component) -> bool {
    let pchar = is_unreserved(b) || is_sub_delim(b) || b == b':' || b == b'@';
    match component {
        Component::UserInfo => is_unreserved(b) || is_sub_delim(b) || b == b':',
        Component::Host => is_unreserved(b) || is_sub_delim(b),
        Component::Path => pchar || b == b'/',
        Component::Query | Component::Fragment => pchar || b == b'/' || b == b'?',
        Component::QueryItem => (pchar || b == b'/' || b == b'?') && !matches!(b, b'&' | b'='),
    }
}

/// Whether `text` is a valid `component` as written: allowed ASCII characters and `%XX` escapes.
fn is_valid(text: &str, component: Component) -> bool {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'%' {
            if !(bytes.get(i + 1).is_some_and(u8::is_ascii_hexdigit) && bytes.get(i + 2).is_some_and(u8::is_ascii_hexdigit)) {
                return false;
            }
            i += 3;
            continue;
        }
        if !(b.is_ascii() && allowed(b, component)) {
            return false;
        }
        i += 1;
    }
    true
}

/// Percent-encodes every byte `component` doesn't allow, `%` included.
fn encode(text: &str, component: Component) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii() && b != b'%' && allowed(b, component) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// A component as `URL(string:)` keeps it: as written when valid, otherwise entirely
/// percent-encoded (its `%` signs too, even those of valid escapes).
fn kept_or_encoded(text: &str, component: Component) -> String {
    if is_valid(text, component) { text.to_string() } else { encode(text, component) }
}

/// Percent-encodes `text` for a query item's name or value (`URLComponents.queryItems` setter).
pub fn encode_query_item(text: &str) -> String { encode(text, Component::QueryItem) }

/// Percent-encodes `text` for a query (`URLComponents.query` setter): `%` too.
pub fn encode_query(text: &str) -> String { encode(text, Component::Query) }

/// Percent-encodes `text` for a path (`URLComponents.path` setter).
pub fn encode_path(text: &str) -> String { encode(text, Component::Path) }

/// `String.removingPercentEncoding`: `None` for a broken escape or bytes that aren't UTF-8.
pub fn removing_percent_encoding(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = bytes.get(i + 1..i + 3)?;
            let value = u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?;
            out.push(value);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Decodes what can be decoded and keeps the rest (query items, user and password).
fn decode_lossy(text: &str) -> String { removing_percent_encoding(text).unwrap_or_else(|| text.to_string()) }

fn scheme_length(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    if !bytes.first()?.is_ascii_alphabetic() {
        return None;
    }
    let end = bytes.iter().position(|&b| !(b.is_ascii_alphanumeric() || matches!(b, b'+' | b'.' | b'-')))?;
    (bytes[end] == b':').then_some(end)
}

impl Url {
    /// `URL(string:)`: `None` when the text can't be a URL (an empty string, an impossible host
    /// or port). Text without a scheme is a relative URL, as in Foundation.
    pub fn parse(text: &str) -> Option<Url> {
        if text.is_empty() {
            return None;
        }
        let (scheme, rest) = match scheme_length(text) {
            Some(n) => (Some(text[..n].to_string()), &text[n + 1..]),
            None => (None, text),
        };
        let (before_fragment, fragment) = match rest.split_once('#') {
            Some((a, f)) => (a, Some(kept_or_encoded(f, Component::Fragment))),
            None => (rest, None),
        };
        let (before_query, query) = match before_fragment.split_once('?') {
            Some((a, q)) => (a, Some(kept_or_encoded(q, Component::Query))),
            None => (before_fragment, None),
        };
        let (authority, path) = match before_query.strip_prefix("//") {
            Some(after) => {
                let end = after.find('/').unwrap_or(after.len());
                (Some(Self::authority(&after[..end])?), &after[end..])
            }
            None => (None, before_query),
        };
        let path = kept_or_encoded(path, Component::Path);
        let mut url = Url { serialization: String::new(), scheme, authority, path, query, fragment };
        url.serialization = url.serialize();
        Some(url)
    }

    fn authority(text: &str) -> Option<Authority> {
        let (user_info, host_port) = match text.rfind('@') {
            Some(at) => (Some(&text[..at]), &text[at + 1..]),
            None => (None, text),
        };
        let (user, password) = match user_info {
            Some(info) => match info.split_once(':') {
                Some((u, p)) => (Some(kept_or_encoded(u, Component::UserInfo)), Some(kept_or_encoded(p, Component::UserInfo))),
                None => (Some(kept_or_encoded(info, Component::UserInfo)), None),
            },
            None => (None, None),
        };
        let (host, port) = if host_port.starts_with('[') {
            let close = host_port.find(']')?;
            let after = &host_port[close + 1..];
            let port = match after.strip_prefix(':') {
                Some(p) => Some(p),
                None if after.is_empty() => None,
                None => return None,
            };
            let literal = host_port[..=close].to_string();
            let inner = host_port[1..close].to_string();
            ((literal, inner), port)
        } else {
            let (host, port) = match host_port.rfind(':') {
                Some(colon) => (&host_port[..colon], Some(&host_port[colon + 1..])),
                None => (host_port, None),
            };
            (Self::parse_host(host)?, port)
        };
        if let Some(port) = port && !port.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let (host, encoded_host) = host;
        Some(Authority { user, password, host, encoded_host, port: port.map(str::to_string) })
    }

    /// A registered name, as serialized and as `host()` returns it. ASCII names stay as written;
    /// a name with non-ASCII letters is lowercased (IDNA) and serialized in punycode.
    fn parse_host(text: &str) -> Option<(String, String)> {
        if text.is_ascii() {
            return is_valid(text, Component::Host).then(|| (text.to_string(), text.to_string()));
        }
        let lower = text.to_lowercase();
        let mut labels = Vec::new();
        let mut encoded = Vec::new();
        for label in lower.split(['.', '。', '．', '｡']) {
            if label.is_ascii() {
                if !is_valid(label, Component::Host) {
                    return None;
                }
                labels.push(label.to_string());
            } else {
                let forbidden = |c: char| c.is_whitespace() || c.is_control() || (c.is_ascii() && !(c.is_ascii_alphanumeric() || c == '-' || c == '_'));
                if label.chars().any(forbidden) {
                    return None;
                }
                labels.push(format!("xn--{}", punycode(label)?));
            }
            encoded.push(encode(label, Component::Host));
        }
        Some((labels.join("."), encoded.join(".")))
    }

    fn serialize(&self) -> String {
        let mut s = String::new();
        if let Some(scheme) = &self.scheme {
            s.push_str(scheme);
            s.push(':');
        }
        if let Some(a) = &self.authority {
            s.push_str("//");
            if let Some(user) = &a.user {
                s.push_str(user);
                if let Some(password) = &a.password {
                    s.push(':');
                    s.push_str(password);
                }
                s.push('@');
            }
            s.push_str(&a.host);
            if let Some(port) = &a.port {
                s.push(':');
                s.push_str(port);
            }
        }
        s.push_str(&self.path);
        if let Some(q) = &self.query {
            s.push('?');
            s.push_str(q);
        }
        if let Some(f) = &self.fragment {
            s.push('#');
            s.push_str(f);
        }
        s
    }

    /// `absoluteString`.
    pub fn as_str(&self) -> &str { &self.serialization }

    /// The scheme as written ("https", "HTTP"…).
    pub fn scheme(&self) -> Option<&str> { self.scheme.as_deref() }

    /// `url.host()`: percent-encoded, without the brackets of an IPv6 literal. `None` without an
    /// authority (`mailto:…`, `otpauth:totp/…`).
    pub fn host(&self) -> Option<&str> { Some(self.authority.as_ref()?.encoded_host.as_str()) }

    /// The user name, decoded (`URLComponents.user`).
    pub fn user(&self) -> Option<String> { removing_percent_encoding(self.authority.as_ref()?.user.as_deref()?) }

    /// The password, decoded (`URLComponents.password`).
    pub fn password(&self) -> Option<String> { removing_percent_encoding(self.authority.as_ref()?.password.as_deref()?) }

    pub fn port(&self) -> Option<&str> { self.authority.as_ref()?.port.as_deref() }

    /// `url.path()`: percent-encoded.
    pub fn path(&self) -> &str { &self.path }

    /// `URLComponents.path`: decoded.
    pub fn decoded_path(&self) -> String { decode_lossy(&self.path) }

    /// The percent-encoded query, without `?`.
    pub fn query(&self) -> Option<&str> { self.query.as_deref() }

    /// The percent-encoded fragment, without `#`.
    pub fn fragment(&self) -> Option<&str> { self.fragment.as_deref() }

    /// `URLComponents.fragment`: decoded.
    pub fn decoded_fragment(&self) -> Option<String> { self.fragment.as_deref().map(decode_lossy) }

    /// `URLComponents.queryItems`: `None` without a query.
    pub fn query_items(&self) -> Option<Vec<QueryItem>> { self.query.as_deref().map(query_items) }
}

/// The items of a percent-encoded query (`a=1&b&c=%20`).
pub fn query_items(query: &str) -> Vec<QueryItem> {
    if query.is_empty() {
        return Vec::new();
    }
    query
        .split('&')
        .map(|item| match item.split_once('=') {
            // A value that doesn't decode to text is missing, as in `URLComponents`.
            Some((name, value)) => QueryItem { name: decode_lossy(name), value: removing_percent_encoding(value) },
            None => QueryItem { name: decode_lossy(item), value: None },
        })
        .collect()
}

impl fmt::Display for Url {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(&self.serialization) }
}

// MARK: Punycode

/// RFC 3492 encoding of one label (without the `xn--` prefix).
pub fn punycode(label: &str) -> Option<String> {
    const BASE: u32 = 36;
    const T_MIN: u32 = 1;
    const T_MAX: u32 = 26;
    const SKEW: u32 = 38;
    const DAMP: u32 = 700;
    const INITIAL_BIAS: u32 = 72;
    const INITIAL_N: u32 = 128;

    fn digit(d: u32) -> char { (if d < 26 { b'a' + d as u8 } else { b'0' + (d - 26) as u8 }) as char }
    fn adapt(mut delta: u32, points: u32, first: bool) -> u32 {
        delta = if first { delta / DAMP } else { delta / 2 };
        delta += delta / points;
        let mut k = 0;
        while delta > ((BASE - T_MIN) * T_MAX) / 2 {
            delta /= BASE - T_MIN;
            k += BASE;
        }
        k + (BASE - T_MIN + 1) * delta / (delta + SKEW)
    }

    let input: Vec<u32> = label.chars().map(u32::from).collect();
    let mut output: String = label.chars().filter(char::is_ascii).collect();
    let basic = output.len() as u32;
    let mut handled = basic;
    if basic > 0 {
        output.push('-');
    }
    let (mut n, mut delta, mut bias) = (INITIAL_N, 0u32, INITIAL_BIAS);
    while (handled as usize) < input.len() {
        let m = input.iter().copied().filter(|&c| c >= n).min()?;
        delta = delta.checked_add((m - n).checked_mul(handled + 1)?)?;
        n = m;
        for &c in &input {
            if c < n {
                delta = delta.checked_add(1)?;
            }
            if c == n {
                let mut q = delta;
                let mut k = BASE;
                loop {
                    let t = if k <= bias { T_MIN } else if k >= bias + T_MAX { T_MAX } else { k - bias };
                    if q < t {
                        break;
                    }
                    output.push(digit(t + (q - t) % (BASE - t)));
                    q = (q - t) / (BASE - t);
                    k += BASE;
                }
                output.push(digit(q));
                bias = adapt(delta, handled + 1, handled == basic);
                delta = 0;
                handled += 1;
            }
        }
        delta += 1;
        n += 1;
    }
    Some(output)
}

#[cfg(test)]
#[path = "url_tests.rs"]
mod tests;
