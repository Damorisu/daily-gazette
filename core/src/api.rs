use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use crate::config::Config;
use crate::events::Event;
use crate::feed::FeedQuery;
use crate::json::{self, Obj, Value};
use crate::{Core, Response};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    FetchPlan,
    Ingest,
    Feed,
    Event,
    Config,
    SetConfig,
}

impl Op {
    pub fn from_code(code: i32) -> Option<Op> {
        Some(match code {
            1 => Op::FetchPlan,
            2 => Op::Ingest,
            3 => Op::Feed,
            4 => Op::Event,
            5 => Op::Config,
            6 => Op::SetConfig,
            _ => return None,
        })
    }

    pub fn code(self) -> i32 {
        match self {
            Op::FetchPlan => 1,
            Op::Ingest => 2,
            Op::Feed => 3,
            Op::Event => 4,
            Op::Config => 5,
            Op::SetConfig => 6,
        }
    }
}

pub fn error(msg: impl Into<String>) -> Value {
    Obj::new().put("error", msg.into()).build()
}

fn optional(arg: &[u8]) -> Result<Option<Value>, String> {
    if arg.is_empty() {
        return Ok(None);
    }
    let text = std::str::from_utf8(arg).map_err(|_| "UTF-8이 아님".to_string())?;
    json::parse(text).map(Some).map_err(|e| e.to_string())
}

fn required(arg: &[u8]) -> Result<Value, String> {
    optional(arg)?.ok_or_else(|| "인자가 필요함".to_string())
}

pub fn call(
    core: &mut Core,
    op: Op,
    arg: &[u8],
    body: &[u8],
    now: i64,
    flag: bool,
) -> Result<Value, String> {
    match op {
        Op::FetchPlan => {
            let requests: Vec<Value> = core
                .fetch_plan(now, flag)
                .iter()
                .map(|r| r.to_json())
                .collect();
            Ok(Obj::new().put("requests", requests).build())
        }
        Op::Ingest => {
            let resp = Response::from_json(&required(arg)?).ok_or("응답 JSON 형식이 아님")?;
            let report = core.ingest(&resp, body, now);
            core.prune(now)?;
            Ok(report.to_json())
        }
        Op::Feed => {
            let query = match optional(arg)? {
                Some(v) => FeedQuery::from_json(&v)?,
                None => FeedQuery::default(),
            };
            Ok(core.feed(&query, now))
        }
        Op::Event => {
            let event = Event::from_json(&required(arg)?, now).ok_or("이벤트 JSON 형식이 아님")?;
            let recorded = core.record(event)?;
            Ok(Obj::new().put("recorded", recorded).build())
        }
        Op::Config => Ok(core.config().to_json()),
        Op::SetConfig => {
            core.set_config(Config::from_json(&required(arg)?))?;
            Ok(core.config().to_json())
        }
    }
}

pub fn respond(
    core: &mut Core,
    code: i32,
    arg: &[u8],
    body: &[u8],
    now: i64,
    flag: bool,
) -> String {
    let result = catch_unwind(AssertUnwindSafe(|| {
        let op = Op::from_code(code).ok_or_else(|| format!("모르는 연산: {code}"))?;
        call(core, op, arg, body, now, flag)
    }));
    let value = match result {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => error(e),
        Err(_) => error("코어 내부 오류(panic)"),
    };
    json::to_string(&value)
}

