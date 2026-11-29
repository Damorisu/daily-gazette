use std::fmt;

pub const NS_ATOM: &str = "http://www.w3.org/2005/Atom";
pub const NS_RSS1: &str = "http://purl.org/rss/1.0/";
pub const NS_RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
pub const NS_DC: &str = "http://purl.org/dc/elements/1.1/";
pub const NS_CONTENT: &str = "http://purl.org/rss/1.0/modules/content/";
pub const NS_ARXIV: &str = "http://arxiv.org/schemas/atom";
const NS_XML: &str = "http://www.w3.org/XML/1998/namespace";

#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    pub name: String,
    pub ns: String,
    pub local: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Element(Element),
    Text(String),
}

impl Element {
    fn new(name: String) -> Self {
        let local = match name.split_once(':') {
            Some((_, l)) => l.to_string(),
            None => name.clone(),
        };
        Element {
            name,
            ns: String::new(),
            local,
            attrs: Vec::new(),
            children: Vec::new(),
        }
    }

    pub fn is(&self, ns: &str, local: &str) -> bool {
        self.ns == ns && self.local == local
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|n| match n {
            Node::Element(e) => Some(e),
            Node::Text(_) => None,
        })
    }

    pub fn children_named<'a>(
        &'a self,
        ns: &'a str,
        local: &'a str,
    ) -> impl Iterator<Item = &'a Element> {
        self.elements().filter(move |e| e.is(ns, local))
    }

    pub fn child(&self, ns: &str, local: &str) -> Option<&Element> {
        self.elements().find(|e| e.is(ns, local))
    }

    pub fn text(&self) -> String {
        let mut s = String::new();
        collect_text(self, &mut s);
        s
    }

    pub fn child_text(&self, ns: &str, local: &str) -> Option<String> {
        let t = self.child(ns, local)?.text();
        let t = t.trim();
        (!t.is_empty()).then(|| t.to_string())
    }
}

