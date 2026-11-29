use std::collections::{HashMap, HashSet};

use super::token::is_hangul;

pub const HASHES: usize = 64;
pub const BANDS: usize = 16;
pub const ROWS: usize = HASHES / BANDS;
pub const THRESHOLD: f64 = 0.6;
pub const SHORT_TITLE_WORDS: usize = 4;

pub type Signature = [u64; HASHES];

pub fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

pub fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

pub fn normalize_title(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut space = true;
    for c in title.chars() {
        if c.is_alphanumeric() || is_hangul(c) {
            out.extend(c.to_lowercase());
            space = false;
        } else if !space {
            out.push(' ');
            space = true;
        }
    }
    out.trim_end().to_string()
}

pub fn shingles(normalized: &str) -> HashSet<u64> {
    let chars: Vec<char> = normalized.chars().collect();
    if chars.len() < 3 {
        return if chars.is_empty() {
            HashSet::new()
        } else {
            [fnv1a(normalized.as_bytes())].into()
        };
    }
    chars
        .windows(3)
        .map(|w| {
            let s: String = w.iter().collect();
            fnv1a(s.as_bytes())
        })
        .collect()
}

pub fn signature(shingles: &HashSet<u64>) -> Signature {
    let mut sig = [u64::MAX; HASHES];
    for &s in shingles {
        for (i, slot) in sig.iter_mut().enumerate() {
            let h = splitmix64(s ^ splitmix64(i as u64 + 1));
            if h < *slot {
                *slot = h;
            }
        }
    }
    sig
}

pub fn jaccard(a: &HashSet<u64>, b: &HashSet<u64>) -> f64 {
    if a.is_empty() && b.is_empty() {
        return 0.0;
    }
    let inter = a.intersection(b).count();
    inter as f64 / (a.len() + b.len() - inter) as f64
}

pub fn estimate(a: &Signature, b: &Signature) -> f64 {
    a.iter().zip(b).filter(|(x, y)| x == y).count() as f64 / HASHES as f64
}

struct UnionFind {
    parent: Vec<usize>,
}

impl UnionFind {
    fn new(n: usize) -> Self {
        UnionFind {
            parent: (0..n).collect(),
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.parent[ra.max(rb)] = ra.min(rb);
        }
    }
}

pub fn clusters(titles: &[String]) -> Vec<Vec<usize>> {
    let normalized: Vec<String> = titles.iter().map(|t| normalize_title(t)).collect();
    let mut uf = UnionFind::new(titles.len());
    let mut exact: HashMap<&str, usize> = HashMap::new();
    for (i, n) in normalized.iter().enumerate() {
        if n.is_empty() {
            continue;
        }
        match exact.get(n.as_str()) {
            Some(&j) => uf.union(i, j),
            None => {
                exact.insert(n, i);
            }
        }
    }
    let long: Vec<usize> = (0..titles.len())
        .filter(|&i| {
            normalized[i].split(' ').count() >= SHORT_TITLE_WORDS
                && exact.get(normalized[i].as_str()) == Some(&i)
        })
        .collect();
    let sets: HashMap<usize, HashSet<u64>> = long
        .iter()
        .map(|&i| (i, shingles(&normalized[i])))
        .collect();
    let mut buckets: HashMap<(usize, u64), Vec<usize>> = HashMap::new();
    for &i in &long {
        let sig = signature(&sets[&i]);
        for band in 0..BANDS {
            let key = sig[band * ROWS..(band + 1) * ROWS]
                .iter()
                .fold(band as u64, |h, &x| splitmix64(h ^ x));
            buckets.entry((band, key)).or_default().push(i);
        }
    }
    let mut checked: HashSet<(usize, usize)> = HashSet::new();
    for members in buckets.values().filter(|m| m.len() > 1) {
        for (x, &a) in members.iter().enumerate() {
            for &b in &members[x + 1..] {
                let pair = (a.min(b), a.max(b));
                if checked.insert(pair) && jaccard(&sets[&a], &sets[&b]) >= THRESHOLD {
                    uf.union(a, b);
                }
            }
        }
    }
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..titles.len() {
        let root = uf.find(i);
        groups.entry(root).or_default().push(i);
    }
    let mut out: Vec<Vec<usize>> = groups.into_values().filter(|g| g.len() > 1).collect();
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(ts: &[&str]) -> Vec<String> {
        ts.iter().map(|t| t.to_string()).collect()
    }

    #[test]
    fn repeated_long_titles_share_one_candidate() {
        let mut t = vec!["Scaling laws for tokenizer free language models".to_string(); 3000];
        t.push("Scaling laws for tokenizer-free language models [pdf]".to_string());
        assert_eq!(clusters(&t), vec![(0..t.len()).collect::<Vec<_>>()]);
    }

    #[test]
    fn normalizes_titles() {
        assert_eq!(
            normalize_title("  LayoutRecall: Preserving — 3D [pdf]! "),
            "layoutrecall preserving 3d pdf"
        );
        assert_eq!(
            normalize_title("허깅페이스, 새 모델 공개"),
            "허깅페이스 새 모델 공개"
        );
    }

    #[test]
    fn jaccard_is_exact() {
        let a: HashSet<u64> = [1, 2, 3, 4].into();
        let b: HashSet<u64> = [3, 4, 5].into();
        assert!((jaccard(&a, &b) - 0.4).abs() < 1e-12);
        assert_eq!(jaccard(&HashSet::new(), &HashSet::new()), 0.0);
    }

    #[test]
    fn signature_estimates_jaccard() {
        let a = shingles(&normalize_title(
            "Scaling laws for tokenizer free language models and their limits",
        ));
        let b = shingles(&normalize_title(
            "Scaling laws for tokenizer-free language models",
        ));
        let est = estimate(&signature(&a), &signature(&b));
        assert!(
            (est - jaccard(&a, &b)).abs() < 0.2,
            "{est} vs {}",
            jaccard(&a, &b)
        );
    }

    #[test]
    fn groups_near_duplicate_titles_only() {
        let t = titles(&[
            "LayoutRecall: Preserving Appearance in Multi-Round 3D Layout-Controlled Image Editing",
            "Show HN: a free PDF editor in the browser",
            "LayoutRecall – preserving appearance in multi-round 3D layout-controlled image editing [pdf]",
            "Preserving appearance in 3D editing is hard, here is why",
            "GPT-5",
            "gpt-5",
            "GPT-6",
            "",
            "",
        ]);
        assert_eq!(clusters(&t), vec![vec![0, 2], vec![4, 5]]);
    }
}
