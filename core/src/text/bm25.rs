use std::collections::{HashMap, HashSet};

use super::token::Token;

pub const K1: f32 = 1.2;
pub const B: f32 = 0.75;

#[derive(Debug, Default)]
pub struct Bm25 {
    postings: HashMap<String, Vec<(u32, u32)>>,
    doc_len: Vec<u32>,
    avgdl: f32,
}

impl Bm25 {
    pub fn build(docs: &[Vec<Token>]) -> Bm25 {
        let mut postings: HashMap<String, Vec<(u32, u32)>> = HashMap::new();
        let mut doc_len = Vec::with_capacity(docs.len());
        for (d, tokens) in docs.iter().enumerate() {
            let mut tf: HashMap<&str, u32> = HashMap::new();
            for t in tokens {
                *tf.entry(t.text.as_str()).or_insert(0) += 1;
            }
            for (term, n) in tf {
                postings
                    .entry(term.to_string())
                    .or_default()
                    .push((d as u32, n));
            }
            doc_len.push(tokens.len() as u32);
        }
        let total: u64 = doc_len.iter().map(|&n| n as u64).sum();
        let avgdl = if doc_len.is_empty() {
            0.0
        } else {
            total as f32 / doc_len.len() as f32
        };
        Bm25 {
            postings,
            doc_len,
            avgdl,
        }
    }

    pub fn docs(&self) -> usize {
        self.doc_len.len()
    }

    pub fn idf(&self, term: &str) -> f32 {
        let n = self.docs() as f32;
        let df = self.postings.get(term).map_or(0, Vec::len) as f32;
        (1.0 + (n - df + 0.5) / (df + 0.5)).ln()
    }

    pub fn score_all(&self, query: &[Token]) -> Vec<f32> {
        let mut scores = vec![0.0f32; self.docs()];
        let unique: HashSet<&str> = query.iter().map(|t| t.text.as_str()).collect();
        for term in unique {
            let Some(list) = self.postings.get(term) else {
                continue;
            };
            let idf = self.idf(term);
            for &(d, tf) in list {
                let tf = tf as f32;
                let len = self.doc_len[d as usize] as f32;
                let norm = if self.avgdl > 0.0 {
                    len / self.avgdl
                } else {
                    1.0
                };
                scores[d as usize] += idf * tf * (K1 + 1.0) / (tf + K1 * (1.0 - B + B * norm));
            }
        }
        scores
    }

    pub fn search(&self, query: &[Token], limit: usize) -> Vec<(usize, f32)> {
        let mut hits: Vec<(usize, f32)> = self
            .score_all(query)
            .into_iter()
            .enumerate()
            .filter(|(_, s)| *s > 0.0)
            .collect();
        hits.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        hits.truncate(limit);
        hits
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::token::tokenize;

    #[test]
    fn matches_hand_computed_score() {
        let docs: Vec<Vec<Token>> = ["rag rag retrieval", "agent planning", "rag agent"]
            .iter()
            .map(|t| tokenize(t))
            .collect();
        let bm = Bm25::build(&docs);
        let q = tokenize("rag");
        let s = bm.score_all(&q);
        let idf = (1.0f32 + (3.0 - 2.0 + 0.5) / (2.0 + 0.5)).ln();
        let avgdl = 7.0 / 3.0;
        let expect0 = idf * 2.0 * (K1 + 1.0) / (2.0 + K1 * (1.0 - B + B * 3.0 / avgdl));
        assert!((s[0] - expect0).abs() < 1e-5);
        assert_eq!(s[1], 0.0);
        assert!(s[0] > s[2]);
    }

    #[test]
    fn search_orders_by_score_and_ignores_misses() {
        let docs: Vec<Vec<Token>> = [
            "vision transformer",
            "language model agent",
            "agent agent benchmark",
        ]
        .iter()
        .map(|t| tokenize(t))
        .collect();
        let bm = Bm25::build(&docs);
        let hits = bm.search(&tokenize("agent benchmark"), 10);
        assert_eq!(hits.iter().map(|h| h.0).collect::<Vec<_>>(), vec![2, 1]);
        assert!(bm.search(&tokenize("nothing"), 10).is_empty());
        assert!(Bm25::build(&[]).search(&tokenize("x y"), 5).is_empty());
    }
}
