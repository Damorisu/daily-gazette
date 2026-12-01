pub mod arxiv;
pub mod feed;
pub mod hf;
pub mod hn;

use crate::html::truncate_chars;
use crate::item::{Item, Kind};
use crate::time::{HOUR, MINUTE};
use crate::url;

pub const TEXT_MAX: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    Arxiv,
    HfPapers,
    HfModels,
    HfSpaces,
    HackerNews,
    Feed(Kind),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub key: String,
    pub name: String,
    pub kind: SourceKind,
    pub url: String,
    pub min_interval: i64,
}

impl Source {
    pub fn arxiv(categories: &[String]) -> Source {
        Source {
            key: "arxiv".into(),
            name: "arXiv".into(),
            kind: SourceKind::Arxiv,
            url: format!("https://rss.arxiv.org/rss/{}", categories.join("+")),
            min_interval: HOUR,
        }
    }

    pub fn hf_papers() -> Source {
        Source {
            key: "hf-papers".into(),
            name: "Hugging Face Daily Papers".into(),
            kind: SourceKind::HfPapers,
            url: "https://huggingface.co/api/daily_papers".into(),
            min_interval: 15 * MINUTE,
        }
    }

    pub fn hf_models() -> Source {
        Source {
            key: "hf-models".into(),
            name: "Hugging Face 트렌딩 모델".into(),
            kind: SourceKind::HfModels,
            url: "https://huggingface.co/api/models?sort=trendingScore&limit=50".into(),
            min_interval: 15 * MINUTE,
        }
    }

    pub fn hf_spaces() -> Source {
        Source {
            key: "hf-spaces".into(),
            name: "Hugging Face 트렌딩 스페이스".into(),
            kind: SourceKind::HfSpaces,
            url: "https://huggingface.co/api/spaces?sort=trendingScore&limit=30".into(),
            min_interval: 15 * MINUTE,
        }
    }

    pub fn hacker_news() -> Source {
        Source {
            key: "hn".into(),
            name: "Hacker News".into(),
            kind: SourceKind::HackerNews,
            url: "https://hn.algolia.com/api/v1/search?tags=front_page&hitsPerPage=30".into(),
            min_interval: 5 * MINUTE,
        }
    }

    pub fn feed(name: &str, feed_url: &str, kind: Kind) -> Source {
        Source {
            key: format!("feed:{}", url::key(feed_url)),
            name: name.to_string(),
            kind: SourceKind::Feed(kind),
            url: feed_url.to_string(),
            min_interval: 15 * MINUTE,
        }
    }

    pub fn parse(&self, body: &str, now: i64) -> Result<Vec<Item>, String> {
        match self.kind {
            SourceKind::Arxiv => arxiv::parse(body, now),
            SourceKind::HfPapers => hf::parse_papers(body, now),
            SourceKind::HfModels => hf::parse_models(body, now),
            SourceKind::HfSpaces => hf::parse_spaces(body, now),
            SourceKind::HackerNews => hn::parse(body, now),
            SourceKind::Feed(kind) => parse_feed(&self.key, body, kind, now),
        }
    }
}

fn parse_feed(source: &str, body: &str, kind: Kind, now: i64) -> Result<Vec<Item>, String> {
    let mut out = Vec::new();
    for e in feed::parse(body)? {
        let raw_link = if e.link.is_empty() { &e.id } else { &e.link };
        if e.title.is_empty() || !raw_link.contains("://") {
            continue;
        }
        let link = url::normalize(raw_link);
        let arxiv_id = arxiv::find_id(&link);
        let (id, kind) = match &arxiv_id {
            Some(a) => (format!("arxiv:{a}"), Kind::Paper),
            None => (format!("url:{}", url::key(&link)), kind),
        };
        let mut it = Item::new(id, kind, e.title, link, source, now);
        let text = if e.content.len() > e.summary.len() {
            e.content
        } else {
            e.summary
        };
        it.text = truncate_chars(&text, TEXT_MAX);
        it.authors = e.authors;
        it.published = e.published.unwrap_or(now);
        it.categories = e.categories;
        it.arxiv_id = arxiv_id;
        out.push(it);
    }
    Ok(out)
}
