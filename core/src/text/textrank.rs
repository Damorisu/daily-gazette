use super::tfidf::{SparseVec, Vocab, cosine};
use super::token::tokenize;

pub const DAMPING: f32 = 0.85;
const MAX_ITER: usize = 100;
const EPSILON: f32 = 1e-6;
const MIN_SENTENCES: usize = 3;
const ABBREVIATIONS: &[&str] = &[
    "e.g", "i.e", "al", "vs", "fig", "eq", "dr", "mr", "ms", "no", "approx", "cf", "etc",
];

fn ends_with_abbreviation(before: &str) -> bool {
    let word = before
        .rsplit(|c: char| c.is_whitespace() || c == '(')
        .next()
        .unwrap_or("");
    let lower = word.to_lowercase();
    let is_initial = word.chars().count() == 1 && word.chars().all(char::is_uppercase);
    is_initial || ABBREVIATIONS.contains(&lower.as_str())
}

pub fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut start = 0;
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for (k, &(i, c)) in chars.iter().enumerate() {
        let next = chars.get(k + 1).map(|&(_, n)| n);
        let boundary = match c {
            '\n' => true,
            '.' | '!' | '?' | '。' => {
                let at_end = next.is_none_or(char::is_whitespace);
                at_end && !(c == '.' && ends_with_abbreviation(&text[start..i]))
            }
            _ => false,
        };
        if boundary {
            let end = i + c.len_utf8();
            push_sentence(&text[start..end], &mut out);
            start = end;
        }
    }
    push_sentence(&text[start..], &mut out);
    out
}

fn push_sentence(s: &str, out: &mut Vec<String>) {
    let s = s.trim();
    if s.chars().filter(|c| c.is_alphanumeric()).count() >= 4 {
        out.push(s.to_string());
    }
}

pub fn rank(vectors: &[SparseVec]) -> Vec<f32> {
    let n = vectors.len();
    if n == 0 {
        return Vec::new();
    }
    let mut weights = vec![vec![0.0f32; n]; n];
    for i in 0..n {
        for j in i + 1..n {
            let w = cosine(&vectors[i], &vectors[j]).max(0.0);
            weights[i][j] = w;
            weights[j][i] = w;
        }
    }
    let out_sum: Vec<f32> = weights.iter().map(|row| row.iter().sum()).collect();
    let base = (1.0 - DAMPING) / n as f32;
    let mut score = vec![1.0 / n as f32; n];
    for _ in 0..MAX_ITER {
        let next: Vec<f32> = (0..n)
            .map(|i| {
                let incoming: f32 = (0..n)
                    .filter(|&j| out_sum[j] > 0.0)
                    .map(|j| weights[j][i] / out_sum[j] * score[j])
                    .sum();
                base + DAMPING * incoming
            })
            .collect();
        let delta: f32 = next.iter().zip(&score).map(|(a, b)| (a - b).abs()).sum();
        score = next;
        if delta < EPSILON {
            break;
        }
    }
    score
}

pub fn key_sentences(text: &str, vocab: &Vocab, k: usize) -> Vec<String> {
    if k == 0 {
        return Vec::new();
    }
    let sents = sentences(text);
    if sents.len() < MIN_SENTENCES {
        return sents.into_iter().take(1).collect();
    }
    let vectors: Vec<SparseVec> = sents.iter().map(|s| vocab.vector(&tokenize(s))).collect();
    let scores = rank(&vectors);
    let mut order: Vec<usize> = (0..sents.len()).collect();
    order.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]).then(a.cmp(&b)));
    let mut picked: Vec<usize> = order.into_iter().take(k).collect();
    picked.sort_unstable();
    picked.into_iter().map(|i| sents[i].clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::token::Token;

    #[test]
    fn splits_sentences_but_not_abbreviations_or_decimals() {
        let s = sentences(
            "We use GPT-4.5 and e.g. Llama. Results improve by 3.5 points! Is it fast? Yes.\n새 모델을 공개했다. 성능이 좋다.",
        );
        assert_eq!(
            s,
            vec![
                "We use GPT-4.5 and e.g. Llama.",
                "Results improve by 3.5 points!",
                "Is it fast?",
                "새 모델을 공개했다.",
                "성능이 좋다.",
            ]
        );
        assert_eq!(
            sentences("Smith J. Doe et al. show this works well."),
            vec!["Smith J. Doe et al. show this works well."]
        );
    }

    #[test]
    fn pagerank_favors_central_sentences_and_handles_isolated_ones() {
        let docs: Vec<Vec<Token>> = [
            "rag retrieval",
            "rag retrieval generation",
            "rag generation",
            "cooking pasta",
        ]
        .iter()
        .map(|t| tokenize(t))
        .collect();
        let vocab = Vocab::build(&docs);
        let vectors: Vec<SparseVec> = docs.iter().map(|d| vocab.vector(d)).collect();
        let s = rank(&vectors);
        assert!(s[1] > s[0] && s[1] > s[2]);
        assert!((s[3] - (1.0 - DAMPING) / 4.0).abs() < 1e-6);
        assert!(rank(&[]).is_empty());
    }

    #[test]
    fn key_sentences_keep_original_order() {
        let text = "Retrieval augmented generation helps language models. \
                    Retrieval augmented generation reduces hallucination in language models. \
                    The weather was nice. \
                    Language models with retrieval answer better.";
        let docs = vec![tokenize(text)];
        let vocab = Vocab::build(&docs);
        assert!(key_sentences("Only one sentence here.", &vocab, 0).is_empty());
        assert!(key_sentences("", &vocab, 2).is_empty());
        let picked = key_sentences(text, &vocab, 2);
        assert_eq!(picked.len(), 2);
        assert!(!picked.iter().any(|s| s.contains("weather")));
        assert_eq!(
            key_sentences("Only one sentence here.", &vocab, 2),
            vec!["Only one sentence here."]
        );
    }
}
