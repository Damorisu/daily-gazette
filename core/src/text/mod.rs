pub mod bm25;
pub mod minhash;
pub mod textrank;
pub mod tfidf;
pub mod token;
pub mod trend;

use std::collections::HashSet;

use crate::item::{Item, Kind};
use bm25::Bm25;
use tfidf::{SparseVec, Vocab, cosine};
use token::{Token, TokenKind, tokenize};

pub const TAG_MIN_DF: u32 = 2;
pub const TITLE_BOOST: f32 = 2.0;

pub fn document(item: &Item) -> String {
    format!(
        "{t}\n{t}\n{}\n{}",
        item.categories.join(" "),
        item.text,
        t = item.title
    )
}

pub fn cluster_title(item: &Item) -> &str {
    match item.kind {
        Kind::Model | Kind::Space => item.title.rsplit('/').next().unwrap_or(&item.title),
        _ => &item.title,
    }
}

pub struct Analysis {
    pub tokens: Vec<Vec<Token>>,
    title_terms: Vec<HashSet<String>>,
    pub vocab: Vocab,
    pub vectors: Vec<SparseVec>,
    pub bm25: Bm25,
    pub clusters: Vec<Vec<usize>>,
    cluster_of: Vec<Option<usize>>,
}

impl Analysis {
    pub fn build(items: &[Item]) -> Analysis {
        let tokens: Vec<Vec<Token>> = items.iter().map(|it| tokenize(&document(it))).collect();
        let vocab = Vocab::build(&tokens);
        let vectors = tokens.iter().map(|t| vocab.vector(t)).collect();
        let bm25 = Bm25::build(&tokens);
        let titles: Vec<String> = items
            .iter()
            .map(|it| cluster_title(it).to_string())
            .collect();
        let title_terms = items
            .iter()
            .map(|it| tokenize(&it.title).into_iter().map(|t| t.text).collect())
            .collect();
        let clusters = minhash::clusters(&titles);
        let mut cluster_of = vec![None; items.len()];
        for (c, members) in clusters.iter().enumerate() {
            for &m in members {
                cluster_of[m] = Some(c);
            }
        }
        Analysis {
            tokens,
            title_terms,
            vocab,
            vectors,
            bm25,
            clusters,
            cluster_of,
        }
    }

    pub fn len(&self) -> usize {
        self.tokens.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tokens.is_empty()
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<(usize, f32)> {
        self.bm25.search(&tokenize(query), limit)
    }

    pub fn story_of(&self, idx: usize) -> Option<usize> {
        self.cluster_of[idx]
    }

    pub fn cluster(&self, idx: usize) -> Option<&[usize]> {
        self.cluster_of[idx].map(|c| self.clusters[c].as_slice())
    }

    pub fn similarity(&self, a: usize, b: usize) -> f32 {
        cosine(&self.vectors[a], &self.vectors[b])
    }

    pub fn similar(&self, idx: usize, limit: usize) -> Vec<(usize, f32)> {
        let mut out: Vec<(usize, f32)> = (0..self.len())
            .filter(|&j| j != idx)
            .map(|j| (j, self.similarity(idx, j)))
            .filter(|(_, s)| *s > 0.0)
            .collect();
        out.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        out.truncate(limit);
        out
    }

    pub fn tags(&self, idx: usize, k: usize) -> Vec<String> {
        let words: HashSet<&str> = self.tokens[idx]
            .iter()
            .filter(|t| t.kind == TokenKind::Word)
            .map(|t| t.text.as_str())
            .collect();
        let mut candidates: Vec<(u32, f32)> = self.vectors[idx]
            .iter()
            .copied()
            .filter(|&(id, _)| {
                let term = self.vocab.term(id);
                words.contains(term) && self.vocab.df(id) >= TAG_MIN_DF && term.chars().count() >= 2
            })
            .map(|(id, w)| {
                let boost = if self.title_terms[idx].contains(self.vocab.term(id)) {
                    TITLE_BOOST
                } else {
                    1.0
                };
                (id, w * boost)
            })
            .collect();
        candidates.sort_by(|a, b| {
            b.1.total_cmp(&a.1)
                .then_with(|| self.vocab.term(a.0).cmp(self.vocab.term(b.0)))
        });
        candidates
            .into_iter()
            .take(k)
            .map(|(id, _)| self.vocab.surface(id).to_string())
            .collect()
    }

    pub fn key_sentences(&self, item: &Item, k: usize) -> Vec<String> {
        textrank::key_sentences(&item.text, &self.vocab, k)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::Kind;

    fn item(id: &str, title: &str, text: &str) -> Item {
        let mut it = Item::new(
            id.into(),
            Kind::News,
            title.into(),
            format!("https://e.com/{id}"),
            "hn",
            0,
        );
        it.text = text.into();
        it
    }

    #[test]
    fn tags_prefer_distinctive_shared_words() {
        let items = vec![
            item(
                "a",
                "Diffusion transformers for video",
                "Video diffusion with transformers.",
            ),
            item(
                "b",
                "Video generation benchmark",
                "A benchmark for video generation.",
            ),
            item("c", "Transformers in robotics", "Robots and transformers."),
        ];
        let a = Analysis::build(&items);
        let tags = a.tags(0, 3);
        assert!(
            tags.contains(&"transformers".to_string()) && tags.contains(&"video".to_string()),
            "{tags:?}"
        );
        assert!(!tags.contains(&"diffusion".to_string()));
    }

    #[test]
    fn model_families_from_one_owner_are_not_one_story() {
        let mut items = Vec::new();
        for (id, kind) in [
            ("thinkingmachines/Inkling-2-Mini", Kind::Model),
            ("thinkingmachines/Inkling-2-Small", Kind::Model),
            ("kandinskylab/Kandinsky-ImageSR-2.0", Kind::Model),
            ("kandinskylab/Kandinsky-ImageSR-2.0-Demo", Kind::Space),
        ] {
            let mut it = item(id, id, "");
            it.kind = kind;
            items.push(it);
        }
        assert_eq!(Analysis::build(&items).clusters, vec![vec![2, 3]]);
    }

    #[test]
    fn search_and_similarity() {
        let items = vec![
            item("a", "RAG survey", "Retrieval augmented generation survey."),
            item("b", "Cooking pasta", "Boil water."),
            item("c", "Better retrieval for RAG", "Dense retrieval."),
        ];
        let a = Analysis::build(&items);
        let hits: Vec<usize> = a.search("retrieval", 5).into_iter().map(|h| h.0).collect();
        assert_eq!(hits.len(), 2);
        assert!(hits.contains(&0) && hits.contains(&2));
        assert_eq!(a.similar(0, 5)[0].0, 2);
        assert!(a.cluster(0).is_none());
    }
}
