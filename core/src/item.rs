use crate::json::{Obj, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Paper,
    Model,
    Space,
    News,
    Post,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Paper => "paper",
            Kind::Model => "model",
            Kind::Space => "space",
            Kind::News => "news",
            Kind::Post => "post",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        Some(match s {
            "paper" => Kind::Paper,
            "model" => Kind::Model,
            "space" => Kind::Space,
            "news" => Kind::News,
            "post" => Kind::Post,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub url: String,
    pub authors: Vec<String>,
    pub text: String,
    pub published: i64,
    pub first_seen: i64,
    pub last_seen: i64,
    pub sources: Vec<String>,
    pub signals: Vec<(String, f64)>,
    pub arxiv_id: Option<String>,
    pub categories: Vec<String>,
    pub links: Vec<Link>,
}

fn source_rank(source: &str) -> u8 {
    match source {
        "arxiv" => 0,
        "hf-papers" | "hf-models" | "hf-spaces" => 1,
        "hn" => 3,
        _ => 2,
    }
}

impl Item {
    pub fn new(id: String, kind: Kind, title: String, url: String, source: &str, now: i64) -> Item {
        Item {
            id,
            kind,
            title,
            url,
            authors: Vec::new(),
            text: String::new(),
            published: now,
            first_seen: now,
            last_seen: now,
            sources: vec![source.to_string()],
            signals: Vec::new(),
            arxiv_id: None,
            categories: Vec::new(),
            links: Vec::new(),
        }
    }

    pub fn primary_source(&self) -> &str {
        self.sources.first().map_or("", String::as_str)
    }

    pub fn signal(&self, key: &str) -> Option<f64> {
        self.signals.iter().find(|(k, _)| k == key).map(|(_, v)| *v)
    }

    pub fn set_signal(&mut self, key: &str, value: f64) {
        match self.signals.binary_search_by(|(k, _)| k.as_str().cmp(key)) {
            Ok(i) => self.signals[i].1 = value,
            Err(i) => self.signals.insert(i, (key.to_string(), value)),
        }
    }

    pub fn add_link(&mut self, label: &str, url: &str) {
        if !url.is_empty() && !self.links.iter().any(|l| l.url == url) {
            self.links.push(Link {
                label: label.to_string(),
                url: url.to_string(),
            });
        }
    }

    pub fn merge(&mut self, other: Item) {
        debug_assert_eq!(self.id, other.id);
        let other_first = other.primary_source().to_string();
        let take_meta = other_first == self.primary_source()
            || source_rank(&other_first) < source_rank(self.primary_source());
        if take_meta {
            self.title = other.title;
            self.url = other.url;
            if !other.authors.is_empty() {
                self.authors = other.authors;
            }
            if !other.text.is_empty() {
                self.text = other.text;
            }
            self.sources.retain(|s| *s != other_first);
            self.sources.insert(0, other_first);
        } else {
            if self.authors.is_empty() {
                self.authors = other.authors;
            }
            let longer_from_same_source =
                self.text.len() < other.text.len() && self.primary_source() == other_first;
            if longer_from_same_source || self.text.is_empty() {
                self.text = other.text;
            }
        }
        for s in other.sources {
            if !self.sources.contains(&s) {
                self.sources.push(s);
            }
        }
        for (k, v) in other.signals {
            self.set_signal(&k, v);
        }
        if other.kind == Kind::Paper {
            self.kind = Kind::Paper;
        }
        if self.arxiv_id.is_none() {
            self.arxiv_id = other.arxiv_id;
        }
        self.published = self.published.min(other.published);
        self.first_seen = self.first_seen.min(other.first_seen);
        self.last_seen = self.last_seen.max(other.last_seen);
        for c in other.categories {
            if !self.categories.contains(&c) {
                self.categories.push(c);
            }
        }
        for l in other.links {
            self.add_link(&l.label, &l.url);
        }
    }

    pub fn to_json(&self) -> Value {
        Obj::new()
            .put("id", &self.id)
            .put("kind", self.kind.as_str())
            .put("title", &self.title)
            .put("url", &self.url)
            .put("authors", self.authors.as_slice())
            .put("text", &self.text)
            .put("published", self.published)
            .put("first_seen", self.first_seen)
            .put("last_seen", self.last_seen)
            .put("sources", self.sources.as_slice())
            .put(
                "signals",
                Value::Obj(
                    self.signals
                        .iter()
                        .map(|(k, v)| (k.clone(), Value::Num(*v)))
                        .collect(),
                ),
            )
            .put("arxiv_id", self.arxiv_id.as_ref())
            .put("categories", self.categories.as_slice())
            .put(
                "links",
                Value::Arr(
                    self.links
                        .iter()
                        .map(|l| Obj::new().put("label", &l.label).put("url", &l.url).build())
                        .collect(),
                ),
            )
            .build()
    }

    pub fn from_json(v: &Value) -> Option<Item> {
        let first_seen = v.i64_at("first_seen")?;
        let mut signals: Vec<(String, f64)> = match v.get("signals") {
            Some(Value::Obj(m)) => m
                .iter()
                .filter_map(|(k, x)| Some((k.clone(), x.as_f64()?)))
                .collect(),
            _ => Vec::new(),
        };
        signals.sort_by(|a, b| a.0.cmp(&b.0));
        let links = v
            .array_at("links")
            .unwrap_or_default()
            .iter()
            .filter_map(|l| {
                Some(Link {
                    label: l.str_at("label")?.to_string(),
                    url: l.str_at("url")?.to_string(),
                })
            })
            .collect();
        Some(Item {
            id: v.str_at("id")?.to_string(),
            kind: Kind::parse(v.str_at("kind")?)?,
            title: v.str_at("title")?.to_string(),
            url: v.str_at("url")?.to_string(),
            authors: v.strings_at("authors"),
            text: v.str_at("text").unwrap_or("").to_string(),
            published: v.i64_at("published")?,
            first_seen,
            last_seen: v.i64_at("last_seen").unwrap_or(first_seen),
            sources: v.strings_at("sources"),
            signals,
            arxiv_id: v.str_at("arxiv_id").map(str::to_string),
            categories: v.strings_at("categories"),
            links,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    fn sample(source: &str, title: &str) -> Item {
        let mut it = Item::new(
            "arxiv:2611.00001".into(),
            Kind::News,
            title.into(),
            "https://x".into(),
            source,
            100,
        );
        it.arxiv_id = Some("2611.00001".into());
        it
    }

    #[test]
    fn json_round_trip() {
        let mut it = sample("arxiv", "제목 \"따옴표\"");
        it.kind = Kind::Paper;
        it.authors = vec!["A".into(), "B".into()];
        it.set_signal("hf.upvotes", 4.0);
        it.set_signal("hn.points", 120.0);
        it.add_link("PDF", "https://arxiv.org/pdf/2611.00001");
        let text = json::to_string(&it.to_json());
        let back = Item::from_json(&json::parse(&text).unwrap()).unwrap();
        assert_eq!(back, it);
    }

    #[test]
    fn refreshes_metadata_from_primary_source() {
        let mut old = sample("arxiv", "Old title");
        old.text = "Long outdated abstract".into();
        let mut updated = sample("arxiv", "Corrected title");
        updated.text = "New abstract".into();
        old.merge(updated);
        assert_eq!(old.title, "Corrected title");
        assert_eq!(old.text, "New abstract");
        assert_eq!(old.sources, ["arxiv"]);
    }

    #[test]
    fn merge_prefers_trusted_metadata_and_keeps_signals() {
        let mut hn = sample("hn", "Show HN: 멋진 논문");
        hn.set_signal("hn.points", 50.0);
        hn.published = 200;
        let mut arxiv = sample("arxiv", "Real Title");
        arxiv.kind = Kind::Paper;
        arxiv.text = "Abstract".into();
        arxiv.published = 150;
        hn.merge(arxiv);
        assert_eq!(hn.title, "Real Title");
        assert_eq!(hn.sources, vec!["arxiv", "hn"]);
        assert_eq!(hn.kind, Kind::Paper);
        assert_eq!(hn.signal("hn.points"), Some(50.0));
        assert_eq!(hn.published, 150);

        let mut newer_hn = sample("hn", "다른 제목");
        newer_hn.set_signal("hn.points", 80.0);
        hn.merge(newer_hn);
        assert_eq!(hn.title, "Real Title");
        assert_eq!(hn.signal("hn.points"), Some(80.0));
        assert_eq!(hn.sources, vec!["arxiv", "hn"]);
    }
}
