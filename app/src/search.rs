//! Ranking for bookmark search: how keyword and semantic matches are merged
//! into one list, and which passage explains each result. Everything here is
//! pure; the SQL lives in `library.rs` and the embedding side in [`semantic`].
use std::collections::HashMap;
use uuid::Uuid;

#[cfg(feature = "qdrant")]
pub mod semantic;

/// Reciprocal rank fusion constant: how quickly a list's influence fades with position.
const FUSION_K: f32 = 60.0;
/// Bookmarks that contain only some of the words count for half of a full match.
const ANY_WORD_WEIGHT: f32 = 0.5;
/// Characters of a passage shown under a result.
pub const PASSAGE_CHARS: usize = 280;
/// Longest passage stored for search by meaning (`semantic::CHUNK_CHARS`).
const NEAREST_CHARS: usize = 500;

/// One bookmark that passed the owner, source and audience filters.
pub struct Candidate {
    pub id: Uuid,
    /// Every word of the query appears in the bookmark.
    pub exact: bool,
    /// Number of query words present plus their full-text prominence; zero when none are.
    pub rank: f32,
}

/// Merge three orderings with reciprocal rank fusion: bookmarks containing
/// every word, bookmarks ranked by the words they do contain, and bookmarks
/// whose passages are closest in meaning. Each semantic match carries a strength
/// from 0 to 1 (how close it is compared with the closest), so a faint
/// resemblance cannot outvote a strong one. The order of `candidates` settles ties. Semantic matches that are not candidates were filtered
/// out by the caller's SQL and stay out.
pub fn fuse(candidates: &[Candidate], semantic: &[(Uuid, f32)]) -> Vec<Uuid> {
    let mut scores: HashMap<Uuid, f32> = candidates.iter().map(|c| (c.id, 0.0)).collect();
    let mut add = |ids: &mut dyn Iterator<Item = (Uuid, f32)>, weight: f32| {
        let mut position = 0.0;
        for (id, strength) in ids {
            if let Some(score) = scores.get_mut(&id) {
                *score += weight * strength / (FUSION_K + position);
                position += 1.0;
            }
        }
    };
    let mut by_rank: Vec<&Candidate> = candidates.iter().filter(|c| c.rank > 0.0).collect();
    by_rank.sort_by(|a, b| b.rank.total_cmp(&a.rank));
    // Exact matches with no ranked word (a fragment of a longer word) follow the ranked ones.
    let fragments = candidates.iter().filter(|c| c.exact && c.rank <= 0.0);
    add(&mut by_rank.iter().copied().filter(|c| c.exact).chain(fragments).map(|c| (c.id, 1.0)), 1.0);
    add(&mut by_rank.iter().map(|c| (c.id, 1.0)), ANY_WORD_WEIGHT);
    add(&mut semantic.iter().copied(), 1.0);
    let mut order: Vec<(usize, Uuid, f32)> =
        candidates.iter().enumerate().map(|(i, c)| (i, c.id, scores[&c.id])).filter(|c| c.2 > 0.0).collect();
    order.sort_by(|a, b| b.2.total_cmp(&a.2).then(a.0.cmp(&b.0)));
    order.into_iter().map(|c| c.1).collect()
}

/// Words too common to explain why a bookmark matched.
const COMMON: &[&str] = &[
    "a",
    "about",
    "ago",
    "all",
    "an",
    "and",
    "any",
    "anything",
    "are",
    "as",
    "at",
    "be",
    "but",
    "by",
    "can",
    "day",
    "days",
    "did",
    "do",
    "does",
    "everything",
    "few",
    "for",
    "from",
    "get",
    "got",
    "guy",
    "had",
    "has",
    "have",
    "he",
    "her",
    "his",
    "how",
    "i",
    "i've",
    "if",
    "in",
    "into",
    "is",
    "it",
    "its",
    "ive",
    "me",
    "month",
    "months",
    "my",
    "of",
    "on",
    "one",
    "or",
    "our",
    "remember",
    "saved",
    "saw",
    "seen",
    "she",
    "so",
    "some",
    "someone",
    "something",
    "than",
    "that",
    "the",
    "their",
    "them",
    "there",
    "they",
    "thing",
    "things",
    "this",
    "to",
    "was",
    "we",
    "week",
    "weeks",
    "were",
    "what",
    "when",
    "where",
    "which",
    "who",
    "why",
    "with",
    "year",
    "years",
    "you",
    "your",
];

