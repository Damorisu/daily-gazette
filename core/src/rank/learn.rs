use crate::{
    events::{Action, Event},
    item::Item,
    text::{Analysis, minhash::fnv1a},
    time::DAY,
};
use std::collections::{BTreeSet, HashMap, HashSet};

pub fn label(action: Action) -> Option<(f64, f64)> {
    match action {
        Action::Open => Some((1.0, 1.0)),
        Action::Save | Action::More => Some((1.0, 3.0)),
        Action::Hide | Action::Less => Some((0.0, 3.0)),
        Action::Impression => Some((0.0, 0.2)),
        _ => None,
    }
}

pub fn positive(action: Action) -> bool {
    matches!(action, Action::Open | Action::Save | Action::More)
}

pub fn features(item: &Item, analysis: &Analysis, index: usize) -> Vec<usize> {
    let mut names = vec!["bias".to_string(), format!("k:{}", item.kind.as_str())];
    names.extend(
        analysis.tokens[index]
            .iter()
            .map(|t| format!("t:{}", t.text)),
    );
    names.extend(item.sources.iter().map(|s| format!("s:{s}")));
    names.extend(
        item.categories
            .iter()
            .map(|s| format!("c:{}", s.to_lowercase())),
    );
    names.extend(
        item.authors
            .iter()
            .map(|s| format!("a:{}", s.to_lowercase())),
    );
    names
        .iter()
        .map(|s| (fnv1a(s.as_bytes()) % (1 << 18)) as usize)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

pub struct Model {
    weights: Vec<f64>,
    pub explicit: usize,
    pub updates: usize,
}

impl Model {
    pub fn train(items: &[Item], analysis: &Analysis, events: &[Event]) -> Self {
        let mut model = Self {
            weights: vec![0.0; 1 << 18],
            explicit: 0,
            updates: 0,
        };
        let indices: HashMap<&str, usize> = items
            .iter()
            .enumerate()
            .map(|(i, it)| (it.id.as_str(), i))
            .collect();
        let positives: HashSet<(&str, i64)> = events
            .iter()
            .filter(|e| positive(e.action))
            .map(|e| (e.item_id.as_str(), e.at.div_euclid(DAY)))
            .collect();
        let mut ordered: Vec<&Event> = events.iter().collect();
        ordered.sort_by_key(|e| e.at);
        let mut impressions = HashSet::new();
        let mut feature_cache = HashMap::new();
        for e in ordered {
            let Some(&i) = indices.get(e.item_id.as_str()) else {
                continue;
            };
            let Some((y, weight)) = label(e.action) else {
                continue;
            };
            if e.action == Action::Impression {
                let key = (e.item_id.as_str(), e.at.div_euclid(DAY));
                if positives.contains(&key) || !impressions.insert(key) {
                    continue;
                }
            } else {
                model.explicit += 1;
            }
            let active = feature_cache
                .entry(i)
                .or_insert_with(|| features(&items[i], analysis, i));
            let p = model.predict_features(active);
            let lr = 0.05 / (1.0 + model.updates as f64 / 1000.0);
            for &j in active.iter() {
                model.weights[j] -= lr * (weight * (p - y) + 1e-6 * model.weights[j]);
            }
            model.updates += 1;
        }
        model
    }

    fn predict_features(&self, active: &[usize]) -> f64 {
        let sum: f64 = active.iter().map(|&i| self.weights[i]).sum();
        1.0 / (1.0 + (-sum).exp())
    }

    pub fn predict(&self, items: &[Item], analysis: &Analysis, index: usize) -> f64 {
        self.predict_features(&features(&items[index], analysis, index))
    }

    pub fn alpha(&self) -> f64 {
        (self.explicit as f64 / 200.0).min(1.0)
    }
}

#[derive(Debug)]
pub struct Evaluation {
    pub day: i64,
    pub precision: f64,
    pub baseline: f64,
}

pub fn evaluate(
    items: &[Item],
    analysis: &Analysis,
    events: &[Event],
) -> Result<Vec<Evaluation>, String> {
    let days: Vec<i64> = events
        .iter()
        .filter(|e| e.action == Action::Impression)
        .map(|e| e.at.div_euclid(DAY))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if days.len() < 2 {
        return Err("평가할 노출 날짜가 부족하다(최소 2일).".into());
    }
    let mut out = Vec::new();
    for &day in &days[(days.len() * 7 / 10).max(1)..] {
        let before: Vec<Event> = events
            .iter()
            .filter(|e| e.at.div_euclid(DAY) < day)
            .cloned()
            .collect();
        let model = Model::train(items, analysis, &before);
        let exposed: HashSet<&str> = events
            .iter()
            .filter(|e| e.at.div_euclid(DAY) == day && e.action == Action::Impression)
            .map(|e| e.item_id.as_str())
            .collect();
        let opened: HashSet<&str> = events
            .iter()
            .filter(|e| e.at.div_euclid(DAY) == day && positive(e.action))
            .map(|e| e.item_id.as_str())
            .collect();
        let candidates: Vec<usize> = items
            .iter()
            .enumerate()
            .filter(|(_, it)| exposed.contains(it.id.as_str()))
            .map(|(i, _)| i)
            .collect();
        if candidates.is_empty() {
            continue;
        }
        let precision = |scores: Vec<f64>| {
            let mut ranked = candidates.clone();
            ranked.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]).then(a.cmp(&b)));
            let count = ranked.len().min(10);
            ranked
                .iter()
                .take(count)
                .filter(|&&i| opened.contains(items[i].id.as_str()))
                .count() as f64
                / count as f64
        };
        out.push(Evaluation {
            day,
            precision: precision(
                (0..items.len())
                    .map(|i| model.predict(items, analysis, i))
                    .collect(),
            ),
            baseline: precision(super::popularity::scores(items, day.saturating_mul(DAY))),
        });
    }
    if out.is_empty() {
        return Err("평가할 저장 항목의 노출 날짜가 부족하다.".into());
    }
    Ok(out)
}
