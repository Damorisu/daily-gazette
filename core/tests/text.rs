mod common;

use common::{corpus, index_of};
use gazette_core::item::Item;
use gazette_core::text::Analysis;

#[test]
fn same_paper_under_different_urls_is_one_story() {
    let items = corpus();
    let a = Analysis::build(&items);
    let paper = index_of(&items, "arxiv:2611.33885");
    let echo = index_of(&items, "url:ykchizs.github.io/layoutrecall");
    let group = a.cluster(paper).expect("묶음이 있어야 한다");
    assert!(group.contains(&echo));
    assert!(a.clusters.iter().all(|g| g.len() < 5), "{:?}", a.clusters);
}

#[test]
fn search_finds_expected_items_first() {
    let items = corpus();
    let a = Analysis::build(&items);
    let top = |q: &str| items[a.search(q, 5)[0].0].id.clone();
    assert!(
        top("LayoutRecall").ends_with("2611.33885") || top("LayoutRecall").contains("layoutrecall")
    );
    assert_eq!(
        top("이미지 스튜디오 슬롯"),
        "url:news.hada.io/topic?id=38062"
    );
    let inkling: Vec<&Item> = a
        .search("Inkling", 10)
        .into_iter()
        .map(|h| &items[h.0])
        .collect();
    assert!(
        inkling[..5]
            .iter()
            .all(|it| it.title.to_lowercase().contains("inkling"))
    );
    assert!(
        inkling
            .iter()
            .any(|it| it.id == "hf-model:thinkingmachines/Inkling-2-Mini")
    );
    assert!(a.search("zzqxj", 5).is_empty());
}

#[test]
fn tags_and_key_sentences_come_from_the_item() {
    let items = corpus();
    let a = Analysis::build(&items);
    let paper = index_of(&items, "arxiv:2611.33885");
    let tags = a.tags(paper, 5);
    assert!(!tags.is_empty());
    let doc = format!("{} {}", items[paper].title, items[paper].text).to_lowercase();
    assert!(tags.iter().all(|t| doc.contains(t.as_str())), "{tags:?}");
    let hf = items
        .iter()
        .position(|it| it.sources.contains(&"hf-papers".to_string()) && it.text.len() > 500)
        .unwrap();
    let key = a.key_sentences(&items[hf], 2);
    assert!((1..=2).contains(&key.len()));
    assert!(key.iter().all(|s| items[hf].text.contains(s.as_str())));
}
