//! Which words might come next: Windows' own guesses, mixed with the words this person uses. Both
//! come from this PC, and nothing is sent anywhere.

use serde::{Deserialize, Serialize};
use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use windows::core::HSTRING;
use windows::Data::Text::{TextPredictionGenerator, TextPredictionOptions};
use windows::Win32::Globalization::GetUserDefaultLocaleName;
use windows_collections::IIterable;

/// How many fit above the keyboard.
const SHOWN: usize = 3;
/// Fewer uses than this may have been a slip.
const KNOWN: u32 = 2;
const MOST: usize = 4000;

/// `before` is the text in front of the caret. Its last word may be unfinished.
pub fn suggest(before: &str, learn: bool) -> Vec<String> {
    let (prev, typed) = split(before);
    let mine = if learn { memory().lock().unwrap().guess(prev.last().map_or("", |w| w), typed) } else { Vec::new() };
    pick(typed, prev.is_empty() || starts_sentence(before, typed), mine, windows_guess(&prev, typed))
}

/// Remembers the words that were finished in the last `new` characters of `before`.
pub fn learn(before: &str, new: usize) {
    let from = before.chars().count().saturating_sub(new);
    let ends = before.char_indices().enumerate().filter(|(i, (_, c))| *i >= from && !part_of_word(*c)).map(|(_, (at, _))| at);
    let mut m = memory().lock().unwrap();
    let mut any = false;
    for end in ends.chain([before.len()]) {
        let done = before[..end].trim_end_matches(['.', '-', '\'']);
        let (prev, word) = split(done);
        if worth_keeping(word) && (end == before.len() || before[..end].ends_with(part_of_word)) {
            m.add(prev.last().map_or("", |w| w), word);
            any = true;
        }
    }
    if any {
        m.save();
    }
}

pub fn forget() {
    let mut m = memory().lock().unwrap();
    *m = Memory::default();
    let _ = std::fs::remove_file(path());
}

// --- text -------------------------------------------------------------------------------------

pub fn part_of_word(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '\'' | '’' | '-' | '.' | '@' | '_')
}

/// The finished words of this sentence, last one last, and the one still being typed.
pub fn split(before: &str) -> (Vec<&str>, &str) {
    let from = before.rfind(|c| !part_of_word(c)).map_or(0, |i| i + before[i..].chars().next().map_or(1, char::len_utf8));
    let (rest, typed) = before.split_at(from);
    let end = rest.trim_end();
    let sentence = end.rfind(['.', '!', '?', '\n', ';', ':']).map_or(end, |i| end[i..].trim_start_matches(['.', '!', '?', '\n', ';', ':']));
    // A new line starts afresh, even when the last one didn't end in a full stop.
    let sentence = if rest.ends_with('\n') { "" } else { sentence };
    let words: Vec<&str> = sentence.split(|c| !part_of_word(c)).filter(|w| !w.is_empty()).collect();
    (words[words.len().saturating_sub(5)..].to_vec(), typed)
}

fn starts_sentence(before: &str, typed: &str) -> bool {
    let rest = before[..before.len() - typed.len()].trim_end_matches([' ', '\u{a0}']);
    rest.is_empty() || rest.ends_with(['.', '!', '?', '\n'])
}

/// Words, names and sites. Not numbers, and nothing that looks like a password or a code.
pub fn worth_keeping(w: &str) -> bool {
    let n = w.chars().count();
    let letters = w.chars().all(|c| c.is_alphabetic() || matches!(c, '\'' | '’' | '-' | '.' | '@' | '_'));
    let odd = w.chars().skip(1).filter(|c| c.is_uppercase()).count();
    (2..=40).contains(&n) && letters && w.chars().next().is_some_and(char::is_alphabetic) && (odd <= 2 || odd + 1 == n && n <= 6)
}

// --- this person's words ----------------------------------------------------------------------

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Memory {
    words: BTreeMap<String, u32>,
    /// A word, then what has followed it. "" is the start of a sentence.
    pairs: BTreeMap<String, BTreeMap<String, u32>>,
}

fn path() -> PathBuf {
    crate::config::folder().join("words.json")
}

fn memory() -> &'static Mutex<Memory> {
    static M: OnceLock<Mutex<Memory>> = OnceLock::new();
    M.get_or_init(|| {
        let m = std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok());
        Mutex::new(m.unwrap_or_default())
    })
}

impl Memory {
    fn add(&mut self, prev: &str, word: &str) {
        // A sentence gives its first word a capital that isn't the word's own.
        let word = match self.words.contains_key(&word.to_lowercase()) || prev.is_empty() && !is_name(word) {
            true => word.to_lowercase(),
            false => word.to_string(),
        };
        *self.words.entry(word.clone()).or_default() += 1;
        *self.pairs.entry(prev.to_lowercase()).or_default().entry(word).or_default() += 1;
        if self.words.len() > MOST {
            self.trim();
        }
    }

