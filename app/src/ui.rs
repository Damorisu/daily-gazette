use crate::engine::{self, Engine};
use gazette_core::{
    api::Op,
    config::{Config, FeedConfig},
    item::Kind,
    json::{self, Obj, Value},
};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

slint::slint! {
    #[edition = "1.19"]
    export { GazetteWindow as MainWindow, Card } from "ui/main.slint";
}

static RESUMED: AtomicBool = AtomicBool::new(false);

pub fn notify_resume() {
    RESUMED.store(true, Ordering::SeqCst);
}

const SEEN_TOP: usize = 5;

fn impression_ids(
    tab: i32,
    search: &str,
    has_tag: bool,
    ids: impl IntoIterator<Item = String>,
) -> Vec<String> {
    if !(0..4).contains(&tab) || !search.trim().is_empty() || has_tag {
        return Vec::new();
    }
    ids.into_iter().take(SEEN_TOP).collect()
}

fn strings(values: impl IntoIterator<Item = String>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(
        values
            .into_iter()
            .map(SharedString::from)
            .collect::<Vec<_>>(),
    ))
}

pub fn relative_time(published: i64, now: i64) -> String {
    let seconds = now.saturating_sub(published).max(0);
    match seconds {
        0..60 => "방금".into(),
        60..3600 => format!("{}분 전", seconds / 60),
        3600..86400 => format!("{}시간 전", seconds / 3600),
        _ => format!("{}일 전", seconds / 86400),
    }
}

fn card(value: &Value) -> Card {
    let text = |key| SharedString::from(value.str_at(key).unwrap_or(""));
    let kind = value.str_at("kind").unwrap_or("");
    let (label, color) = match kind {
        "paper" => ("논문", slint::Color::from_rgb_u8(80, 93, 190)),
        "model" => ("모델", slint::Color::from_rgb_u8(25, 133, 111)),
        "space" => ("스페이스", slint::Color::from_rgb_u8(137, 80, 170)),
        "post" => ("글", slint::Color::from_rgb_u8(165, 102, 45)),
        _ => ("뉴스", slint::Color::from_rgb_u8(48, 115, 169)),
    };
    let mut signals = value
        .array_at("signals")
        .unwrap_or(&[])
        .iter()
        .map(|s| {
            format!(
                "{} {}",
                s.str_at("label").unwrap_or(""),
                s.f64_at("value").unwrap_or(0.0)
            )
        })
        .collect::<Vec<_>>();
    if let Some(n) = value.i64_at("story_size").filter(|n| *n > 1) {
        signals.push(format!("같은 소식 {n}곳"));
    }
    if value.bool_at("exploration") == Some(true) {
        signals.push("탐색".into());
    }
    let links = value.array_at("links").unwrap_or(&[]);
    Card {
        id: text("id"),
        title: text("title"),
        url: text("url"),
        kind: label.into(),
        meta: format!(
            "{} · {}",
            value.strings_at("sources").join(" · "),
            relative_time(value.i64_at("published").unwrap_or(0), engine::now())
        )
        .into(),
        sentence: text("key_sentence"),
        signals: signals.join(" · ").into(),
        tags: strings(value.strings_at("tags")),
        links: strings(
            links
                .iter()
                .filter_map(|l| l.str_at("url").map(str::to_string)),
        ),
        link_labels: strings(
            links
                .iter()
                .map(|l| l.str_at("label").unwrap_or("링크").into()),
        ),
        saved: value.bool_at("saved").unwrap_or(false),
        badge: color,
    }
}

