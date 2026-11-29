use crate::html;
use crate::time;
use crate::xml::{self, Element, NS_ARXIV, NS_ATOM, NS_CONTENT, NS_DC, NS_RDF, NS_RSS1};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Entry {
    pub title: String,
    pub link: String,
    pub id: String,
    pub published: Option<i64>,
    pub summary: String,
    pub content: String,
    pub authors: Vec<String>,
    pub categories: Vec<String>,
    pub announce_type: Option<String>,
}

pub fn parse(body: &str) -> Result<Vec<Entry>, String> {
    let root = xml::parse(body).map_err(|e| e.to_string())?;
    if root.is(NS_ATOM, "feed") {
        Ok(root
            .children_named(NS_ATOM, "entry")
            .map(atom_entry)
            .collect())
    } else if root.local == "rss" {
        let channel = root.child("", "channel").ok_or("RSS에 channel이 없음")?;
        Ok(channel
            .children_named("", "item")
            .map(|e| rss_item(e, ""))
            .collect())
    } else if root.is(NS_RDF, "RDF") {
        Ok(root
            .children_named(NS_RSS1, "item")
            .map(|e| rss_item(e, NS_RSS1))
            .collect())
    } else {
        Err(format!("피드가 아님: <{}>", root.name))
    }
}

fn rss_item(e: &Element, ns: &str) -> Entry {
    let guid = e.child(ns, "guid");
    let guid_text = guid
        .map(|g| g.text().trim().to_string())
        .unwrap_or_default();
    let guid_is_link = guid.is_some_and(|g| g.attr("isPermaLink") != Some("false"))
        && guid_text.starts_with("http");
    let link = e
        .child_text(ns, "link")
        .or_else(|| e.attr("rdf:about").map(str::to_string))
        .or_else(|| guid_is_link.then(|| guid_text.clone()))
        .unwrap_or_default();
    let published = e
        .child_text(ns, "pubDate")
        .or_else(|| e.child_text(NS_DC, "date"))
        .and_then(|d| time::parse_any(&d));
    let mut authors: Vec<String> = e
        .children_named(NS_DC, "creator")
        .chain(e.children_named(ns, "author"))
        .map(|a| html::to_text(&a.text()))
        .filter(|a| !a.is_empty())
        .collect();
    authors.dedup();
    Entry {
        title: e
            .child_text(ns, "title")
            .map(|t| html::to_text(&t))
            .unwrap_or_default(),
        id: if guid_text.is_empty() {
            link.clone()
        } else {
            guid_text
        },
        link,
        published,
        summary: e
            .child_text(ns, "description")
            .map(|d| html::to_text(&d))
            .unwrap_or_default(),
        content: e
            .child_text(NS_CONTENT, "encoded")
            .map(|c| html::to_text(&c))
            .unwrap_or_default(),
        authors,
        categories: e
            .children_named(ns, "category")
            .chain(e.children_named(NS_DC, "subject"))
            .map(|c| c.text().trim().to_string())
            .filter(|c| !c.is_empty())
            .collect(),
        announce_type: e.child_text(NS_ARXIV, "announce_type"),
    }
}

fn atom_text(e: &Element) -> String {
    match e.attr("type") {
        Some("html") | Some("xhtml") | Some("text/html") => html::to_text(&e.text()),
        _ => html::decode(e.text().trim()),
    }
}

