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
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

slint::slint! {
    #[edition = "1.19"]
    export { GazetteWindow as MainWindow, Card } from "ui/main.slint";
}

static RESUMED: AtomicBool = AtomicBool::new(false);
static RESUME_REFRESH: AtomicBool = AtomicBool::new(false);
static PAUSED_AT: Mutex<Option<Instant>> = Mutex::new(None);
static IMPRESSION_IDS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static UI_ENGINE: OnceLock<Arc<Engine>> = OnceLock::new();
const RESUME_REFRESH_AFTER: Duration = Duration::from_secs(5 * 60);

fn resume_refresh_due(elapsed: Duration) -> bool {
    elapsed >= RESUME_REFRESH_AFTER
}

pub fn notify_resume() {
    let paused = PAUSED_AT.lock().unwrap().take();
    RESUME_REFRESH.store(
        paused.is_some_and(|at| resume_refresh_due(at.elapsed())),
        Ordering::SeqCst,
    );
    RESUMED.store(true, Ordering::SeqCst);
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn notify_pause() {
    *PAUSED_AT.lock().unwrap() = Some(Instant::now());
    let ids = IMPRESSION_IDS.lock().unwrap().clone();
    if let Some(engine) = UI_ENGINE.get() {
        for id in ids {
            let arg = Obj::new()
                .put("item_id", id)
                .put("action", "impression")
                .build();
            let _ = engine.call(Op::Event, json::to_string(&arg).as_bytes());
        }
    }
}

fn update_impression_ids(
    tab: i32,
    search: &str,
    has_tag: bool,
    ids: impl IntoIterator<Item = String>,
) {
    *IMPRESSION_IDS.lock().unwrap() = impression_ids(tab, search, has_tag, ids);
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
        "paper" => ("논문", slint::Color::from_rgb_u8(88, 86, 214)),
        "model" => ("모델", slint::Color::from_rgb_u8(36, 138, 61)),
        "space" => ("스페이스", slint::Color::from_rgb_u8(175, 82, 222)),
        "post" => ("글", slint::Color::from_rgb_u8(201, 52, 0)),
        _ => ("뉴스", slint::Color::from_rgb_u8(0, 122, 255)),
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

#[derive(Debug, PartialEq)]
enum BackAction {
    Settings,
    Filter,
    Pass,
}

fn back_action(settings: bool, search: &str, tag: &str) -> BackAction {
    if settings {
        BackAction::Settings
    } else if !search.is_empty() || !tag.is_empty() {
        BackAction::Filter
    } else {
        BackAction::Pass
    }
}

fn notice(window: &MainWindow, message: String, error: bool) {
    window.set_status_error(error);
    window.set_status(message.into());
    let id = window.get_notice_id().wrapping_add(1);
    window.set_notice_id(id);
    let weak = window.as_weak();
    slint::Timer::single_shot(Duration::from_secs(if error { 5 } else { 3 }), move || {
        if let Some(w) = weak.upgrade()
            && w.get_notice_id() == id
        {
            w.set_status("".into());
        }
    });
}

fn load(window: &MainWindow, engine: Arc<Engine>, generation: Arc<AtomicU64>, tag: Option<String>) {
    load_page(window, engine, generation, tag, false, true);
}

fn load_page(
    window: &MainWindow,
    engine: Arc<Engine>,
    generation: Arc<AtomicU64>,
    tag: Option<String>,
    refresh_after: bool,
    reset_scroll: bool,
) {
    let tabs = ["today", "papers", "models", "news", "saved"];
    window.set_ranked_list(false);
    update_impression_ids(4, "", false, Vec::new());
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
                        update_impression_ids(
                            if ranked { 0 } else { 4 },
                            "",
                            false,
                            page.array_at("items")
                                .unwrap_or(&[])
                                .iter()
                                .filter_map(|item| item.str_at("id").map(str::to_string)),
                        );
                        window.set_cards(ModelRc::new(VecModel::from(
                            page.array_at("items")
                                .unwrap_or(&[])
                                .iter()
                                .map(card)
                                .collect::<Vec<_>>(),
                        )));
                        if reset_scroll {
                            window.invoke_scroll_top(false);
                        }
                        window.set_trends(strings(
                            page.array_at("trending")
                                .unwrap_or(&[])
                                .iter()
                                .filter_map(|v| v.str_at("term").map(str::to_string)),
                        ));
                    }
                    Err(error) => notice(&window, error, true),
                }
                if refresh_after {
                    refresh_automatically(&window);
                }
            }
        });
    });
}

