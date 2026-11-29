#![allow(clippy::missing_safety_doc)]

use std::ffi::{CStr, CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::ptr;

use crate::config::Config;
use crate::events::Event;
use crate::feed::FeedQuery;
use crate::json::{self, Obj, Value};
use crate::{Core, Response};

pub struct GzCore {
    core: Core,
}

fn error(msg: impl Into<String>) -> Value {
    Obj::new().put("error", msg.into()).build()
}

fn into_c(v: Value) -> *mut c_char {
    CString::new(json::to_string(&v))
        .or_else(|_| CString::new(json::to_string(&error("응답에 NUL 문자가 있음"))))
        .map_or(ptr::null_mut(), CString::into_raw)
}

fn guard(f: impl FnOnce() -> Result<Value, String>) -> *mut c_char {
    let v = match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => error(e),
        Err(_) => error("코어 내부 오류(panic)"),
    };
    into_c(v)
}

unsafe fn text<'a>(p: *const c_char) -> Result<&'a str, String> {
    if p.is_null() {
        return Err("NULL 문자열".to_string());
    }
    unsafe { CStr::from_ptr(p) }
        .to_str()
        .map_err(|_| "UTF-8이 아님".to_string())
}

unsafe fn json_arg(p: *const c_char) -> Result<Value, String> {
    json::parse(unsafe { text(p) }?).map_err(|e| e.to_string())
}