pub fn open(dir: &[u8]) -> Option<Core> {
    catch_unwind(|| {
        let dir = std::str::from_utf8(dir).ok().filter(|d| !d.is_empty())?;
        Core::open(Path::new(dir)).ok()
    })
    .ok()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const NOW: i64 = 1_795_928_400;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("gazette-api-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn run(core: &mut Core, op: Op, arg: &str, body: &[u8], now: i64) -> Value {
        json::parse(&respond(core, op.code(), arg.as_bytes(), body, now, false)).unwrap()
    }

    #[test]
    fn op_codes_round_trip() {
        for op in [
            Op::FetchPlan,
            Op::Ingest,
            Op::Feed,
            Op::Event,
            Op::Config,
            Op::SetConfig,
        ] {
            assert_eq!(Op::from_code(op.code()), Some(op));
        }
        assert_eq!(Op::from_code(0), None);
    }

    #[test]
    fn full_round_trip() {
        let dir = temp_dir("roundtrip");
        let mut core = open(dir.to_str().unwrap().as_bytes()).unwrap();
        let plan = run(&mut core, Op::FetchPlan, "", b"", NOW);
        assert!(
            plan.array_at("requests")
                .unwrap()
                .iter()
                .any(|r| r.str_at("id") == Some("hn"))
        );

        let body = include_bytes!("../../tests/fixtures/hn_front.json");
        let report = run(
            &mut core,
            Op::Ingest,
            r#"{"request_id":"hn","status":200,"final_url":"","headers":{}}"#,
            body,
            NOW,
        );
        assert_eq!(report.i64_at("new"), Some(30));

        let feed = run(&mut core, Op::Feed, "", b"", NOW + 60);
        let first = feed.array_at("items").unwrap()[0]
            .str_at("id")
            .unwrap()
            .to_string();
        let saved = run(
            &mut core,
            Op::Event,
            &format!(r#"{{"item_id":"{first}","action":"save"}}"#),
            b"",
            NOW + 61,
        );
        assert_eq!(saved.bool_at("recorded"), Some(true));
        let saved_tab = run(&mut core, Op::Feed, r#"{"tab":"saved"}"#, b"", NOW + 62);
        assert_eq!(
            saved_tab.array_at("items").unwrap()[0].str_at("id"),
            Some(first.as_str())
        );

        let updated = run(
            &mut core,
            Op::SetConfig,
            r#"{"keywords":["에이전트😀"]}"#,
            b"",
            NOW,
        );
        assert_eq!(updated.strings_at("keywords"), vec!["에이전트😀"]);
        drop(core);
        let mut reopened = open(dir.to_str().unwrap().as_bytes()).unwrap();
        assert_eq!(
            run(&mut reopened, Op::Config, "", b"", NOW).strings_at("keywords"),
            vec!["에이전트😀"]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ingest_prunes_old_items_but_preserves_saved_items() {
        let dir = temp_dir("retention");
        let mut core = open(dir.to_str().unwrap().as_bytes()).unwrap();
        let body = include_bytes!("../../tests/fixtures/hn_front.json");
        run(
            &mut core,
            Op::Ingest,
            r#"{"request_id":"hn","status":200,"final_url":"","headers":{}}"#,
            body,
            NOW,
        );
        let feed = run(&mut core, Op::Feed, "", b"", NOW);
        let id = feed.array_at("items").unwrap()[0]
            .str_at("id")
            .unwrap()
            .to_string();
        run(
            &mut core,
            Op::Event,
            &format!(r#"{{"item_id":"{id}","action":"save"}}"#),
            b"",
            NOW,
        );
        let later = NOW + 100 * crate::time::DAY;
        run(
            &mut core,
            Op::Ingest,
            r#"{"request_id":"hn","status":304,"final_url":"","headers":{}}"#,
            b"",
            later,
        );
        assert_eq!(core.items().len(), 1);
        assert_eq!(core.items()[0].id, id);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bad_inputs_become_errors() {
        let dir = temp_dir("bad");
        let mut core = open(dir.to_str().unwrap().as_bytes()).unwrap();
        assert!(
            run(&mut core, Op::Ingest, "not json", b"", 0)
                .str_at("error")
                .is_some()
        );
        assert!(
            run(&mut core, Op::Ingest, "", b"", 0)
                .str_at("error")
                .is_some()
        );
        assert!(
            run(&mut core, Op::Feed, r#"{"tab":"nope"}"#, b"", 0)
                .str_at("error")
                .is_some()
        );
        assert!(
            run(
                &mut core,
                Op::Event,
                r#"{"item_id":"x","action":"explode"}"#,
                b"",
                0
            )
            .str_at("error")
            .is_some()
        );
        let invalid = respond(
            &mut core,
            Op::SetConfig.code(),
            &[0xff, 0xfe],
            b"",
            0,
            false,
        );
        assert_eq!(
            json::parse(&invalid).unwrap().str_at("error"),
            Some("UTF-8이 아님")
        );
        let unknown = respond(&mut core, 99, b"", b"", 0, false);
        assert_eq!(
            json::parse(&unknown).unwrap().str_at("error"),
            Some("모르는 연산: 99")
        );
        assert!(open(b"").is_none());
        assert!(open(&[0xff]).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
