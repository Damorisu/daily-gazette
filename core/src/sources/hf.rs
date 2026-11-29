use super::arxiv;
use crate::html::truncate_chars;
use crate::item::{Item, Kind};
use crate::json::{self, Value};
use crate::time;

fn parse_array(body: &str) -> Result<Vec<Value>, String> {
    match json::parse(body).map_err(|e| e.to_string())? {
        Value::Arr(a) => Ok(a),
        _ => Err("JSON 배열이 아님".to_string()),
    }
}

pub fn parse_papers(body: &str, now: i64) -> Result<Vec<Item>, String> {
    let mut out = Vec::new();
    for e in parse_array(body)? {
        let Some(paper) = e.get("paper") else {
            continue;
        };
        let Some(id) = paper.str_at("id").and_then(arxiv::parse_id) else {
            continue;
        };
        let title = e
            .str_at("title")
            .or_else(|| paper.str_at("title"))
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let summary = e
            .str_at("summary")
            .or_else(|| paper.str_at("summary"))
            .unwrap_or("");
        let mut it = Item::new(
            format!("arxiv:{id}"),
            Kind::Paper,
            title,
            arxiv::abs_url(&id),
            "hf-papers",
            now,
        );
        it.text = truncate_chars(summary.trim(), super::TEXT_MAX);
        it.authors = paper
            .array_at("authors")
            .unwrap_or_default()
            .iter()
            .filter_map(|a| a.str_at("name").map(|n| n.trim().to_string()))
            .filter(|n| !n.is_empty())
            .collect();
        it.published = e
            .str_at("publishedAt")
            .or_else(|| paper.str_at("publishedAt"))
            .and_then(time::parse_rfc3339)
            .unwrap_or(now);
        if let Some(n) = paper.f64_at("upvotes") {
            it.set_signal("hf.upvotes", n);
        }
        if let Some(n) = e.f64_at("numComments") {
            it.set_signal("hf.comments", n);
        }
        it.add_link(
            "Hugging Face",
            &format!("https://huggingface.co/papers/{id}"),
        );
        it.add_link("arXiv", &arxiv::abs_url(&id));
        it.add_link("PDF", &arxiv::pdf_url(&id));
        if let Some(p) = paper.str_at("projectPage") {
            it.add_link("프로젝트", p);
        }
        if let Some(g) = paper.str_at("githubRepo") {
            it.add_link("GitHub", g);
        }
        it.arxiv_id = Some(id);
        out.push(it);
    }
    Ok(out)
}

fn useful_tags(v: &Value) -> Vec<String> {
    v.strings_at("tags")
        .into_iter()
        .filter(|t| {
            !t.starts_with("region:")
                && !t.starts_with("deploy:")
                && !matches!(
                    t.as_str(),
                    "endpoints_compatible" | "autotrain_compatible" | "eval-results"
                )
        })
        .collect()
}

fn repo_items(body: &str, now: i64, space: bool) -> Result<Vec<Item>, String> {
    let (kind, prefix, source) = if space {
        (Kind::Space, "hf-space", "hf-spaces")
    } else {
        (Kind::Model, "hf-model", "hf-models")
    };
    let mut out = Vec::new();
    for e in parse_array(body)? {
        let Some(id) = e.str_at("id").filter(|s| !s.is_empty()) else {
            continue;
        };
        if e.bool_at("private") == Some(true) {
            continue;
        }
        let url = if space {
            format!("https://huggingface.co/spaces/{id}")
        } else {
            format!("https://huggingface.co/{id}")
        };
        let mut it = Item::new(
            format!("{prefix}:{id}"),
            kind,
            id.to_string(),
            url.clone(),
            source,
            now,
        );
        let mut cats = Vec::new();
        for key in ["pipeline_tag", "library_name", "sdk"] {
            if let Some(t) = e.str_at(key) {
                cats.push(t.to_string());
            }
        }
        for t in useful_tags(&e) {
            if !cats.contains(&t) {
                cats.push(t);
            }
        }
        it.text = cats.join(", ");
        it.categories = cats;
        if let Some((owner, _)) = id.split_once('/') {
            it.authors = vec![owner.to_string()];
        }
        it.published = e
            .str_at("createdAt")
            .and_then(time::parse_rfc3339)
            .unwrap_or(now);
        for (field, signal) in [
            ("trendingScore", "hf.trending"),
            ("likes", "hf.likes"),
            ("downloads", "hf.downloads"),
        ] {
            if let Some(n) = e.f64_at(field) {
                it.set_signal(signal, n);
            }
        }
        it.add_link("Hugging Face", &url);
        out.push(it);
    }
    Ok(out)
}

pub fn parse_models(body: &str, now: i64) -> Result<Vec<Item>, String> {
    repo_items(body, now, false)
}

pub fn parse_spaces(body: &str, now: i64) -> Result<Vec<Item>, String> {
    repo_items(body, now, true)
}