fn collect_text(e: &Element, out: &mut String) {
    for n in &e.children {
        match n {
            Node::Text(t) => out.push_str(t),
            Node::Element(c) => collect_text(c, out),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Error {
    pub pos: usize,
    pub msg: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "XML 오류(위치 {}): {}", self.pos, self.msg)
    }
}

impl std::error::Error for Error {}

pub fn decode_entities(s: &str) -> String {
    decode_entities_with(s, |_| None)
}

pub fn decode_entities_with(s: &str, extra: impl Fn(&str) -> Option<&'static str>) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.bytes().take(32).position(|b| b == b';');
        let decoded = end.and_then(|e| {
            let name = &rest[1..e];
            let ch = if let Some(num) = name.strip_prefix('#') {
                let cp = match num.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16).ok(),
                    None => num.parse::<u32>().ok(),
                };
                cp.map(|c| char::from_u32(c).unwrap_or('\u{FFFD}').to_string())
            } else {
                match name {
                    "amp" => Some("&".to_string()),
                    "lt" => Some("<".to_string()),
                    "gt" => Some(">".to_string()),
                    "quot" => Some("\"".to_string()),
                    "apos" => Some("'".to_string()),
                    _ => extra(name).map(str::to_string),
                }
            };
            ch.map(|c| (c, e + 1))
        });
        match decoded {
            Some((c, len)) => {
                out.push_str(&c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn parse(input: &str) -> Result<Element, Error> {
    let s = input.strip_prefix('\u{FEFF}').unwrap_or(input);
    Parser { s, i: 0 }.document()
}

struct Parser<'a> {
    s: &'a str,
    i: usize,
}

struct Open {
    el: Element,
    bindings: usize,
}

impl<'a> Parser<'a> {
    fn err(&self, msg: impl Into<String>) -> Error {
        Error {
            pos: self.i,
            msg: msg.into(),
        }
    }

    fn rest(&self) -> &'a str {
        &self.s[self.i..]
    }

    fn skip_past(&mut self, pat: &str) -> Result<(), Error> {
        match self.rest().find(pat) {
            Some(j) => {
                self.i += j + pat.len();
                Ok(())
            }
            None => Err(self.err(format!("'{pat}'를 찾지 못함"))),
        }
    }

    fn skip_ws(&mut self) {
        let n = self.rest().len() - self.rest().trim_start().len();
        self.i += n;
    }

    fn document(mut self) -> Result<Element, Error> {
        let mut bindings: Vec<(String, String)> = vec![("xml".into(), NS_XML.into())];
        let mut stack: Vec<Open> = Vec::new();
        let mut root: Option<Element> = None;

        while self.i < self.s.len() {
            if root.is_some() && stack.is_empty() {
                break;
            }
            let rest = self.rest();
            if !rest.starts_with('<') {
                let end = rest.find('<').unwrap_or(rest.len());
                let raw = &rest[..end];
                self.i += end;
                if let Some(top) = stack.last_mut() {
                    push_text(&mut top.el, decode_entities(raw));
                } else if !raw.trim().is_empty() {
                    return Err(self.err("루트 요소 밖의 텍스트"));
                }
                continue;
            }
            if rest.starts_with("<!--") {
                self.skip_past("-->")?;
            } else if rest.starts_with("<![CDATA[") {
                self.i += 9;
                let end = self
                    .rest()
                    .find("]]>")
                    .ok_or_else(|| self.err("CDATA가 닫히지 않음"))?;
                let text = self.rest()[..end].to_string();
                self.i += end + 3;
                if let Some(top) = stack.last_mut() {
                    push_text(&mut top.el, text);
                }
            } else if rest.starts_with("<?") {
                let end = rest
                    .find("?>")
                    .ok_or_else(|| self.err("처리 명령이 닫히지 않음"))?;
                let pi = &rest[2..end];
                if let Some(decl) = pi.strip_prefix("xml") {
                    check_encoding(decl).map_err(|m| self.err(m))?;
                }
                self.i += end + 2;
            } else if rest.starts_with("<!") {
                self.skip_doctype()?;
            } else if rest.starts_with("</") {
                self.i += 2;
                let name = self.name()?;
                self.skip_ws();
                if !self.rest().starts_with('>') {
                    return Err(self.err("닫는 태그에 '>'가 필요함"));
                }
                self.i += 1;
                if let Some(pos) = stack.iter().rposition(|o| o.el.name == name) {
                    while stack.len() > pos {
                        let done = stack.pop().expect("스택 길이 확인함");
                        bindings.truncate(bindings.len() - done.bindings);
                        attach(&mut stack, &mut root, done.el);
                    }
                }
            } else {
                if stack.len() >= 128 {
                    return Err(self.err("중첩이 너무 깊음"));
                }
                self.i += 1;
                let (mut el, self_closing) = self.start_tag()?;
                let before = bindings.len();
                for (k, v) in &el.attrs {
                    if k == "xmlns" {
                        bindings.push((String::new(), v.clone()));
                    } else if let Some(p) = k.strip_prefix("xmlns:") {
                        bindings.push((p.to_string(), v.clone()));
                    }
                }
                let prefix = el.name.split_once(':').map_or("", |(p, _)| p);
                el.ns = bindings
                    .iter()
                    .rev()
                    .find(|(p, _)| p == prefix)
                    .map(|(_, u)| u.clone())
                    .unwrap_or_default();
                let added = bindings.len() - before;
                if self_closing {
                    bindings.truncate(before);
                    attach(&mut stack, &mut root, el);
                } else {
                    stack.push(Open {
                        el,
                        bindings: added,
                    });
                }
            }
        }
        while let Some(done) = stack.pop() {
            attach(&mut stack, &mut root, done.el);
        }
        root.ok_or_else(|| self.err("루트 요소가 없음"))
    }

    fn skip_doctype(&mut self) -> Result<(), Error> {
        let mut depth = 0i32;
        for (j, c) in self.rest().char_indices() {
            match c {
                '[' => depth += 1,
                ']' => depth -= 1,
                '>' if depth <= 0 => {
                    self.i += j + 1;
                    return Ok(());
                }
                _ => {}
            }
        }
        Err(self.err("DOCTYPE이 닫히지 않음"))
    }

    fn name(&mut self) -> Result<String, Error> {
        let rest = self.rest();
        let end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '>' | '/' | '=' | '<'))
            .unwrap_or(rest.len());
        if end == 0 {
            return Err(self.err("이름이 필요함"));
        }
        let name = rest[..end].to_string();
        self.i += end;
        Ok(name)
    }

    fn start_tag(&mut self) -> Result<(Element, bool), Error> {
        let mut el = Element::new(self.name()?);
        loop {
            self.skip_ws();
            let rest = self.rest();
            if rest.starts_with("/>") {
                self.i += 2;
                return Ok((el, true));
            }
            if rest.starts_with('>') {
                self.i += 1;
                return Ok((el, false));
            }
            if rest.is_empty() || rest.starts_with('<') {
                return Err(self.err("시작 태그가 닫히지 않음"));
            }
            let key = self.name()?;
            self.skip_ws();
            if !self.rest().starts_with('=') {
                el.attrs.push((key, String::new()));
                continue;
            }
            self.i += 1;
            self.skip_ws();
            let q = self
                .rest()
                .chars()
                .next()
                .ok_or_else(|| self.err("속성 값이 필요함"))?;
            let value = if q == '"' || q == '\'' {
                self.i += 1;
                let end = self
                    .rest()
                    .find(q)
                    .ok_or_else(|| self.err("속성 값이 닫히지 않음"))?;
                let v = decode_entities(&self.rest()[..end]);
                self.i += end + 1;
                v
            } else {
                let rest = self.rest();
                let end = rest
                    .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
                    .unwrap_or(rest.len());
                let v = decode_entities(&rest[..end]);
                self.i += end;
                v
            };
            el.attrs.push((key, value));
        }
    }
}

