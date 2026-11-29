use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::json::{self, Obj, Value};
use crate::time::DAY;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    Impression,
    Open,
    Save,
    Unsave,
    Hide,
    Unhide,
    More,
    Less,
}

impl Action {
    pub fn as_str(self) -> &'static str {
        match self {
            Action::Impression => "impression",
            Action::Open => "open",
            Action::Save => "save",
            Action::Unsave => "unsave",
            Action::Hide => "hide",
            Action::Unhide => "unhide",
            Action::More => "more",
            Action::Less => "less",
        }
    }

    pub fn parse(s: &str) -> Option<Action> {
        Some(match s {
            "impression" => Action::Impression,
            "open" => Action::Open,
            "save" => Action::Save,
            "unsave" => Action::Unsave,
            "hide" => Action::Hide,
            "unhide" => Action::Unhide,
            "more" => Action::More,
            "less" => Action::Less,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub item_id: String,
    pub action: Action,
    pub at: i64,
}

impl Event {
    pub fn to_json(&self) -> Value {
        Obj::new()
            .put("item_id", &self.item_id)
            .put("action", self.action.as_str())
            .put("at", self.at)
            .build()
    }

    pub fn from_json(v: &Value, default_at: i64) -> Option<Event> {
        let item_id = v.str_at("item_id")?.trim();
        if item_id.is_empty() {
            return None;
        }
        Some(Event {
            item_id: item_id.to_string(),
            action: Action::parse(v.str_at("action")?)?,
            at: v.i64_at("at").unwrap_or(default_at),
        })
    }
}

pub struct EventLog {
    path: PathBuf,
    events: Vec<Event>,
    impressions: HashSet<(String, i64)>,
}

impl EventLog {
    pub fn open(dir: &Path) -> io::Result<EventLog> {
        let path = dir.join("events.jsonl");
        let mut log = EventLog {
            path,
            events: Vec::new(),
            impressions: HashSet::new(),
        };
        match fs::read_to_string(&log.path) {
            Ok(text) => {
                for line in text.lines() {
                    if let Some(e) = json::parse(line).ok().and_then(|v| Event::from_json(&v, 0)) {
                        log.remember(e);
                    }
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        Ok(log)
    }

    fn remember(&mut self, e: Event) {
        if e.action == Action::Impression {
            self.impressions
                .insert((e.item_id.clone(), e.at.div_euclid(DAY)));
        }
        self.events.push(e);
    }

    pub fn record(&mut self, e: Event) -> io::Result<bool> {
        if e.action == Action::Impression
            && self
                .impressions
                .contains(&(e.item_id.clone(), e.at.div_euclid(DAY)))
        {
            return Ok(false);
        }
        let mut line = json::to_string(&e.to_json());
        line.push('\n');
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        f.write_all(line.as_bytes())?;
        self.remember(e);
        Ok(true)
    }

    pub fn events(&self) -> &[Event] {
        &self.events
    }

    fn latest_toggle(&self, on: Action, off: Action) -> HashSet<String> {
        let mut state: HashMap<&str, bool> = HashMap::new();
        for e in &self.events {
            if e.action == on {
                state.insert(&e.item_id, true);
            } else if e.action == off {
                state.insert(&e.item_id, false);
            }
        }
        state
            .into_iter()
            .filter(|(_, v)| *v)
            .map(|(k, _)| k.to_string())
            .collect()
    }

    pub fn saved(&self) -> HashSet<String> {
        self.latest_toggle(Action::Save, Action::Unsave)
    }

    pub fn hidden(&self) -> HashSet<String> {
        self.latest_toggle(Action::Hide, Action::Unhide)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("gazette-events-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn ev(id: &str, action: Action, at: i64) -> Event {
        Event {
            item_id: id.into(),
            action,
            at,
        }
    }

    #[test]
    fn toggles_follow_the_latest_event_and_survive_reopen() {
        let dir = temp_dir("toggle");
        let mut log = EventLog::open(&dir).unwrap();
        log.record(ev("a", Action::Save, 1)).unwrap();
        log.record(ev("b", Action::Save, 2)).unwrap();
        log.record(ev("a", Action::Unsave, 3)).unwrap();
        log.record(ev("c", Action::Hide, 4)).unwrap();
        let back = EventLog::open(&dir).unwrap();
        assert_eq!(back.saved(), ["b".to_string()].into());
        assert_eq!(back.hidden(), ["c".to_string()].into());
        assert_eq!(back.events().len(), 4);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn one_impression_per_item_per_day() {
        let dir = temp_dir("impression");
        let mut log = EventLog::open(&dir).unwrap();
        assert!(log.record(ev("a", Action::Impression, 10)).unwrap());
        assert!(!log.record(ev("a", Action::Impression, 20)).unwrap());
        assert!(log.record(ev("a", Action::Impression, DAY + 5)).unwrap());
        assert!(log.record(ev("b", Action::Impression, 20)).unwrap());
        let mut back = EventLog::open(&dir).unwrap();
        assert!(!back.record(ev("a", Action::Impression, DAY + 6)).unwrap());
        assert_eq!(back.events().len(), 3);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_events_with_default_time() {
        let v = json::parse(r#"{"item_id":"x","action":"more"}"#).unwrap();
        assert_eq!(Event::from_json(&v, 9), Some(ev("x", Action::More, 9)));
        assert!(
            Event::from_json(
                &json::parse(r#"{"item_id":"x","action":"zap"}"#).unwrap(),
                0
            )
            .is_none()
        );
        assert!(
            Event::from_json(
                &json::parse(r#"{"item_id":" ","action":"open"}"#).unwrap(),
                0
            )
            .is_none()
        );
    }
}
