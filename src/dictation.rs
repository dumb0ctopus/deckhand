//! Turns what was said into what should be typed: spaces and capitals that fit the text already
//! there, web addresses, and a few spoken commands.

use serde::Serialize;

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "kind", content = "what", rename_all = "lowercase")]
pub enum Said {
    Type(String),
    /// Keys to press, as `inject::parse_combo` reads them.
    Keys(&'static str),
    /// Take back what was said last.
    Scratch,
    /// Stop listening.
    Stop,
    Nothing,
}

/// Small words that only have a capital because the model takes every start for a sentence's. Others
/// might be names, so they keep theirs.
const SMALL: [&str; 84] = [
    "a", "about", "after", "all", "also", "an", "and", "are", "as", "at", "be", "because", "been", "before", "but", "by",
    "can", "could", "did", "do", "does", "don't", "for", "from", "get", "go", "had", "has", "have", "he", "her", "here",
    "his", "how", "if", "in", "is", "it", "it's", "just", "let", "like", "maybe", "me", "more", "my", "no", "not", "of",
    "on", "or", "our", "please", "she", "so", "some", "that", "that's", "the", "their", "then", "there", "they", "this",
    "to", "too", "up", "was", "we", "were", "what", "when", "where", "which", "who", "why", "will", "with", "would",
    "yes", "you", "your", "you're", "really",
];
const ENDS: [&str; 12] = ["com", "org", "net", "io", "co", "uk", "tv", "dev", "app", "gov", "edu", "me"];
const MAIL: [&str; 8] = ["gmail.com", "yahoo.com", "outlook.com", "hotmail.com", "icloud.com", "live.com", "proton.me", "aol.com"];

fn plain(w: &str) -> String {
    w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()
}

/// Joins the parts of a spoken address: "YouTube dot com" and "YouTube. com" are youtube.com.
pub fn tidy(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut i = 0;
    while i < words.len() {
        let w = words[i];
        let next = words.get(i + 1).map(|n| plain(n));
        let end = |n: &Option<String>| n.as_deref().is_some_and(|n| ENDS.contains(&n));
        let tail = |n: &str| n.trim_start_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        if let Some(last) = out.last_mut() {
            if plain(w) == "dot" && end(&next) {
                *last = format!("{}.{}", last.trim_end_matches(['.', ',']).to_lowercase(), tail(words[i + 1]));
                i += 2;
                continue;
            }
            let lower = w.chars().next().is_some_and(char::is_lowercase);
            if last.len() > 1 && last.ends_with('.') && lower && ENDS[..4].contains(&plain(w).as_str()) {
                *last = format!("{}{}", last.to_lowercase(), tail(w));
                i += 1;
                continue;
            }
        }
        out.push(w.to_string());
        i += 1;
    }
    // "david at gmail.com"
    let at = (1..out.len().saturating_sub(1)).find(|i| out[*i].eq_ignore_ascii_case("at") && MAIL.contains(&plain(&out[i + 1]).as_str()));
    if let Some(i) = at {
        let mail = format!("{}@{}", out[i - 1].to_lowercase(), out[i + 1]);
        out.splice(i - 1..=i + 1, [mail]);
    }
    out.join(" ")
}

/// How questions that need an answer begin. Not every "when" or "what" is one: "When I get home…"
const ASKS: [&str; 50] = [
    "are you", "are they", "are we", "are there", "is it", "is he", "is she", "is there", "is that", "is this", "can you",
    "can i", "can we", "could you", "could we", "do you", "do we", "do they", "does it", "does he", "does she", "did you",
    "did he", "did she", "did they", "will you", "will it", "would you", "should i", "should we", "have you", "has he",
    "has she", "how are", "how is", "how much", "how many", "how do", "how did", "how long", "what is", "what's", "what are",
    "what time", "what do", "what did", "where is", "where are", "who is", "why is",
];

/// The model only knows that a sentence has ended once the next one starts, so a question that is the
/// last thing said comes without its mark.
fn asks(said: &str) -> bool {
    let last = said.rsplit(['.', '?', '!', ',']).next().unwrap_or("").trim().to_lowercase();
    last.split_whitespace().count() >= 3 && ASKS.iter().any(|a| last.strip_prefix(a).is_some_and(|r| r.starts_with(' ')))
}

/// `before` is the text in front of the caret, when that is known.
pub fn fit(before: Option<&str>, said: &str, one_line: bool) -> Said {
    let said = said.trim();
    let command = said.to_lowercase().replace(|c: char| !c.is_alphanumeric() && c != ' ', "");
    match command.as_str() {
        "" => return Said::Nothing,
        "scratch that" | "delete that" => return Said::Scratch,
        "undo" | "undo that" => return Said::Keys("ctrl+z"),
        "select all" => return Said::Keys("ctrl+a"),
        "press enter" | "send it" | "send message" | "send the message" => return Said::Keys("enter"),
        // In a chat, Enter alone would send it.
        "new line" | "newline" | "next line" => return Said::Keys("shift+enter"),
        "stop listening" => return Said::Stop,
        _ => {}
    }
    let mut text = said.to_string();
    let first = text.split_whitespace().next().unwrap_or("").to_string();
    let only = text.split_whitespace().count() == 1;
    // Nobody searches for a full stop, nor ends an address with one.
    if one_line || only && first.trim_end_matches('.').contains(['.', '@']) {
        text = text.trim_end_matches('.').to_string();
    }
    if text.ends_with(char::is_alphanumeric) && asks(&text) {
        text.push('?');
    }
    let Some(b) = before else { return Said::Type(text) };
    let end = b.trim_end_matches([' ', '\u{a0}']);
    // The model's mark for the sentence before, which already has one.
    if end.ends_with(['.', '!', '?']) && text.starts_with(['.', '!', '?', ',']) {
        text = text.trim_start_matches(['.', '!', '?', ',', ' ']).to_string();
        if text.is_empty() {
            return Said::Nothing;
        }
    }
    let first = text.split_whitespace().next().unwrap_or("").to_string();
    let inside = !end.is_empty() && !end.ends_with(['.', '!', '?', '\n', ':', '(', '[', '"', '\u{201c}']);
    if inside && SMALL.contains(&plain(&first).as_str()) {
        text = text[..1].to_lowercase() + &text[1..];
    }
    let joined = b.is_empty() || b.ends_with(|c: char| c.is_whitespace() || matches!(c, '(' | '[' | '{' | '"' | '/' | '@' | '#' | '\u{201c}'));
    if !joined && !text.starts_with([',', '.', '!', '?', ';', ':', ')']) {
        text.insert(0, ' ');
    }
    Said::Type(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(before: &str, said: &str) -> String {
        match fit(Some(before), said, false) {
            Said::Type(s) => s,
            x => panic!("{x:?}"),
        }
    }

    #[test]
    fn joins_addresses() {
        assert_eq!(tidy("Open YouTube dot com"), "Open youtube.com");
        assert_eq!(tidy("Open YouTube dot com."), "Open youtube.com.");
        assert_eq!(tidy("Open YouTube. com"), "Open youtube.com");
        assert_eq!(tidy("go to bbc dot co dot uk"), "go to bbc.co.uk");
        assert_eq!(tidy("David at gmail dot com"), "david@gmail.com");
        assert_eq!(tidy("Meet me at Gmail."), "Meet me at Gmail.");
        assert_eq!(tidy("I can't. Come here."), "I can't. Come here.");
        assert_eq!(tidy("Join the dots."), "Join the dots.");
        assert_eq!(tidy(" "), "");
    }

    #[test]
    fn fits_what_is_already_there() {
        assert_eq!(t("", "Hello there."), "Hello there.");
        assert_eq!(t("Hi.", "How are you?"), " How are you?");
        assert_eq!(t("Hi. ", "How are you?"), "How are you?");
        assert_eq!(t("I went", "To the shop."), " to the shop.");
        assert_eq!(t("I met ", "David."), "David.", "it may be a name");
        assert_eq!(t("I think ", "I know."), "I know.");
        assert_eq!(t("hello\n", "The end."), "The end.");
        assert_eq!(t("(", "The end."), "The end.");
    }

    #[test]
    fn a_pause_carries_on_the_same_sentence() {
        assert_eq!(t("Are you coming tonight?", "? Let me know."), " Let me know.");
        assert_eq!(t("I am on my way", ". See you soon"), ". See you soon");
        assert_eq!(t("I am on my way", "to the shop"), " to the shop");
        assert_eq!(fit(Some("Fine."), ".", false), Said::Nothing);
    }

    #[test]
    fn a_question_gets_its_mark() {
        assert_eq!(t("", "Are you still coming over tonight"), "Are you still coming over tonight?");
        assert_eq!(t("", "Hey, are you coming home"), "Hey, are you coming home?");
        assert_eq!(t("", "When I get home I'll call"), "When I get home I'll call");
        assert_eq!(t("", "How are you?"), "How are you?");
    }

    #[test]
    fn a_search_box_gets_no_full_stop() {
        assert_eq!(fit(Some(""), "Funny cat videos.", true), Said::Type("Funny cat videos".into()));
        assert_eq!(fit(Some(""), "Who is he?", true), Said::Type("Who is he?".into()));
        assert_eq!(t("", "youtube.com."), "youtube.com");
        assert_eq!(fit(None, "Hello.", false), Said::Type("Hello.".into()));
    }

    #[test]
    fn hears_commands_only_on_their_own() {
        assert_eq!(fit(None, "Scratch that.", false), Said::Scratch);
        assert_eq!(fit(None, "New line.", false), Said::Keys("shift+enter"));
        assert_eq!(fit(None, "Send it!", false), Said::Keys("enter"));
        assert_eq!(fit(None, "...", false), Said::Nothing);
        assert_eq!(t("", "Please send it tomorrow."), "Please send it tomorrow.");
    }

    #[test]
    fn commands_are_keys_that_exist() {
        for s in ["undo", "select all", "press enter", "new line"] {
            let Said::Keys(k) = fit(None, s, false) else { panic!("{s}") };
            assert!(crate::inject::parse_combo(k).is_some(), "{k}");
        }
    }
}