fn check_encoding(decl: &str) -> Result<(), String> {
    let Some(pos) = decl.find("encoding") else {
        return Ok(());
    };
    let after = decl[pos + 8..]
        .trim_start()
        .strip_prefix('=')
        .unwrap_or("")
        .trim_start();
    let Some(q) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else {
        return Ok(());
    };
    let value = after[1..].split(q).next().unwrap_or("");
    if value.eq_ignore_ascii_case("utf-8") || value.eq_ignore_ascii_case("utf8") {
        Ok(())
    } else {
        Err(format!("지원하지 않는 인코딩: {value}"))
    }
}

fn push_text(el: &mut Element, text: String) {
    if text.is_empty() {
        return;
    }
    if let Some(Node::Text(last)) = el.children.last_mut() {
        last.push_str(&text);
    } else {
        el.children.push(Node::Text(text));
    }
}

fn attach(stack: &mut [Open], root: &mut Option<Element>, el: Element) {
    match stack.last_mut() {
        Some(parent) => parent.el.children.push(Node::Element(el)),
        None => {
            if root.is_none() {
                *root = Some(el);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_elements_attrs_and_text() {
        let doc = parse(
            r#"<?xml version="1.0" encoding="UTF-8"?>
            <!-- 주석 -->
            <root a="1" b='x &amp; y'><item>안녕 &lt;b&gt; &#xAC00;&#44032;</item><empty/></root>"#,
        )
        .unwrap();
        assert_eq!(doc.name, "root");
        assert_eq!(doc.attr("b"), Some("x & y"));
        assert_eq!(doc.child_text("", "item").as_deref(), Some("안녕 <b> 가가"));
        assert!(doc.child("", "empty").is_some());
    }

    #[test]
    fn resolves_namespaces() {
        let doc = parse(
            r#"<feed xmlns="http://www.w3.org/2005/Atom" xmlns:dc="http://purl.org/dc/elements/1.1/">
                 <entry><title>T</title><dc:creator>A</dc:creator><x:y xmlns:x="urn:x">z</x:y></entry>
                 <other:thing>no binding</other:thing>
               </feed>"#,
        )
        .unwrap();
        assert!(doc.is(NS_ATOM, "feed"));
        let entry = doc.child(NS_ATOM, "entry").unwrap();
        assert_eq!(entry.child_text(NS_ATOM, "title").as_deref(), Some("T"));
        assert_eq!(entry.child_text(NS_DC, "creator").as_deref(), Some("A"));
        assert_eq!(entry.child_text("urn:x", "y").as_deref(), Some("z"));
        assert!(doc.child("", "thing").is_some());
    }

    #[test]
    fn keeps_cdata_raw() {
        let doc = parse("<a><![CDATA[<p>x &amp; y</p>]]> tail</a>").unwrap();
        assert_eq!(doc.text(), "<p>x &amp; y</p> tail");
    }

    #[test]
    fn recovers_from_mismatched_tags() {
        let doc = parse("<a><b><c>text</b><d/></a></z>").unwrap();
        let b = doc.child("", "b").unwrap();
        assert_eq!(b.child_text("", "c").as_deref(), Some("text"));
        assert!(doc.child("", "d").is_some());
        let unclosed = parse("<a><b>open").unwrap();
        assert_eq!(unclosed.text(), "open");
    }

    #[test]
    fn skips_doctype_with_internal_subset() {
        let doc = parse("<!DOCTYPE rss [<!ENTITY x \"y\">]><rss><c>1</c></rss>").unwrap();
        assert_eq!(doc.child_text("", "c").as_deref(), Some("1"));
    }

    #[test]
    fn rejects_other_encodings_and_garbage() {
        assert!(parse("<?xml version='1.0' encoding='EUC-KR'?><a/>").is_err());
        assert!(parse("just text").is_err());
        assert!(parse("").is_err());
    }

    #[test]
    fn rejects_deep_nesting() {
        assert!(parse(&("<a>".repeat(129) + &"</a>".repeat(129))).is_err());
    }

    #[test]
    fn leaves_unknown_entities() {
        assert_eq!(
            decode_entities("a &nbsp; &bogus b & c &#xZZ;"),
            "a &nbsp; &bogus b & c &#xZZ;"
        );
        assert_eq!(decode_entities("&#128512;&#x1F600;"), "😀😀");
    }
}
