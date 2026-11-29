use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::item::Item;
use crate::json::{self, Obj, Value};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SourceState {
    pub last_fetch: i64,
    pub last_success: i64,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub last_error: Option<String>,
    pub last_count: usize,
}

impl SourceState {
    fn to_json(&self) -> Value {
        Obj::new()
            .put("last_fetch", self.last_fetch)
            .put("last_success", self.last_success)
            .put("etag", self.etag.as_ref())
            .put("last_modified", self.last_modified.as_ref())
            .put("last_error", self.last_error.as_ref())
            .put("last_count", self.last_count)
            .build()
    }

    fn from_json(v: &Value) -> SourceState {
        SourceState {
            last_fetch: v.i64_at("last_fetch").unwrap_or(0),
            last_success: v.i64_at("last_success").unwrap_or(0),
            etag: v.str_at("etag").map(str::to_string),
            last_modified: v.str_at("last_modified").map(str::to_string),
            last_error: v.str_at("last_error").map(str::to_string),
            last_count: v.i64_at("last_count").unwrap_or(0).max(0) as usize,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Upsert {
    New,
    Updated,
}

pub struct Store {
    dir: PathBuf,
    items: Vec<Item>,
    index: HashMap<String, usize>,
    states: BTreeMap<String, SourceState>,
    pub skipped_lines: usize,
}

impl Store {
    pub fn open(dir: &Path) -> io::Result<Store> {
        fs::create_dir_all(dir)?;
        let mut store = Store {
            dir: dir.to_path_buf(),
            items: Vec::new(),
            index: HashMap::new(),
            states: BTreeMap::new(),
            skipped_lines: 0,
        };
        match fs::read_to_string(dir.join("items.jsonl")) {
            Ok(text) => {
                for line in text.lines().filter(|l| !l.trim().is_empty()) {
                    match json::parse(line).ok().as_ref().and_then(Item::from_json) {
                        Some(item) => {
                            store.upsert(item);
                        }
                        None => store.skipped_lines += 1,
                    }
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        match fs::read_to_string(dir.join("state.json")) {
            Ok(text) => {
                if let Ok(Value::Obj(m)) = json::parse(&text) {
                    for (k, v) in m {
                        store.states.insert(k, SourceState::from_json(&v));
                    }
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        Ok(store)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn get(&self, id: &str) -> Option<&Item> {
        self.index.get(id).map(|&i| &self.items[i])
    }

    pub fn upsert(&mut self, item: Item) -> Upsert {
        match self.index.get(&item.id) {
            Some(&i) => {
                self.items[i].merge(item);
                Upsert::Updated
            }
            None => {
                self.index.insert(item.id.clone(), self.items.len());
                self.items.push(item);
                Upsert::New
            }
        }
    }

    pub fn state(&self, key: &str) -> SourceState {
        self.states.get(key).cloned().unwrap_or_default()
    }

    pub fn set_state(&mut self, key: &str, state: SourceState) {
        self.states.insert(key.to_string(), state);
    }

    pub fn states(&self) -> &BTreeMap<String, SourceState> {
        &self.states
    }

    pub fn prune(&mut self, now: i64, max_age: i64, keep: &HashSet<String>) -> usize {
        let before = self.items.len();
        self.items
            .retain(|it| now.saturating_sub(it.first_seen) <= max_age || keep.contains(&it.id));
        self.index = self
            .items
            .iter()
            .enumerate()
            .map(|(i, it)| (it.id.clone(), i))
            .collect();
        before - self.items.len()
    }

    pub fn save(&self) -> io::Result<()> {
        let mut items = String::new();
        for it in &self.items {
            json::write_value(&it.to_json(), &mut items);
            items.push('\n');
        }
        write_atomic(&self.dir.join("items.jsonl"), items.as_bytes())?;
        let states = Value::Obj(
            self.states
                .iter()
                .map(|(k, s)| (k.clone(), s.to_json()))
                .collect(),
        );
        write_atomic(
            &self.dir.join("state.json"),
            json::to_string(&states).as_bytes(),
        )
    }
}

pub fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let (tmp, mut file) = loop {
        let mut name = path.as_os_str().to_owned();
        name.push(format!(
            ".{}.{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let tmp = PathBuf::from(name);
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
        {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let result = (|| {
        file.write_all(data)?;
        file.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::Kind;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("gazette-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    fn item(id: &str, first_seen: i64) -> Item {
        Item::new(
            id.into(),
            Kind::News,
            id.into(),
            format!("https://e.com/{id}"),
            "hn",
            first_seen,
        )
    }

    #[test]
    fn concurrent_replacements_keep_complete_contents() {
        let dir = temp_dir("atomic");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("file");
        std::thread::scope(|scope| {
            for byte in *b"ab" {
                let path = &path;
                scope.spawn(move || {
                    for _ in 0..20 {
                        write_atomic(path, &vec![byte; 8192]).unwrap();
                    }
                });
            }
        });
        let bytes = fs::read(&path).unwrap();
        assert_eq!(bytes.len(), 8192);
        assert!(bytes.iter().all(|b| *b == bytes[0]));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saves_and_loads() {
        let dir = temp_dir("roundtrip");
        let mut s = Store::open(&dir).unwrap();
        assert_eq!(s.upsert(item("a", 10)), Upsert::New);
        assert_eq!(s.upsert(item("a", 5)), Upsert::Updated);
        s.upsert(item("b", 20));
        s.set_state(
            "hn",
            SourceState {
                last_fetch: 7,
                etag: Some("\"x\"".into()),
                ..Default::default()
            },
        );
        s.save().unwrap();
        fs::write(
            dir.join("items.jsonl"),
            fs::read_to_string(dir.join("items.jsonl")).unwrap() + "깨진 줄\n",
        )
        .unwrap();

        let back = Store::open(&dir).unwrap();
        assert_eq!(back.items().len(), 2);
        assert_eq!(back.get("a").unwrap().first_seen, 5);
        assert_eq!(back.state("hn").etag.as_deref(), Some("\"x\""));
        assert_eq!(back.skipped_lines, 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_items_merge_last_seen_and_persist_it() {
        let dir = temp_dir("legacy-last-seen");
        fs::create_dir_all(&dir).unwrap();
        let legacy = json::to_string(&item("a", 10).to_json()).replace(",\"last_seen\":10", "");
        assert!(!legacy.contains("last_seen"));
        fs::write(dir.join("items.jsonl"), legacy + "\n").unwrap();
        let mut store = Store::open(&dir).unwrap();
        assert_eq!(store.get("a").unwrap().last_seen, 10);
        store.upsert(item("a", 30));
        store.upsert(item("a", 5));
        store.save().unwrap();
        let back = Store::open(&dir).unwrap();
        assert_eq!(back.get("a").unwrap().first_seen, 5);
        assert_eq!(back.get("a").unwrap().last_seen, 30);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn prunes_old_items_but_keeps_saved() {
        let dir = temp_dir("prune");
        let mut s = Store::open(&dir).unwrap();
        s.upsert(item("old", 0));
        s.upsert(item("kept", 0));
        s.upsert(item("new", 95));
        let keep: HashSet<String> = ["kept".to_string()].into();
        assert_eq!(s.prune(100, 10, &keep), 1);
        assert!(s.get("old").is_none());
        assert!(s.get("kept").is_some());
        assert_eq!(s.get("new").unwrap().id, "new");
        let _ = fs::remove_dir_all(&dir);
    }
}