/// The words of a query that say what it is about, lowercased: what partial
/// matches are ranked on and what is pointed out in a passage.
pub fn terms(query: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for word in query.split_whitespace() {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        if word.chars().count() >= 2 && !COMMON.contains(&word.as_str()) && !found.contains(&word) {
            found.push(word);
        }
    }
    found
}

/// Lowercase without moving byte offsets, so matches map back onto the original text.
fn folded(text: &str) -> String {
    let lower = text.to_lowercase();
    if lower.len() == text.len() { lower } else { text.to_ascii_lowercase() }
}

fn floor(text: &str, mut at: usize) -> usize {
    at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

fn ceil(text: &str, mut at: usize) -> usize {
    at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at += 1;
    }
    at
}

/// Byte ranges of `terms` in `text`, in order, overlaps merged.
pub fn occurrences(text: &str, terms: &[String]) -> Vec<(usize, usize)> {
    let lower = folded(text);
    let mut found: Vec<(usize, usize)> = Vec::new();
    for term in terms {
        // A page repeating one word thousands of times needs no more marks than this.
        found.extend(lower.match_indices(term.as_str()).take(256).map(|(at, hit)| (at, at + hit.len())));
    }
    found.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(found.len());
    for (start, end) in found {
        let (start, end) = (floor(text, start), ceil(text, end));
        match merged.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    merged
}

/// A passage and how many different query words it contains.
pub struct Passage {
    pub text: String,
    pub words: usize,
}

/// The stretch of `text`, about `width` characters, that contains the most
/// different `terms`; the earliest wins a tie. `None` when no term appears.
pub fn passage(text: &str, terms: &[String], width: usize) -> Option<Passage> {
    let lower = folded(text);
    let mut hits: Vec<(usize, usize)> = Vec::new();
    for (index, term) in terms.iter().enumerate() {
        hits.extend(lower.match_indices(term.as_str()).take(256).map(|(at, _)| (at, index)));
    }
    hits.sort_unstable();
    // Bytes are a fair stand-in for characters when choosing a window.
    let span = width * 2;
    let mut best: Option<(usize, usize)> = None;
    for (i, &(start, _)) in hits.iter().enumerate() {
        let mut seen = 0u64;
        for &(_, term) in hits[i..].iter().take_while(|hit| hit.0 < start + span) {
            seen |= 1 << (term % 64);
        }
        let words = seen.count_ones() as usize;
        if best.is_none_or(|(_, most)| words > most) {
            best = Some((start, words));
        }
    }
    let (start, words) = best?;
    Some(Passage { text: excerpt(text, start, width), words })
}

/// About `width` characters of `text` around byte `at`, cut at word
/// boundaries, whitespace collapsed, with an ellipsis where text was left out.
pub fn excerpt(text: &str, at: usize, width: usize) -> String {
    let at = floor(text, at);
    // Start a little before the match, at the beginning of a word.
    let lead = text[..at].char_indices().rev().take(width / 5).last().map_or(at, |(i, _)| i);
    let lead = match text[lead..at].find(char::is_whitespace) {
        Some(space) if lead > 0 => lead + space,
        _ => lead,
    };
    let mut end = text[lead..].char_indices().nth(width).map_or(text.len(), |(i, _)| lead + i);
    if end < text.len() {
        end = text[lead..end].rfind(char::is_whitespace).map_or(end, |space| lead + space);
    }
    let body = text[lead..end].split_whitespace().collect::<Vec<_>>().join(" ");
    format!("{}{body}{}", if lead > 0 { "…" } else { "" }, if end < text.len() { "…" } else { "" })
}

/// Choose what to show under a result. Literal matches explain themselves
/// best, so the stretch of the bookmark's own text with most query words wins
/// when it holds at least half of them. Otherwise the passage closest in
/// meaning is shown, narrowed to its best part.
pub fn explain(fields: &[&str], nearest: Option<&str>, terms: &[String]) -> String {
    let mut literal: Option<Passage> = None;
    for field in fields {
        if let Some(found) = passage(field, terms, PASSAGE_CHARS)
            && literal.as_ref().is_none_or(|best| found.words > best.words)
        {
            literal = Some(found);
        }
    }
    let enough = terms.len().div_ceil(2).max(1);
    match (literal, nearest) {
        (Some(found), _) if found.words >= enough => found.text,
        // A stored passage is short and about one thing; without a word to
        // centre on, it is shown whole.
        (_, Some(nearest)) => passage(nearest, terms, PASSAGE_CHARS)
            .map_or_else(|| excerpt(nearest, 0, NEAREST_CHARS), |found| found.text),
        (Some(found), None) => found.text,
        (None, None) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    #[test]
    fn full_matches_lead_and_agreement_between_lists_beats_either() {
        let candidates = [
            Candidate { id: id(1), exact: false, rank: 0.9 },
            Candidate { id: id(2), exact: true, rank: 0.2 },
            Candidate { id: id(3), exact: false, rank: 0.0 },
            Candidate { id: id(4), exact: true, rank: 0.0 },
            Candidate { id: id(5), exact: false, rank: 0.0 },
        ];
        // No embeddings: all words first (ranked, then fragments), then partial matches.
        assert_eq!(fuse(&candidates, &[]), [id(2), id(4), id(1)]);
        // A semantic-only match joins the list; one found both ways rises to the top.
        assert_eq!(fuse(&candidates, &[(id(1), 1.0), (id(3), 1.0), (id(9), 1.0)]), [id(1), id(2), id(3), id(4)]);
        // A faint resemblance on top of one shared word does not beat a close match in meaning.
        assert_eq!(fuse(&candidates[..1], &[(id(1), 0.2)]), [id(1)]);
        assert_eq!(fuse(&candidates, &[(id(5), 1.0), (id(1), 0.2)])[..2], [id(2), id(5)]);
        assert!(fuse(&[], &[(id(1), 1.0)]).is_empty());
    }

    #[test]
    fn terms_drop_filler_and_punctuation() {
        assert_eq!(terms("That open-source alternative to Vercel, I saw!"), ["open-source", "alternative", "vercel"]);
        assert_eq!(terms("Go go C++ a"), ["go"]);
        assert!(terms("the of and").is_empty());
    }

    #[test]
    fn passage_prefers_the_densest_stretch_and_marks_what_was_cut() {
        let filler = "lorem ipsum dolor sit amet ".repeat(30);
        let text = format!("Postgres intro. {filler}Later: run Postgres backups to object storage nightly. {filler}");
        let words = ["postgres".to_owned(), "backups".to_owned()];
        let found = passage(&text, &words, 80).unwrap();
        assert_eq!(found.words, 2);
        assert!(found.text.starts_with('…') && found.text.ends_with('…'), "{}", found.text);
        assert!(found.text.contains("run Postgres backups"), "{}", found.text);
        assert!(found.text.chars().count() <= 82);
        assert!(passage(&text, &["absent".to_owned()], 80).is_none());
        // Short text is returned whole, and multi-byte text is never split inside a character.
        assert_eq!(passage("Tiny Postgres note", &words, 80).unwrap().text, "Tiny Postgres note");
        let accented = "é".repeat(400) + " postgres " + &"ü".repeat(400);
        assert!(passage(&accented, &words, 40).unwrap().text.contains("postgres"));
        assert_eq!(
            occurrences("Rust and RUST, trusted", &["rust".to_owned(), "trust".to_owned()]),
            [(0, 4), (9, 13), (15, 20)]
        );
    }

    #[test]
    fn explanation_prefers_literal_matches_then_the_nearest_passage() {
        let words = terms("self hosted deploy platform");
        let nearest = "Coolify lets you run apps on your own server.";
        // Half of the words in the bookmark's own text is enough.
        assert_eq!(explain(&["", "A deploy platform for teams"], Some(nearest), &words), "A deploy platform for teams");
        // One word of four is not; the nearest passage explains the match better.
        assert_eq!(explain(&["We deploy weekly"], Some(nearest), &words), nearest);
        assert_eq!(explain(&["We deploy weekly"], None, &words), "We deploy weekly");
        assert_eq!(explain(&["Nothing relevant"], None, &words), "");
    }
}
