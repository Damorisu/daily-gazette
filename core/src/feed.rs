use std::collections::{HashMap, HashSet};

use crate::item::{Item, Kind};
use crate::json::{Obj, Value};
use crate::rank::{self, Weights};
use crate::text::Analysis;

pub const TAGS: usize = 4;
pub const DEFAULT_LIMIT: usize = 50;
pub const MAX_LIMIT: usize = 200;

const SIGNAL_LABELS: [(&str, &str); 5] = [
    ("hn.points", "HN"),
    ("hf.upvotes", "추천"),
    ("hf.trending", "트렌드"),
    ("hf.likes", "좋아요"),
    ("hn.comments", "댓글"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Today,
    Papers,
    Models,
    News,
    Posts,
    Saved,
}

impl Tab {
    pub fn parse(s: &str) -> Option<Tab> {
        Some(match s {
            "today" => Tab::Today,
            "paper" | "papers" => Tab::Papers,
            "model" | "models" => Tab::Models,
            "news" => Tab::News,
            "post" | "posts" => Tab::Posts,
            "saved" => Tab::Saved,
            _ => return None,
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Tab::Today => "today",
            Tab::Papers => "papers",
            Tab::Models => "models",
            Tab::News => "news",
            Tab::Posts => "posts",
            Tab::Saved => "saved",
        }
    }

    pub fn kinds(self) -> Option<Vec<Kind>> {
        match self {
            Tab::Today | Tab::Saved => None,
            Tab::Papers => Some(vec![Kind::Paper]),
            Tab::Models => Some(vec![Kind::Model, Kind::Space]),
            Tab::News => Some(vec![Kind::News, Kind::Post]),
            Tab::Posts => Some(vec![Kind::Post]),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FeedQuery {
    pub tab: Tab,
    pub search: Option<String>,
    pub tag: Option<String>,
    pub limit: usize,
}

impl Default for FeedQuery {
    fn default() -> Self {
        FeedQuery {
            tab: Tab::Today,
            search: None,
            tag: None,
            limit: DEFAULT_LIMIT,
        }
    }
}

impl FeedQuery {
    pub fn from_json(v: &Value) -> Result<FeedQuery, String> {
        let tab = match v.str_at("tab") {
            Some(t) => Tab::parse(t).ok_or_else(|| format!("모르는 탭: {t}"))?,
            None => Tab::Today,
        };
        let text = |key: &str| {
            v.str_at(key)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        let limit = v
            .i64_at("limit")
            .map_or(DEFAULT_LIMIT, |n| n.clamp(1, MAX_LIMIT as i64) as usize);
        Ok(FeedQuery {
            tab,
            search: text("search"),
            tag: text("tag"),
            limit,
        })
    }
}

pub struct Context<'a> {
    pub items: &'a [Item],
    pub analysis: &'a Analysis,
    pub learning: &'a rank::learn::Model,
    pub events: &'a [crate::events::Event],
    pub keywords: &'a [String],
    pub saved: &'a HashSet<String>,
    pub hidden: &'a HashSet<String>,
    pub source_names: &'a HashMap<String, String>,
    pub now: i64,
}

pub fn select(ctx: &Context, q: &FeedQuery) -> Vec<(usize, usize, bool)> {
    let kinds = q.tab.kinds();
    let allowed = |it: &Item| {
        !ctx.hidden.contains(&it.id)
            && kinds.as_ref().is_none_or(|ks| ks.contains(&it.kind))
            && (q.tab != Tab::Saved || ctx.saved.contains(&it.id))
    };
    let story = |i: usize| ctx.analysis.cluster(i).map_or(1, <[usize]>::len);
    let newest_first = |mut picks: Vec<usize>| {
        picks.sort_by_key(|&i| std::cmp::Reverse(ctx.items[i].published));
        picks.truncate(q.limit);
        picks.into_iter().map(|i| (i, story(i), false)).collect()
    };
    if let Some(search) = &q.search {
        return ctx
            .analysis
            .search(search, ctx.items.len())
            .into_iter()
            .filter(|&(i, _)| allowed(&ctx.items[i]))
            .take(q.limit)
            .map(|(i, _)| (i, story(i), false))
            .collect();
    }
    if let Some(tag) = &q.tag {
        let picks = (0..ctx.items.len())
            .filter(|&i| {
                allowed(&ctx.items[i]) && ctx.analysis.tags(i, TAGS).iter().any(|t| t == tag)
            })
            .collect();
        return newest_first(picks);
    }
    if q.tab == Tab::Saved {
        return newest_first(
            (0..ctx.items.len())
                .filter(|&i| allowed(&ctx.items[i]))
                .collect(),
        );
    }
    rank::personalized(
        ctx.items,
        ctx.analysis,
        ctx.keywords,
        Weights::default(),
        ctx.now,
        q.limit,
        allowed,
        ctx.learning,
        ctx.events,
    )
    .into_iter()
    .map(|r| (r.index, r.story_size, r.exploration))
    .collect()
}

pub fn key_sentence(ctx: &Context, it: &Item) -> Option<String> {
    match it.kind {
        Kind::Model | Kind::Space => None,
        _ => ctx.analysis.key_sentences(it, 1).into_iter().next(),
    }
}

pub fn card(ctx: &Context, index: usize, story_size: usize, exploration: bool) -> Value {
    let it = &ctx.items[index];
    let sources: Vec<Value> = it
        .sources
        .iter()
        .map(|s| Value::from(ctx.source_names.get(s).map_or(s.as_str(), String::as_str)))
        .collect();
    let signals: Vec<Value> = SIGNAL_LABELS
        .iter()
        .filter_map(|(key, label)| {
            it.signal(key)
                .map(|v| Obj::new().put("label", *label).put("value", v).build())
        })
        .collect();
    let links: Vec<Value> = it
        .links
        .iter()
        .map(|l| Obj::new().put("label", &l.label).put("url", &l.url).build())
        .collect();
    let tags: Vec<Value> = ctx
        .analysis
        .tags(index, TAGS)
        .into_iter()
        .map(Value::from)
        .collect();
    Obj::new()
        .put("id", &it.id)
        .put("kind", it.kind.as_str())
        .put("title", &it.title)
        .put("url", &it.url)
        .put("sources", sources)
        .put("published", it.published)
        .put("signals", signals)
        .put("tags", tags)
        .put("key_sentence", key_sentence(ctx, it))
        .put("story_size", story_size)
        .put("links", links)
        .put("exploration", exploration)
        .put("saved", ctx.saved.contains(&it.id))
        .build()
}

pub fn page(ctx: &Context, q: &FeedQuery) -> Value {
    let cards: Vec<Value> = select(ctx, q)
        .into_iter()
        .map(|(i, s, e)| card(ctx, i, s, e))
        .collect();
    let mut page = Obj::new()
        .put("tab", q.tab.as_str())
        .put("count", cards.len())
        .put("items", cards);
    if q.tab == Tab::Today && q.search.is_none() && q.tag.is_none() {
        let trends: Vec<Value> = crate::text::trend::trending(ctx.items, ctx.analysis, ctx.now, 8)
            .into_iter()
            .map(|t| {
                Obj::new()
                    .put("term", t.term)
                    .put("count", t.count)
                    .put("z", t.z)
                    .build()
            })
            .collect();
        page = page.put("trending", trends);
    }
    page.build()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    fn item(id: &str, kind: Kind, title: &str, published: i64) -> Item {
        let mut it = Item::new(
            id.into(),
            kind,
            title.into(),
            format!("https://e.com/{id}"),
            "hn",
            0,
        );
        it.published = published;
        it
    }

    fn items() -> Vec<Item> {
        let mut v = vec![
            item("a", Kind::News, "Agent news today", 100),
            item("b", Kind::Paper, "Agent paper", 90),
            item("c", Kind::News, "Cooking", 80),
            item("d", Kind::Post, "Agent post", 70),
        ];
        v[0].set_signal("hn.points", 12.0);
        v[0].text = "Agents shipped today. They plan well. They also use tools.".into();
        v
    }

    fn with_ctx<T>(saved: &[&str], hidden: &[&str], f: impl FnOnce(&Context) -> T) -> T {
        let items = items();
        let analysis = Analysis::build(&items);
        let saved: HashSet<String> = saved.iter().map(|s| s.to_string()).collect();
        let hidden: HashSet<String> = hidden.iter().map(|s| s.to_string()).collect();
        let names: HashMap<String, String> = [("hn".to_string(), "Hacker News".to_string())].into();
        let learning = rank::learn::Model::train(&items, &analysis, &[]);
        let ctx = Context {
            items: &items,
            analysis: &analysis,
            keywords: &[],
            learning: &learning,
            events: &[],
            saved: &saved,
            hidden: &hidden,
            source_names: &names,
            now: 200,
        };
        f(&ctx)
    }

    fn ids(ctx: &Context, q: &FeedQuery) -> Vec<String> {
        select(ctx, q)
            .into_iter()
            .map(|(i, _, _)| ctx.items[i].id.clone())
            .collect()
    }

    #[test]
    fn parses_queries_with_defaults_and_limits() {
        let q = FeedQuery::from_json(
            &json::parse(r#"{"tab":"papers","search":"  ","limit":9999}"#).unwrap(),
        )
        .unwrap();
        assert_eq!(
            q,
            FeedQuery {
                tab: Tab::Papers,
                search: None,
                tag: None,
                limit: MAX_LIMIT
            }
        );
        assert_eq!(
            FeedQuery::from_json(&json::parse("{}").unwrap()).unwrap(),
            FeedQuery::default()
        );
        assert!(FeedQuery::from_json(&json::parse(r#"{"tab":"zzz"}"#).unwrap()).is_err());
    }

    #[test]
    fn tabs_hidden_and_saved() {
        with_ctx(&["d"], &["c"], |ctx| {
            assert!(
                page(ctx, &FeedQuery::default())
                    .array_at("trending")
                    .is_some()
            );
            let today = ids(ctx, &FeedQuery::default());
            assert_eq!(today.len(), 3);
            assert!(!today.contains(&"c".to_string()));
            let papers = ids(
                ctx,
                &FeedQuery {
                    tab: Tab::Papers,
                    ..Default::default()
                },
            );
            assert_eq!(papers, vec!["b"]);
            let saved = ids(
                ctx,
                &FeedQuery {
                    tab: Tab::Saved,
                    ..Default::default()
                },
            );
            assert_eq!(saved, vec!["d"]);
        });
    }

    #[test]
    fn search_and_tag_filters() {
        with_ctx(&[], &["a"], |ctx| {
            let found = ids(
                ctx,
                &FeedQuery {
                    search: Some("agent".into()),
                    ..Default::default()
                },
            );
            assert_eq!(found.len(), 2);
            assert!(!found.contains(&"a".to_string()));
            let tagged = ids(
                ctx,
                &FeedQuery {
                    tag: Some("agent".into()),
                    ..Default::default()
                },
            );
            assert_eq!(tagged, vec!["b", "d"]);
        });
    }

    #[test]
    fn models_have_no_key_sentence() {
        let mut model = item("m", Kind::Model, "org/model", 0);
        model.text = "text-generation, gguf, llama.cpp. Another part. And more.".into();
        let items = vec![model];
        let analysis = Analysis::build(&items);
        let empty = HashSet::new();
        let names = HashMap::new();
        let learning = rank::learn::Model::train(&items, &analysis, &[]);
        let ctx = Context {
            items: &items,
            analysis: &analysis,
            keywords: &[],
            learning: &learning,
            events: &[],
            saved: &empty,
            hidden: &empty,
            source_names: &names,
            now: 0,
        };
        assert_eq!(key_sentence(&ctx, &items[0]), None);
    }

    #[test]
    fn cards_carry_display_fields() {
        with_ctx(&["a"], &[], |ctx| {
            let page = page(
                ctx,
                &FeedQuery {
                    search: Some("news today".into()),
                    limit: 1,
                    ..Default::default()
                },
            );
            assert_eq!(page.i64_at("count"), Some(1));
            let card = &page.array_at("items").unwrap()[0];
            assert_eq!(card.str_at("id"), Some("a"));
            assert_eq!(card.bool_at("saved"), Some(true));
            assert_eq!(card.bool_at("exploration"), Some(false));
            assert!(page.array_at("trending").is_none());
            assert_eq!(card.strings_at("sources"), vec!["Hacker News"]);
            assert!(card.str_at("key_sentence").is_some());
            let signal = &card.array_at("signals").unwrap()[0];
            assert_eq!(
                (signal.str_at("label"), signal.f64_at("value")),
                (Some("HN"), Some(12.0))
            );
        });
    }
}