    /// Halves every count, so that what isn't used any more makes room.
    fn trim(&mut self) {
        let halve = |m: &mut BTreeMap<String, u32>| m.retain(|_, n| { *n /= 2; *n > 0 });
        halve(&mut self.words);
        self.pairs.values_mut().for_each(halve);
        self.pairs.retain(|_, m| !m.is_empty());
    }

    /// The best first. True for those that have followed `prev` before.
    fn guess(&self, prev: &str, typed: &str) -> Vec<(String, bool)> {
        let after = self.pairs.get(&prev.to_lowercase());
        let t = bare(typed);
        let mut v: Vec<(&String, u32, bool)> = if t.is_empty() {
            after.into_iter().flatten().filter(|(_, n)| **n >= KNOWN).map(|(w, n)| (w, *n, true)).collect()
        } else {
            let here = |w: &String| after.and_then(|m| m.get(w)).copied().unwrap_or(0);
            self.words
                .iter()
                .filter(|(w, n)| **n >= KNOWN && bare(w).starts_with(&t) && w.chars().count() > typed.chars().count())
                .map(|(w, n)| (w, n + here(w) * 8, here(w) > 0))
                .collect()
        };
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.len().cmp(&b.0.len())));
        v.into_iter().take(SHOWN).map(|(w, _, h)| (w.clone(), h)).collect()
    }

    fn save(&self) {
        let p = path();
        let _ = p.parent().map(std::fs::create_dir_all);
        let tmp = p.with_extension("tmp");
        if let Ok(t) = serde_json::to_string(self) {
            let _ = std::fs::write(&tmp, t).and_then(|_| std::fs::rename(&tmp, &p));
        }
    }
}

/// A capital that isn't only the first letter: WhatsApp, NASA.
pub fn is_name(w: &str) -> bool {
    w.chars().skip(1).any(char::is_uppercase)
}

fn bare(s: &str) -> String {
    s.to_lowercase().replace(['\'', '’'], "")
}

/// What Windows is set to, such as en-GB.
pub fn locale() -> String {
    let mut b = [0u16; 85];
    let n = unsafe { GetUserDefaultLocaleName(&mut b) }.max(1) as usize - 1;
    String::from_utf16_lossy(&b[..n])
}

// --- Windows' guesses -------------------------------------------------------------------------

fn windows_guess(prev: &[&str], typed: &str) -> Vec<String> {
    thread_local!(static G: OnceCell<Option<TextPredictionGenerator>> = const { OnceCell::new() });
    let make = || {
        let mine = HSTRING::from(locale());
        // Windows also makes one for a language it has no words for, and that one stays silent.
        let knows_words = |g: &TextPredictionGenerator| !ask(g, &[], "th").is_empty() || !ask(g, &[], "de").is_empty();
        [mine, HSTRING::from("en-US")].iter().filter_map(|l| TextPredictionGenerator::Create(l).ok()).find(knows_words)
    };
    G.with(|g| g.get_or_init(make).as_ref().map(|g| ask(g, prev, typed)).unwrap_or_default())
}

fn ask(g: &TextPredictionGenerator, prev: &[&str], typed: &str) -> Vec<String> {
    let before: IIterable<HSTRING> = prev.iter().map(|w| HSTRING::from(*w)).collect::<Vec<_>>().into();
    let both = TextPredictionOptions::Predictions | TextPredictionOptions::Corrections;
    let found = if typed.is_empty() {
        g.GetNextWordCandidatesAsync(12, &before).and_then(|r| r.get())
    } else {
        g.GetCandidatesWithParametersAsync(&HSTRING::from(typed), 16, both, &before).and_then(|r| r.get())
    };
    found.map(|r| r.into_iter().map(|h| h.to_string()).collect()).unwrap_or_default()
}