unsafe fn core_mut<'a>(p: *mut GzCore) -> Result<&'a mut Core, String> {
    unsafe { p.as_mut() }
        .map(|g| &mut g.core)
        .ok_or_else(|| "NULL 코어".to_string())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gz_open(data_dir: *const c_char) -> *mut GzCore {
    let opened = catch_unwind(AssertUnwindSafe(|| {
        let dir = unsafe { text(data_dir) }.ok()?;
        Core::open(Path::new(dir)).ok()
    }));
    match opened {
        Ok(Some(core)) => Box::into_raw(Box::new(GzCore { core })),
        _ => ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gz_close(core: *mut GzCore) {
    if !core.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(core) })));
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gz_string_free(s: *mut c_char) {
    if !s.is_null() {
        drop(unsafe { CString::from_raw(s) });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gz_fetch_plan(core: *mut GzCore, now: i64, force: bool) -> *mut c_char {
    guard(|| {
        let core = unsafe { core_mut(core) }?;
        let requests: Vec<Value> = core
            .fetch_plan(now, force)
            .iter()
            .map(|r| r.to_json())
            .collect();
        Ok(Obj::new().put("requests", requests).build())
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gz_ingest(
    core: *mut GzCore,
    response_json: *const c_char,
    body: *const u8,
    len: usize,
    now: i64,
) -> *mut c_char {
    guard(|| {
        let core = unsafe { core_mut(core) }?;
        let resp = Response::from_json(&unsafe { json_arg(response_json) }?)
            .ok_or("응답 JSON 형식이 아님")?;
        let bytes: &[u8] = if body.is_null() || len == 0 {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(body, len) }
        };
        let report = core.ingest(&resp, bytes, now);
        core.prune(now)?;
        Ok(report.to_json())
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gz_feed(
    core: *mut GzCore,
    query_json: *const c_char,
    now: i64,
) -> *mut c_char {
    guard(|| {
        let core = unsafe { core_mut(core) }?;
        let query = if query_json.is_null() {
            FeedQuery::default()
        } else {
            FeedQuery::from_json(&unsafe { json_arg(query_json) }?)?
        };
        Ok(core.feed(&query, now))
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gz_event(
    core: *mut GzCore,
    event_json: *const c_char,
    now: i64,
) -> *mut c_char {
    guard(|| {
        let core = unsafe { core_mut(core) }?;
        let event = Event::from_json(&unsafe { json_arg(event_json) }?, now)
            .ok_or("이벤트 JSON 형식이 아님")?;
        let recorded = core.record(event)?;
        Ok(Obj::new().put("recorded", recorded).build())
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gz_config(core: *mut GzCore) -> *mut c_char {
    guard(|| Ok(unsafe { core_mut(core) }?.config().to_json()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gz_set_config(
    core: *mut GzCore,
    config_json: *const c_char,
) -> *mut c_char {
    guard(|| {
        let core = unsafe { core_mut(core) }?;
        let config = Config::from_json(&unsafe { json_arg(config_json) }?);
        core.set_config(config)?;
        Ok(core.config().to_json())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn take(p: *mut c_char) -> Value {
        assert!(!p.is_null());
        let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string();
        unsafe { gz_string_free(p) };
        json::parse(&s).unwrap()
    }

    fn cstr(s: &str) -> CString {
        CString::new(s).unwrap()
    }

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("gazette-ffi-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    const NOW: i64 = 1_795_928_400;

    #[test]
    fn full_round_trip_through_the_c_abi() {
        let dir = temp_dir("roundtrip");
        let path = cstr(dir.to_str().unwrap());
        let core = unsafe { gz_open(path.as_ptr()) };
        assert!(!core.is_null());

        let plan = take(unsafe { gz_fetch_plan(core, NOW, false) });
        let requests = plan.array_at("requests").unwrap();
        assert!(requests.iter().any(|r| r.str_at("id") == Some("hn")));

        let body = std::fs::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/hn_front.json"),
        )
        .unwrap();
        let resp =
            cstr(r#"{"request_id":"hn","status":200,"final_url":"","headers":{"ETag":"\"1\""}}"#);
        let report =
            take(unsafe { gz_ingest(core, resp.as_ptr(), body.as_ptr(), body.len(), NOW) });
        assert_eq!(report.i64_at("new"), Some(30));
        assert_eq!(report.get("error"), Some(&Value::Null));

        let feed = take(unsafe { gz_feed(core, ptr::null(), NOW + 60) });
        let first = feed.array_at("items").unwrap()[0]
            .str_at("id")
            .unwrap()
            .to_string();

        let event = cstr(&format!(r#"{{"item_id":"{first}","action":"save"}}"#));
        assert_eq!(
            take(unsafe { gz_event(core, event.as_ptr(), NOW + 61) }).bool_at("recorded"),
            Some(true)
        );
        let saved_query = cstr(r#"{"tab":"saved"}"#);
        let saved = take(unsafe { gz_feed(core, saved_query.as_ptr(), NOW + 62) });
        assert_eq!(
            saved.array_at("items").unwrap()[0].str_at("id"),
            Some(first.as_str())
        );

        let config = take(unsafe { gz_config(core) });
        assert!(config.bool_at("hacker_news").unwrap());
        let update = cstr(r#"{"hacker_news":false,"keywords":["agent"]}"#);
        let updated = take(unsafe { gz_set_config(core, update.as_ptr()) });
        assert_eq!(updated.bool_at("hacker_news"), Some(false));
        assert_eq!(updated.strings_at("keywords"), vec!["agent"]);
        unsafe { gz_close(core) };

        let reopened = unsafe { gz_open(path.as_ptr()) };
        let config = take(unsafe { gz_config(reopened) });
        assert_eq!(config.strings_at("keywords"), vec!["agent"]);
        unsafe { gz_close(reopened) };
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ingest_prunes_old_items_but_preserves_saved_items() {
        let dir = temp_dir("retention");
        let path = cstr(dir.to_str().unwrap());
        let core = unsafe { gz_open(path.as_ptr()) };
        let body = include_bytes!("../../tests/fixtures/hn_front.json");
        let response = cstr(r#"{"request_id":"hn","status":200,"final_url":"","headers":{}}"#);
        take(unsafe { gz_ingest(core, response.as_ptr(), body.as_ptr(), body.len(), NOW) });
        let feed = take(unsafe { gz_feed(core, ptr::null(), NOW) });
        let id = feed.array_at("items").unwrap()[0].str_at("id").unwrap();
        let event = cstr(&format!(r#"{{"item_id":"{id}","action":"save"}}"#));
        take(unsafe { gz_event(core, event.as_ptr(), NOW) });
        let unchanged = cstr(r#"{"request_id":"hn","status":304,"final_url":"","headers":{}}"#);
        let later = NOW + 100 * crate::time::DAY;
        take(unsafe { gz_ingest(core, unchanged.as_ptr(), ptr::null(), 0, later) });
        assert_eq!(unsafe { &*core }.core.items().len(), 1);
        unsafe { gz_close(core) };
        let reopened = unsafe { gz_open(path.as_ptr()) };
        assert_eq!(unsafe { &*reopened }.core.items()[0].id, id);
        unsafe { gz_close(reopened) };
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn bad_inputs_become_errors_not_crashes() {
        assert!(unsafe { gz_open(ptr::null()) }.is_null());
        let err = take(unsafe { gz_feed(ptr::null_mut(), ptr::null(), 0) });
        assert_eq!(err.str_at("error"), Some("NULL 코어"));
        unsafe { gz_close(ptr::null_mut()) };
        unsafe { gz_string_free(ptr::null_mut()) };

        let dir = temp_dir("bad");
        let path = cstr(dir.to_str().unwrap());
        let core = unsafe { gz_open(path.as_ptr()) };
        let not_json = cstr("not json");
        assert!(
            take(unsafe { gz_ingest(core, not_json.as_ptr(), ptr::null(), 0, 0) })
                .str_at("error")
                .is_some()
        );
        let bad_tab = cstr(r#"{"tab":"nope"}"#);
        assert!(
            take(unsafe { gz_feed(core, bad_tab.as_ptr(), 0) })
                .str_at("error")
                .is_some()
        );
        let bad_event = cstr(r#"{"item_id":"x","action":"explode"}"#);
        assert!(
            take(unsafe { gz_event(core, bad_event.as_ptr(), 0) })
                .str_at("error")
                .is_some()
        );
        let invalid_utf8 = [0xffu8, 0xfe, 0];
        let raw = invalid_utf8.as_ptr() as *const c_char;
        assert_eq!(
            take(unsafe { gz_config_set_raw(core, raw) }).str_at("error"),
            Some("UTF-8이 아님")
        );
        unsafe { gz_close(core) };
        let _ = std::fs::remove_dir_all(&dir);
    }

    unsafe fn gz_config_set_raw(core: *mut GzCore, raw: *const c_char) -> *mut c_char {
        unsafe { gz_set_config(core, raw) }
    }
}
