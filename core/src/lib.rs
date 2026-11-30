pub mod api;
pub mod config;
pub mod events;
pub mod feed;
pub mod html;
pub mod item;
pub mod jni;
pub mod json;
pub mod rank;
pub mod sources;
pub mod store;
pub mod text;
pub mod time;
pub mod url;
pub mod xml;

use std::collections::HashMap;
use std::path::Path;

use config::Config;
use events::{Event, EventLog};
use feed::FeedQuery;
use item::Item;
use json::Value;
use sources::Source;
use store::{SourceState, Store, Upsert};
use text::Analysis;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const USER_AGENT: &str = concat!("daily-gazette/", env!("CARGO_PKG_VERSION"));
pub const RETENTION: i64 = 90 * time::DAY;
const TIMEOUT_MS: u64 = 15_000;
const TRANSPORT_ERROR: i32 = 0;

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub id: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub timeout_ms: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    pub request_id: String,
    pub status: i32,
    pub final_url: String,
    pub headers: Vec<(String, String)>,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .rev()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct IngestReport {
    pub source: String,
    pub status: i32,
    pub parsed: usize,
    pub new: usize,
    pub updated: usize,
    pub error: Option<String>,
}

impl IngestReport {
    pub fn to_json(&self) -> Value {
        json::Obj::new()
            .put("source", &self.source)
            .put("status", self.status as i64)
            .put("parsed", self.parsed)
            .put("new", self.new)
            .put("updated", self.updated)
            .put("error", self.error.as_ref())
            .build()
    }
}

pub struct Core {
    store: Store,
    config: Config,
    events: EventLog,
    analysis: Option<Analysis>,
    learning: Option<rank::learn::Model>,
}

impl Core {
    pub fn open(dir: &Path) -> Result<Core, String> {
        let store = Store::open(dir).map_err(|e| format!("저장소를 열 수 없음: {e}"))?;
        let config_path = dir.join("config.json");
        let config = match std::fs::read_to_string(&config_path) {
            Ok(text) => {
                Config::from_json(&json::parse(&text).map_err(|e| format!("config.json: {e}"))?)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let c = Config::default();
                store::write_atomic(&config_path, json::to_string(&c.to_json()).as_bytes())
                    .map_err(|e| format!("config.json을 쓸 수 없음: {e}"))?;
                c
            }
            Err(e) => return Err(format!("config.json을 읽을 수 없음: {e}")),
        };
        let events =
            EventLog::open(dir).map_err(|e| format!("events.jsonl을 읽을 수 없음: {e}"))?;
        Ok(Core {
            store,
            config,
            events,
            analysis: None,
            learning: None,
        })
    }

    pub fn events(&self) -> &EventLog {
        &self.events
    }

    pub fn analysis(&mut self) -> &Analysis {
        self.analysis
            .get_or_insert_with(|| Analysis::build(self.store.items()))
    }

    pub fn record(&mut self, event: Event) -> Result<bool, String> {
        self.learning = None;
        self.events
            .record(event)
            .map_err(|e| format!("events.jsonl을 쓸 수 없음: {e}"))
    }

    pub fn set_config(&mut self, config: Config) -> Result<(), String> {
        store::write_atomic(
            &self.store.dir().join("config.json"),
            json::to_string(&config.to_json()).as_bytes(),
        )
        .map_err(|e| format!("config.json을 쓸 수 없음: {e}"))?;
        self.config = config;
        Ok(())
    }

    pub fn source_names(&self) -> HashMap<String, String> {
        self.sources()
            .into_iter()
            .map(|s| (s.key, s.name))
            .collect()
    }

