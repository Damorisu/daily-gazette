#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenKind {
    Word,
    Bigram,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Token {
    pub text: String,
    pub surface: String,
    pub kind: TokenKind,
}

const STOPWORDS: &[&str] = &[
    "a", "about", "above", "across", "after", "again", "al", "all", "also", "am", "among", "an",
    "and", "any", "approach", "are", "as", "at", "back", "based", "be", "been", "before", "being",
    "between", "both", "but", "by", "can", "could", "did", "do", "does", "down", "during", "each",
    "eg", "et", "etc", "even", "few", "first", "for", "from", "get", "gn", "had", "has", "have",
    "he", "her", "here", "his", "hn", "how", "however", "i", "ie", "if", "in", "into", "is", "it",
    "its", "just", "last", "like", "made", "make", "many", "may", "me", "method", "methods",
    "might", "more", "most", "much", "my", "new", "no", "non", "not", "now", "of", "off", "on",
    "one", "only", "or", "other", "our", "out", "over", "own", "paper", "per", "propose",
    "proposed", "result", "results", "same", "she", "should", "show", "so", "some", "still",
    "such", "than", "that", "the", "their", "them", "then", "there", "these", "they", "this",
    "those", "three", "through", "to", "two", "under", "up", "upon", "us", "use", "used", "using",
    "very", "via", "was", "way", "we", "well", "were", "what", "when", "where", "which", "while",
    "who", "whom", "why", "will", "with", "within", "without", "work", "would", "yet", "you",
    "your",
];

const KOREAN_STOPWORDS: &[&str] = &[
    "다른",
    "결과",
    "문제",
    "버전",
    "있음",
    "같은",
    "기존",
    "다시",
    "변경",
    "위해",
    "이제",
    "지금",
    "가장",
    "하나",
    "정말",
    "계속",
    "먼저",
    "직접",
    "함께",
    "바로",
    "통한",
    "대해",
    "관련",
    "새로운",
    "그리고",
    "하지만",
    "그러나",
    "또한",
    "이번",
    "있다",
    "있는",
    "있습니다",
    "합니다",
    "하는",
    "했다",
    "위한",
    "대한",
    "통해",
    "가능",
    "기반",
    "사용",
    "제공",
    "지원",
    "정도",
    "경우",
    "때문",
    "모든",
    "여러",
    "이런",
    "그런",
    "어떤",
];

const PARTICLES: &[&str] = &[
    "에서는",
    "으로는",
    "에서",
    "으로",
    "에게",
    "까지",
    "부터",
    "보다",
    "처럼",
    "하고",
    "이다",
    "입니다",
    "은",
    "는",
    "이",
    "가",
    "을",
    "를",
    "의",
    "에",
    "로",
    "와",
    "과",
    "도",
    "만",
    "랑",
];

pub fn is_hangul(c: char) -> bool {
    ('\u{AC00}'..='\u{D7A3}').contains(&c)
}

fn is_latin_part(c: char) -> bool {
    c.is_alphanumeric() && !is_hangul(c) && !is_cjk(c)
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0x1100..=0x11FF | 0x3130..=0x318F)
}

fn is_connector(c: char) -> bool {
    matches!(c, '-' | '.' | '_' | '+')
}

pub fn stem(word: &str) -> String {
    if word.len() <= 3 || !word.bytes().all(|b| b.is_ascii_lowercase()) {
        return word.to_string();
    }
    let mut w = word.to_string();
    if w.ends_with("ies") && w.len() > 4 {
        w.truncate(w.len() - 3);
        w.push('y');
    } else if w.ends_with("sses") {
        w.truncate(w.len() - 2);
    } else if w.ends_with('s') && !(w.ends_with("ss") || w.ends_with("us") || w.ends_with("is")) {
        w.pop();
    }
    if w.ends_with("ing") && w.len() > 5 {
        w.truncate(w.len() - 3);
        undouble(&mut w);
    } else if w.ends_with("ed") && w.len() > 5 {
        w.truncate(w.len() - 2);
        undouble(&mut w);
    }
    w
}

fn undouble(w: &mut String) {
    let b = w.as_bytes();
    let n = b.len();
    if n >= 2 && b[n - 1] == b[n - 2] && !matches!(b[n - 1], b'l' | b's' | b'z' | b'e' | b'o') {
        w.pop();
    }
}

fn strip_particle(word: &str) -> &str {
    for p in PARTICLES {
        if let Some(rest) = word.strip_suffix(p)
            && rest.chars().count() >= 2
        {
            return rest;
        }
    }
    word
}

fn push_latin(run: &str, out: &mut Vec<Token>) {
    let run = run.trim_matches(is_connector);
    if run.is_empty() {
        return;
    }
    let lower = run.to_lowercase();
    if !lower.chars().any(char::is_alphabetic) || lower.chars().count() < 2 {
        return;
    }
    if STOPWORDS.binary_search(&lower.as_str()).is_ok() {
        return;
    }
    let text = match acronym_plural(run) {
        Some(singular) => singular.to_lowercase(),
        None => stem(&lower),
    };
    let parts: Vec<String> = if lower.contains(is_connector) {
        let mut seen: Vec<String> = Vec::new();
        for part in lower.split(is_connector) {
            let usable = part.chars().count() >= 2
                && part.chars().any(char::is_alphabetic)
                && part != text
                && STOPWORDS.binary_search(&part).is_err();
            if usable && !seen.iter().any(|s| s == part) {
                seen.push(part.to_string());
            }
        }
        seen
    } else {
        Vec::new()
    };
    out.push(Token {
        text,
        surface: lower,
        kind: TokenKind::Word,
    });
    for part in parts {
        out.push(Token {
            text: stem(&part),
            surface: part,
            kind: TokenKind::Word,
        });
    }
}

