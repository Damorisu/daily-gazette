use gazette_core::{
    Core, Request, Response, api,
    json::{self, Obj, Value},
};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use ureq::ResponseExt;

pub struct Engine {
    dir: PathBuf,
    core: Mutex<Option<Core>>,
    refresh: Mutex<()>,
}

static ENGINE: OnceLock<Arc<Engine>> = OnceLock::new();
static INIT: Mutex<()> = Mutex::new(());

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

pub fn global(dir: &Path) -> Result<Arc<Engine>, String> {
    let _guard = INIT.lock().map_err(|e| e.to_string())?;
    if let Some(engine) = ENGINE.get() {
        if engine.dir != dir {
            return Err("다른 저장소가 이미 열려 있음".into());
        }
        return Ok(engine.clone());
    }
    let engine = Arc::new(Engine::open(dir)?);
    let _ = ENGINE.set(engine.clone());
    Ok(engine)
}

const BACKUP_FILES: [&str; 4] = ["config.json", "events.jsonl", "items.jsonl", "state.json"];

fn recover_import(dir: &Path) -> Result<(), String> {
    let journal = dir.join("import-rollback.json");
    let text = match std::fs::read_to_string(&journal) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.to_string()),
    };
    let value = json::parse(&text).map_err(|e| e.to_string())?;
    for name in BACKUP_FILES {
        let path = dir.join(name);
        match value.get(name) {
            Some(Value::Str(text)) => gazette_core::store::write_atomic(&path, text.as_bytes())
                .map_err(|e| e.to_string())?,
            Some(Value::Null) => match std::fs::remove_file(path) {
                Ok(()) => (),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                Err(e) => return Err(e.to_string()),
            },
            _ => return Err("잘못된 백업 복구 기록".into()),
        }
    }
    std::fs::remove_file(journal).map_err(|e| e.to_string())
}

impl Engine {
    pub fn open(dir: &Path) -> Result<Self, String> {
        recover_import(dir)?;
        Ok(Self {
            dir: dir.into(),
            core: Mutex::new(Some(Core::open(dir)?)),
            refresh: Mutex::new(()),
        })
    }

    pub fn with_core<T>(
        &self,
        f: impl FnOnce(&mut Core) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut core = self.core.lock().map_err(|e| e.to_string())?;
        f(core.as_mut().ok_or("저장소가 닫혀 있음")?)
    }

    pub fn call(&self, op: api::Op, arg: &[u8]) -> Result<Value, String> {
        self.with_core(|core| api::call(core, op, arg, &[], now(), false))
    }

    pub fn refresh_due(&self) -> bool {
        self.with_core(|core| {
            Ok(core
                .source_states()
                .iter()
                .map(|(_, state)| state.last_fetch)
                .max()
                .unwrap_or(0)
                <= now() - 1800)
        })
        .unwrap_or(false)
    }

    pub fn refresh(&self, force: bool) -> Result<Value, String> {
        let _refresh = self.refresh.lock().map_err(|e| e.to_string())?;
        let plan = self.with_core(|core| Ok(core.fetch_plan(now(), force)))?;
        let responses = std::thread::scope(|scope| {
            let workers: Vec<_> = plan
                .into_iter()
                .map(|request| scope.spawn(move || download(request)))
                .collect();
            workers
                .into_iter()
                .map(|w| w.join().map_err(|_| "받기 스레드 오류".to_string()))
                .collect::<Result<Vec<_>, _>>()
        })?;
        self.with_core(|core| {
            let mut new = 0usize;
            let failures: Vec<Value> = responses
                .into_iter()
                .filter_map(|(response, body)| {
                    let report = core.ingest(&response, &body, now());
                    new += report.new;
                    report.error.as_ref().map(|_| report.to_json())
                })
                .collect();
            core.prune(now())?;
            Ok(Obj::new().put("failures", failures).put("new", new).build())
        })
    }

    pub fn export_backup(&self) -> Result<Value, String> {
        self.with_core(|core| {
            let saved = core.events().saved();
            let events = core
                .events()
                .events()
                .iter()
                .map(|e| json::to_string(&e.to_json()) + "\n")
                .collect::<String>();
            let items = core
                .items()
                .iter()
                .filter(|item| saved.contains(&item.id))
                .map(|item| json::to_string(&item.to_json()) + "\n")
                .collect::<String>();
            Ok(Obj::new()
                .put("version", 1i64)
                .put("config", core.config().to_json())
                .put("events", events)
                .put("saved_items", items)
                .build())
        })
    }