fn load(window: &MainWindow, engine: Arc<Engine>, generation: Arc<AtomicU64>, tag: Option<String>) {
    let tabs = ["today", "papers", "models", "news", "saved"];
    window.set_ranked_list(false);
    let ranked = (0..4).contains(&window.get_tab())
        && window.get_search().trim().is_empty()
        && tag.is_none();
    let query = Obj::new()
        .put("tab", tabs[window.get_tab().clamp(0, 4) as usize])
        .put("search", window.get_search().to_string())
        .put("tag", tag)
        .build();
    let ticket = generation.fetch_add(1, Ordering::SeqCst) + 1;
    let weak = window.as_weak();
    std::thread::spawn(move || {
        let result = engine.call(Op::Feed, json::to_string(&query).as_bytes());
        let _ = slint::invoke_from_event_loop(move || {
            if generation.load(Ordering::SeqCst) != ticket {
                return;
            }
            if let Some(window) = weak.upgrade() {
                match result {
                    Ok(page) => {
                        window.set_ranked_list(ranked);
                        window.set_cards(ModelRc::new(VecModel::from(
                            page.array_at("items")
                                .unwrap_or(&[])
                                .iter()
                                .map(card)
                                .collect::<Vec<_>>(),
                        )));
                        window.set_trends(strings(
                            page.array_at("trending")
                                .unwrap_or(&[])
                                .iter()
                                .filter_map(|v| v.str_at("term").map(str::to_string)),
                        ));
                    }
                    Err(error) => window.set_status(error.into()),
                }
            }
        });
    });
}

fn config_to_window(window: &MainWindow, config: &Config) {
    window.set_keywords(config.keywords.join(", ").into());
    window.set_categories(config.arxiv_categories.join(", ").into());
    window.set_hf_papers(config.hf_papers);
    window.set_hf_models(config.hf_models);
    window.set_hf_spaces(config.hf_spaces);
    window.set_hacker_news(config.hacker_news);
    window.set_feeds(strings(
        config
            .feeds
            .iter()
            .map(|f| format!("{} · {}", f.name, f.url)),
    ));
}

fn update_config(
    window: &MainWindow,
    engine: Arc<Engine>,
    edit: impl FnOnce(&mut Config) + Send + 'static,
) {
    let weak = window.as_weak();
    std::thread::spawn(move || {
        let result = engine.with_core(|core| {
            let mut config = core.config().clone();
            edit(&mut config);
            core.set_config(config.clone())?;
            Ok(config)
        });
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(w) = weak.upgrade() {
                match result {
                    Ok(config) => {
                        config_to_window(&w, &config);
                        w.set_status("설정을 저장했습니다".into());
                    }
                    Err(e) => w.set_status(e.into()),
                }
            }
        });
    });
}

fn refresh_when_due(window: &MainWindow, engine: Arc<Engine>, record: bool) {
    let weak = window.as_weak();
    std::thread::spawn(move || {
        if engine.refresh_due() {
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(window) = weak.upgrade() {
                    window.set_record_impressions(record);
                    window.invoke_refresh(false);
                    window.set_record_impressions(true);
                }
            });
        } else if record {
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(window) = weak.upgrade() {
                    window.invoke_query();
                }
            });
        }
    });
}

fn reload_config(window: &MainWindow, engine: Arc<Engine>) {
    let weak = window.as_weak();
    std::thread::spawn(move || {
        let result = engine.with_core(|core| Ok(core.config().clone()));
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(window) = weak.upgrade() {
                match result {
                    Ok(config) => config_to_window(&window, &config),
                    Err(e) => window.set_status(e.into()),
                }
            }
        });
    });
}

pub fn open_link(url: &str) {
    #[cfg(target_os = "android")]
    crate::android::open_link(url);
    #[cfg(not(target_os = "android"))]
    {
        let program = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        let _ = std::process::Command::new(program).arg(url).spawn();
    }
}

pub fn run(dir: &Path, smoke: bool) -> Result<(), String> {
    run_with_exit_after(dir, smoke, None)
}

