use super::feed;
use crate::html::truncate_chars;
use crate::item::{Item, Kind};

const MARKERS: [&str; 6] = [
    "arxiv.org/abs/",
    "arxiv.org/pdf/",
    "arxiv.org/html/",
    "huggingface.co/papers/",
    "oai:arxiv.org:",
    "arxiv:",
];

pub fn parse_id(s: &str) -> Option<String> {
    parse_new(s).or_else(|| parse_old(s))
}

fn digits_at(b: &[u8], from: usize) -> usize {
    b[from.min(b.len())..]
        .iter()
        .take_while(|c| c.is_ascii_digit())
        .count()
}

fn valid_month(yymm: &[u8]) -> bool {
    let mm = (yymm[2] - b'0') * 10 + (yymm[3] - b'0');
    (1..=12).contains(&mm)
}

fn parse_new(s: &str) -> Option<String> {
    let b = s.as_bytes();
    if digits_at(b, 0) != 4 || b.get(4) != Some(&b'.') || !valid_month(&b[..4]) {
        return None;
    }
    let n = digits_at(b, 5);
    let yymm: u32 = s[..4].parse().ok()?;
    let want = if yymm >= 1501 { 5 } else { 4 };
    (n == want).then(|| s[..5 + n].to_string())
}

fn parse_old(s: &str) -> Option<String> {
    let slash = s.find('/')?;
    let archive = &s[..slash];
    let (name, class) = match archive.split_once('.') {
        Some((n, c)) => (n, Some(c)),
        None => (archive, None),
    };
    let name_ok =
        (2..=12).contains(&name.len()) && name.bytes().all(|c| c.is_ascii_lowercase() || c == b'-');
    let class_ok = class.is_none_or(|c| c.len() == 2 && c.bytes().all(|x| x.is_ascii_uppercase()));
    let b = s.as_bytes();
    if !name_ok
        || !class_ok
        || digits_at(b, slash + 1) != 7
        || !valid_month(&b[slash + 1..slash + 5])
    {
        return None;
    }
    Some(s[..slash + 8].to_string())
}

pub fn find_id(s: &str) -> Option<String> {
    let lower = s.to_ascii_lowercase();
    for m in MARKERS {
        let mut from = 0;
        while let Some(i) = lower[from..].find(m) {
            let start = from + i + m.len();
            if let Some(id) = parse_id(&s[start..]) {
                return Some(id);
            }
            from = start;
        }
    }
    None
}

pub fn abs_url(id: &str) -> String {
    format!("https://arxiv.org/abs/{id}")
}

pub fn pdf_url(id: &str) -> String {
    format!("https://arxiv.org/pdf/{id}")
}

pub fn parse(body: &str, now: i64) -> Result<Vec<Item>, String> {
    let mut out = Vec::new();
    for e in feed::parse(body)? {
        if e.announce_type
            .as_deref()
            .is_some_and(|t| t.starts_with("replace"))
        {
            continue;
        }
        let Some(id) = find_id(&e.id).or_else(|| find_id(&e.link)) else {
            continue;
        };
        let text = match e.summary.find("Abstract:") {
            Some(i) => e.summary[i + 9..].trim().to_string(),
            None => e.summary.trim().to_string(),
        };
        let mut it = Item::new(
            format!("arxiv:{id}"),
            Kind::Paper,
            e.title,
            abs_url(&id),
            "arxiv",
            now,
        );
        it.text = truncate_chars(&text, super::TEXT_MAX);
        it.authors = e
            .authors
            .iter()
            .flat_map(|a| a.split(", "))
            .map(|a| a.trim().to_string())
            .filter(|a| !a.is_empty())
            .collect();
        it.published = e.published.unwrap_or(now);
        it.categories = e.categories;
        it.add_link("arXiv", &abs_url(&id));
        it.add_link("PDF", &pdf_url(&id));
        it.arxiv_id = Some(id);
        out.push(it);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ids() {
        assert_eq!(parse_id("2611.33885v1"), Some("2611.33885".into()));
        assert_eq!(parse_id("0704.0001"), Some("0704.0001".into()));
        assert_eq!(parse_id("cs/0601001v2"), Some("cs/0601001".into()));
        assert_eq!(parse_id("math.GT/0309136"), Some("math.GT/0309136".into()));
        assert_eq!(parse_id("hep-th/9901001"), Some("hep-th/9901001".into()));
        for bad in [
            "2613.12345",
            "2611.1234",
            "1401.12345",
            "26111.12345",
            "CS/0601001",
            "cs/060100",
            "abc",
        ] {
            assert_eq!(parse_id(bad), None, "{bad}");
        }
    }

    #[test]
    fn finds_ids_after_markers_only() {
        assert_eq!(
            find_id("https://arxiv.org/pdf/2611.33885v2.pdf"),
            Some("2611.33885".into())
        );
        assert_eq!(
            find_id("oai:arXiv.org:2611.33885v1"),
            Some("2611.33885".into())
        );
        assert_eq!(
            find_id("see arXiv:cs/0601001 for details"),
            Some("cs/0601001".into())
        );
        assert_eq!(
            find_id("https://huggingface.co/papers/2611.00042"),
            Some("2611.00042".into())
        );
        assert_eq!(find_id("https://example.com/2611.33885"), None);
        assert_eq!(
            find_id("arxiv: nothing, then arxiv.org/abs/2611.00001"),
            Some("2611.00001".into())
        );
    }
}