    pub fn import_backup(&self, backup: &Value) -> Result<Value, String> {
        if backup.i64_at("version") != Some(1) {
            return Err("지원하지 않는 백업 버전".into());
        }
        let config = backup.get("config").ok_or("설정이 없음")?;
        let events = backup.str_at("events").ok_or("행동 기록이 없음")?;
        let items = backup.str_at("saved_items").ok_or("저장 항목이 없음")?;
        for line in events.lines().filter(|l| !l.is_empty()) {
            let value = json::parse(line).map_err(|e| e.to_string())?;
            gazette_core::events::Event::from_json(&value, now()).ok_or("잘못된 행동 기록")?;
        }
        for line in items.lines().filter(|l| !l.is_empty()) {
            let value = json::parse(line).map_err(|e| e.to_string())?;
            gazette_core::item::Item::from_json(&value).ok_or("잘못된 저장 항목")?;
        }
        if !matches!(config, Value::Obj(_)) {
            return Err("잘못된 설정".into());
        }
        let _refresh = self.refresh.lock().map_err(|e| e.to_string())?;
        let mut slot = self.core.lock().map_err(|e| e.to_string())?;
        let replacements = [
            ("config.json", json::to_string(config)),
            ("events.jsonl", events.into()),
            ("items.jsonl", items.into()),
            ("state.json", "{}".into()),
        ];
        let mut previous = Obj::new();
        for name in BACKUP_FILES {
            let text = match std::fs::read_to_string(self.dir.join(name)) {
                Ok(text) => Some(text),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(e.to_string()),
            };
            previous = previous.put(name, text);
        }
        let journal = self.dir.join("import-rollback.json");
        gazette_core::store::write_atomic(&journal, json::to_string(&previous.build()).as_bytes())
            .map_err(|e| e.to_string())?;
        slot.take();
        let result = (|| {
            for (name, bytes) in &replacements {
                gazette_core::store::write_atomic(&self.dir.join(name), bytes.as_bytes())
                    .map_err(|e| e.to_string())?;
            }
            *slot = Some(Core::open(&self.dir)?);
            std::fs::remove_file(&journal).map_err(|e| e.to_string())?;
            Ok(Obj::new().put("ok", true).build())
        })();
        if result.is_err() {
            slot.take();
            recover_import(&self.dir).map_err(|e| format!("백업 복구 실패: {e}"))?;
            *slot = Some(Core::open(&self.dir)?);
        }
        result
    }
}

