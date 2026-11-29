const TRACKING: [&str; 9] = [
    "fbclid", "gclid", "dclid", "mc_cid", "mc_eid", "ref_src", "igshid", "yclid", "_hsenc",
];

struct Parts<'a> {
    scheme: String,
    host: String,
    port: Option<&'a str>,
    path: &'a str,
    query: Vec<&'a str>,
}

fn split(url: &str) -> Option<Parts<'_>> {
    let url = url.trim();
    let (scheme, rest) = url.split_once("://")?;
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    {
        return None;
    }
    let rest = rest.split('#').next().unwrap_or("");
    let auth_end = rest.find(['/', '?']).unwrap_or(rest.len());
    let authority = &rest[..auth_end];
    let after = &rest[auth_end..];
    let hostport = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let (host, port) = if hostport.starts_with('[') {
        let end = hostport.find(']')? + 1;
        let suffix = &hostport[end..];
        let port = if suffix.is_empty() {
            None
        } else {
            Some(suffix.strip_prefix(':')?)
        };
        (&hostport[..end], port)
    } else {
        match hostport.rsplit_once(':') {
            Some((h, p)) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) => (h, Some(p)),
            _ => (hostport, None),
        }
    };
    if host.is_empty() {
        return None;
    }
    let (path, query) = match after.split_once('?') {
        Some((p, q)) => (p, q),
        None => (after, ""),
    };
    let scheme = scheme.to_ascii_lowercase();
    let port = port.filter(|p| !matches!((scheme.as_str(), *p), ("http", "80") | ("https", "443")));
    let query = query
        .split('&')
        .filter(|kv| {
            let key = kv.split('=').next().unwrap_or("").to_ascii_lowercase();
            !kv.is_empty() && !key.starts_with("utm_") && !TRACKING.contains(&key.as_str())
        })
        .collect();
    Some(Parts {
        scheme,
        host: host.to_ascii_lowercase(),
        port,
        path,
        query,
    })
}

pub fn normalize(url: &str) -> String {
    let Some(p) = split(url) else {
        return url.trim().to_string();
    };
    let mut s = format!("{}://{}", p.scheme, p.host);
    if let Some(port) = p.port {
        s.push(':');
        s.push_str(port);
    }
    s.push_str(if p.path.is_empty() { "/" } else { p.path });
    if !p.query.is_empty() {
        s.push('?');
        s.push_str(&p.query.join("&"));
    }
    s
}

pub fn key(url: &str) -> String {
    let Some(p) = split(url) else {
        return url.trim().to_string();
    };
    let host = p.host.strip_prefix("www.").unwrap_or(&p.host);
    let mut s = host.to_string();
    if let Some(port) = p.port {
        s.push(':');
        s.push_str(port);
    }
    s.push_str(if p.path.is_empty() { "/" } else { p.path });
    if !p.query.is_empty() {
        s.push('?');
        s.push_str(&p.query.join("&"));
    }
    s
}

pub fn host(url: &str) -> Option<String> {
    let p = split(url)?;
    Some(p.host.strip_prefix("www.").unwrap_or(&p.host).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_tracking_and_fragment() {
        assert_eq!(
            normalize("HTTPS://News.Hada.io/topic?id=38062&utm_source=geeknews&utm_medium=rss#c1"),
            "https://news.hada.io/topic?id=38062"
        );
        assert_eq!(normalize("http://example.com:80"), "http://example.com/");
        assert_eq!(
            normalize("https://example.com:8443/a?fbclid=x"),
            "https://example.com:8443/a"
        );
        assert_eq!(normalize("not a url"), "not a url");
    }

    #[test]
    fn preserves_ipv6_authorities() {
        assert_eq!(normalize("http://[::80]/a"), "http://[::80]/a");
        assert_eq!(normalize("http://[::1]:80/a"), "http://[::1]/a");
        assert_eq!(host("https://[::1]:8443/"), Some("[::1]".into()));
    }

    #[test]
    fn key_ignores_scheme_and_www() {
        assert_eq!(
            key("http://www.example.com/a?b=1"),
            key("https://example.com/a?b=1&utm_campaign=x")
        );
        assert_ne!(key("https://example.com/a"), key("https://example.com/a/"));
        assert_eq!(
            host("https://user:pw@www.Example.com:8080/x"),
            Some("example.com".into())
        );
    }
}
