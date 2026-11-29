use crate::item::Item;
use crate::time::DAY;

pub const WINDOW: i64 = 7 * DAY;
pub const MIN_SAMPLE: usize = 5;
pub const NEUTRAL: f64 = 0.5;

pub fn signal_key(source: &str) -> Option<&'static str> {
    match source {
        "hn" => Some("hn.points"),
        "hf-papers" => Some("hf.upvotes"),
        "hf-models" | "hf-spaces" => Some("hf.trending"),
        _ => None,
    }
}

pub fn percentiles(values: &[f64]) -> Vec<f64> {
    let n = values.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![NEUTRAL];
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| values[a].total_cmp(&values[b]));
    let mut out = vec![0.0; n];
    let mut lo = 0;
    while lo < n {
        let mut hi = lo;
        while hi + 1 < n && values[order[hi + 1]] == values[order[lo]] {
            hi += 1;
        }
        let pct = (lo + hi) as f64 / 2.0 / (n - 1) as f64;
        for &i in &order[lo..=hi] {
            out[i] = pct;
        }
        lo = hi + 1;
    }
    out
}

pub fn scores(items: &[Item], now: i64) -> Vec<f64> {
    let mut best: Vec<Option<f64>> = vec![None; items.len()];
    let mut sources: Vec<&str> = items
        .iter()
        .flat_map(|it| it.sources.iter().map(String::as_str))
        .collect();
    sources.sort_unstable();
    sources.dedup();
    for source in sources {
        let mut source_scores = vec![NEUTRAL; items.len()];
        if let Some(key) = signal_key(source) {
            let pool: Vec<(usize, f64)> = items
                .iter()
                .enumerate()
                .filter(|(_, it)| {
                    it.sources.iter().any(|s| s == source)
                        && now.saturating_sub(it.first_seen) <= WINDOW
                })
                .filter_map(|(i, it)| it.signal(key).map(|v| (i, v)))
                .collect();
            if pool.len() >= MIN_SAMPLE {
                let values: Vec<f64> = pool.iter().map(|&(_, v)| v).collect();
                for (&(i, _), pct) in pool.iter().zip(percentiles(&values)) {
                    source_scores[i] = pct;
                }
            }
        }
        for (i, it) in items.iter().enumerate() {
            if it.sources.iter().any(|s| s == source) {
                let pct = source_scores[i];
                best[i] = Some(best[i].map_or(pct, |b| b.max(pct)));
            }
        }
    }
    best.into_iter().map(|b| b.unwrap_or(NEUTRAL)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::Kind;

    fn item(id: &str, source: &str, key: &str, value: f64) -> Item {
        let mut it = Item::new(
            id.into(),
            Kind::News,
            id.into(),
            format!("https://e.com/{id}"),
            source,
            0,
        );
        it.set_signal(key, value);
        it
    }

    #[test]
    fn mid_rank_percentiles_with_ties() {
        assert_eq!(
            percentiles(&[10.0, 20.0, 20.0, 30.0]),
            vec![0.0, 0.5, 0.5, 1.0]
        );
        assert_eq!(percentiles(&[3.0, 1.0, 2.0]), vec![1.0, 0.0, 0.5]);
        assert_eq!(percentiles(&[7.0]), vec![NEUTRAL]);
        assert!(percentiles(&[]).is_empty());
        assert_eq!(percentiles(&[1.0, 1.0]), vec![0.5, 0.5]);
    }

    #[test]
    fn small_samples_and_unsignaled_sources_are_neutral() {
        let mut items: Vec<Item> = (0..4)
            .map(|i| item(&format!("h{i}"), "hn", "hn.points", i as f64))
            .collect();
        items.push(item("blog", "feed:x", "none", 0.0));
        assert!(scores(&items, 0).iter().all(|&s| s == NEUTRAL));
    }

    #[test]
    fn neutral_sources_participate_in_the_maximum() {
        let mut items: Vec<Item> = (0..5)
            .map(|i| item(&format!("h{i}"), "hn", "hn.points", i as f64))
            .collect();
        items[0].sources.push("arxiv".into());
        items[1].sources.push("hf-papers".into());
        items[1].set_signal("hf.upvotes", 1.0);
        assert_eq!(scores(&items, 0), vec![0.5, 0.5, 0.5, 0.75, 1.0]);
    }

    #[test]
    fn uses_best_source_and_recent_window() {
        let mut items: Vec<Item> = (0..5)
            .map(|i| item(&format!("h{i}"), "hn", "hn.points", i as f64 * 10.0))
            .collect();
        let mut both = item("p", "hn", "hn.points", 0.0);
        both.sources.push("hf-papers".into());
        both.set_signal("hf.upvotes", 100.0);
        items.push(both);
        for i in 0..4 {
            items.push(item(&format!("f{i}"), "hf-papers", "hf.upvotes", i as f64));
        }
        let mut old = item("old", "hn", "hn.points", 1000.0);
        old.first_seen = -(WINDOW + 1);
        items.push(old);
        let s = scores(&items, 0);
        assert_eq!(s[4], 1.0);
        assert_eq!(s[5], 1.0);
        assert_eq!(s[10], NEUTRAL);
    }
}
