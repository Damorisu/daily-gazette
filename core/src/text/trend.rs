use super::{Analysis, token::TokenKind};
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
    let mut counts: HashMap<&str, (usize, HashMap<i64, usize>)> = HashMap::new();
    for (i, item) in items.iter().enumerate() {
        if item.published > now {
            continue;
        }
        let day = item.published.div_euclid(DAY);
        let words: HashSet<&str> = analysis.tokens[i]
            .iter()
            .filter(|t| t.kind == TokenKind::Word)
            .map(|t| t.text.as_str())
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
    let mut out: Vec<Trend> = counts
        .into_iter()
        .filter(|(_, (n, _))| *n >= 3)
        .map(|(word, (count, days))| {
            let mean = days.values().sum::<usize>() as f64 / 14.0;
            Trend {
                term: analysis
                    .vocab
                    .id(word)
                    .map_or(word, |id| analysis.vocab.surface(id))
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
