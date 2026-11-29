use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub index: usize,
    pub score: f64,
    pub source: String,
    pub family: &'static str,
    pub story: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    pub lambda: f64,
    pub block: usize,
    pub max_per_source: usize,
    pub max_per_family: usize,
}

pub fn select(
    cands: &[Candidate],
    sim: impl Fn(usize, usize) -> f64,
    limits: Limits,
    limit: usize,
) -> Vec<usize> {
    let mut picked: Vec<usize> = Vec::new();
    let mut taken = vec![false; cands.len()];
    let mut max_sim = vec![0.0f64; cands.len()];
    let mut used_stories: HashSet<usize> = HashSet::new();
    while picked.len() < limit {
        let block_start = picked.len() / limits.block.max(1) * limits.block.max(1);
        let mut per_source: HashMap<&str, usize> = HashMap::new();
        let mut per_family: HashMap<&str, usize> = HashMap::new();
        for &p in &picked[block_start..] {
            *per_source.entry(cands[p].source.as_str()).or_insert(0) += 1;
            *per_family.entry(cands[p].family).or_insert(0) += 1;
        }
        let open =
            |c: usize| !taken[c] && cands[c].story.is_none_or(|s| !used_stories.contains(&s));
        let under_cap = |c: usize| {
            let source = per_source
                .get(cands[c].source.as_str())
                .copied()
                .unwrap_or(0);
            let family = per_family.get(cands[c].family).copied().unwrap_or(0);
            source < limits.max_per_source && family < limits.max_per_family
        };
        let value = |c: usize| limits.lambda * cands[c].score - (1.0 - limits.lambda) * max_sim[c];
        let best = |capped: bool| {
            (0..cands.len())
                .filter(|&c| open(c) && (!capped || under_cap(c)))
                .max_by(|&a, &b| {
                    value(a)
                        .total_cmp(&value(b))
                        .then(cands[a].score.total_cmp(&cands[b].score))
                        .then(b.cmp(&a))
                })
        };
        let Some(next) = best(true).or_else(|| best(false)) else {
            break;
        };
        taken[next] = true;
        if let Some(s) = cands[next].story {
            used_stories.insert(s);
        }
        for c in 0..cands.len() {
            if !taken[c] {
                max_sim[c] = max_sim[c].max(sim(cands[c].index, cands[next].index));
            }
        }
        picked.push(next);
    }
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: Limits = Limits {
        lambda: 0.7,
        block: 10,
        max_per_source: 5,
        max_per_family: 10,
    };

    fn cand(index: usize, score: f64, source: &str, story: Option<usize>) -> Candidate {
        Candidate {
            index,
            score,
            source: source.into(),
            family: "news",
            story,
        }
    }

    #[test]
    fn similarity_calls_scale_with_limit_times_candidates() {
        let cands: Vec<Candidate> = (0..4000).map(|i| cand(i, 1.0, "hn", None)).collect();
        let calls = std::cell::Cell::new(0usize);
        let picked = select(
            &cands,
            |_, _| {
                calls.set(calls.get() + 1);
                0.0
            },
            LIMITS,
            30,
        );
        assert_eq!(picked.len(), 30);
        assert!(calls.get() <= 30 * cands.len());
        assert!(select(&cands, |_, _| panic!(), LIMITS, 0).is_empty());
    }

    #[test]
    fn caps_a_family_across_sources() {
        let mut cands: Vec<Candidate> = [
            "hf-models",
            "hf-spaces",
            "hf-models",
            "hf-spaces",
            "hf-models",
        ]
        .iter()
        .enumerate()
        .map(|(i, s)| Candidate {
            family: "repo",
            ..cand(i, 1.0 - i as f64 * 0.01, s, None)
        })
        .collect();
        cands.push(cand(5, 0.1, "hn", None));
        let limits = Limits {
            max_per_family: 4,
            ..LIMITS
        };
        assert_eq!(select(&cands, |_, _| 0.0, limits, 5), vec![0, 1, 2, 3, 5]);
    }

    #[test]
    fn first_pick_is_best_score_then_diversity_wins() {
        let cands = vec![
            cand(0, 0.9, "a", None),
            cand(1, 0.88, "b", None),
            cand(2, 0.7, "c", None),
        ];
        let sim = |x: usize, y: usize| {
            if (x, y) == (1, 0) || (x, y) == (0, 1) {
                0.95
            } else {
                0.0
            }
        };
        assert_eq!(select(&cands, sim, LIMITS, 3), vec![0, 2, 1]);
        assert_eq!(select(&cands, |_, _| 0.0, LIMITS, 3), vec![0, 1, 2]);
    }

    #[test]
    fn one_card_per_story() {
        let cands = vec![
            cand(0, 0.9, "a", Some(7)),
            cand(1, 0.8, "b", Some(7)),
            cand(2, 0.1, "c", None),
        ];
        assert_eq!(select(&cands, |_, _| 0.0, LIMITS, 5), vec![0, 2]);
    }

    #[test]
    fn caps_a_source_per_block_and_relaxes_when_nothing_else_is_left() {
        let mut cands: Vec<Candidate> = (0..8)
            .map(|i| cand(i, 1.0 - i as f64 * 0.01, "hn", None))
            .collect();
        cands.push(cand(8, 0.1, "arxiv", None));
        cands.push(cand(9, 0.05, "hf", None));
        let picked = select(&cands, |_, _| 0.0, LIMITS, 10);
        assert_eq!(picked.len(), 10);
        assert_eq!(&picked[..7], &[0, 1, 2, 3, 4, 8, 9]);
        assert!(
            picked[..10]
                .iter()
                .filter(|&&p| cands[p].source == "hn")
                .count()
                == 8
        );
        let strict: Vec<usize> = select(&cands, |_, _| 0.0, LIMITS, 7);
        assert_eq!(
            strict.iter().filter(|&&p| cands[p].source == "hn").count(),
            5
        );
    }
}
