#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use gazette_core::item::{Item, Kind};
use gazette_core::sources::Source;
use gazette_core::store::Store;

pub const NOW: i64 = 1_795_928_400;

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

pub fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/fixtures")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

pub fn corpus() -> Vec<Item> {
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

pub fn index_of(items: &[Item], id: &str) -> usize {
    items
        .iter()
        .position(|it| it.id == id)
        .unwrap_or_else(|| panic!("{id} 없음"))
}
