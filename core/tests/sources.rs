use std::path::PathBuf;

use gazette_core::item::Kind;
use gazette_core::sources::Source;
use gazette_core::store::Store;
use gazette_core::{Core, Response, time, xml};

const NOW: i64 = 1_795_928_400;

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/fixtures")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("gazette-it-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn arxiv_source() -> Source {
    Source::arxiv(&["cs.CL".to_string()])
}

#[test]
fn arxiv_rss_skips_replacements() {
    let items = arxiv_source()
        .parse(&fixture("arxiv_rss.xml"), NOW)
        .unwrap();
    assert_eq!(items.len(), 6);
    let first = &items[0];
    assert_eq!(first.id, "arxiv:2611.34956");
    assert_eq!(first.kind, Kind::Paper);
    assert_eq!(first.url, "https://arxiv.org/abs/2611.34956");
    assert_eq!(
        first.title,
        "Explanations from ChatGPT: Targeted Task Improvements but No Generalized Gains in Metacognitive Abilities for Intermediate Language Learners"
    );
    assert_eq!(first.authors, vec!["Mohammad Mousazadeh"]);
    assert!(
        first
            .text
            .starts_with("Metacognition is crucial for self-directed second language acquisition")
    );
    assert_eq!(first.categories, vec!["cs.CL"]);
    assert_eq!(
        first.published,
        time::parse_rfc3339("2026-11-30T05:00:00Z").unwrap()
    );
    assert!(
        items
            .iter()
            .all(|it| !it.text.contains("Announce Type:") && !it.text.starts_with("Abstract:"))
    );
    assert_eq!(
        items[1].authors,
        vec![
            "Daniel T. Speckhard",
            "Lucas Pinede",
            "Sagar Pal",
            "Ali Ramlaoui",
            "Hannah Bull",
            "Cory Hargus",
            "Victor Schmidt",
            "Alexandre Duval"
        ]
    );
    assert_eq!(
        items[1].categories,
        vec!["cs.CL", "cond-mat.mtrl-sci", "cs.CE", "cs.LG", "cs.MA"]
    );
    assert_eq!(items[4].id, "arxiv:2611.34951");
    assert_eq!(items[5].id, "arxiv:2611.35056");
    assert!(items[4].text.contains("Probe -> Ingest -> Render -> Act"));
}