fn config_to_window(window: &MainWindow, config: &Config) {
    window.set_theme(config.theme.clone().into());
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
                        w.set_feeds(strings(
                            config
                                .feeds
                                .iter()
                                .map(|f| format!("{} · {}", f.name, f.url)),
                        ));
                        notice(&w, "설정을 저장했습니다".into(), false);
                    }
                    Err(e) => notice(&w, e, true),
                }
            }
        });
    });
}

fn refresh_automatically(window: &MainWindow) {
    window.set_record_impressions(false);
    window.invoke_refresh(false);
    window.set_record_impressions(true);
}

fn reload_config(window: &MainWindow, engine: Arc<Engine>, refresh: bool) {
    let weak = window.as_weak();
    std::thread::spawn(move || {
        let result = engine.with_core(|core| Ok(core.config().clone()));
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(window) = weak.upgrade() {
                match result {
                    Ok(config) => {
                        config_to_window(&window, &config);
                        if refresh {
                            refresh_automatically(&window);
                        }
                    }
                    Err(e) => notice(&window, e, true),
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
    let _ = UI_ENGINE.set(engine.clone());
    let window = MainWindow::new().map_err(|e| e.to_string())?;
    let generation = Arc::new(AtomicU64::new(0));
    reload_config(&window, engine.clone(), false);
    let weak = window.as_weak();
    let e = engine.clone();
    let g = generation.clone();
    window.on_query(move || {
        if let Some(w) = weak.upgrade() {
            load(
                &w,
                e.clone(),
                g.clone(),
                (!w.get_active_tag().is_empty()).then(|| w.get_active_tag().to_string()),
            );
        }
    });
    let weak = window.as_weak();
    let e = engine.clone();
    let g = generation.clone();
    window.on_tag(move |tag| {
        if let Some(w) = weak.upgrade() {
            w.set_search("".into());
            w.set_active_tag(tag.clone());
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
                            load(
                                &w,
                                e,
                                g,
                                (!w.get_active_tag().is_empty())
                                    .then(|| w.get_active_tag().to_string()),
                            );
                            notice(
                                &w,
                                format!(
                                    "받기 완료 · 새 소식 {}개 · 오류 {}곳",
                                    report.i64_at("new").unwrap_or(0),
                                    report.array_at("failures").unwrap_or(&[]).len()
                                ),
                                report.array_at("failures").is_some_and(|f| !f.is_empty()),
                            );
                        }
                        Err(error) => notice(&w, error, true),
                    }
                }
            });
        });
    });
    let weak = window.as_weak();
    let e = engine.clone();
    let g = generation.clone();
    window.on_action(move |id, action| {
        let saved_notice = match action.as_str() {
            "save" => Some("소식을 저장했습니다"),
            "unsave" => Some("저장을 취소했습니다"),
            _ => None,
        };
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
                        Ok(_) => {
                            load_page(
                                &w,
                                e,
                                g,
                                (!w.get_active_tag().is_empty())
                                    .then(|| w.get_active_tag().to_string()),
                                false,
                                false,
                            );
                            if let Some(message) = saved_notice {
                                notice(&w, message.into(), false);
                            }
                        }
                        Err(error) => notice(&w, error, true),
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
    window.on_save_config(move |fields| {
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
            let theme = w.get_theme().to_string();
            let result = e.with_core(|core| {
                let mut c = core.config().clone();
                if fields {
                    c.keywords = keywords;
                    c.arxiv_categories = categories;
                }
                c.theme = theme;
                (c.hf_papers, c.hf_models, c.hf_spaces, c.hacker_news) = flags;
                if &c == core.config() {
                    return Ok(false);
                }
                core.set_config(c)?;
                Ok(true)
            });
            match result {
                Ok(true) => notice(&w, "설정을 저장했습니다".into(), false),
                Ok(false) => {}
                Err(error) => notice(&w, error, true),
            }
        }
    });
    let weak = window.as_weak();
    let e = engine.clone();
    window.on_add_feed(move || {
        if let Some(w) = weak.upgrade() {
            let name = w.get_feed_name().trim().to_string();
            let url = w.get_feed_url().trim().to_string();
            if name.is_empty() || !(url.starts_with("https://") || url.starts_with("http://")) {
                notice(&w, "피드 이름과 HTTP 주소를 입력하세요".into(), true);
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
                        match result {
                            Ok(()) => notice(&w, format!("백업: {}", path.display()), false),
                            Err(e) => notice(&w, e, true),
                        }
                        w.invoke_query();
                    }
                });
            });
        }
    });
    let weak = window.as_weak();
    window.on_leave_settings(move || {
        if let Some(w) = weak.upgrade() {
            w.invoke_save_config(true);
            w.set_settings(false);
        }
    });
    let weak = window.as_weak();
    window.on_back(move || {
        let Some(w) = weak.upgrade() else {
            return false;
        };
        match back_action(w.get_settings(), &w.get_search(), &w.get_active_tag()) {
            BackAction::Settings => w.invoke_leave_settings(),
            BackAction::Filter => {
                w.set_search("".into());
                w.set_active_tag("".into());
                w.invoke_query();
            }
            BackAction::Pass => return false,
        }
        true
    });
    load_page(&window, engine.clone(), generation, None, !smoke, true);
    let resume_timer = slint::Timer::default();
    let weak = window.as_weak();
    resume_timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_secs(1),
        move || {
            if RESUMED.swap(false, Ordering::SeqCst)
                && let Some(w) = weak.upgrade()
            {
                reload_config(
                    &w,
                    engine.clone(),
                    RESUME_REFRESH.swap(false, Ordering::SeqCst),
                );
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
    fn back_prioritizes_settings_then_filters_and_passes_otherwise() {
        use super::{BackAction, back_action};
        assert_eq!(back_action(true, "agent", "tag"), BackAction::Settings);
        assert_eq!(back_action(true, "", ""), BackAction::Settings);
        assert_eq!(back_action(false, "agent", ""), BackAction::Filter);
        assert_eq!(back_action(false, "", "tag"), BackAction::Filter);
        assert_eq!(back_action(false, "", ""), BackAction::Pass);
    }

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
    fn resume_refresh_requires_five_minutes() {
        use std::time::Duration;
        for seconds in [0, 1, 299] {
            assert!(!super::resume_refresh_due(Duration::from_secs(seconds)));
        }
        for seconds in [300, 301, 3600] {
            assert!(super::resume_refresh_due(Duration::from_secs(seconds)));
        }
    }

    #[test]
    fn impression_candidates_replace_and_clear_global_ids() {
        let ids = || (0..9).map(|i| i.to_string());
        for tab in 0..4 {
            super::update_impression_ids(tab, "", false, ids());
            assert_eq!(
                *super::IMPRESSION_IDS.lock().unwrap(),
                vec!["0", "1", "2", "3", "4"]
            );
        }
        for (tab, search, tag) in [(4, "", false), (0, "agent", false), (0, "", true)] {
            super::update_impression_ids(0, "", false, ids());
            super::update_impression_ids(tab, search, tag, ids());
            assert!(super::IMPRESSION_IDS.lock().unwrap().is_empty());
        }
    }

    #[test]
    fn relative_time_boundaries() {
        assert_eq!(super::relative_time(100, 90), "방금");
        assert_eq!(super::relative_time(0, 60), "1분 전");
        assert_eq!(super::relative_time(0, 3600), "1시간 전");
        assert_eq!(super::relative_time(0, 86400), "1일 전");
    }
}