pub fn run_with_exit_after(dir: &Path, smoke: bool, exit_after: Option<u64>) -> Result<(), String> {
    let engine = engine::global(dir)?;
    let window = MainWindow::new().map_err(|e| e.to_string())?;
    let generation = Arc::new(AtomicU64::new(0));
    reload_config(&window, engine.clone());
    let weak = window.as_weak();
    let e = engine.clone();
    let g = generation.clone();
    window.on_query(move || {
        if let Some(w) = weak.upgrade() {
            load(&w, e.clone(), g.clone(), None);
        }
    });
    let weak = window.as_weak();
    let e = engine.clone();
    let g = generation.clone();
    window.on_tag(move |tag| {
        if let Some(w) = weak.upgrade() {
            w.set_search("".into());
            load(&w, e.clone(), g.clone(), Some(tag.into()));
        }
    });
    let weak = window.as_weak();
    let e = engine.clone();
    let g = generation.clone();
    window.on_refresh(move |force| {
        let Some(w) = weak.upgrade() else {
            return;
        };
        if w.get_busy() {
            return;
        }
        let ids = if w.get_ranked_list() && w.get_record_impressions() {
            impression_ids(
                w.get_tab(),
                &w.get_search(),
                false,
                w.get_cards().iter().map(|c| c.id.to_string()),
            )
        } else {
            Vec::new()
        };
        w.set_busy(true);
        let weak = w.as_weak();
        let e = e.clone();
        let g = g.clone();
        std::thread::spawn(move || {
            let result = ids
                .into_iter()
                .try_for_each(|id| {
                    let arg = Obj::new()
                        .put("item_id", id)
                        .put("action", "impression")
                        .build();
                    e.call(Op::Event, json::to_string(&arg).as_bytes())
                        .map(|_| ())
                })
                .and_then(|()| e.refresh(force));
            #[cfg(target_os = "android")]
            crate::android::update_widgets();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(w) = weak.upgrade() {
                    w.set_busy(false);
                    match result {
                        Ok(report) => {
                            load(&w, e, g, None);
                            w.set_status(
                                format!(
                                    "받기 완료 · 새 소식 {}개 · 오류 {}곳",
                                    report.i64_at("new").unwrap_or(0),
                                    report.array_at("failures").unwrap_or(&[]).len()
                                )
                                .into(),
                            );
                        }
                        Err(error) => w.set_status(error.into()),
                    }
                }
            });
        });
    });
    let weak = window.as_weak();
    let e = engine.clone();
    let g = generation.clone();
    window.on_action(move |id, action| {
        let arg = Obj::new()
            .put("item_id", id.to_string())
            .put("action", action.to_string())
            .build();
        let e = e.clone();
        let g = g.clone();
        let weak = weak.clone();
        std::thread::spawn(move || {
            let result = e.call(Op::Event, json::to_string(&arg).as_bytes());
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(w) = weak.upgrade() {
                    match result {
                        Ok(_) => load(&w, e, g, None),
                        Err(error) => w.set_status(error.into()),
                    }
                }
            });
        });
    });
    let e = engine.clone();
    window.on_open(move |id, url| {
        let e = e.clone();
        std::thread::spawn(move || {
            let arg = Obj::new()
                .put("item_id", id.to_string())
                .put("action", "open")
                .build();
            let _ = e.call(Op::Event, json::to_string(&arg).as_bytes());
            open_link(&url);
        });
    });
    let weak = window.as_weak();
    let e = engine.clone();
    window.on_save_config(move || {
        if let Some(w) = weak.upgrade() {
            let split = |s: SharedString| {
                s.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            };
            let keywords = split(w.get_keywords());
            let categories = split(w.get_categories());
            let flags = (
                w.get_hf_papers(),
                w.get_hf_models(),
                w.get_hf_spaces(),
                w.get_hacker_news(),
            );
            update_config(&w, e.clone(), move |c| {
                c.keywords = keywords;
                c.arxiv_categories = categories;
                (c.hf_papers, c.hf_models, c.hf_spaces, c.hacker_news) = flags;
            });
        }
    });
    let weak = window.as_weak();
    let e = engine.clone();
    window.on_add_feed(move || {
        if let Some(w) = weak.upgrade() {
            let name = w.get_feed_name().trim().to_string();
            let url = w.get_feed_url().trim().to_string();
            if name.is_empty() || !(url.starts_with("https://") || url.starts_with("http://")) {
                w.set_status("피드 이름과 HTTP 주소를 입력하세요".into());
                return;
            }
            update_config(&w, e.clone(), move |c| {
                c.feeds.push(FeedConfig {
                    name,
                    url,
                    kind: Kind::News,
                })
            });
        }
    });
    let weak = window.as_weak();
    let e = engine.clone();
    window.on_remove_feed(move |index| {
        if let Some(w) = weak.upgrade() {
            update_config(&w, e.clone(), move |c| {
                if let Ok(index) = usize::try_from(index)
                    && index < c.feeds.len()
                {
                    c.feeds.remove(index);
                }
            });
        }
    });
    #[cfg(not(target_os = "android"))]
    let weak = window.as_weak();
    #[cfg(not(target_os = "android"))]
    let e = engine.clone();
    #[cfg(not(target_os = "android"))]
    let backup_path = dir.join("backup.json");
    window.on_backup(move |import| {
        #[cfg(target_os = "android")]
        crate::android::backup(import);
        #[cfg(not(target_os = "android"))]
        {
            let weak = weak.clone();
            let e = e.clone();
            let path = backup_path.clone();
            std::thread::spawn(move || {
                let result = if import {
                    std::fs::read_to_string(&path)
                        .map_err(|e| e.to_string())
                        .and_then(|s| json::parse(&s).map_err(|e| e.to_string()))
                        .and_then(|v| e.import_backup(&v))
                        .map(|_| ())
                } else {
                    e.export_backup().and_then(|v| {
                        gazette_core::store::write_atomic(&path, json::to_string(&v).as_bytes())
                            .map_err(|e| e.to_string())
                    })
                };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(w) = weak.upgrade() {
                        w.set_status(match result {
                            Ok(()) => format!("백업: {}", path.display()).into(),
                            Err(e) => e.into(),
                        });
                        w.invoke_query();
                    }
                });
            });
        }
    });
    load(&window, engine.clone(), generation, None);
    if !smoke {
        refresh_when_due(&window, engine.clone(), false);
    }
    let resume_timer = slint::Timer::default();
    let weak = window.as_weak();
    resume_timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_secs(1),
        move || {
            if RESUMED.swap(false, Ordering::SeqCst)
                && let Some(w) = weak.upgrade()
            {
                reload_config(&w, engine.clone());
                refresh_when_due(&w, engine.clone(), true);
            }
        },
    );
    let timer = slint::Timer::default();
    if let Some(seconds) = exit_after.or(smoke.then_some(3)) {
        timer.start(
            slint::TimerMode::SingleShot,
            std::time::Duration::from_secs(seconds),
            || {
                let _ = slint::quit_event_loop();
            },
        );
    }
    window.run().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn impressions_only_take_five_unfiltered_ranked_cards() {
        let ids = || (0..9).map(|i| i.to_string());
        for tab in 0..4 {
            assert_eq!(
                super::impression_ids(tab, "", false, ids()),
                vec!["0", "1", "2", "3", "4"]
            );
        }
        assert!(super::impression_ids(4, "", false, ids()).is_empty());
        assert!(super::impression_ids(0, "agent", false, ids()).is_empty());
        assert!(super::impression_ids(0, "", true, ids()).is_empty());
    }

    #[test]
    fn relative_time_boundaries() {
        assert_eq!(super::relative_time(100, 90), "방금");
        assert_eq!(super::relative_time(0, 60), "1분 전");
        assert_eq!(super::relative_time(0, 3600), "1시간 전");
        assert_eq!(super::relative_time(0, 86400), "1일 전");
    }
}
