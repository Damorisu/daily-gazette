use std::collections::HashMap;

use super::token::Token;

pub type SparseVec = Vec<(u32, f32)>;

#[derive(Debug, Default)]
pub struct Vocab {
    ids: HashMap<String, u32>,
    terms: Vec<String>,
    surfaces: Vec<String>,
    df: Vec<u32>,
    docs: u32,
}

impl Vocab {
    pub fn build(docs: &[Vec<Token>]) -> Vocab {
        let mut v = Vocab {
            docs: docs.len() as u32,
            ..Default::default()
        };
        let mut seen: Vec<u32> = Vec::new();
        for (d, tokens) in docs.iter().enumerate() {
            for t in tokens {
                let id = match v.ids.get(&t.text) {
                    Some(&id) => id,
                    None => {
                        let id = v.terms.len() as u32;
                        v.ids.insert(t.text.clone(), id);
                        v.terms.push(t.text.clone());
                        v.surfaces.push(t.surface.clone());
                        v.df.push(0);
                        seen.push(u32::MAX);
                        id
                    }
                };
                if seen[id as usize] != d as u32 {
                    seen[id as usize] = d as u32;
                    v.df[id as usize] += 1;
                }
            }
        }
        v
    }

    pub fn len(&self) -> usize {
        self.terms.len()
    }

    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    pub fn docs(&self) -> u32 {
        self.docs
    }

    pub fn id(&self, term: &str) -> Option<u32> {
        self.ids.get(term).copied()
    }

    pub fn term(&self, id: u32) -> &str {
        &self.terms[id as usize]
    }

    pub fn surface(&self, id: u32) -> &str {
        &self.surfaces[id as usize]
    }

    pub fn df(&self, id: u32) -> u32 {
        self.df[id as usize]
    }

    pub fn idf(&self, id: u32) -> f32 {
        ((1.0 + self.docs as f32) / (1.0 + self.df(id) as f32)).ln() + 1.0
    }

    pub fn vector(&self, tokens: &[Token]) -> SparseVec {
        let mut tf: HashMap<u32, u32> = HashMap::new();
        for t in tokens {
            if let Some(id) = self.id(&t.text) {
                *tf.entry(id).or_insert(0) += 1;
            }
        }
        let mut v: SparseVec = tf
            .into_iter()
            .map(|(id, n)| (id, (1.0 + (n as f32).ln()) * self.idf(id)))
            .collect();
        v.sort_unstable_by_key(|(id, _)| *id);
        normalize(&mut v);
        v
    }
}

pub fn normalize(v: &mut SparseVec) {
    let norm = v.iter().map(|(_, w)| w * w).sum::<f32>().sqrt();
    if norm > 0.0 {
        for (_, w) in v.iter_mut() {
            *w /= norm;
        }
    }
}

pub fn cosine(a: &SparseVec, b: &SparseVec) -> f32 {
    let (mut i, mut j, mut dot) = (0, 0, 0.0);
    while i < a.len() && j < b.len() {
        match a[i].0.cmp(&b[j].0) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                dot += a[i].1 * b[j].1;
                i += 1;
                j += 1;
            }
        }
    }
    dot
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::token::tokenize;

    fn docs(texts: &[&str]) -> Vec<Vec<Token>> {
        texts.iter().map(|t| tokenize(t)).collect()
    }

    #[test]
    fn idf_and_vectors_match_hand_computation() {
        let d = docs(&["rag retrieval", "rag agent", "agent agent planning"]);
        let v = Vocab::build(&d);
        assert_eq!(v.docs(), 3);
        let rag = v.id("rag").unwrap();
        assert_eq!(v.df(rag), 2);
        assert!((v.idf(rag) - ((4.0f32 / 3.0).ln() + 1.0)).abs() < 1e-6);
        let vec = v.vector(&d[2]);
        let agent = v.id("agent").unwrap();
        let planning = v.id("plan").unwrap();
        let wa = (1.0 + 2f32.ln()) * v.idf(agent);
        let wp = v.idf(planning);
        let norm = (wa * wa + wp * wp).sqrt();
        let got: HashMap<u32, f32> = vec.into_iter().collect();
        assert!((got[&agent] - wa / norm).abs() < 1e-6);
        assert!((got[&planning] - wp / norm).abs() < 1e-6);
    }

    #[test]
    fn cosine_of_normalized_vectors() {
        let d = docs(&["rag retrieval", "rag retrieval", "graph neural network"]);
        let v = Vocab::build(&d);
        let a = v.vector(&d[0]);
        assert!((cosine(&a, &v.vector(&d[1])) - 1.0).abs() < 1e-5);
        assert_eq!(cosine(&a, &v.vector(&d[2])), 0.0);
        assert_eq!(cosine(&a, &Vec::new()), 0.0);
        assert!(v.vector(&[]).is_empty());
    }
}
