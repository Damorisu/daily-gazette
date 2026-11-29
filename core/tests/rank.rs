mod common;

use std::collections::{HashMap, HashSet};

use common::{NOW, corpus};
use gazette_core::item::{Item, Kind};
use gazette_core::rank::{self, Ranked, Weights};
use gazette_core::text::Analysis;

fn ranked(keywords: &[&str], kinds: Option<&[Kind]>, limit: usize) -> (Vec<Item>, Vec<Ranked>) {
    let items = corpus();
    let analysis = Analysis::build(&items);
    let keywords: Vec<String> = keywords.iter().map(|k| k.to_string()).collect();
    let list = rank::rank(
        &items,
        &analysis,
        &keywords,
        Weights::default(),
        kinds,
        NOW + 3600,
        limit,
    );
    (items, list)
}

#[test]
fn top_ten_is_diverse_and_has_no_repeated_story() {
    let (items, list) = ranked(&[], None, 30);
    assert!(list.len() >= 20, "{}", list.len());
    for block in list.chunks(10) {
        let mut per_source: HashMap<&str, usize> = HashMap::new();
        for r in block {
            *per_source
                .entry(items[r.index].primary_source())
                .or_insert(0) += 1;
        }
        assert!(per_source.values().all(|&n| n <= 5), "{per_source:?}");
    }
    let analysis = Analysis::build(&items);
    let stories: Vec<usize> = list
        .iter()
        .filter_map(|r| analysis.story_of(r.index))
        .collect();
    let unique: HashSet<usize> = stories.iter().copied().collect();
    assert_eq!(stories.len(), unique.len());
    assert!(list.iter().all(|r| (0.0..=1.0).contains(&r.score)));
    assert!(list.iter().all(|r| r.score <= list[0].score));
}

#[test]
fn keywords_pull_matching_items_up() {
    let count_agent = |list: &[Ranked], items: &[Item]| {
        list.iter()
            .take(10)
            .filter(|r| items[r.index].title.to_lowercase().contains("agent"))
            .count()
    };
    let (items, plain) = ranked(&[], None, 10);
    let (_, focused) = ranked(&["agent"], None, 10);
    assert!(count_agent(&focused, &items) > count_agent(&plain, &items));
    assert!(focused.iter().take(3).all(|r| r.interest >= 0.5));
}

#[test]
fn tabs_filter_by_kind() {
    let (items, papers) = ranked(&[], Some(&[Kind::Paper]), 20);
    assert!(!papers.is_empty());
    assert!(papers.iter().all(|r| items[r.index].kind == Kind::Paper));
    let (items, models) = ranked(&[], Some(&[Kind::Model, Kind::Space]), 20);
    assert_eq!(models.len(), 20);
    assert!(
        models
            .iter()
            .all(|r| matches!(items[r.index].kind, Kind::Model | Kind::Space))
    );
    assert!(models[0].popularity >= 0.9, "{:?}", models[0]);
}
