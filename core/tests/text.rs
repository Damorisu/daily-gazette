use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

use gazette_core::item::{Item, Kind};
use gazette_core::sources::Source;
use gazette_core::store::Store;
use gazette_core::text::Analysis;

const NOW: i64 = 1_795_928_400;

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/fixtures")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn corpus() -> Vec<Item> {
    let dir = std::env::temp_dir().join(format!(
        "gazette-text-{}-{}",
        std::process::id(),
        NEXT_DIR.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir(&dir).unwrap();
    let mut store = Store::open(&dir).unwrap();
    let sources = [
        (
            Source::arxiv(&["cs.CL".to_string()]),
            "arxiv_rss_handmade.xml",
        ),
        (Source::hf_papers(), "hf_daily_papers.json"),
        (Source::hf_models(), "hf_models.json"),
        (Source::hf_spaces(), "hf_spaces.json"),
        (Source::hacker_news(), "hn_front.json"),
        (
            Source::feed("GeekNews", "https://news.hada.io/rss/news", Kind::News),
            "geeknews.xml",
        ),
        (
            Source::feed("HF", "https://huggingface.co/blog/feed.xml", Kind::Post),
            "hf_blog.xml",
        ),
    ];
    for (source, file) in sources {
        for it in source.parse(&fixture(file), NOW).unwrap() {
            store.upsert(it);
        }
    }
    let mut echo = Item::new(
        "url:ykchizs.github.io/layoutrecall".into(),
        Kind::News,
        "LayoutRecall – preserving appearance in multi-round 3D layout-controlled image editing"
            .into(),
        "https://ykchizs.github.io/layoutrecall".into(),
        "hn",
        NOW,
    );
    echo.set_signal("hn.points", 42.0);
    store.upsert(echo);
    let items = store.items().to_vec();
    let _ = std::fs::remove_dir_all(&dir);
    items
}

fn index_of(items: &[Item], id: &str) -> usize {
    items
        .iter()
        .position(|it| it.id == id)
        .unwrap_or_else(|| panic!("{id} 없음"))
}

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
