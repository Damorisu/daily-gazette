use crate::xml::decode_entities_with;

const SKIP_CONTENT: [&str; 6] = ["script", "style", "noscript", "template", "svg", "head"];
const BLOCK: [&str; 24] = [
    "p",
    "br",
    "div",
    "li",
    "ul",
    "ol",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "tr",
    "table",
    "blockquote",
    "pre",
    "section",
    "article",
    "header",
    "footer",
    "figure",
    "figcaption",
    "hr",
    "dd",
];

fn html_entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "nbsp" => " ",
        "hellip" => "…",
        "mdash" => "—",
        "ndash" => "–",
        "lsquo" => "‘",
        "rsquo" => "’",
        "ldquo" => "“",
        "rdquo" => "”",
        "laquo" => "«",
        "raquo" => "»",
        "middot" => "·",
        "bull" => "•",
        "copy" => "©",
        "reg" => "®",
        "trade" => "™",
        "times" => "×",
        "divide" => "÷",
        "rarr" => "→",
        "larr" => "←",
        "deg" => "°",
        "plusmn" => "±",
        "eacute" => "é",
        "uuml" => "ü",
        "ouml" => "ö",
        "auml" => "ä",
        "szlig" => "ß",
        "euro" => "€",
        "pound" => "£",
        "yen" => "¥",
        "shy" => "",
        "zwj" | "zwnj" => "",
        _ => return None,
    })
}

pub fn decode(s: &str) -> String {
    decode_entities_with(s, html_entity)
}

pub fn to_text(html: &str) -> String {
    let mut raw = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(lt) = rest.find('<') {
        raw.push_str(&decode(&rest[..lt]));
        rest = &rest[lt..];
        if let Some(after) = rest.strip_prefix("<!--") {
            rest = after.find("-->").map_or("", |j| &after[j + 3..]);
            continue;
        }
        let Some(gt) = tag_end(rest) else {
            raw.push('<');
            rest = &rest[1..];
            continue;
        };
        let tag = &rest[1..gt];
        rest = &rest[gt + 1..];
        let closing = tag.starts_with('/');
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();
        if name.is_empty() {
            raw.push_str(&decode(&format!("<{tag}>")));
            continue;
        }
        if !closing && SKIP_CONTENT.contains(&name.as_str()) && !tag.ends_with('/') {
            rest = skip_element(rest, &name);
            continue;
        }
        if name == "br" {
            raw.push('\n');
        } else if BLOCK.contains(&name.as_str()) {
            let paragraph = matches!(
                name.as_str(),
                "p" | "div" | "blockquote" | "pre" | "table" | "ul" | "ol"
            ) || (name.len() == 2 && name.starts_with('h'));
            ensure_newlines(&mut raw, if paragraph { 2 } else { 1 });
        } else if name == "td" || name == "th" {
            raw.push(' ');
        }
    }
    raw.push_str(&decode(rest));
    tidy(&raw)
}

fn ensure_newlines(raw: &mut String, n: usize) {
    let have = raw
        .chars()
        .rev()
        .filter(|c| *c != ' ' && *c != '\t')
        .take_while(|c| *c == '\n')
        .count();
    for _ in have..n {
        raw.push('\n');
    }
}

fn tag_end(s: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    for (i, c) in s.char_indices().skip(1) {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == '>' => return Some(i),
            None if c == '<' => return None,
            None => {}
        }
    }
    None
}

fn skip_element<'a>(s: &'a str, name: &str) -> &'a str {
    let lower = s.to_ascii_lowercase();
    let close = format!("</{name}");
    match lower.find(&close) {
        Some(j) => match s[j..].find('>') {
            Some(k) => &s[j + k + 1..],
            None => "",
        },
        None => "",
    }
}

fn tidy(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut blank = 0;
    for line in s.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        if words.is_empty() {
            blank += 1;
            continue;
        }
        if !out.is_empty() {
            out.push_str(if blank > 0 { "\n\n" } else { "\n" });
        }
        blank = 0;
        out.push_str(&words.join(" "));
    }
    out
}

pub fn truncate_chars(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", s[..i].trim_end()),
        None => s.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_tags_and_keeps_paragraphs() {
        let html = "<div><p>첫 문단 <b>굵게</b>&nbsp;끝.</p><p>둘째&hellip;</p><ul><li>하나</li><li>둘</li></ul></div>";
        assert_eq!(to_text(html), "첫 문단 굵게 끝.\n\n둘째…\n\n하나\n둘");
    }

    #[test]
    fn drops_script_style_and_comments() {
        let html = "a<script>var x = '<p>';</script>b<!-- c -->d<STYLE>p{}</STYLE>e";
        assert_eq!(to_text(html), "abde");
    }

    #[test]
    fn handles_quotes_and_stray_brackets() {
        assert_eq!(
            to_text(r#"<a href="x>y" title='>'>링크</a> 1 < 2 &amp; 3 > 2"#),
            "링크 1 < 2 & 3 > 2"
        );
        assert_eq!(to_text("a <br/>b<br>c"), "a\nb\nc");
    }

    #[test]
    fn truncates_on_char_boundary() {
        assert_eq!(truncate_chars("가나다라", 2), "가나…");
        assert_eq!(truncate_chars("가나", 2), "가나");
    }
}