pub fn download(request: Request) -> (Response, Vec<u8>) {
    let mut response = Response {
        request_id: request.id,
        status: 0,
        final_url: request.url.clone(),
        headers: Vec::new(),
    };
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_millis(request.timeout_ms)))
        .http_status_as_error(false)
        .build();
    let agent: ureq::Agent = config.into();
    let mut call = agent.get(&request.url);
    for (key, value) in &request.headers {
        call = call.header(key, value);
    }
    if let Ok(mut received) = call.call() {
        response.status = received.status().as_u16() as i32;
        response.final_url = received.get_uri().to_string();
        response.headers = received
            .headers()
            .iter()
            .filter_map(|(k, v)| Some((k.to_string(), v.to_str().ok()?.into())))
            .collect();
        match received
            .body_mut()
            .with_config()
            .limit(16 * 1024 * 1024)
            .read_to_vec()
        {
            Ok(body) => return (response, body),
            Err(_) => response.status = 0,
        }
    }
    (response, Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gazette_core::{
        events::{Action, Event},
        feed::{FeedQuery, Tab},
    };
    use std::{
        io::{Read, Write},
        net::TcpListener,
        sync::atomic::{AtomicUsize, Ordering},
    };

    static NEXT: AtomicUsize = AtomicUsize::new(0);
    struct Directory(PathBuf);
    impl Directory {
        fn new() -> Self {
            Self(std::env::temp_dir().join(format!(
                "gazette-app-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            )))
        }
    }
    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn backup_round_trip_and_invalid_import_preserve_store() {
        let a = Directory::new();
        let b = Directory::new();
        let engine = Engine::open(&a.0).unwrap();
        engine
            .with_core(|core| {
                core.ingest(
                    &Response {
                        request_id: "hn".into(),
                        status: 200,
                        final_url: String::new(),
                        headers: vec![],
                    },
                    include_bytes!("../../tests/fixtures/hn_front.json"),
                    1_795_928_400,
                );
                assert!(!core.items().is_empty());
                core.record(Event {
                    item_id: core.items()[0].id.clone(),
                    action: Action::Save,
                    at: now(),
                })?;
                let mut config = core.config().clone();
                config.keywords = vec!["한글😀".into()];
                core.set_config(config)
            })
            .unwrap();
        let backup = engine.export_backup().unwrap();
        let restored = Engine::open(&b.0).unwrap();
        restored.import_backup(&backup).unwrap();
        assert_eq!(restored.export_backup().unwrap(), backup);
        assert!(
            restored
                .import_backup(&Obj::new().put("version", 2i64).build())
                .is_err()
        );
        assert_eq!(restored.export_backup().unwrap(), backup);
        restored
            .with_core(|core| {
                assert_eq!(
                    core.feed(
                        &FeedQuery {
                            tab: Tab::Saved,
                            ..Default::default()
                        },
                        now()
                    )
                    .i64_at("count"),
                    Some(1)
                );
                Ok(())
            })
            .unwrap();
        drop(restored);
        assert_eq!(Engine::open(&b.0).unwrap().export_backup().unwrap(), backup);
    }

    #[test]
    fn interrupted_import_restores_all_files_before_open() {
        let dir = Directory::new();
        let engine = Engine::open(&dir.0).unwrap();
        let backup = engine.export_backup().unwrap();
        let mut previous = Obj::new();
        for name in BACKUP_FILES {
            previous = previous.put(name, std::fs::read_to_string(dir.0.join(name)).ok());
        }
        gazette_core::store::write_atomic(
            &dir.0.join("import-rollback.json"),
            json::to_string(&previous.build()).as_bytes(),
        )
        .unwrap();
        std::fs::write(dir.0.join("config.json"), "{}").unwrap();
        std::fs::write(dir.0.join("events.jsonl"), "incomplete").unwrap();
        drop(engine);
        let restored = Engine::open(&dir.0).unwrap();
        assert_eq!(restored.export_backup().unwrap(), backup);
        assert!(!dir.0.join("import-rollback.json").exists());
    }

    #[test]
    fn concurrent_events_are_not_lost() {
        let dir = Directory::new();
        let engine = Arc::new(Engine::open(&dir.0).unwrap());
        std::thread::scope(|scope| {
            for index in 0..20 {
                let engine = engine.clone();
                scope.spawn(move || {
                    let arg = Obj::new()
                        .put("item_id", format!("item-{index}"))
                        .put("action", "save")
                        .build();
                    engine
                        .call(api::Op::Event, json::to_string(&arg).as_bytes())
                        .unwrap();
                    engine.call(api::Op::Feed, b"{}").unwrap();
                });
            }
        });
        engine
            .with_core(|core| {
                assert_eq!(core.events().saved().len(), 20);
                Ok(())
            })
            .unwrap();
    }

    fn request(url: String) -> Request {
        Request {
            id: "test".into(),
            url,
            headers: vec![("If-None-Match".into(), "test-etag".into())],
            timeout_ms: 1000,
        }
    }

    #[test]
    fn transport_preserves_status_headers_and_body() {
        for status in [200, 304, 503] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/feed", listener.local_addr().unwrap());
            let worker = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut bytes = [0; 4096];
                let count = stream.read(&mut bytes).unwrap();
                assert!(
                    String::from_utf8_lossy(&bytes[..count])
                        .to_ascii_lowercase()
                        .contains("if-none-match: test-etag")
                );
                let body = if status == 304 { "" } else { "feed" };
                write!(stream, "HTTP/1.1 {status} OK\r\nETag: next\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            });
            let (response, body) = download(request(url));
            worker.join().unwrap();
            assert_eq!(response.status, status);
            assert_eq!(response.header("etag"), Some("next"));
            assert_eq!(
                body,
                if status == 304 {
                    b"".as_slice()
                } else {
                    b"feed".as_slice()
                }
            );
        }
    }

    #[test]
    fn transport_failure_has_status_zero() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        let (response, body) = download(request(format!("http://{address}/")));
        assert_eq!(response.status, 0);
        assert!(body.is_empty());
    }
}
