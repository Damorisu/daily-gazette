use super::arxiv;
use crate::html::{self, truncate_chars};
use crate::item::{Item, Kind};
use crate::json;
use crate::url;

pub fn parse(body: &str, now: i64) -> Result<Vec<Item>, String> {
    let v = json::parse(body).map_err(|e| e.to_string())?;
    let hits = v.array_at("hits").ok_or("hits가 없음")?;
    let mut out = Vec::new();
    for h in hits {
        let Some(object_id) = h.str_at("objectID") else {
            continue;
        };
        let title = h.str_at("title").unwrap_or("").trim();
        if title.is_empty() {
            continue;
        }
        let discussion = format!("https://news.ycombinator.com/item?id={object_id}");
        let link = h
            .str_at("url")
            .filter(|u| !u.is_empty())
            .map(url::normalize);
        let arxiv_id = link.as_deref().and_then(arxiv::find_id);
        let target = link.clone().unwrap_or_else(|| discussion.clone());
        let (id, kind) = match &arxiv_id {
            Some(a) => (format!("arxiv:{a}"), Kind::Paper),
            None => (format!("url:{}", url::key(&target)), Kind::News),
        };
        let mut it = Item::new(id, kind, title.to_string(), target, "hn", now);
        if let Some(t) = h.str_at("story_text") {
            it.text = truncate_chars(&html::to_text(t), super::TEXT_MAX);
        }
        it.published = h.i64_at("created_at_i").unwrap_or(now);
        if let Some(n) = h.f64_at("points") {
            it.set_signal("hn.points", n);
        }
        if let Some(n) = h.f64_at("num_comments") {
            it.set_signal("hn.comments", n);
        }
        for tag in h.strings_at("_tags") {
            if matches!(tag.as_str(), "show_hn" | "ask_hn") {
                it.categories.push(tag);
            }
        }
        it.add_link("HN 토론", &discussion);
        it.arxiv_id = arxiv_id;
        out.push(it);
    }
    Ok(out)
}