#[test]
fn arxiv_rss_weekend_is_empty() {
    assert!(
        arxiv_source()
            .parse(&fixture("arxiv_rss_empty.xml"), NOW)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn hf_daily_papers() {
    let items = Source::hf_papers()
        .parse(&fixture("hf_daily_papers.json"), NOW)
        .unwrap();
    assert_eq!(items.len(), 8);
    let first = &items[0];
    assert_eq!(first.id, "arxiv:2611.33885");
    assert!(first.title.starts_with("LayoutRecall"));
    assert_eq!(first.signal("hf.upvotes"), Some(4.0));
    assert!(
        first
            .links
            .iter()
            .any(|l| l.url == "https://huggingface.co/papers/2611.33885")
    );
    assert!(
        items
            .iter()
            .all(|i| i.kind == Kind::Paper && i.arxiv_id.is_some() && !i.text.is_empty())
    );
}

#[test]
fn hf_trending_models_and_spaces() {
    let models = Source::hf_models()
        .parse(&fixture("hf_models.json"), NOW)
        .unwrap();
    assert_eq!(models.len(), 30);
    assert_eq!(models[0].id, "hf-model:thinkingmachines/Inkling-2-Mini");
    assert_eq!(
        models[0].url,
        "https://huggingface.co/thinkingmachines/Inkling-2-Mini"
    );
    assert_eq!(models[0].signal("hf.trending"), Some(747.5));
    assert_eq!(models[0].authors, vec!["thinkingmachines"]);
    assert!(
        models[0]
            .categories
            .contains(&"image-text-to-text".to_string())
    );
    assert!(
        !models[0]
            .categories
            .iter()
            .any(|c| c.starts_with("region:"))
    );

    let spaces = Source::hf_spaces()
        .parse(&fixture("hf_spaces.json"), NOW)
        .unwrap();
    assert_eq!(spaces.len(), 30);
    assert_eq!(spaces[0].kind, Kind::Space);
    assert_eq!(
        spaces[0].url,
        "https://huggingface.co/spaces/JCisHERE/wan2-2-i2v-v3"
    );
}

#[test]
fn hacker_news_front_page() {
    let items = Source::hacker_news()
        .parse(&fixture("hn_front.json"), NOW)
        .unwrap();
    assert_eq!(items.len(), 30);
    assert!(items.iter().all(|i| i.signal("hn.points").is_some()));
    let papers: Vec<_> = items
        .iter()
        .filter(|i| i.kind == Kind::Paper)
        .map(|i| i.id.as_str())
        .collect();
    assert_eq!(papers, vec!["arxiv:2609.37693", "arxiv:2611.00301"]);
    assert!(
        items[0]
            .links
            .iter()
            .any(|l| l.url.starts_with("https://news.ycombinator.com/item?id="))
    );
}

#[test]
fn geeknews_atom_in_korean() {
    let items = Source::feed("GeekNews", "https://news.hada.io/rss/news", Kind::News)
        .parse(&fixture("geeknews.xml"), NOW)
        .unwrap();
    assert_eq!(items.len(), 20);
    assert!(items[0].title.starts_with("Show GN:"));
    assert_eq!(items[0].url, "https://news.hada.io/topic?id=38062");
    assert!(
        items
            .iter()
            .all(|i| !i.url.contains("utm_") && !i.text.is_empty())
    );
    assert!(items[0].text.contains("안녕하세요"));
}

#[test]
fn hf_blog_rss() {
    let items = Source::feed("HF", "https://huggingface.co/blog/feed.xml", Kind::Post)
        .parse(&fixture("hf_blog.xml"), NOW)
        .unwrap();
    assert_eq!(items.len(), 8);
    assert_eq!(items[0].kind, Kind::Post);
    assert_eq!(items[0].url, "https://huggingface.co/blog/video-trainium3");
    assert_eq!(
        items[0].published,
        time::parse_rfc2822("Fri, 27 Nov 2026 00:00:00 GMT").unwrap()
    );
}

#[test]
fn same_paper_from_arxiv_and_hf_becomes_one_item() {
    let dir = temp_dir("merge");
    let mut store = Store::open(&dir).unwrap();
    for it in Source::hf_papers()
        .parse(&fixture("hf_daily_papers.json"), NOW)
        .unwrap()
    {
        store.upsert(it);
    }
    let mut echo = store.get("arxiv:2611.33885").unwrap().clone();
    echo.sources = vec!["arxiv".into()];
    echo.categories = vec!["cs.CV".into(), "cs.CL".into()];
    echo.first_seen = NOW + 60;
    store.upsert(echo);
    let merged = store.get("arxiv:2611.33885").unwrap();
    assert_eq!(merged.sources, vec!["arxiv", "hf-papers"]);
    assert_eq!(merged.signal("hf.upvotes"), Some(4.0));
    assert_eq!(merged.first_seen, NOW);
    assert_eq!(merged.categories, vec!["cs.CV", "cs.CL"]);
    let _ = std::fs::remove_dir_all(&dir);
}

fn ok(id: &str, status: i32, headers: &[(&str, &str)]) -> Response {
    Response {
        request_id: id.to_string(),
        status,
        final_url: String::new(),
        headers: headers
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
    }
}

#[test]
fn core_plans_ingests_and_persists() {
    let dir = temp_dir("core");
    let mut core = Core::open(&dir).unwrap();
    assert!(dir.join("config.json").exists());
    let plan = core.fetch_plan(NOW, false);
    assert_eq!(plan.len(), core.sources().len());
    assert!(
        plan.iter()
            .all(|r| r.headers.iter().any(|(k, _)| k == "User-Agent"))
    );

    let body = fixture("hn_front.json");
    let r = core.ingest(&ok("hn", 200, &[("etag", "\"v1\"")]), body.as_bytes(), NOW);
    assert_eq!((r.parsed, r.new, r.error.clone()), (30, 30, None));
    let again = core.ingest(&ok("hn", 200, &[]), body.as_bytes(), NOW + 10);
    assert_eq!((again.new, again.updated), (0, 30));

    let plan = core.fetch_plan(NOW + 60, false);
    assert!(!plan.iter().any(|r| r.id == "hn"));
    let later = core.fetch_plan(NOW + 5 * time::MINUTE + 10, false);
    let hn = later.iter().find(|r| r.id == "hn").unwrap();
    assert!(hn.headers.is_empty() || hn.headers.iter().all(|(k, _)| k != "If-None-Match"));

    let not_modified = core.ingest(&ok("hf-papers", 304, &[]), b"", NOW);
    assert_eq!(not_modified.error, None);

    let transport = core.ingest(&ok("hf-models", 0, &[]), b"", NOW);
    assert!(transport.error.is_some());
    assert_eq!(core.store().state("hf-models").last_fetch, 0);

    let server = core.ingest(&ok("hf-spaces", 503, &[]), b"", NOW);
    assert_eq!(server.error.as_deref(), Some("HTTP 503"));
    assert_eq!(core.store().state("hf-spaces").last_fetch, NOW);

    let bad = core.ingest(&ok("hf-spaces", 200, &[]), b"<html>oops</html>", NOW);
    assert!(bad.error.is_some());
    let not_utf8 = core.ingest(&ok("hf-spaces", 200, &[]), &[0xff, 0xfe], NOW);
    assert_eq!(not_utf8.error.as_deref(), Some("UTF-8이 아님"));
    assert!(core.ingest(&ok("nope", 200, &[]), b"", NOW).error.is_some());

    let reopened = Core::open(&dir).unwrap();
    assert_eq!(reopened.items().len(), 30);
    assert_eq!(reopened.store().state("hn").last_count, 30);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn etag_is_sent_back() {
    let dir = temp_dir("etag");
    let mut core = Core::open(&dir).unwrap();
    core.ingest(
        &ok(
            "hn",
            200,
            &[
                ("ETag", "\"abc\""),
                ("Last-Modified", "Sun, 29 Nov 2026 05:00:00 GMT"),
            ],
        ),
        fixture("hn_front.json").as_bytes(),
        NOW,
    );
    let plan = core.fetch_plan(NOW + time::HOUR, false);
    let hn = plan.iter().find(|r| r.id == "hn").unwrap();
    assert!(
        hn.headers
            .contains(&("If-None-Match".to_string(), "\"abc\"".to_string()))
    );
    assert!(hn.headers.iter().any(|(k, _)| k == "If-Modified-Since"));
    let forced = core.fetch_plan(NOW + 60, true);
    let hn = forced.iter().find(|r| r.id == "hn").unwrap();
    assert!(!hn.headers.iter().any(|(k, _)| k == "If-None-Match"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn items_older_than_retention_are_not_stored() {
    let dir = temp_dir("retention");
    let mut core = Core::open(&dir).unwrap();
    let blog = "feed:huggingface.co/blog/feed.xml";
    let body = fixture("hf_blog.xml");
    let late = core.ingest(&ok(blog, 200, &[]), body.as_bytes(), NOW + 200 * time::DAY);
    assert_eq!((late.parsed, late.new), (8, 0));
    let on_time = core.ingest(&ok(blog, 200, &[]), body.as_bytes(), NOW);
    assert_eq!(on_time.new, 8);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn every_fixture_is_well_formed_enough() {
    for name in [
        "arxiv_rss.xml",
        "arxiv_rss_empty.xml",
        "geeknews.xml",
        "hf_blog.xml",
    ] {
        assert!(xml::parse(&fixture(name)).is_ok(), "{name}");
    }
}

#[test]
fn feed_recovers_mismatched_tags_and_invalid_utf8_date_fields() {
    let body = fixture("arxiv_rss.xml");
    let body = body
        .replace("</title>", "</b></title>")
        .replace("Mon, 30 Nov 2026 00:00:00 -0500", "202é-11-29");
    let items = arxiv_source().parse(&body, NOW).unwrap();
    assert_eq!(items.len(), 6);
    assert!(items.iter().all(|it| !it.title.is_empty()));
    assert!(items.iter().all(|it| it.published == NOW));
}

#[test]
fn extreme_publication_time_is_skipped_without_overflow() {
    let dir = temp_dir("extreme-date");
    let mut core = Core::open(&dir).unwrap();
    let mut body = gazette_core::json::parse(&fixture("hn_front.json")).unwrap();
    if let gazette_core::json::Value::Obj(fields) = &mut body {
        let (_, gazette_core::json::Value::Arr(hits)) =
            fields.iter_mut().find(|(k, _)| k == "hits").unwrap()
        else {
            panic!("hits");
        };
        for hit in hits {
            if let gazette_core::json::Value::Obj(fields) = hit {
                fields
                    .iter_mut()
                    .find(|(k, _)| k == "created_at_i")
                    .unwrap()
                    .1 = gazette_core::json::Value::Num(-1e30);
            }
        }
    }
    let resp = Response {
        request_id: "hn".into(),
        status: 200,
        final_url: String::new(),
        headers: vec![],
    };
    let report = core.ingest(&resp, gazette_core::json::to_string(&body).as_bytes(), NOW);
    assert_eq!(report.error, None);
    assert!(report.parsed > 0);
    assert!(core.items().is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn source_refresh_intervals() {
    use gazette_core::{item::Kind, sources::Source};
    assert_eq!(Source::arxiv(&[]).min_interval, 3600);
    assert_eq!(Source::hf_papers().min_interval, 900);
    assert_eq!(Source::hf_models().min_interval, 900);
    assert_eq!(Source::hf_spaces().min_interval, 900);
    assert_eq!(Source::hacker_news().min_interval, 300);
    for url in ["https://example.com/rss", "https://example.com/atom"] {
        assert_eq!(Source::feed("feed", url, Kind::News).min_interval, 900);
    }
}
