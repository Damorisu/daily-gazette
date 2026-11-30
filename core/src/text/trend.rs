use super::{
    Analysis,
    token::{TokenKind, tokenize},
};
use crate::{item::Item, time::DAY};
use std::collections::{HashMap, HashSet};

#[derive(Debug, PartialEq)]
pub struct Trend {
    pub term: String,
    pub count: usize,
    pub z: f64,
}

pub fn trending(items: &[Item], analysis: &Analysis, now: i64, k: usize) -> Vec<Trend> {
    let start = now.saturating_sub(DAY);
    let first_day = start.div_euclid(DAY);
    let mut history_days = HashSet::new();
    let mut counts: HashMap<String, (usize, HashMap<i64, usize>)> = HashMap::new();
    for item in items {
        if item.published > now {
            continue;
        }
        let day = item.published.div_euclid(DAY);
        if day < first_day && day >= first_day.saturating_sub(14) {
            history_days.insert(day);
        }
        let words: HashSet<String> = tokenize(&item.title)
            .into_iter()
            .filter(|t| t.kind == TokenKind::Word)
            .filter(|t| trend_word(&t.text))
            .map(|t| t.text)
            .collect();
        for word in words {
            let entry = counts.entry(word).or_default();
            if item.published > start {
                entry.0 += 1;
            } else if day < first_day && day >= first_day.saturating_sub(14) {
                *entry.1.entry(day).or_default() += 1;
            }
        }
    }
    if history_days.len() < 3 {
        return Vec::new();
    }
    let mut out: Vec<Trend> = counts
        .into_iter()
        .filter(|(_, (n, _))| *n >= 3)
        .map(|(word, (count, days))| {
            let mean = days.values().sum::<usize>() as f64 / 14.0;
            Trend {
                term: analysis
                    .vocab
                    .id(&word)
                    .map_or(word.as_str(), |id| analysis.vocab.surface(id))
                    .to_string(),
                count,
                z: (count as f64 - mean) / (mean + 1.0).sqrt(),
            }
        })
        .collect();
    out.sort_by(|a, b| b.z.total_cmp(&a.z).then(a.term.cmp(&b.term)));
    out.truncate(k);
    out
}

fn trend_word(word: &str) -> bool {
    let category = word.split_once('.').is_some_and(|(prefix, suffix)| {
        prefix.len() >= 2
            && suffix.len() == 2
            && prefix
                .bytes()
                .chain(suffix.bytes())
                .all(|b| b.is_ascii_lowercase())
    });
    !category && !(word.len() <= 2 && word.bytes().all(|b| b.is_ascii_lowercase()) && word != "ai")
}
