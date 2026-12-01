use crate::item::Kind;
use crate::json::{Obj, Value};
use crate::sources::Source;

#[derive(Debug, Clone, PartialEq)]
pub struct FeedConfig {
    pub name: String,
    pub url: String,
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub theme: String,
    pub arxiv_categories: Vec<String>,
    pub hf_papers: bool,
    pub hf_models: bool,
    pub hf_spaces: bool,
    pub hacker_news: bool,
    pub feeds: Vec<FeedConfig>,
    pub keywords: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            theme: "system".into(),
            arxiv_categories: vec!["cs.CL".into(), "cs.LG".into(), "cs.AI".into()],
            hf_papers: true,
            hf_models: true,
            hf_spaces: true,
            hacker_news: true,
            feeds: vec![
                FeedConfig {
                    name: "GeekNews".into(),
                    url: "https://news.hada.io/rss/news".into(),
                    kind: Kind::News,
                },
                FeedConfig {
                    name: "Hugging Face 블로그".into(),
                    url: "https://huggingface.co/blog/feed.xml".into(),
                    kind: Kind::Post,
                },
            ],
            keywords: Vec::new(),
        }
    }
}

impl Config {
    pub fn sources(&self) -> Vec<Source> {
        let mut out = Vec::new();
        if !self.arxiv_categories.is_empty() {
            out.push(Source::arxiv(&self.arxiv_categories));
        }
        if self.hf_papers {
            out.push(Source::hf_papers());
        }
        if self.hf_models {
            out.push(Source::hf_models());
        }
        if self.hf_spaces {
            out.push(Source::hf_spaces());
        }
        if self.hacker_news {
            out.push(Source::hacker_news());
        }
        for f in &self.feeds {
            out.push(Source::feed(&f.name, &f.url, f.kind));
        }
        out
    }

    pub fn to_json(&self) -> Value {
        Obj::new()
            .put("theme", &self.theme)
            .put("arxiv_categories", self.arxiv_categories.as_slice())
            .put("hf_papers", self.hf_papers)
            .put("hf_models", self.hf_models)
            .put("hf_spaces", self.hf_spaces)
            .put("hacker_news", self.hacker_news)
            .put(
                "feeds",
                Value::Arr(
                    self.feeds
                        .iter()
                        .map(|f| {
                            Obj::new()
                                .put("name", &f.name)
                                .put("url", &f.url)
                                .put("kind", f.kind.as_str())
                                .build()
                        })
                        .collect(),
                ),
            )
            .put("keywords", self.keywords.as_slice())
            .build()
    }

    pub fn from_json(v: &Value) -> Config {
        let d = Config::default();
        Config {
            theme: match v.str_at("theme") {
                Some("light") => "light",
                Some("dark") => "dark",
                _ => "system",
            }
            .into(),
            arxiv_categories: match v.get("arxiv_categories") {
                Some(_) => v.strings_at("arxiv_categories"),
                None => d.arxiv_categories,
            },
            hf_papers: v.bool_at("hf_papers").unwrap_or(d.hf_papers),
            hf_models: v.bool_at("hf_models").unwrap_or(d.hf_models),
            hf_spaces: v.bool_at("hf_spaces").unwrap_or(d.hf_spaces),
            hacker_news: v.bool_at("hacker_news").unwrap_or(d.hacker_news),
            feeds: match v.array_at("feeds") {
                Some(a) => a
                    .iter()
                    .filter_map(|f| {
                        Some(FeedConfig {
                            name: f.str_at("name")?.to_string(),
                            url: f.str_at("url")?.to_string(),
                            kind: f.str_at("kind").and_then(Kind::parse).unwrap_or(Kind::Post),
                        })
                    })
                    .collect(),
                None => d.feeds,
            },
            keywords: v.strings_at("keywords"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    #[test]
    fn theme_round_trips_and_accepts_legacy_config() {
        for theme in ["system", "light", "dark"] {
            let c = Config {
                theme: theme.into(),
                ..Config::default()
            };
            let value = json::parse(&json::to_string(&c.to_json())).unwrap();
            assert_eq!(value.str_at("theme"), Some(theme));
            assert_eq!(Config::from_json(&value), c);
        }
        for text in [r#"{}"#, r#"{"theme":"invalid"}"#, r#"{"theme":null}"#] {
            assert_eq!(
                Config::from_json(&json::parse(text).unwrap()).theme,
                "system"
            );
        }
    }

    #[test]
    fn round_trips_and_fills_defaults() {
        let c = Config::default();
        assert_eq!(
            Config::from_json(&json::parse(&json::to_string(&c.to_json())).unwrap()),
            c
        );
        let partial = Config::from_json(
            &json::parse(r#"{"hf_spaces": false, "keywords": ["rag"]}"#).unwrap(),
        );
        assert!(!partial.hf_spaces);
        assert_eq!(partial.keywords, vec!["rag"]);
        assert_eq!(partial.feeds, c.feeds);
        assert_eq!(partial.sources().len(), c.sources().len() - 1);
    }
}