fn acronym_plural(run: &str) -> Option<&str> {
    let head = run.strip_suffix('s')?;
    let upper = head.chars().filter(char::is_ascii_uppercase).count();
    let all_caps = head
        .chars()
        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
    (all_caps && upper >= 2).then_some(head)
}

fn push_hangul(run: &str, out: &mut Vec<Token>) {
    if PARTICLES.contains(&run) {
        return;
    }
    let word = strip_particle(run);
    let chars: Vec<char> = word.chars().collect();
    if chars.len() < 2 || KOREAN_STOPWORDS.contains(&word) {
        return;
    }
    out.push(Token {
        text: word.to_string(),
        surface: word.to_string(),
        kind: TokenKind::Word,
    });
    if chars.len() >= 3 {
        for pair in chars.windows(2) {
            let bigram: String = pair.iter().collect();
            out.push(Token {
                surface: bigram.clone(),
                text: bigram,
                kind: TokenKind::Bigram,
            });
        }
    }
}

pub fn tokenize(text: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some(&(start, c)) = chars.peek() {
        if is_latin_part(c) {
            let mut end = start;
            while let Some(&(i, ch)) = chars.peek() {
                let next_is_part = || {
                    let mut look = text[i + ch.len_utf8()..].chars();
                    look.next().is_some_and(is_latin_part)
                };
                if is_latin_part(ch) || (is_connector(ch) && next_is_part()) {
                    end = i + ch.len_utf8();
                    chars.next();
                } else {
                    break;
                }
            }
            push_latin(&text[start..end], &mut out);
        } else if is_hangul(c) {
            let mut end = start;
            while let Some(&(i, ch)) = chars.peek() {
                if is_hangul(ch) {
                    end = i + ch.len_utf8();
                    chars.next();
                } else {
                    break;
                }
            }
            push_hangul(&text[start..end], &mut out);
        } else {
            chars.next();
        }
    }
    out
}

pub fn words(text: &str) -> Vec<String> {
    tokenize(text)
        .into_iter()
        .filter(|t| t.kind == TokenKind::Word)
        .map(|t| t.text)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(s: &str) -> Vec<String> {
        tokenize(s).into_iter().map(|t| t.text).collect()
    }

    #[test]
    fn stopwords_are_sorted_for_binary_search() {
        assert!(STOPWORDS.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn english_words_are_lowercased_stemmed_and_filtered() {
        assert_eq!(
            texts("The Transformers are training LLMs, using 3 GPUs in 2026."),
            vec!["transformer", "train", "llm", "gpu"]
        );
        assert_eq!(
            texts("studies classes running"),
            vec!["study", "class", "run"]
        );
    }

    #[test]
    fn keeps_names_with_versions() {
        assert_eq!(
            texts("Llama-3.1 beats GPT-5 and qwen2.5-vl."),
            vec![
                "llama-3.1",
                "llama",
                "beat",
                "gpt-5",
                "gpt",
                "qwen2.5-vl",
                "qwen2",
                "vl"
            ]
        );
        assert_eq!(texts("end. Next"), vec!["end", "next"]);
    }

    #[test]
    fn korean_words_drop_particles_and_add_bigrams() {
        let toks = tokenize("트랜스포머를 학습했다. 모델은 빠르다");
        let words: Vec<_> = toks
            .iter()
            .filter(|t| t.kind == TokenKind::Word)
            .map(|t| t.text.as_str())
            .collect();
        assert_eq!(words, vec!["트랜스포머", "학습했다", "모델", "빠르다"]);
        let bigrams: Vec<_> = toks
            .iter()
            .filter(|t| t.kind == TokenKind::Bigram)
            .map(|t| t.text.as_str())
            .collect();
        assert!(bigrams.starts_with(&["트랜", "랜스", "스포", "포머"]));
        assert!(!bigrams.contains(&"모델"));
    }

    #[test]
    fn empty_and_adjacent_scripts_keep_utf8_boundaries() {
        assert!(texts("").is_empty());
        assert!(texts("😀。123").is_empty());
        assert_eq!(texts("RAG모델은GPT-5"), vec!["rag", "모델", "gpt-5", "gpt"]);
        assert_eq!(texts("café 모델"), vec!["café", "모델"]);
    }

    #[test]
    fn particles_and_filler_words_are_not_tokens() {
        assert_eq!(texts("에서 있음 같은 GN"), Vec::<String>::new());
        assert_eq!(texts("서울에서 개발"), vec!["서울", "개발"]);
    }

    #[test]
    fn mixed_text() {
        assert_eq!(
            texts("허깅페이스의 RAG 데모"),
            vec!["허깅페이스", "허깅", "깅페", "페이", "이스", "rag", "데모"]
        );
    }
}