/// Mixes the two. What this person has said right here before comes first, then Windows' best guess,
/// then their other words. A correction is only worth showing when nothing carries on from `typed`.
fn pick(typed: &str, start: bool, mine: Vec<(String, bool)>, theirs: Vec<String>) -> Vec<String> {
    let t = bare(typed);
    let real = |w: &String| !w.contains(' ') && *w != typed && (w.chars().count() > 1 || w.eq_ignore_ascii_case("i") || w == "a") && w.chars().any(char::is_alphabetic);
    let (on, off): (Vec<_>, Vec<_>) = theirs.into_iter().filter(real).partition(|w| bare(w).starts_with(&t));
    let (here, rest): (Vec<_>, Vec<_>) = mine.into_iter().partition(|m| m.1);
    let mut on = on.into_iter();
    let mut all: Vec<String> = here.into_iter().map(|m| m.0).collect();
    all.extend(on.next());
    all.extend(rest.into_iter().map(|m| m.0));
    all.extend(on);
    if t.chars().count() >= 3 {
        all.extend(off.into_iter().take(usize::from(all.is_empty())));
    }
    let capital = if t.is_empty() { start } else { typed.chars().next().is_some_and(char::is_uppercase) };
    let mut out: Vec<String> = Vec::new();
    for w in all {
        let mut c = w.chars();
        let site = w.contains(['.', '@']);
        let w = if capital && !site { c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect()) } else { w };
        if !out.iter().any(|o| o.eq_ignore_ascii_case(&w)) {
            out.push(w);
        }
    }
    out.truncate(SHOWN);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Vec<String> {
        s.split(',').filter(|s| !s.is_empty()).map(String::from).collect()
    }

    /// Needs Windows' own word list, which a build machine may not have.
    #[test]
    #[ignore]
    fn windows_knows_words() {
        for t in ["th", "gr", "Hel", "how are y", "how are ", "see you to", "see you ", "thank ", "happy birth", "I am going to the ", "what time ", "teh", "definately", ""] {
            let at = std::time::Instant::now();
            println!("{t:?} -> {:?} ({} ms)", suggest(t, false), at.elapsed().as_millis());
        }
        assert!(!suggest("th", false).is_empty());
    }

    #[test]
    fn finds_the_sentence_and_the_word() {
        assert_eq!(split("how are y"), (vec!["how", "are"], "y"));
        assert_eq!(split("Fine. See you "), (vec!["See", "you"], ""));
        assert_eq!(split("go to github.co"), (vec!["go", "to"], "github.co"));
        assert_eq!(split("hello\n"), (vec![], ""));
        assert_eq!(split("a b c d e f g").0, ["b", "c", "d", "e", "f"]);
        assert_eq!(split("café — né"), (vec!["café"], "né"));
        assert_eq!(split(""), (vec![], ""));
    }

    #[test]
    fn words_carry_on_from_what_was_typed() {
        assert_eq!(pick("hel", false, vec![], v("yep,hello,he'll,help,he m,gel")), ["hello", "he'll", "help"]);
        assert_eq!(pick("Hel", false, vec![], v("hello,Hello,help")), ["Hello", "Help"]);
        assert_eq!(pick("whats", false, vec![], v("what's,what a,WhatsApp")), ["what's", "WhatsApp"]);
        assert_eq!(pick("wolrd", false, vec![], v("world,word")), ["world"]);
        assert!(pick("xq", false, vec![], v("so,to")).is_empty());
    }

    #[test]
    fn a_sentence_starts_with_a_capital() {
        assert_eq!(pick("", true, vec![], v("i,the,what")), ["I", "The", "What"]);
        assert_eq!(pick("", false, vec![], v("you,.,the")), ["you", "the"]);
        assert!(starts_sentence("Fine. ", ""));
        assert!(!starts_sentence("see you ", ""));
    }

    #[test]
    fn learns_what_is_used_twice() {
        let mut m = Memory::default();
        m.add("call", "Tunde");
        assert!(m.guess("call", "").is_empty(), "once may be a slip");
        m.add("call", "Tunde");
        assert_eq!(m.guess("call", ""), [("Tunde".to_string(), true)]);
        assert_eq!(m.guess("", "tu"), [("Tunde".to_string(), false)]);
        // Said here before, so it goes ahead of what Windows thinks.
        assert_eq!(pick("t", false, m.guess("call", "t"), v("the,to")), ["Tunde", "the", "to"]);
        assert_eq!(pick("t", false, m.guess("", "t"), v("the,to")), ["the", "Tunde", "to"]);
    }

    #[test]
    fn the_first_word_of_a_sentence_loses_its_capital() {
        let mut m = Memory::default();
        m.add("", "Hello");
        m.add("", "Hello");
        m.add("", "WhatsApp");
        assert_eq!(m.words.get("hello"), Some(&2));
        assert!(m.words.contains_key("WhatsApp"));
    }

    #[test]
    fn keeps_words_and_sites_but_not_secrets() {
        for w in ["hello", "don't", "WhatsApp", "youtube.com", "NASA", "well-known"] {
            assert!(worth_keeping(w), "{w}");
        }
        for w in ["", "a", "1234", "hunter2", "xK9pQz", "aBcDeFgH", "-x", "4111-1111"] {
            assert!(!worth_keeping(w), "{w}");
        }
    }

    #[test]
    fn old_words_make_room() {
        let mut m = Memory::default();
        for i in 0..=MOST {
            m.words.insert(format!("w{i}"), 1);
        }
        m.words.insert("often".into(), 9);
        m.trim();
        assert_eq!(m.words.len(), 1);
    }
}