    pub fn feed(&mut self, query: &FeedQuery, now: i64) -> Value {
        let saved = self.events.saved();
        let hidden = self.events.hidden();
        let names = self.source_names();
        let keywords = self.config.keywords.clone();
        let analysis = self
            .analysis
            .get_or_insert_with(|| Analysis::build(self.store.items()));
        let learning = self.learning.get_or_insert_with(|| {
            rank::learn::Model::train(self.store.items(), analysis, self.events.events())
        });
        let ctx = feed::Context {
            items: self.store.items(),
            analysis,
            keywords: &keywords,
            learning,
            events: self.events.events(),
            saved: &saved,
            hidden: &hidden,
            source_names: &names,
            now,
        };
        feed::page(&ctx, query)
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    pub fn items(&self) -> &[Item] {
        self.store.items()
    }

    pub fn sources(&self) -> Vec<Source> {
        self.config.sources()
    }

    pub fn fetch_plan(&self, now: i64, force: bool) -> Vec<Request> {
        self.sources()
            .into_iter()
            .filter_map(|s| {
                let st = self.store.state(&s.key);
                let due = force
                    || st.last_fetch == 0
                    || now.saturating_sub(st.last_fetch) >= s.min_interval;
                due.then(|| {
                    let mut headers = vec![("User-Agent".to_string(), USER_AGENT.to_string())];
                    if let Some(etag) = st.etag.filter(|_| !force) {
                        headers.push(("If-None-Match".to_string(), etag));
                    }
                    if let Some(lm) = st.last_modified.filter(|_| !force) {
                        headers.push(("If-Modified-Since".to_string(), lm));
                    }
                    Request {
                        id: s.key.clone(),
                        url: s.url.clone(),
                        headers,
                        timeout_ms: TIMEOUT_MS,
                    }
                })
            })
            .collect()
    }

    pub fn ingest(&mut self, resp: &Response, body: &[u8], now: i64) -> IngestReport {
        self.learning = None;
        let mut report = IngestReport {
            source: resp.request_id.clone(),
            status: resp.status,
            ..Default::default()
        };
        let Some(source) = self
            .sources()
            .into_iter()
            .find(|s| s.key == resp.request_id)
        else {
            report.error = Some("알 수 없는 요청".to_string());
            return report;
        };
        let mut st = self.store.state(&source.key);
        match resp.status {
            TRANSPORT_ERROR => {
                st.last_error = Some("전송 오류".to_string());
            }
            304 => {
                st.last_fetch = now;
                st.last_success = now;
                st.last_error = None;
            }
            200..=299 => {
                st.last_fetch = now;
                match std::str::from_utf8(body)
                    .map_err(|_| "UTF-8이 아님".to_string())
                    .and_then(|t| source.parse(t, now))
                {
                    Ok(items) => {
                        report.parsed = items.len();
                        let fresh = items
                            .into_iter()
                            .filter(|it| now.saturating_sub(it.published) <= RETENTION);
                        for it in fresh {
                            self.analysis = None;
                            self.learning = None;
                            match self.store.upsert(it) {
                                Upsert::New => report.new += 1,
                                Upsert::Updated => report.updated += 1,
                            }
                        }
                        st.last_success = now;
                        st.last_count = report.parsed;
                        st.last_error = None;
                        st.etag = resp.header("ETag").map(str::to_string);
                        st.last_modified = resp.header("Last-Modified").map(str::to_string);
                    }
                    Err(e) => st.last_error = Some(e),
                }
            }
            code => {
                st.last_fetch = now;
                st.last_error = Some(format!("HTTP {code}"));
            }
        }
        report.error = report.error.or_else(|| st.last_error.clone());
        self.store.set_state(&source.key, st);
        if let Err(e) = self.store.save() {
            report.error = Some(format!("저장 실패: {e}"));
        }
        report
    }

    pub fn prune(&mut self, now: i64) -> Result<usize, String> {
        self.learning = None;
        let n = self.store.prune(now, RETENTION, &self.events.saved());
        if n > 0 {
            self.analysis = None;
            self.learning = None;
        }
        self.store.save().map_err(|e| format!("저장 실패: {e}"))?;
        Ok(n)
    }

    pub fn source_states(&self) -> Vec<(Source, SourceState)> {
        self.sources()
            .into_iter()
            .map(|s| {
                let st = self.store.state(&s.key);
                (s, st)
            })
            .collect()
    }
}

impl Request {
    pub fn to_json(&self) -> Value {
        json::Obj::new()
            .put("id", &self.id)
            .put("url", &self.url)
            .put(
                "headers",
                Value::Obj(
                    self.headers
                        .iter()
                        .map(|(k, v)| (k.clone(), Value::from(v)))
                        .collect(),
                ),
            )
            .put("timeout_ms", self.timeout_ms as i64)
            .build()
    }
}

impl Response {
    pub fn from_json(v: &Value) -> Option<Response> {
        let headers = match v.get("headers") {
            Some(Value::Obj(m)) => m
                .iter()
                .filter_map(|(k, x)| Some((k.clone(), x.as_str()?.to_string())))
                .collect(),
            _ => Vec::new(),
        };
        Some(Response {
            request_id: v.str_at("request_id")?.to_string(),
            status: v.i64_at("status")? as i32,
            final_url: v.str_at("final_url").unwrap_or("").to_string(),
            headers,
        })
    }
}