fn atom_entry(e: &Element) -> Entry {
    let link = e
        .children_named(NS_ATOM, "link")
        .filter(|l| matches!(l.attr("rel"), None | Some("alternate")))
        .max_by_key(|l| l.attr("type").is_some_and(|t| t.contains("html")))
        .and_then(|l| l.attr("href"))
        .unwrap_or_default()
        .to_string();
    let published = e
        .child_text(NS_ATOM, "published")
        .or_else(|| e.child_text(NS_ATOM, "updated"))
        .and_then(|d| time::parse_any(&d));
    Entry {
        title: e.child(NS_ATOM, "title").map(atom_text).unwrap_or_default(),
        id: e.child_text(NS_ATOM, "id").unwrap_or_else(|| link.clone()),
        link,
        published,
        summary: e
            .child(NS_ATOM, "summary")
            .map(atom_text)
            .unwrap_or_default(),
        content: e
            .child(NS_ATOM, "content")
            .map(atom_text)
            .unwrap_or_default(),
        authors: e
            .children_named(NS_ATOM, "author")
            .filter_map(|a| a.child_text(NS_ATOM, "name"))
            .collect(),
        categories: e
            .children_named(NS_ATOM, "category")
            .filter_map(|c| c.attr("term").map(str::to_string))
            .collect(),
        announce_type: e.child_text(NS_ARXIV, "announce_type"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_rss2() {
        let body = r#"<rss version="2.0" xmlns:dc="http://purl.org/dc/elements/1.1/"
              xmlns:content="http://purl.org/rss/1.0/modules/content/"><channel>
            <item><title>A &amp;amp; B</title><link>https://e.com/a</link>
              <guid isPermaLink="false">id-1</guid><pubDate>Fri, 27 Nov 2026 00:00:00 GMT</pubDate>
              <description>&lt;p&gt;요약&lt;/p&gt;</description>
              <content:encoded><![CDATA[<p>본문</p>]]></content:encoded>
              <dc:creator>Kim</dc:creator><category>ai</category></item>
            <item><title>No link</title><guid>https://e.com/b</guid></item>
            </channel></rss>"#;
        let es = parse(body).unwrap();
        assert_eq!(es.len(), 2);
        assert_eq!(es[0].title, "A & B");
        assert_eq!(es[0].id, "id-1");
        assert_eq!(es[0].summary, "요약");
        assert_eq!(es[0].content, "본문");
        assert_eq!(es[0].authors, vec!["Kim"]);
        assert_eq!(es[0].categories, vec!["ai"]);
        assert_eq!(es[0].published, time::parse_rfc3339("2026-11-27T00:00:00Z"));
        assert_eq!(es[1].link, "https://e.com/b");
    }

    #[test]
    fn reads_atom() {
        let body = r#"<feed xmlns="http://www.w3.org/2005/Atom"><entry>
            <title type="html">&lt;b&gt;굵은&lt;/b&gt; 제목</title>
            <link rel="self" href="https://e.com/self"/><link rel="alternate" type="text/html" href="https://e.com/1"/>
            <id>tag:1</id><updated>2026-11-29T23:12:15+09:00</updated>
            <content type="html"><![CDATA[<p>내용</p>]]></content>
            <author><name>gn</name></author><category term="tech"/></entry></feed>"#;
        let es = parse(body).unwrap();
        assert_eq!(es[0].title, "굵은 제목");
        assert_eq!(es[0].link, "https://e.com/1");
        assert_eq!(es[0].content, "내용");
        assert_eq!(es[0].authors, vec!["gn"]);
        assert_eq!(es[0].categories, vec!["tech"]);
        assert_eq!(es[0].published, time::parse_rfc3339("2026-11-29T14:12:15Z"));
    }

    #[test]
    fn atom_text_titles_decode_double_escaped_entities() {
        let body = r#"<feed xmlns="http://www.w3.org/2005/Atom"><entry>
            <title><![CDATA[Editor &amp; Diff]]></title><link href="https://e.com/2"/><id>2</id></entry></feed>"#;
        assert_eq!(parse(body).unwrap()[0].title, "Editor & Diff");
    }

    #[test]
    fn reads_rss1() {
        let body = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns="http://purl.org/rss/1.0/">
            <channel rdf:about="x"><title>c</title></channel>
            <item rdf:about="https://e.com/r"><title>R</title></item></rdf:RDF>"#;
        let es = parse(body).unwrap();
        assert_eq!(es.len(), 1);
        assert_eq!(es[0].link, "https://e.com/r");
    }

    #[test]
    fn rejects_non_feeds() {
        assert!(parse("<html><body/></html>").is_err());
        assert!(parse("{\"json\": true}").is_err());
    }
}
