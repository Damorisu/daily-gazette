pub mod learn;
pub mod mmr;
pub mod popularity;

use crate::item::{Item, Kind};
use crate::text::Analysis;
use crate::text::token::tokenize;
use crate::time::{DAY, HOUR};
use mmr::{Candidate, Limits};
use std::collections::{HashMap, HashSet};

pub const WINDOW: i64 = 3 * DAY;
pub const TRENDING_WINDOW: i64 = 2 * DAY;
pub const BLOCK: usize = 10;
pub const MAX_PER_SOURCE: usize = 5;
pub const MAX_PER_FAMILY: usize = 4;
pub const NEUTRAL_INTEREST: f64 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Weights {
    pub interest: f64,
    pub popularity: f64,
    pub freshness: f64,
    pub lambda: f64,
}

impl Default for Weights {
    fn default() -> Self {
        Weights {
            interest: 0.5,
            popularity: 0.3,
            freshness: 0.2,
            lambda: 0.7,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ranked {
    pub impression_days: usize,
    pub seen_multiplier: f64,
    pub exploration: bool,
    pub index: usize,
    pub score: f64,
    pub interest: f64,
    pub popularity: f64,
    pub freshness: f64,
    pub story_size: usize,
}

pub fn tau(kind: Kind) -> i64 {
    match kind {
        Kind::News => 12 * HOUR,
        Kind::Post => 2 * DAY,
        Kind::Paper => 3 * DAY,
        Kind::Model | Kind::Space => 14 * DAY,
    }
}

fn jitter(seed: i64, id: &str) -> f64 {
    let mut x = seed as u64;
    for byte in id.bytes() {
        x = (x ^ u64::from(byte)).wrapping_mul(0x100000001b3);
    }
    x = x.wrapping_add(0x9e3779b97f4a7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^= x >> 31;
    0.04 * ((x >> 11) as f64 / (1u64 << 53) as f64)
}

pub fn family(kind: Kind) -> &'static str {
    match kind {
        Kind::Paper => "paper",
        Kind::Model | Kind::Space => "repo",
        Kind::News => "news",
        Kind::Post => "post",
    }
}

pub fn freshness(it: &Item, now: i64) -> f64 {
    let age = now.saturating_sub(it.published).max(0) as f64;
    (-age / tau(it.kind) as f64).exp()
}

pub fn is_candidate(it: &Item, now: i64) -> bool {
    match it.kind {
        Kind::Model | Kind::Space => now.saturating_sub(it.last_seen) <= TRENDING_WINDOW,
        _ => now.saturating_sub(it.published) <= WINDOW,
    }
}

pub fn interest(analysis: &Analysis, keywords: &[String], candidates: &[usize]) -> Vec<f64> {
    let query = tokenize(&keywords.join(" "));
    if query.is_empty() {
        return vec![NEUTRAL_INTEREST; candidates.len()];
    }
    let all = analysis.bm25.score_all(&query);
    let raw: Vec<f64> = candidates.iter().map(|&i| all[i] as f64).collect();
    let positive: Vec<f64> = raw.iter().copied().filter(|&s| s > 0.0).collect();
    let pct = popularity::percentiles(&positive);
    let mut k = 0;
    raw.iter()
        .map(|&s| {
            if s > 0.0 {
                let p = pct[k];
                k += 1;
                0.5 + 0.5 * p
            } else {
                0.0
            }
        })
        .collect()
}

pub fn rank(
    items: &[Item],
    analysis: &Analysis,
    keywords: &[String],
    weights: Weights,
    kinds: Option<&[Kind]>,
    now: i64,
    limit: usize,
) -> Vec<Ranked> {
    rank_where(items, analysis, keywords, weights, now, limit, |it| {
        kinds.is_none_or(|ks| ks.contains(&it.kind))
    })
}

pub fn rank_where(
    items: &[Item],
    analysis: &Analysis,
    keywords: &[String],
    weights: Weights,
    now: i64,
    limit: usize,
    allow: impl Fn(&Item) -> bool,
) -> Vec<Ranked> {
    let model = learn::Model::train(items, analysis, &[]);
    personalized(
        items,
        analysis,
        keywords,
        weights,
        now,
        limit,
        allow,
        &model,
        &[],
    )
}

#[allow(clippy::too_many_arguments)]
pub fn personalized(
    items: &[Item],
    analysis: &Analysis,
    keywords: &[String],
    weights: Weights,
    now: i64,
    limit: usize,
    allow: impl Fn(&Item) -> bool,
    model: &learn::Model,
    events: &[crate::events::Event],
) -> Vec<Ranked> {
    let candidates: Vec<usize> = (0..items.len())
        .filter(|&i| is_candidate(&items[i], now) && allow(&items[i]))
        .collect();
    let pop = popularity::scores(items, now);
    let int: Vec<f64> = interest(analysis, keywords, &candidates)
        .into_iter()
        .zip(&candidates)
        .map(|(n, &i)| {
            (1.0 - model.alpha()) * n + model.alpha() * model.predict(items, analysis, i)
        })
        .collect();
    let parts: Vec<(f64, f64, f64)> = candidates
        .iter()
        .zip(&int)
        .map(|(&i, &n)| (n, pop[i], freshness(&items[i], now)))
        .collect();
    let mut cands: Vec<Candidate> = candidates
        .iter()
        .zip(&parts)
        .map(|(&i, &(n, p, f))| Candidate {
            index: i,
            score: weights.interest * n + weights.popularity * p + weights.freshness * f,
            source: items[i].primary_source().to_string(),
            family: family(items[i].kind),
            story: analysis.story_of(i),
        })
        .collect();
    let indices: HashMap<&str, usize> = items
        .iter()
        .enumerate()
        .map(|(i, it)| (it.id.as_str(), i))
        .collect();
    let mut days: HashMap<usize, HashSet<i64>> = HashMap::new();
    let mut opened = HashSet::new();
    let mut seed = None;
    for event in events.iter().filter(|e| e.at <= now) {
        if event.action == crate::events::Action::Impression {
            seed = Some(seed.map_or(event.at, |s: i64| s.max(event.at)));
        }
        if now.saturating_sub(event.at) >= 14 * DAY {
            continue;
        }
        let Some(&i) = indices.get(event.item_id.as_str()) else {
            continue;
        };
        match event.action {
            crate::events::Action::Impression => {
                days.entry(i).or_default().insert(event.at.div_euclid(DAY));
            }
            crate::events::Action::Open => {
                opened.insert(i);
            }
            _ => {}
        }
    }
    let seen: Vec<(usize, f64)> = candidates
        .iter()
        .map(|i| {
            let k = days.get(i).map_or(0, HashSet::len);
            (
                k,
                0.5f64.powi(k as i32).max(0.1) * if opened.contains(i) { 0.5 } else { 1.0 },
            )
        })
        .collect();
    let noise: Vec<f64> = candidates
        .iter()
        .map(|&i| jitter(seed.unwrap_or(0), &items[i].id))
        .collect();
    let mut negatives = HashSet::new();
    let mut positives = HashSet::new();
    for event in events
        .iter()
        .filter(|e| e.at <= now && now.saturating_sub(e.at) <= DAY)
    {
        let Some(&i) = indices.get(event.item_id.as_str()) else {
            continue;
        };
        match event.action {
            crate::events::Action::Hide | crate::events::Action::Less => {
                negatives.insert(i);
            }
            crate::events::Action::Save | crate::events::Action::More => {
                positives.insert(i);
            }
            _ => {}
        }
    }
    for (c, cand) in cands.iter_mut().enumerate() {
        let negative = negatives
            .iter()
            .any(|&i| analysis.similarity(cand.index, i) >= 0.5);
        let positive = positives
            .iter()
            .any(|&i| analysis.similarity(cand.index, i) >= 0.5);
        if negative {
            cand.score *= 0.5;
        }
        if positive {
            cand.score = (cand.score + 0.1).min(1.0);
        }
        cand.score = cand.score * seen[c].1 + noise[c];
    }
    let limits = Limits {
        lambda: weights.lambda,
        block: BLOCK,
        max_per_source: MAX_PER_SOURCE,
        max_per_family: MAX_PER_FAMILY,
    };
    let picked = mmr::select(
        &cands,
        |a, b| analysis.similarity(a, b) as f64,
        limits,
        if model.alpha() > 0.0 || !keywords.is_empty() {
            limit.saturating_add(limit / 10)
        } else {
            limit
        },
    );
    let mut selected: Vec<(usize, bool)> = Vec::new();
    let mut median = int.clone();
    median.sort_by(f64::total_cmp);
    let median = if median.is_empty() {
        0.0
    } else {
        (median[(median.len() - 1) / 2] + median[median.len() / 2]) / 2.0
    };
    let exploring = model.alpha() > 0.0 || !keywords.is_empty();
    for _ in 0..limit {
        let available = |c: &usize| {
            !selected.iter().any(|&(p, _)| {
                p == *c || (cands[*c].story.is_some() && cands[*c].story == cands[p].story)
            })
        };
        let exploration =
            if exploring && selected.len() < 30 && (selected.len() + 1).is_multiple_of(10) {
                (0..cands.len())
                    .filter(available)
                    .filter(|&c| parts[c].0 < median)
                    .max_by(|&a, &b| {
                        (parts[a].1 * seen[a].1 + noise[a])
                            .total_cmp(&(parts[b].1 * seen[b].1 + noise[b]))
                            .then(b.cmp(&a))
                    })
            } else {
                None
            };
        let next = exploration.or_else(|| picked.iter().copied().find(available));
        let Some(next) = next else { break };
        selected.push((next, exploration.is_some()));
    }
    selected
        .into_iter()
        .map(|(c, exploration)| {
            let (n, p, f) = parts[c];
            Ranked {
                impression_days: seen[c].0,
                seen_multiplier: seen[c].1,
                exploration,
                index: cands[c].index,
                score: cands[c].score,
                interest: n,
                popularity: p,
                freshness: f,
                story_size: analysis.cluster(cands[c].index).map_or(1, <[usize]>::len),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, kind: Kind, title: &str, published: i64) -> Item {
        let mut it = Item::new(
            id.into(),
            kind,
            title.into(),
            format!("https://e.com/{id}"),
            "hn",
            0,
        );
        it.published = published;
        it
    }

    #[test]
    fn impressions_rotate_top_cards_and_seed_is_repeatable() {
        use crate::events::{Action, Event};
        let items: Vec<_> = (0..40)
            .map(|i| {
                let mut it = item(
                    &format!("item-{i}"),
                    Kind::News,
                    &format!("topic{i} report{i}"),
                    0,
                );
                it.sources = vec![format!("source{i}")];
                it
            })
            .collect();
        let analysis = Analysis::build(&items);
        let model = learn::Model::train(&items, &analysis, &[]);
        let rank = |events: &[Event]| {
            personalized(
                &items,
                &analysis,
                &[],
                Weights::default(),
                HOUR,
                5,
                |_| true,
                &model,
                events,
            )
        };
        let before = rank(&[]);
        let events: Vec<_> = before
            .iter()
            .map(|r| Event {
                item_id: items[r.index].id.clone(),
                action: Action::Impression,
                at: 1,
            })
            .collect();
        let after = rank(&events);
        assert!(
            after
                .iter()
                .filter(|r| before.iter().any(|b| b.index == r.index))
                .count()
                <= 1
        );
        assert_eq!(after, rank(&events));
        let mut changed = events.clone();
        for e in &mut changed {
            e.at = 2;
        }
        assert_ne!(
            after.iter().map(|r| r.index).collect::<Vec<_>>(),
            rank(&changed).iter().map(|r| r.index).collect::<Vec<_>>()
        );
        let opened = vec![Event {
            item_id: items[before[0].index].id.clone(),
            action: Action::Open,
            at: 1,
        }];
        assert!(!rank(&opened).iter().any(|r| r.index == before[0].index));
    }

    #[test]
    fn seen_days_are_distinct_recent_and_capped() {
        use crate::events::{Action, Event};
        let items = vec![item("one", Kind::News, "one", 20 * DAY)];
        let analysis = Analysis::build(&items);
        let model = learn::Model::train(&items, &analysis, &[]);
        let mut events: Vec<_> = (0..=20)
            .map(|d| Event {
                item_id: "one".into(),
                action: Action::Impression,
                at: d * DAY,
            })
            .collect();
        events.push(events[20].clone());
        events.push(Event {
            item_id: "one".into(),
            action: Action::Open,
            at: 20 * DAY,
        });
        let got = personalized(
            &items,
            &analysis,
            &[],
            Weights::default(),
            20 * DAY,
            1,
            |_| true,
            &model,
            &events,
        );
        assert_eq!(got[0].impression_days, 14);
        assert_eq!(got[0].seen_multiplier, 0.05);
    }

    #[test]
    fn freshness_decays_by_kind_and_ignores_future_dates() {
        let news = item("n", Kind::News, "n", 0);
        assert!((freshness(&news, 12 * HOUR) - (-1.0f64).exp()).abs() < 1e-12);
        assert_eq!(freshness(&item("f", Kind::News, "f", 100), 0), 1.0);
        let mut model = item("m", Kind::Model, "m", -14 * DAY);
        model.last_seen = 0;
        model.first_seen = 0;
        assert!((freshness(&model, 0) - (-1.0f64).exp()).abs() < 1e-12);
        assert!(is_candidate(&model, DAY) && !is_candidate(&model, 3 * DAY));
        assert!(!is_candidate(&item("o", Kind::Paper, "o", 0), 4 * DAY));
    }

    #[test]
    fn extreme_timestamps_do_not_overflow() {
        let mut old = item("old", Kind::News, "old", i64::MIN);
        assert_eq!(freshness(&old, i64::MAX), 0.0);
        assert!(!is_candidate(&old, i64::MAX));
        old.kind = Kind::Model;
        old.last_seen = i64::MIN;
        assert!(!is_candidate(&old, i64::MAX));
        old.published = i64::MAX;
        assert_eq!(freshness(&old, i64::MIN), 1.0);
        old.first_seen = i64::MIN;
        assert_eq!(popularity::scores(&[old], i64::MAX), vec![0.5]);
    }

    #[test]
    fn keyword_interest_puts_matches_above_misses() {
        let items = vec![
            item("a", Kind::News, "Agents that plan", 0),
            item("b", Kind::News, "Cooking pasta", 0),
            item("c", Kind::News, "Agent benchmark for agents", 0),
        ];
        let a = Analysis::build(&items);
        let none = interest(&a, &[], &[0, 1, 2]);
        assert_eq!(none, vec![NEUTRAL_INTEREST; 3]);
        let got = interest(&a, &["agent".to_string()], &[0, 1, 2]);
        assert_eq!(got[1], 0.0);
        assert!(got[0] >= 0.5 && got[2] >= 0.5 && got[2] > got[0]);
    }

    #[test]
    fn rank_respects_kind_filter_and_window() {
        let items = vec![
            item("a", Kind::News, "fresh news", 0),
            item("b", Kind::Paper, "fresh paper", 0),
            item("c", Kind::News, "old news", -10 * DAY),
        ];
        let a = Analysis::build(&items);
        let all = rank(&items, &a, &[], Weights::default(), None, HOUR, 10);
        assert_eq!(all.len(), 2);
        let papers = rank(
            &items,
            &a,
            &[],
            Weights::default(),
            Some(&[Kind::Paper]),
            HOUR,
            10,
        );
        assert_eq!(papers.iter().map(|r| r.index).collect::<Vec<_>>(), vec![1]);
        assert!(all.iter().all(|r| (0.0..=1.0).contains(&r.score)));
    }
}
