//! Mends the words that voice typing is known to get wrong, going by the words this person types and
//! by what they have put right before. It all stays on this PC. When in doubt, nothing is changed.

use crate::words;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::{Interface, HSTRING};
use windows::Win32::Globalization::{ISpellChecker, ISpellCheckerFactory, SpellCheckerFactory};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};

/// A word typed fewer times than this may have been a slip.
const SURE: u32 = 3;
const MOST: usize = 1000;
/// No sentence waits longer than this for Windows to say whether something is a word.
const PATIENCE: Duration = Duration::from_millis(3);

/// Spells what was said the way this person would. `learned` is whether to go by what they typed.
pub fn mend(text: String, learned: bool) -> String {
    let mut s = shop().lock().unwrap();
    let until = Instant::now() + PATIENCE;
    let (new, mends) = s.book.mend(&text, learned, &|w| is_word(w, until));
    s.mends.extend(mends);
    let old = s.mends.len().saturating_sub(20);
    s.mends.drain(..old);
    new
}

/// `what` was typed for someone who said it, right after `before`.
pub fn said(before: Option<&str>, what: &str) {
    let mut s = shop().lock().unwrap();
    s.watch = Some(Watch::after(s.watch.take(), before, what));
}

/// Someone moved the caret. This is what is in front of it now, unless that is private.
pub fn looked(before: Option<&str>, learn: bool) {
    let mut s = shop().lock().unwrap();
    let until = Instant::now() + PATIENCE * 10;
    if s.looked(before, learn, &|w| is_word(w, until)) {
        s.book.save();
    }
}

/// Learns from the words that were finished in the last `new` characters of `before`.
pub fn learn(before: &str, new: usize) {
    let mut s = shop().lock().unwrap();
    let until = Instant::now() + PATIENCE * 10;
    if s.learn(before, new, &|w| is_word(w, until)) {
        s.book.save();
    }
}

pub fn forget() {
    *shop().lock().unwrap() = Shop::default();
    let _ = std::fs::remove_file(path());
}

/// Gets everything ready before anyone speaks.
pub fn warm() {
    drop(shop().lock());
    is_word("ready", Instant::now());
}

// --- what is kept -----------------------------------------------------------------------------

#[derive(Default)]
struct Shop {
    book: Book,
    /// What was dictated last, to see what becomes of it.
    watch: Option<Watch>,
    /// The latest repairs: what was heard, and what was made of it.
    mends: Vec<(String, String)>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Book {
    /// Words typed by hand that aren't everyday ones, and how often.
    typed: BTreeMap<String, u32>,
    /// Two or three words in a row with one of those in it, such as the name of a museum.
    names: BTreeMap<String, u32>,
    /// Words and names put into the file by hand.
    added: Vec<String>,
    taught: Vec<Rule>,
    /// Repairs that were taken back.
    never: Vec<(String, String)>,
    #[serde(skip)]
    terms: Vec<Term>,
    /// What they typed or put in, in small letters.
    #[serde(skip)]
    known: HashSet<String>,
    #[serde(skip)]
    phrases: Vec<Phrase>,
    /// Where in `phrases` those are that begin or end with a word.
    #[serde(skip)]
    edges: HashMap<String, Vec<usize>>,
}

/// When you hear this, write that.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Rule {
    heard: String,
    write: String,
    times: u32,
    /// What was heard isn't English, so there is no need to look at the words around it.
    everywhere: bool,
    /// Where it was put right: the words around it, with a _ for the word itself.
    near: Vec<String>,
}

/// A word or a name of theirs, and how it sounds: as it is written, and as it was heard before.
struct Term {
    word: String,
    /// How many words it has.
    n: usize,
    sounds: Vec<Vec<u8>>,
    /// How many there are of each kind of sound.
    kinds: Vec<[i8; 6]>,
}

struct Phrase {
    words: Vec<String>,
    /// The same, as `norm` has them.
    keys: Vec<String>,
    added: bool,
}

fn path() -> PathBuf {
    crate::config::folder().join("repairs.json")
}

fn shop() -> &'static Mutex<Shop> {
    static S: OnceLock<Mutex<Shop>> = OnceLock::new();
    S.get_or_init(|| {
        let mut book: Book = std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        book.index();
        Mutex::new(Shop { book, ..Default::default() })
    })
}

impl Book {
    fn save(&self) {
        let p = path();
        let _ = p.parent().map(std::fs::create_dir_all);
        let tmp = p.with_extension("tmp");
        if let Ok(t) = serde_json::to_string(self) {
            let _ = std::fs::write(&tmp, t).and_then(|_| std::fs::rename(&tmp, &p));
        }
    }

    /// Works out how the words sound, once, rather than for every sentence.
    fn index(&mut self) {
        self.known = self.typed.keys().map(|w| w.to_lowercase()).chain(self.added.iter().flat_map(|a| a.split(' ')).map(str::to_lowercase)).collect();
        let mut all: BTreeMap<String, Vec<Vec<u8>>> = BTreeMap::new();
        let mut put = |w: &String, least: usize| {
            let s = spoken(&w.split(' ').collect::<Vec<_>>());
            if s.iter().any(|s| s.len() >= least) { all.entry(w.clone()).or_default().extend(s); }
        };
        // One they put in by hand, or where voice typing had something else, needs no more proof.
        let sure: Vec<&String> = self.added.iter().chain(self.taught.iter().map(|r| &r.write)).filter(|w| !w.split(' ').all(everyday)).collect();
        sure.iter().for_each(|w| put(w, 3));
        // With a capital or without, it is one word, written the way it mostly is.
        let mut both: HashMap<String, (u32, u32, &String)> = HashMap::new();
        for (w, n) in &self.typed {
            let b = both.entry(w.to_lowercase()).or_insert((0, 0, w));
            b.0 += n;
            if *n > b.1 { (b.1, b.2) = (*n, w); }
        }
        both.values().filter(|b| b.0 >= SURE && !sure.iter().any(|s| same(s, b.2))).for_each(|b| put(b.2, 4));
        // Half of a longer name is no name of its own.
        let half: HashSet<String> = self.names.iter().filter(|(_, n)| **n >= 2).flat_map(|(w, n)| {
            let all: Vec<&str> = w.split(' ').collect();
            all.windows(2).filter(|p| all.len() > 2 && self.names.get(&p.join(" ")).is_some_and(|half| half <= n)).map(|p| p.join(" ")).collect::<Vec<_>>()
        }).collect();
        let names: Vec<&String> = self.names.iter().filter(|(w, n)| **n >= 2 && !half.contains(*w)).map(|(w, _)| w).collect();
        names.iter().filter(|w| w.split(' ').all(|w| w.starts_with(char::is_uppercase))).for_each(|w| put(w, 4));
        // What it was heard as before is what it will be heard as again, or nearly.
        for r in &self.taught {
            let h: Vec<&str> = r.heard.split(' ').collect();
            if let Some(s) = all.get_mut(&r.write).filter(|_| !h.iter().all(|w| everyday(w))) { s.extend(spoken(&h).into_iter().filter(|s| s.len() > 4)); }
        }
        self.terms = all.into_iter().map(|(word, mut sounds)| {
            sounds.sort();
            sounds.dedup();
            Term { n: word.split(' ').count(), kinds: sounds.iter().map(|s| kinds(s)).collect(), sounds, word }
        }).collect();
        let long = self.added.iter().filter(|a| a.contains(' ')).map(|w| (w, true));
        let long = long.chain(names.into_iter().map(|w| (w, false)));
        self.phrases = long.map(|(p, added)| Phrase { words: p.split(' ').map(String::from).collect(), keys: p.split(' ').map(norm).collect(), added }).collect();
        // The longest says the most.
        self.phrases.sort_by_key(|p| std::cmp::Reverse(p.words.len()));
        self.edges.clear();
        for (i, p) in self.phrases.iter().enumerate() {
            self.edges.entry(p.keys[0].clone()).or_default().push(i);
            self.edges.entry(p.keys[p.keys.len() - 1].clone()).or_default().push(i);
        }
    }

    /// `heard` is the part of `before` that was dictated and hasn't been touched since.
    fn learn(&mut self, before: &str, new: usize, heard: Option<(usize, usize)>) -> bool {
        let from = before.chars().count().saturating_sub(new);
        let ends: Vec<usize> = before.char_indices().enumerate().filter(|(i, (_, c))| *i >= from && !words::part_of_word(*c)).map(|(_, (at, _))| at).chain([before.len()]).collect();
        let (mut any, mut enough) = (false, false);
        for end in ends {
            let done = before[..end].trim_end_matches(['.', '-', '\'']);
            let (prev, word) = words::split(done);
            if !words::worth_keeping(word) || word.contains(['@', '.', '_']) || end < before.len() && !before[..end].ends_with(words::part_of_word) {
                continue;
            }
            let at = |w: &str| w.as_ptr() as usize - before.as_ptr() as usize;
            let by_hand = |w: &str| heard.is_none_or(|(a, b)| at(w) < a || at(w) + w.len() > b);
            if !by_hand(word) {
                continue;
            }
            if !everyday(word) {
                // A sentence gives its first word a capital that isn't the word's own.
                let low = word.to_lowercase();
                let key = if prev.is_empty() && !words::is_name(word) && self.typed.contains_key(&low) { low.clone() } else { word.to_string() };
                self.known.insert(low);
                let n = self.typed.entry(key).or_default();
                *n += 1;
                enough |= *n == SURE;
                any = true;
            }
            for n in [1, 2] {
                let Some(p) = prev.len().checked_sub(n).map(|i| &prev[i..]) else { continue };
                let all: Vec<&str> = p.iter().copied().chain([word]).collect();
                if all.iter().any(|w| !everyday(w)) && !all.iter().any(|w| small(w)) && all.iter().all(|w| by_hand(w) && words::worth_keeping(w)) {
                    let n = self.names.entry(all.join(" ")).or_default();
                    *n += 1;
                    enough |= *n == 2;
                    any = true;
                }
            }
        }
        if self.typed.len() > MOST { trim(&mut self.typed); }
        if self.names.len() > MOST { trim(&mut self.names); }
        if enough { self.index(); }
        any
    }

    /// Remembers that `heard` should have been `write`. `near` is where it was, with a _ for the word.
    fn teach(&mut self, heard: &str, write: &str, near: String, real: &dyn Fn(&str) -> bool) -> bool {
        let (h, w): (Vec<&str>, Vec<&str>) = (heard.split(' ').collect(), write.split(' ').collect());
        let fits = |v: &[&str], n: usize| (1..=n).contains(&v.len());
        if !fits(&h, 4) || !fits(&w, 4) || !w.iter().all(|w| words::worth_keeping(w)) || same(heard, write) {
            return false;
        }
        let plain = h.iter().chain(&w).all(|w| everyday(w));
        // Words that sound nothing alike are a change of mind, not a mistake.
        let far = apart(&spoken(&h), &spoken(&w));
        if far > if plain { 0.45 } else { 0.62 } {
            return false;
        }
        self.never.retain(|n| !(same(&n.0, heard) && same(&n.1, write)));
        let heard = heard.to_lowercase();
        let everywhere = h.iter().any(|w| broken(w) || !acronym(w) && !everyday(w) && !real(w) && !self.knows(w));
        self.taught.retain(|r| r.heard != heard || r.write == write || !(everywhere || r.everywhere));
        let i = self.taught.iter().position(|r| r.heard == heard && r.write == write).unwrap_or_else(|| {
            if self.taught.len() >= 300 { self.taught.remove(0); }
            self.taught.push(Rule { heard, write: write.to_string(), ..Default::default() });
            self.taught.len() - 1
        });
        let r = &mut self.taught[i];
        r.times += 1;
        r.everywhere = everywhere;
        r.near.retain(|n| *n != near);
        r.near.push(near);
        if r.near.len() > 5 { r.near.remove(0); }
        self.index();
        true
    }
}

/// Halves every count, so that what isn't used any more makes room.
fn trim(m: &mut BTreeMap<String, u32>) {
    m.retain(|_, n| { *n /= 2; *n > 0 });
}

// --- putting it right -------------------------------------------------------------------------

/// Something that was dictated, for as long as it may still be put right.
#[derive(Debug, Default)]
struct Watch {
    /// The end of what was in front of it. None when nobody knows.
    lead: Option<String>,
    what: String,
    /// How far into it the caret was put by hand.
    top: Option<usize>,
    /// The words already learned from, by their place, so that each counts once.
    done: Vec<(usize, String, String)>,
}

impl Watch {
    fn after(old: Option<Watch>, before: Option<&str>, what: &str) -> Watch {
        // One sentence after another is all one.
        if let (Some(old), Some(b)) = (old, before) {
            if old.what.len() < 600 && old.piece(b) == Some(&old.what) {
                return Watch { what: old.what + what, top: None, ..old };
            }
        }
        let end = |b: &str| b[b.char_indices().rev().nth(29).map_or(0, |c| c.0)..].to_string();
        Watch { lead: before.map(end), what: what.to_string(), ..Default::default() }
    }

    /// What has become of it, in a text that ends at the caret.
    fn piece<'a>(&self, before: &'a str) -> Option<&'a str> {
        let at = match self.lead.as_deref() {
            Some("") => 0,
            Some(l) => before.rfind(l)? + l.len(),
            None => before.rfind(self.what.get(..self.what.char_indices().nth(12)?.0)?)?,
        };
        Some(&before[at..])
    }

    /// The part of `before` that is still just as it was dictated.
    fn untouched(&self, before: &str) -> Option<(usize, usize)> {
        let p = self.piece(before)?;
        let at = before.len() - p.len();
        Some((at, at + p.char_indices().zip(self.what.chars()).take_while(|((_, a), b)| a == b).map(|((i, a), _)| i + a.len_utf8()).last().unwrap_or(0)))
    }

    /// Which words were replaced by which: their place, how many, and what stands there now.
    fn changes(&self, before: &str, real: &dyn Fn(&str) -> bool) -> Vec<(usize, usize, String)> {
        let Some(piece) = self.piece(before) else { return Vec::new() };
        let was: Vec<&str> = self.what.split_whitespace().map(|w| Word::new(w).core).collect();
        let now: Vec<&str> = piece.split_whitespace().map(|w| Word::new(w).core).collect();
        // The last one may still be being typed.
        let open = piece.ends_with(char::is_alphanumeric);
        let mut out = Vec::new();
        let (mut i, mut j) = (0, 0);
        loop {
            while i < was.len() && j < now.len() && same(was[i], now[j]) { i += 1; j += 1; }
            let (a, b) = (&was[i..], &now[j..]);
            if a.is_empty() || b.is_empty() {
                return out;
            }
            // The nearest place from where both go on alike.
            let alike = |h: usize, r: usize| {
                let n = (a.len() - h).min(b.len() - r).min(3);
                let all = (0..n).all(|k| same(a[h + k], b[r + k]) || open && r + k + 1 == b.len() && !b[r + k].is_empty() && a[h + k].to_lowercase().starts_with(&b[r + k].to_lowercase()));
                all && (n >= 2 || n == 1 && (h + 1 == a.len() || !small(a[h])))
            };
            let near = (1..=8).flat_map(|s| (0..=s).map(move |h| (h, s - h))).filter(|(h, r)| *h <= 4 && *r <= 4 && *h < a.len() && *r < b.len()).find(|(h, r)| alike(*h, *r));
            if let Some((h, r)) = near {
                if h > 0 && r > 0 {
                    out.push((i, h, b[..r].join(" ")));
                }
                i += h;
                j += r;
                continue;
            }
            // Nothing after it yet, so go by where the caret was put, or by there being as many words.
            let upto = self.top.map(|t| self.what[..t].split_whitespace().count()).filter(|n| *n > i).map(|n| n - i);
            let h = upto.unwrap_or(a.len());
            // On its way to being deleted, or typed to the end.
            let last = b[b.len() - 1];
            let whole = !open || real(last) && !a.iter().any(|w| w.to_lowercase().starts_with(&last.to_lowercase()));
            if h <= 4 && b.len() <= 4 && whole && (upto.is_some() || h == 1 || h == b.len()) {
                out.push((i, h, b.join(" ")));
            }
            return out;
        }
    }

    /// The words around, with a _ for the one in question.
    fn near(&self, at: usize, n: usize) -> String {
        let all: Vec<Word> = self.what.split_whitespace().map(Word::new).collect();
        let (l, r) = around(&all, at, n, 4);
        l.iter().rev().map(String::as_str).chain(["_"]).chain(r.iter().map(String::as_str)).collect::<Vec<_>>().join(" ")
    }
}

impl Shop {
    fn looked(&mut self, before: Option<&str>, learn: bool, real: &dyn Fn(&str) -> bool) -> bool {
        let Some(b) = before else { self.watch = None; return false };
        let any = learn && self.put_right(b, real);
        // Gone from in front of the caret: it was sent, or this is another text box.
        self.watch = self.watch.take().filter(|w| !b.is_empty() && w.piece(b).is_some()).map(|w| {
            let top = w.piece(b).map(str::len).filter(|n| *n < w.what.len() && w.what.is_char_boundary(*n));
            Watch { top, ..w }
        });
        any
    }

    fn learn(&mut self, before: &str, new: usize, real: &dyn Fn(&str) -> bool) -> bool {
        let fixed = self.put_right(before, real);
        // What was dictated proves nothing: it may be the very mistake to mend.
        let heard = self.watch.as_ref().and_then(|w| w.untouched(before));
        self.book.learn(before, new, heard) || fixed
    }

    /// Learns from what was dictated and then put right by hand.
    fn put_right(&mut self, before: &str, real: &dyn Fn(&str) -> bool) -> bool {
        let Some(mut w) = self.watch.take() else { return false };
        let mut any = false;
        for (at, n, write) in w.changes(before, real) {
            let was: Vec<&str> = w.what.split_whitespace().skip(at).take(n).map(|w| Word::new(w).core).collect();
            let mut heard = was.join(" ");
            if w.done.iter().any(|d| d.0 == at && d.2 == write) {
                continue;
            }
            let mended = self.mends.iter().rev().find(|m| same(&m.1, &heard)).cloned();
            if let Some(m) = &mended { heard = m.0.clone(); }
            let new = self.book.teach(&heard, &write, w.near(at, n), real);
            // A repair that is taken back isn't made again.
            if let Some(m) = mended.filter(|_| new || same(&heard, &write)) {
                self.book.taught.retain(|r| !(same(&r.heard, &m.0) && same(&r.write, &m.1)));
                self.book.never.retain(|n| *n != m);
                self.book.never.push(m);
                if self.book.never.len() > 300 { self.book.never.remove(0); }
                any = true;
            }
            if new {
                // They went on typing, so what was learned from the first half goes.
                for d in w.done.iter().filter(|d| d.0 == at) {
                    self.book.taught.retain_mut(|r| {
                        let it = r.heard == d.1 && r.write == d.2;
                        r.times -= u32::from(it);
                        !it || r.times > 0
                    });
                }
                w.done.retain(|d| d.0 != at);
                w.done.push((at, heard.to_lowercase(), write));
                any = true;
            }
        }
        self.watch = Some(w);
        if any { self.book.index(); }
        any
    }
}

// --- mending ----------------------------------------------------------------------------------

/// A word as it stands in a sentence, apart from its quotes, commas and the like.
#[derive(Clone, Copy, Debug)]
struct Word<'a> {
    lead: &'a str,
    core: &'a str,
    /// Ends in 's when there is one: that isn't part of the word.
    tail: &'a str,
}

impl<'a> Word<'a> {
    fn new(w: &'a str) -> Word<'a> {
        let a = w.find(char::is_alphanumeric).unwrap_or(w.len());
        let b = w.rfind(char::is_alphanumeric).map_or(a, |i| i + w[i..].chars().next().map_or(0, char::len_utf8));
        Word { lead: &w[..a], core: &w[a..b], tail: &w[b..] }
    }
    fn owner(&self) -> &'a str {
        self.core.strip_suffix("'s").or(self.core.strip_suffix("’s")).filter(|c| c.chars().count() > 2).unwrap_or(self.core)
    }
}

/// A repair: how many words to take away, what to write, and which words it was about.
struct Mend {
    n: usize,
    write: String,
    pair: (String, String),
}

impl Book {
    fn mend(&self, text: &str, learned: bool, real: &dyn Fn(&str) -> bool) -> (String, Vec<(String, String)>) {
        let raw: Vec<&str> = text.split_whitespace().collect();
        let all: Vec<Word> = raw.iter().map(|w| Word::new(w)).collect();
        // In another language, everything looks like a mistake.
        let known = all.iter().filter(|w| everyday(w.core)).count();
        let keys: Vec<String> = all.iter().map(|w| norm(w.owner())).collect();
        let english = all.len() < 4 || known * 5 >= all.len() * 2;
        let (mut out, mut mends): (Vec<String>, Vec<(String, String)>) = Default::default();
        let mut i = 0;
        while i < all.len() {
            // As far as the next comma or full stop.
            let run = 1 + (i..all.len() - 1).take_while(|k| all[*k].tail.is_empty() && all[*k + 1].lead.is_empty()).take(3).count();
            let at = At { all: &all, keys: &keys, i, run, starts: i == 0 || all[i - 1].tail.contains(['.', '?', '!']) };
            let found = (learned.then(|| self.by_rule(&at)).flatten())
                .or_else(|| self.by_name(&at, learned, english, real))
                .or_else(|| english.then(|| self.by_sound(&at, learned, real)).flatten())
                .filter(|m| !self.never.iter().any(|n| same(&n.0, &m.pair.0) && same(&n.1, &m.pair.1)));
            let Some(m) = found else {
                out.push(raw[i].to_string());
                i += 1;
                continue;
            };
            let last = &all[i + m.n - 1];
            let write = if at.starts && all[i].core.starts_with(char::is_uppercase) { capital(&m.write) } else { m.write };
            let s = &last.core[last.owner().len()..];
            let s = if m.pair.0.ends_with(s) { "" } else { s };
            out.push(format!("{}{write}{s}{}", all[i].lead, last.tail));
            mends.push(m.pair);
            i += m.n;
        }
        // Nothing done leaves the text just as it came.
        (if mends.is_empty() { text.to_string() } else { out.join(" ") }, mends)
    }

    /// What was put right before.
    fn by_rule(&self, at: &At) -> Option<Mend> {
        let fits = |r: &&Rule| {
            let n = r.heard.split(' ').count();
            if n > at.run || !r.heard.split(' ').enumerate().all(|(k, h)| if k + 1 == n { same(at.word(k).owner(), h) || same(at.word(k).core, h) } else { same(at.word(k).core, h) }) {
                return false;
            }
            // "Good" for "great" may have been a change of mind, so once isn't enough.
            let (h, w): (Vec<&str>, Vec<&str>) = (r.heard.split(' ').collect(), r.write.split(' ').collect());
            let plain = !r.everywhere && h.iter().chain(&w).all(|w| everyday(w)) && apart(&spoken(&h), &spoken(&w)) > 0.2;
            // A real word, or letters, may be meant the next time, so it has to be about the same thing.
            // For one that is rare, a single telling word is enough.
            let rare = h.iter().any(|w| !everyday(w) && !self.knows(w));
            // Whoever has typed what was heard may well mean it.
            let theirs = h.iter().any(|w| self.knows(w));
            let enough = if !theirs && (rare || acronym(at.word(0).core)) { 3 } else { 4 };
            r.times > u32::from(plain) && (r.everywhere && !theirs || r.near.iter().any(|near| likeness(near, at.all, at.i, n) >= enough))
        };
        let r = self.taught.iter().filter(fits).max_by_key(|r| (r.heard.len(), r.times))?;
        Some(Mend { n: r.heard.split(' ').count(), write: r.write.clone(), pair: (r.heard.clone(), r.write.clone()) })
    }

    /// A name of several words, of which some were heard well.
    fn by_name(&self, at: &At, learned: bool, english: bool, real: &dyn Fn(&str) -> bool) -> Option<Mend> {
        // It begins or ends with a word of that name.
        let mut near: Vec<usize> = (0..at.run).filter_map(|k| self.edges.get(&at.keys[at.i + k])).flatten().copied().collect();
        near.sort_unstable();
        near.dedup();
        near.into_iter().map(|i| &self.phrases[i]).filter(|p| learned || p.added).find_map(|p| {
            // One word may have been heard as two, or two as one.
            let len = p.words.len();
            [len, len + 1, len - 1].into_iter().filter(|n| (2..=at.run).contains(n)).find_map(|n| self.as_name(at, p, n, english, real))
        })
    }

    fn as_name(&self, at: &At, p: &Phrase, n: usize, english: bool, real: &dyn Fn(&str) -> bool) -> Option<Mend> {
        let (len, keys) = (p.words.len(), &at.keys[at.i..at.i + n]);
        let least = len.min(n);
        let front = (0..least).take_while(|k| keys[*k] == p.keys[*k]).count();
        let back = (0..least - front).take_while(|k| keys[n - 1 - k] == p.keys[len - 1 - k]).count();
        if front + back == 0 {
            return None;
        }
        let run: Vec<&str> = (0..n).map(|k| at.word(k).owner()).collect();
        if (0..n - 1).any(|k| run[k] != at.word(k).core) {
            return None;
        }
        let (bad, good) = (&run[front..n - back], &p.words[front..len - back]);
        // Who types it in small letters still gets the capitals that were heard.
        let write = |k: usize| if n == len && run[k].starts_with(char::is_uppercase) { capital(&p.words[k]) } else { p.words[k].clone() };
        let mend = |a: &[&str], b: &[String]| Some(Mend { n, write: (0..len).map(write).collect::<Vec<_>>().join(" "), pair: (a.join(" "), b.join(" ")) });
        if bad.is_empty() && good.is_empty() {
            // Only the capitals or the spelling differ, and those of a common phrase may be meant.
            let differs = (0..n).any(|k| run[k] != write(k));
            let named = p.added || p.words.iter().all(|w| w.starts_with(char::is_uppercase)) && p.words.iter().any(|w| !everyday(w) && (len > 2 || !real(w)));
            return if differs && named { mend(&run, &p.words) } else { None };
        }
        let sure: Vec<&String> = p.words[..front].iter().chain(&p.words[len - back..]).filter(|w| !small(w)).collect();
        if bad.is_empty() || good.is_empty() || !english || sure.len() < 2 && !sure.iter().any(|w| !everyday(w)) {
            return None;
        }
        // Someone who types the word that was heard means that one.
        if good.iter().all(|w| everyday(w)) || bad.iter().any(|w| small(w)) || bad.len() == 1 && self.knows(bad[0]) {
            return None;
        }
        if !alike(&spoken(bad), &spoken(&good.iter().map(String::as_str).collect::<Vec<_>>())) {
            return None;
        }
        let odd = bad.iter().any(|w| broken(w) || !real(w));
        // One dictionary word beside another proves nothing: that takes a name, or two words.
        if !odd && sure.len() < 2 && real(sure[0]) {
            return None;
        }
        // "They were happy ..." says how somebody is, and names nothing.
        if !odd && front == 0 && BEING.contains(&at.prev().as_str()) {
            return None;
        }
        mend(bad, good)
    }

    fn knows(&self, w: &str) -> bool {
        self.known.contains(&w.to_lowercase())
    }

    /// One of their words or names, where what was heard isn't a word at all.
    fn by_sound(&self, at: &At, learned: bool, real: &dyn Fn(&str) -> bool) -> Option<Mend> {
        if self.terms.is_empty() || at.i > 0 && at.all[at.i - 1].tail.is_empty() && at.word(0).lead.is_empty() && at.bit(at.i - 1) {
            return None;
        }
        // No word at all, as far as anyone here can tell. Windows is asked last, since that takes longer.
        // A capital in the middle is somebody's way to spell something.
        let strange = |w: &str| w.chars().count() > 2 && w.chars().all(char::is_alphabetic) && !words::is_name(w) && !everyday(w) && !acronym(w) && !self.knows(w);
        let mut found: Vec<(f32, usize, &Term)> = Vec::new();
        for n in 1..=at.run {
            let run: Vec<&str> = (0..n).map(|k| if k + 1 == n { at.word(k).owner() } else { at.word(k).core }).collect();
            let bits = (0..n).filter(|k| at.bit(at.i + k)).count();
            if small(run[0]) || n > 2 && small(run[n - 2]) || run.iter().any(|w| w.is_empty() || !w.chars().all(char::is_alphabetic)) {
                break;
            }
            // All the bits of a word that was cut up, and not just some of them.
            if small(run[n - 1]) || bits == 0 && !run.iter().any(|w| strange(w)) || bits > 0 && (n < at.run && at.bit(at.i + n) || run.iter().all(|w| w.chars().count() == 1)) {
                continue;
            }
            // The letter in "position x" is no part of a word.
            if bits == 1 && run.iter().any(|w| w.len() > 4 && !strange(w)) {
                continue;
            }
            // An everyday word in the middle of a sentence is likely to be just that.
            let plain = if bits > 0 { 0 } else { run.iter().filter(|w| w.starts_with(char::is_lowercase) && everyday(w)).count() };
            let heard = spoken(&run);
            let kind: Vec<[i8; 6]> = heard.iter().map(|h| kinds(h)).collect();
            for t in self.mine(learned).filter(|t| t.n.abs_diff(n) < 3) {
                let mut far = 9.0f32;
                for ((s, k), (h, kind)) in t.sounds.iter().zip(&t.kinds).flat_map(|t| heard.iter().zip(&kind).map(move |h| (t, h))) {
                    let len = h.len().max(s.len());
                    // Names may be spelt in any way, but not other words.
                    let most = |len: usize| if run[0].starts_with(char::is_lowercase) && t.word.starts_with(char::is_lowercase) { most(len).min(1.0) } else { most(len) };
                    // Too many sounds of other kinds to be worth the work.
                    let more = |a: &[i8; 6], b: &[i8; 6]| a.iter().zip(b).map(|(a, b)| (a - b).max(0)).sum::<i8>();
                    if h.len().abs_diff(s.len()) > 1 + len / 5 || f32::from(more(k, kind).max(more(kind, k))) > 1.0 + most(len) { continue; }
                    // Below 1 is close enough.
                    far = far.min(between(h, s, most(len) * 1.3 / len as f32) * len as f32 / most(len) + plain as f32 * 0.5);
                }
                if far < 1.3 { found.push((far, n, t)); }
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        let has = |long: &Term, short: &Term| long.word.split(' ').any(|w| w == short.word);
        let first = *found.first()?;
        // The whole name, when that is close too, and not just the first word of it.
        let (far, n, t) = *found.iter().find(|f| f.0 <= 1.0 && f.2.n > first.2.n && has(f.2, first.2)).unwrap_or(&first);
        // Only when no other word of theirs comes close.
        let alone = found.iter().all(|f| f.0 >= far + 0.3 || f.2.word == t.word || has(t, f.2));
        let run: Vec<&str> = (0..n).map(|k| if k + 1 == n { at.word(k).owner() } else { at.word(k).core }).collect();
        // With their word in it, whole, it is that word and something more, such as an s.
        let letters = |w: &str| w.to_lowercase().replace(['-', ' '], "");
        let cut = (0..n).any(|k| at.bit(at.i + k));
        let (h, w) = (letters(&run.concat()), letters(&t.word));
        let form = h.contains(&w) && if h == w { !cut } else { h.len() - w.len() > 2 || ["s", "d", "r", "es", "ed", "er"].iter().any(|e| h.strip_suffix(e) == Some(w.as_str())) };
        let odd = cut || run.iter().any(|w| strange(w) && !real(w));
        (far <= 1.0 && alone && !form && odd).then(|| Mend { n, write: t.word.clone(), pair: (run.join(" "), t.word.clone()) })
    }

    fn mine(&self, learned: bool) -> impl Iterator<Item = &Term> {
        self.terms.iter().filter(move |t| learned || self.added.contains(&t.word))
    }
}

/// A place in a sentence. `run` is how many words there are before the next comma or full stop, up to 4.
struct At<'a> {
    all: &'a [Word<'a>],
    keys: &'a [String],
    i: usize,
    run: usize,
    starts: bool,
}

impl<'a> At<'a> {
    fn word(&self, k: usize) -> &Word<'a> {
        &self.all[self.i + k]
    }
    /// Whether word `i` is only a bit of one. The first of a sentence has a capital all the same.
    fn bit(&self, i: usize) -> bool {
        let w = self.all[i].core;
        broken(w) || (i == 0 || self.all[i - 1].tail.contains(['.', '?', '!'])) && w.len() == 1 && broken(&w.to_lowercase())
    }
    fn prev(&self) -> String {
        if self.starts { String::new() } else { self.all[self.i - 1].core.to_lowercase() }
    }
}

const BEING: [&str; 21] = [
    "so", "very", "how", "quite", "really", "too", "were", "are", "am", "be", "been", "i'm", "we're", "you're", "they're",
    "he's", "she's", "feel", "felt", "got", "get",
];
/// The words before and after, nearest first, within the sentence.
fn around(all: &[Word], at: usize, n: usize, most: usize) -> (Vec<String>, Vec<String>) {
    let ends = |w: &Word| w.tail.contains(['.', '?', '!']);
    let l = all[..at].iter().rev().take(most).take_while(|w| !ends(w)).map(|w| w.core.to_lowercase()).collect();
    let rest = &all[at + n..];
    let upto = if ends(&all[at + n - 1]) { 0 } else { rest.iter().position(ends).map_or(most, |p| (p + 1).min(most)) };
    let r = rest.iter().take(upto).map(|w| w.core.to_lowercase()).collect();
    (l, r)
}

/// How much the words around are like those of `near`. From 4 on, it is about the same thing.
fn likeness(near: &str, all: &[Word], at: usize, n: usize) -> i32 {
    let Some((l, r)) = near.split_once('_') else { return 0 };
    let (l, r): (Vec<&str>, Vec<&str>) = (l.split_whitespace().rev().collect(), r.split_whitespace().collect());
    let (a, b) = around(all, at, n, 6);
    let (mut score, mut telling) = (0, 0);
    for (was, now) in [(&l, &a), (&r, &b)] {
        for (k, w) in was.iter().enumerate() {
            let here = k < 2 && now.get(k).is_some_and(|n| n == w);
            let worth = !small(w) && (here || a.iter().chain(&b).any(|n| n == w));
            telling += i32::from(worth);
            score += i32::from(here) + i32::from(worth);
        }
    }
    // "My … to the" says nothing by itself.
    if telling > 0 { score } else { score.min(2) }
}

// --- words ------------------------------------------------------------------------------------

/// Words that hold a sentence together and say nothing about what it is about.
const SMALL: &str = " a an the this that these those my your his her its our their me you him us them i he she it we they who what \
    which when where why how is am are was were be been being do does did don't doesn't didn't have has had will would can could \
    shall should may might must not no yes and or but so if then than as at by for from in into of off on onto out over to too up \
    down back away with without about after before again here there now just very really also only some any all both each more most much many \
    it's i'm that's i've i'll can't won't isn't get got go goes going went come came one two let make made put still because while ";

fn small(w: &str) -> bool {
    let w = w.to_lowercase();
    !w.is_empty() && SMALL.contains(&format!(" {w} "))
}

/// Whether nearly everyone uses this word, in this form or another.
fn everyday(w: &str) -> bool {
    static ALL: OnceLock<HashSet<&'static str>> = OnceLock::new();
    let all = ALL.get_or_init(|| include_str!("everyday.txt").split_whitespace().collect());
    let w = w.to_lowercase().replace('’', "'");
    if all.contains(w.as_str()) || w.chars().all(|c| c.is_numeric()) || w.contains('-') && w.split('-').all(|p| all.contains(p)) {
        return true;
    }
    if ["'s", "'ll", "'ve", "'re", "'d", "'m", "'"].iter().any(|e| w.strip_suffix(e).is_some_and(|s| all.contains(s) || s.strip_suffix('s').is_some_and(|s| all.contains(s)))) {
        return true;
    }
    ["s", "es", "ed", "d", "ing", "ings", "er", "ers", "r", "rs", "est", "ly", "y", "ness", "ful", "less", "able", "un", "re"].iter().any(|e| {
        let s = match *e {
            "un" | "re" => return w.strip_prefix(e).is_some_and(|s| s.len() > 3 && (all.contains(s) || s.strip_suffix("ed").is_some_and(|s| all.contains(s)))),
            e => match w.strip_suffix(e) { Some(s) if s.len() > 2 && s.is_ascii() => s, _ => return false },
        };
        let b = s.as_bytes();
        let vowel = e.starts_with(['i', 'e', 'a', 'y']);
        all.contains(s) || vowel && all.contains(format!("{s}e").as_str()) || s.ends_with('i') && all.contains(format!("{}y", &s[..s.len() - 1]).as_str())
            || vowel && b[b.len() - 1] == b[b.len() - 2] && all.contains(&s[..s.len() - 1])
    })
}

/// A bit of a word on its own: "s", "ce". Letters by name are capitals: plan B.
fn broken(w: &str) -> bool {
    (1..=2).contains(&w.chars().count()) && w.chars().all(|c| c.is_ascii_lowercase()) && !everyday(w)
}

/// Letters said one by one: TVs.
fn acronym(w: &str) -> bool {
    let w = w.strip_suffix("'s").or(w.strip_suffix('s')).unwrap_or(w);
    w.len() >= 2 && w.chars().all(|c| c.is_ascii_uppercase()) && !everyday(w)
}

fn capital(w: &str) -> String {
    let mut c = w.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

fn same(a: &str, b: &str) -> bool {
    a == b || a.to_lowercase().replace('’', "'") == b.to_lowercase().replace('’', "'")
}

/// For telling that two words are the same, in British or American spelling.
fn norm(w: &str) -> String {
    let w = w.to_lowercase().replace('’', "'");
    match w.strip_suffix("tre") { Some(s) => format!("{s}ter"), None if w.len() > 5 => w.replace("our", "or").replace("isation", "ization"), None => w }
}

/// Whether Windows' spelling checker has this word. If it can't say by `until`, it is taken for one.
fn is_word(w: &str, until: Instant) -> bool {
    static SEEN: Mutex<Option<HashMap<String, bool>>> = Mutex::new(None);
    type Ask = (String, Sender<()>);
    static ASK: OnceLock<Mutex<Sender<Ask>>> = OnceLock::new();
    let seen = |w: &str| SEEN.lock().unwrap().as_ref().and_then(|s| s.get(w).copied());
    if let Some(s) = seen(w) {
        return s;
    }
    let ask = ASK.get_or_init(|| {
        let (send, get) = channel::<Ask>();
        std::thread::spawn(move || {
            let all = spellers();
            for (w, tell) in get {
                let ok = all.is_empty() || all.iter().any(|s| knows(s, &w).unwrap_or(true));
                let mut s = SEEN.lock().unwrap();
                let s = s.get_or_insert_default();
                if s.len() > 5000 { s.clear(); }
                s.insert(w, ok);
                let _ = tell.send(());
            }
        });
        Mutex::new(send)
    });
    let (tell, told) = channel();
    let _ = ask.lock().unwrap().send((w.to_string(), tell));
    let _ = told.recv_timeout(until.saturating_duration_since(Instant::now()));
    seen(w).unwrap_or(true)
}

/// For English, and for what Windows is set to. One is enough when that is English too: the words that
/// the British and Americans spell differently are everyday ones.
fn spellers() -> Vec<ISpellChecker> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(f) = CoCreateInstance::<_, windows::core::IUnknown>(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER).and_then(|f| f.cast::<ISpellCheckerFactory>()) else {
            return Vec::new();
        };
        let mine = words::locale();
        let get = |l: &str| f.CreateSpellChecker(&HSTRING::from(l)).ok();
        let own = get(&mine);
        let other = if own.is_some() && mine.starts_with("en") { None } else { get("en-US").or_else(|| get("en-GB")) };
        own.into_iter().chain(other).collect()
    }
}

fn knows(s: &ISpellChecker, w: &str) -> windows::core::Result<bool> {
    unsafe {
        let mut wrong = None;
        s.Check(&HSTRING::from(w))?.Next(&mut wrong).ok()?;
        Ok(wrong.is_none())
    }
}

// --- sounds -----------------------------------------------------------------------------------

/// How a word sounds, as near as its spelling tells, and as said in West Africa: ship like sheep, no r
/// after a vowel. One letter for each sound; I, W and O are the ones in pie, cow and boy, S C J T D N
/// those in ship, chip, jam, thin, then and sing. An e at the end may be said or not, which makes two.
fn sounds(word: &str) -> Vec<Vec<u8>> {
    let w: Vec<char> = word.to_lowercase().chars().filter_map(|c| match c {
        'é' | 'è' | 'ê' | 'ẹ' | 'ë' => Some('e'),
        'à' | 'â' | 'á' | 'ä' | 'ã' => Some('a'),
        'ọ' | 'ô' | 'ó' | 'ò' | 'ö' => Some('o'),
        'ì' | 'í' | 'î' | 'ï' => Some('i'),
        'ù' | 'ú' | 'û' | 'ü' => Some('u'),
        'ṣ' | 'ş' => Some('s'),
        'ç' => Some('s'),
        'ñ' => Some('n'),
        c => c.is_ascii_alphabetic().then_some(c),
    }).collect();
    let n = w.len();
    let vowel = |i: usize| i < n && matches!(w[i], 'a' | 'e' | 'i' | 'o' | 'u' | 'y');
    let has = |i: usize, s: &str| s.chars().enumerate().all(|(k, c)| w.get(i + k) == Some(&c));
    let ends = |i: usize, s: &str| has(i, s) && i + s.len() == n;
    let first = |i: usize| !(0..i).any(|k| matches!(w[k], 'a' | 'e' | 'i' | 'o' | 'u' | 'y'));
    // Like the a in "name": a vowel, one consonant and a silent e.
    let long = |i: usize| i + 3 == n && !vowel(i + 1) && w[i + 2] == 'e' && !matches!(w[i + 1], 'x' | 'w');
    let mut out: Vec<u8> = Vec::new();
    let mut last_e = false;
    let mut i = 0;
    while i < n {
        let c = w[i];
        let (s, len): (&str, usize) = match c {
            _ if i > 0 && c == w[i - 1] && !vowel(i) && !(c == 'c' && matches!(w.get(i + 1), Some('e' | 'i'))) => ("", 1),
            'a' if has(i, "augh") => ("o", 4),
            'a' if has(i, "ai") || has(i, "ay") || has(i, "ae") => ("e", 2),
            'a' if has(i, "au") || has(i, "aw") => ("o", 2),
            'a' if long(i) => ("e", 1),
            'a' if has(i, "all") || has(i, "alk") => ("o", 1),
            'a' => ("a", 1),
            'e' if has(i, "eigh") => ("e", 4),
            'e' if has(i, "eau") => ("o", 3),
            'e' if has(i, "ee") || has(i, "ea") || ends(i, "ey") || ends(i, "eys") => ("i", 2),
            'e' if has(i, "ei") || has(i, "ey") => ("e", 2),
            'e' if has(i, "ew") || has(i, "eu") => ("u", 2),
            'e' if ends(i, "er") || ends(i, "ers") => ("a", 2),
            'e' if i > 1 && ends(i, "ed") && !matches!(w[i - 1], 't' | 'd') && !first(i) => ("", 1),
            'e' if i + 1 == n && i > 0 && !first(i) && !vowel(i - 1) => { last_e = true; ("", 1) }
            'e' if long(i) || i + 1 == n && first(i) => ("i", 1),
            'e' => ("e", 1),
            'i' if has(i, "igh") => ("I", 3),
            'i' if has(i, "ie") && i + 2 == n && first(i) => ("I", 2),
            'i' if has(i, "ie") => ("i", 2),
            'i' if has(i, "io") && i > 0 && matches!(w[i - 1], 't' | 's') && has(i, "ion") => ("o", 2),
            'i' if long(i) => ("I", 1),
            'i' => ("i", 1),
            'o' if has(i, "ough") => ("o", 4),
            'o' if has(i, "oo") => ("u", 2),
            'o' if has(i, "ou") => ("W", 2),
            'o' if has(i, "ow") && first(i) && n < 6 => ("W", 2),
            'o' if has(i, "ow") => ("o", 2),
            'o' if has(i, "oi") || has(i, "oy") => ("O", 2),
            'o' if has(i, "oa") || has(i, "oe") => ("o", 2),
            'o' => ("o", 1),
            'u' if has(i, "ue") && i + 2 == n || has(i, "ui") => ("u", 2),
            // As in cut, when two consonants or the end come after it, and as in tune or judo otherwise.
            'u' if long(i) || i == 0 || i + 1 == n || vowel(i + 1) || !(i + 2 >= n || has(i + 1, "ck") || w[i + 1] == w[i + 2]) => ("u", 1),
            'u' => ("a", 1),
            'y' if i > 0 && !vowel(i - 1) => if i + 1 == n && first(i) || long(i) { ("I", 1) } else { ("i", 1) },
            'y' => ("y", 1),
            'b' if ends(i, "b") && i > 0 && w[i - 1] == 'm' => ("", 1),
            'c' if has(i, "ch") => (if matches!(w.get(i + 2), Some('r' | 'l')) { "k" } else { "C" }, 2),
            'c' if has(i, "ck") => ("k", 2),
            'c' if has(i, "cia") || has(i, "cio") => ("S", 2),
            'c' if matches!(w.get(i + 1), Some('e' | 'i' | 'y')) => ("s", 1),
            'c' => ("k", 1),
            'd' if has(i, "dge") => ("J", 2),
            'g' if has(i, "gh") => (if i == 0 { "g" } else { "" }, 2),
            'g' if has(i, "gn") && i == 0 => ("n", 2),
            'g' if matches!(w.get(i + 1), Some('e' | 'i' | 'y')) && i > 0 => ("J", 1),
            'g' => ("g", 1),
            'h' => (if vowel(i + 1) { "h" } else { "" }, 1),
            'j' => ("J", 1),
            'k' if i == 0 && has(i, "kn") => ("n", 2),
            'n' if has(i, "ng") && (i + 2 == n || !vowel(i + 2)) => ("N", 2),
            'p' if has(i, "ph") => ("f", 2),
            'q' if has(i, "qu") => ("kw", 2),
            'q' => ("k", 1),
            'r' => (if vowel(i + 1) && !(i + 2 == n && w[i + 1] == 'e' && i > 0) { "r" } else { "" }, 1),
            's' if has(i, "sh") => ("S", 2),
            's' if has(i, "sch") => ("sk", 3),
            's' if i > 0 && has(i, "sion") => ("S", 1),
            't' if ends(i, "tre") => ("ta", 3),
            't' if has(i, "tch") => ("C", 3),
            't' if has(i, "tion") => ("S", 1),
            't' if has(i, "th") => ("T", 2),
            'w' if has(i, "wr") && i == 0 => ("", 1),
            'w' if has(i, "wh") => ("w", 2),
            'x' => ("ks", 1),
            'b' => ("b", 1), 'd' => ("d", 1), 'f' => ("f", 1), 'k' => ("k", 1), 'l' => ("l", 1), 'm' => ("m", 1),
            'n' => ("n", 1), 'p' => ("p", 1), 's' => ("s", 1), 't' => ("t", 1), 'v' => ("v", 1), 'w' => ("w", 1), 'z' => ("z", 1),
            _ => ("", 1),
        };
        // Two of the same in a row are one.
        s.bytes().for_each(|b| if out.last() != Some(&b) { out.push(b) });
        i += len;
    }
    let mut all = vec![out];
    if last_e {
        // As in karate, where the vowel before it isn't a long one either.
        let short: String = w[..n - 1].iter().collect();
        let mut said = sounds(&short).swap_remove(0);
        said.push(b'e');
        all.push(said);
    }
    all
}

/// Several words said as one, in the ways they may be meant.
fn spoken(run: &[&str]) -> Vec<Vec<u8>> {
    if let [w] = run {
        return if acronym(w) { vec![letters(w)] } else { sounds(w) };
    }
    // One word cut up into bits is also read in one go.
    let mut all = if run.iter().any(|w| broken(w)) { sounds(&run.concat()) } else { Vec::new() };
    let mut one: Vec<u8> = Vec::new();
    for w in run {
        spoken(&[w])[0].iter().for_each(|b| if one.last() != Some(b) { one.push(*b) });
    }
    all.push(one);
    all
}

fn letters(w: &str) -> Vec<u8> {
    let names = ["e", "bi", "si", "di", "i", "ef", "Ji", "eC", "I", "Je", "ke", "el", "em", "en", "o", "pi", "kiu", "a", "es", "ti", "yu", "vi", "dabu", "eks", "wI", "zi"];
    w.bytes().filter(u8::is_ascii_alphabetic).flat_map(|b| if b.is_ascii_lowercase() { "s" } else { names[(b - b'A') as usize] }.bytes()).collect()
}

/// How much may differ in a word of so many sounds. The longer it is, the less it can be anything else.
fn most(len: usize) -> f32 {
    [0.01, 0.01, 0.01, 0.01, 0.35, 0.4, 0.6, 0.9, 1.6, 2.0, 2.4, 2.8, 3.2][len.min(12)]
}

/// How far apart two words sound: 0 is the same, 1 nothing alike.
fn apart(a: &[Vec<u8>], b: &[Vec<u8>]) -> f32 {
    a.iter().flat_map(|x| b.iter().map(move |y| between(x, y, 1.0))).fold(1.0, f32::min)
}

/// Whether one may be the other, heard a little wrong.
fn alike(a: &[Vec<u8>], b: &[Vec<u8>]) -> bool {
    a.iter().any(|x| b.iter().any(|y| { let n = x.len().max(y.len()); between(x, y, 1.0) * n as f32 <= most(n) }))
}

/// Gives up, at 1, once it is over `enough`.
fn between(a: &[u8], b: &[u8], enough: f32) -> f32 {
    const MOST: usize = 32;
    let most = a.len().max(b.len());
    // Too different in length to be worth the work.
    if most == 0 || most >= MOST || a.len().abs_diff(b.len()) * 2 > most {
        return 1.0;
    }
    let gone = |s: &[u8], i: usize| match s[i] {
        b'h' | b'r' => 0.3,
        // The end of "hand", "test".
        b't' | b'd' if i > 0 && i + 1 == s.len() && !is_vowel(s[i - 1]) => 0.3,
        b'a' | b'e' | b'i' | b'o' | b'u' | b'w' | b'y' => 0.5,
        _ => 1.0,
    };
    let mut row = [0.0; MOST];
    for j in 0..b.len() { row[j + 1] = row[j] + gone(b, j); }
    for i in 0..a.len() {
        let out = gone(a, i);
        let mut left = row[0] + out;
        let mut corner = std::mem::replace(&mut row[0], left);
        for j in 0..b.len() {
            left = f32::min(corner + swap(a[i], b[j]), row[j + 1] + out).min(left + gone(b, j));
            corner = std::mem::replace(&mut row[j + 1], left);
        }
        if row[..=b.len()].iter().all(|r| *r > enough * most as f32) {
            return 1.0;
        }
    }
    row[b.len()] / most as f32
}

/// How many consonants of each kind a word has, to tell at once that two are nothing alike.
fn kinds(s: &[u8]) -> [i8; 6] {
    let mut k = [0; 6];
    for c in s {
        let i = match c {
            b't' | b'd' | b'T' | b'D' => 0,
            b'p' | b'b' | b'f' | b'v' => 1,
            b'k' | b'g' => 2,
            b's' | b'z' | b'S' | b'C' | b'J' => 3,
            b'm' | b'n' | b'N' => 4,
            b'l' => 5,
            _ => continue,
        };
        k[i] += 1;
    }
    k
}

fn is_vowel(c: u8) -> bool {
    matches!(c, b'a' | b'e' | b'i' | b'o' | b'u' | b'I' | b'W' | b'O')
}

/// How different two sounds are.
fn swap(a: u8, b: u8) -> f32 {
    if a == b {
        return 0.0;
    }
    let place = |c: u8| b"ieaou".iter().position(|v| *v == c);
    if let (Some(x), Some(y)) = (place(a), place(b)) {
        return [0.0, 0.35, 0.6, 0.8, 0.9][x.abs_diff(y)];
    }
    match (a.min(b), a.max(b)) {
        (b'T', b't') | (b'D', b'd') | (b's', b'z') => 0.1,
        (b'C', b'S') | (b'N', b'n') => 0.2,
        (b'd', b't') | (b'b', b'p') | (b'g', b'k') | (b'f', b'v') | (b'b', b'v') | (b'T', b's') | (b'T', b'f') | (b'C', b'J') => 0.35,
        (b'I', b'a') | (b'W', b'a') | (b'W', b'o') | (b'O', b'o') => 0.4,
        (b'S', b's') | (b'J', b'g') | (b'J', b'z') | (b'I', b'i') | (b'm', b'n') => 0.5,
        _ if is_vowel(a) && is_vowel(b) => 0.8,
        _ => 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Types a sentence, word by word.
    fn write(b: &mut Book, s: &str) {
        for (i, _) in s.match_indices(' ').chain([(s.len(), "")]) {
            b.learn(&s[..(i + 1).min(s.len())], 1, None);
        }
    }

    /// Someone who has been typing for some weeks: real places and made-up friends.
    fn typed() -> Book {
        let mut b = Book::default();
        for _ in 0..3 {
            for s in [
                "I live in Sonni near Yaba and Ajah ", "see you at Sonni Heritage Centre ", "we met at Sonni Phase One ", "call Adaeze Okonkwo ", "ask Tunde Bakare ",
                "from Ikeja City Mall to Surulere ", "take the Third Mainland Bridge ", "on Victoria Island ", "at Computer Village ", "to Murtala Muhammed Airport ",
                "near Eko Hotel and Balogun Market ", "with Chidinma and Kelechi and Olamide ", "Emeka and Ngozi and Bolanle and Uche ", "tell Femi and Kunle ",
                "it was Victor Osimhen and Lookman for Arsenal ", "is Lucky coming with Mercy Johnson and Blessing on Sunday ", "at the National Theatre ",
                "my teapot is cracked ", "the bathrobe is loose ", "a steel teapot ", "the DualSense works with DeckHand ", "new firmware for the dongle ",
                "the rumble and the joystick ", "send it by Paystack or Kuda or OPay ", "it is on GitHub in Rust and Tauri ", "from Figma to Lightroom ", "a webhook failed ",
                "egusi and suya and eba and fufu ", "ankara and gele and agbada ", "an okada or a danfo ", "the greenhouse needs a handbrake ", "backup and setup and login ",
                "my workout then the bathtub and toothpaste ", "the landlady likes penalties ", "physiotherapy or accounting or oncology ", "a hypothesis in a spreadsheet ",
                "chlorine is deductible ",
            ] {
                write(&mut b, s);
            }
        }
        b
    }

    const ORDINARY: &str = include_str!("ordinary.txt");

    fn sentences() -> impl Iterator<Item = &'static str> {
        ORDINARY.lines().filter(|l| !l.is_empty() && !l.starts_with('#'))
    }

    /// Knows what a spelling checker would: the words of the sentences, but not this person's names.
    fn real(w: &str) -> bool {
        static MORE: OnceLock<HashSet<String>> = OnceLock::new();
        let more = MORE.get_or_init(|| {
            let parts = ORDINARY.split("\n# ").filter(|p| !p.starts_with("sentences with their own names"));
            parts.flat_map(|p| p.lines().skip(1)).flat_map(str::split_whitespace).map(|w| Word::new(w).owner().to_lowercase()).collect()
        });
        everyday(w) || more.contains(&w.to_lowercase())
    }

    fn m(b: &Book, s: &str) -> String {
        b.mend(s, true, &real).0
    }

    #[test]
    fn names_heard_in_part_are_mended() {
        let b = typed();
        assert_eq!(m(&b, "I want to go to the sunny heritage center, it opens at nine"), "I want to go to the Sonni Heritage Centre, it opens at nine");
        assert_eq!(m(&b, "Is sonni heritage center's gate open?"), "Is Sonni Heritage Centre's gate open?");
        assert_eq!(m(&b, "Meet me at the third main land bridge."), "Meet me at the Third Mainland Bridge.");
        assert_eq!(m(&b, "Call Adaeze Okonko now."), "Call Adaeze Okonkwo now.");
    }

    #[test]
    fn their_own_words_are_mended_when_what_was_heard_is_none() {
        let b = typed();
        assert_eq!(m(&b, "Put the t ea pot on the table"), "Put the teapot on the table");
        assert_eq!(m(&b, "I will be in Sonnie on Friday."), "I will be in Sonni on Friday.");
        assert_eq!(m(&b, "Where is my teepot?"), "Where is my teapot?");
        assert_eq!(m(&b, "T ea pot on the table."), "Teapot on the table.");
        assert_eq!(m(&b, "My name is spelt s p i c e."), "My name is spelt s p i c e.");
        // As it came, gibberish and all.
        let heard = "The Wobling My t ea pot on the Shelf Brimzol tarsk ins Plonk IC Vasnit Plonk it groosnt work";
        assert_eq!(m(&b, heard), heard.replace("t ea pot", "teapot"));
    }

    /// Says something, then moves the caret to just after `wrong`, deletes it and types `right`.
    fn put_right(s: &mut Shop, say: &str, wrong: &str, right: &str) {
        s.watch = Some(Watch::after(None, Some(""), say));
        assert!(!s.learn(say, say.chars().count(), &real), "nothing is learned from what was only said");
        let at = say.find(wrong).unwrap();
        s.looked(Some(&say[..at + wrong.len()]), true, &real);
        let (front, rest) = (&say[..at], &say[at + wrong.len()..]);
        for (i, _) in right.match_indices(' ') {
            s.learn(&format!("{front}{}", &right[..=i]), 1, &real);
        }
        // Then the caret goes to the end again.
        s.looked(Some(&format!("{front}{right}{rest}")), true, &real);
    }

    fn taught() -> Shop {
        let mut s = Shop { book: typed(), ..Default::default() };
        put_right(&mut s, "Hook my horse to the beam.", "horse", "hoist");
        put_right(&mut s, "Put up the TPs by the lake.", "TPs", "teepees");
        put_right(&mut s, "He moved the ship into the barn so it stays dry.", "ship", "sheep");
        put_right(&mut s, "The wait lifting is over there so come and see.", "wait lifting", "weight lifting");
        s
    }

    #[test]
    fn what_was_put_right_once_is_remembered() {
        let mut s = taught();
        assert_eq!(s.book.taught.len(), 4, "{:?}", s.book.taught);
        assert!(s.book.taught.iter().all(|r| !r.everywhere));
        for (heard, right) in [
            ("I hook my horse to the beam and pull.", "I hook my hoist to the beam and pull."),
            ("We put up the TPs near the lake.", "We put up the teepees near the lake."),
            ("Once we put up the TPs it got dark.", "Once we put up the TPs it got dark."),
            ("They moved the ship into the barn again.", "They moved the sheep into the barn again."),
            ("The wait is over there.", "The wait is over there."),
            ("The wait lifting is about to start.", "The weight lifting is about to start."),
            ("My horse is tired.", "My horse is tired."), ("The ship left the harbour.", "The ship left the harbour."),
        ] {
            assert_eq!(m(&s.book, heard), right, "{:?}", s.book.taught);
        }
        // What isn't English at all needs no such care.
        put_right(&mut s, "Clean the wind s creen now.", "wind s creen", "windscreen");
        assert!(s.book.taught.last().unwrap().everywhere);
        assert_eq!(m(&s.book, "Where is my wind s creen?"), "Where is my windscreen?");
    }

    /// A rare word that is heard as a real one. The names are made up.
    #[test]
    fn a_real_word_put_right_once_can_still_be_meant() {
        let real = |w: &str| everyday(w) || ["heron", "herons"].contains(&w.to_lowercase().as_str());
        let mut s = Shop::default();
        for (say, wrong, right) in [("They rode back to the heron before dark.", "heron", "Herrun"), ("We went to the UN for lunch.", "UN", "Yuenn")] {
            s.watch = Some(Watch::after(None, Some(""), say));
            s.looked(Some(&say[..say.find(wrong).unwrap() + wrong.len()]), true, &real);
            s.looked(Some(&say.replace(wrong, right)), true, &real);
        }
        assert_eq!(s.book.taught.len(), 2, "{:?}", s.book.taught);
        for same in [
            "A heron stood in the river.", "The heron flew away.", "I saw a heron and two ducks.", "Is that a heron?", "Go back to the heron.", "Two herons flew over.",
            "He spoke to the UN about it.", "The UN voted today.",
        ] {
            assert_eq!(s.book.mend(same, true, &real).0, same, "{:?}", s.book.taught);
        }
        assert_eq!(s.book.mend("We rode to the heron at night.", true, &real).0, "We rode to the Herrun at night.");
    }

    #[test]
    fn the_last_word_can_be_put_right_from_the_end() {
        let mut s = Shop::default();
        let say = "I am going to Sonnie";
        s.watch = Some(Watch::after(None, Some(""), say));
        for i in (14..20).rev() {
            assert!(!s.learn(&say[..i], 0, &real) || s.book.taught.is_empty());
        }
        s.learn("I am going to Sonni ", 1, &real);
        assert_eq!(s.book.taught.len(), 1);
        assert_eq!((s.book.taught[0].heard.as_str(), s.book.taught[0].write.as_str(), s.book.taught[0].times), ("sonnie", "Sonni", 1));
        // Another word after it changes nothing, and isn't counted again.
        s.learn("I am going to Sonni now ", 1, &real);
        assert_eq!((s.book.taught.len(), s.book.taught[0].times), (1, 1));
    }

    #[test]
    fn a_change_of_mind_teaches_nothing() {
        for (say, wrong, right) in [
            ("The food was good today.", "good", "terrible"), ("I will call you tomorrow.", "tomorrow", "tonight"), ("See you at five.", "five", "six"),
            ("I like the big one.", "big", "large"), ("He is going home.", "He", "She"), ("Go to the shop.", "shop", "market"),
        ] {
            let mut s = Shop::default();
            put_right(&mut s, say, wrong, right);
            let again = m(&s.book, say);
            assert_eq!(again, say, "{:?}", s.book.taught);
        }
        // Adding or taking out a word isn't putting one right.
        let mut s = Shop::default();
        put_right(&mut s, "I will go Sonni tomorrow.", "go", "go to");
        put_right(&mut s, "I will go to to Sonni tomorrow.", "to to", "to");
        assert!(s.book.taught.is_empty(), "{:?}", s.book.taught);
    }

    #[test]
    fn two_friends_with_names_alike_stay_apart() {
        let mut s = Shop::default();
        let real = |w: &str| everyday(w);
        s.watch = Some(Watch::after(None, Some(""), "Ask Kemi to come."));
        s.looked(Some("Ask Remi to come."), true, &real);
        assert_eq!(s.book.taught.len(), 1);
        assert!(s.book.taught[0].everywhere);
        // Whoever has typed that name means it.
        s.book.learn("Kemi ", 1, None);
        assert_eq!(s.book.mend("Kemi is my sister.", true, &real).0, "Kemi is my sister.");
        // Sent, so what comes next has nothing to do with it.
        s.looked(Some(""), true, &real);
        assert!(s.watch.is_none());
    }

    #[test]
    fn a_repair_that_is_taken_back_is_not_made_again() {
        let mut s = Shop { book: typed(), ..Default::default() };
        let say = "I will be in Sonnie on Friday.";
        let (new, mends) = s.book.mend(say, true, &real);
        assert_eq!(new, "I will be in Sonni on Friday.");
        s.mends = mends;
        put_right(&mut s, &new, "Sonni", "Sonnie");
        assert_eq!(m(&s.book, say), say);
        assert_eq!(m(&s.book, "At the sunny heritage center."), "At the Sonni Heritage Centre.");
    }

    #[test]
    fn what_was_only_said_is_never_taken_for_theirs() {
        let mut s = Shop::default();
        for _ in 0..5 {
            let say = "Zorbly is here ";
            s.watch = Some(Watch::after(None, Some(""), say));
            s.learn(say, say.len(), &real);
        }
        assert!(s.book.typed.is_empty());
        s.learn("Zorbly is here with Wemimo ", 1, &real);
        assert_eq!(s.book.typed.keys().collect::<Vec<_>>(), ["Wemimo"]);
    }

    #[test]
    fn words_can_be_put_in_by_hand() {
        let mut b = Book { added: vec!["Wemimo".into(), "Banana Republic Sonni".into()], ..Default::default() };
        b.index();
        assert_eq!(b.mend("Is Wemymo coming?", false, &real).0, "Is Wemimo coming?");
        assert_eq!(b.mend("At banana republic sunny.", false, &real).0, "At Banana Republic Sonni.");
    }

    #[test]
    fn what_is_kept_comes_back_the_same() {
        let s = taught();
        let text = serde_json::to_string(&s.book).unwrap();
        assert!(text.contains(r#"{"heard":"horse","write":"hoist","times":1,"everywhere":false,"near":["hook my _ to the beam"]}"#), "{text}");
        let mut b: Book = serde_json::from_str(&text).unwrap();
        b.index();
        assert_eq!(m(&b, "I hook my horse to the beam."), "I hook my hoist to the beam.");
        assert_eq!(m(&b, "In sunny heritage center."), "In Sonni Heritage Centre.");
        // Everyday words aren't kept, nor is anything with a number or an address in it.
        let mut b = Book::default();
        for _ in 0..3 { write(&mut b, "the house hunter2 me@home.com xK9pQz 4111-1111 "); }
        assert!(b.typed.is_empty() && b.names.is_empty(), "{:?} {:?}", b.typed, b.names);
    }

    #[test]
    fn ordinary_sentences_stay_as_they_are() {
        let b = taught().book;
        let all: Vec<&str> = sentences().collect();
        assert!(all.len() >= 300, "{}", all.len());
        let changed: Vec<String> = all.iter().filter(|s| m(&b, s) != **s).map(|s| format!("{s}\n  -> {}", m(&b, s))).collect();
        assert!(changed.is_empty(), "{} of {}:\n{}", changed.len(), all.len(), changed.join("\n"));
    }

    /// With as much learned as there is room for.
    #[test]
    fn is_quick() {
        let mut b = typed();
        let made = |i: usize| ["ba", "ko", "lu", "ne", "shi", "to", "wa", "mi", "du", "fe"].iter().cycle().skip(i % 10).step_by(1 + i / 10 % 7).take(3 + i % 2).copied().collect::<String>() + ["n", "la", "ya", "", "go"][i / 70 % 5] + ["", "ri", "sa", "de"][i / 350 % 4];
        for i in 0..MOST { *b.typed.entry(made(i)).or_default() += 9; }
        for i in 0..MOST { *b.names.entry(format!("{} Street {}", made(i), made(i * 7))).or_default() += 9; }
        b.index();
        let hard = "I went to the sunny heritage center with Kolumba and Shimidu, then my t ea pot fell off near the wabako street in Dufeshi and nobody saw it at all";
        // The best of some, since other programs run too.
        let one = (0..30).map(|_| { let t = Instant::now(); b.mend(hard, true, &everyday); t.elapsed() }).min().unwrap();
        println!("{} words and names: {one:?}", b.terms.len());
        assert!(one < Duration::from_millis(if cfg!(debug_assertions) { 100 } else { 5 }), "{one:?}");
    }

    /// How many names come out right. HEARD names a file with a name, a sentence with it and what voice
    /// typing made of that on each line, three lines for each name.
    #[test]
    #[ignore]
    fn counts_repairs() {
        let text = std::fs::read_to_string(std::env::var("HEARD").unwrap()).unwrap();
        let more = std::env::var("PLAIN_TEXT").map(|p| std::fs::read_to_string(p).unwrap()).unwrap_or_default();
        let all: Vec<Vec<&str>> = text.lines().map(|l| l.split('\t').collect()).collect();
        let far = Instant::now() + Duration::from_secs(600);
        let windows = |w: &str| is_word(w, far);
        let right = |text: &str, name: &str| format!(" {} ", text.split_whitespace().map(|w| norm(Word::new(w).owner())).collect::<Vec<_>>().join(" ")).contains(&format!(" {} ", name.split(' ').map(norm).collect::<Vec<_>>().join(" ")));
        let score = |what: &str, b: &Book, of: &mut dyn Iterator<Item = &Vec<&str>>, tally: &mut [usize; 4]| for l in of {
            let (new, mends) = b.mend(l[2], true, &windows);
            let (was, is) = (right(l[2], l[0]), right(&new, l[0]));
            let wrong = was && !is || !mends.is_empty() && !is;
            for (i, t) in [true, was, is, wrong].iter().enumerate() { tally[i] += usize::from(*t); }
            if !mends.is_empty() || !was { println!("{what} {}{} | {} | {new}", if is { "+" } else { "-" }, if wrong { "!" } else { "" }, l[2]); }
        };
        // Someone who has typed all of these names.
        let mut b = Book::default();
        for _ in 0..3 { all.iter().step_by(3).for_each(|l| write(&mut b, &format!("with {} ", l[0]))); }
        // Someone who has typed all but one, and speaks of that one.
        let names: HashSet<&str> = all.iter().map(|l| l[0]).collect();
        for (i, name) in names.iter().enumerate() {
            let mut b = Book::default();
            for _ in 0..3 { names.iter().filter(|n| *n != name).for_each(|n| write(&mut b, &format!("with {n} "))); }
            let said = format!("Tell me more about {name} when you can.");
            let new = b.mend(&said, true, &windows).0;
            if new != said { println!("another's name {i}: {said} -> {new}"); }
        }
        let (mut typed, mut taught) = ([0; 4], [0; 4]);
        score("typed", &b, &mut all.iter(), &mut typed);
        // Someone who has typed none, and puts the first of the three right.
        let mut every = Shop::default();
        for l in all.chunks(3) {
            let mut s = Shop::default();
            for s in [&mut s, &mut every] {
                s.watch = Some(Watch::after(None, Some(""), l[0][2]));
                s.looked(Some(l[0][1]), true, &windows);
            }
            score("taught", &s.book, &mut l[1..].iter(), &mut taught);
        }
        let plain: Vec<&str> = sentences().map(|s| s as &str).collect::<Vec<&str>>().into_iter().chain(more.lines()).collect();
        for (what, b) in [("typed", &b), ("taught", &every.book)] {
            let bad: Vec<String> = plain.iter().map(|s| (s, b.mend(s, true, &windows).1)).filter(|m| !m.1.is_empty()).map(|(s, m)| format!("{m:?} in {s}")).collect();
            println!("{what}: {} of {} ordinary sentences changed\n  {}", bad.len(), plain.len(), bad.join("\n  "));
        }
        println!("of, right before, right after, made wrong: typed {typed:?}, taught {taught:?}");
    }

    /// How often ordinary text would be changed, with Windows' own spelling checker, or with none of
    /// the rare words known. PLAIN_TEXT may name a file with more of it.
    #[test]
    #[ignore]
    fn counts_false_repairs() {
        let b = taught().book;
        let more = std::env::var("PLAIN_TEXT").map(|p| std::fs::read_to_string(p).unwrap()).unwrap_or_default();
        let all: Vec<&str> = sentences().map(|s| s as &str).collect::<Vec<&str>>().into_iter().chain(more.lines()).collect();
        let far = Instant::now() + Duration::from_secs(600);
        let windows = |w: &str| is_word(w, far);
        let count = |name: &str, real: &dyn Fn(&str) -> bool| {
            let bad: Vec<String> = all.iter().filter_map(|s| Some((s, b.mend(s, true, real))).filter(|m| !m.1.1.is_empty()).map(|(s, m)| format!("{:?} in {s}", m.1))).collect();
            println!("{name}: {} of {}\n{}\n", bad.len(), all.len(), bad.join("\n"));
        };
        count("everything is a word", &|_| true);
        count("Windows", &windows);
        count("only everyday words", &everyday);
        // Someone who types half of the rare words of that text, and says the others.
        let mut rare: HashMap<String, u32> = HashMap::new();
        for w in more.split_whitespace().map(|w| Word::new(w).owner()).filter(|w| words::worth_keeping(w) && !w.contains('.') && !everyday(w)) { *rare.entry(w.to_string()).or_default() += 1; }
        let mut rare: Vec<_> = rare.into_iter().collect();
        rare.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut b = taught().book;
        rare.iter().step_by(2).take(700).for_each(|(w, _)| { b.typed.insert(w.clone(), 5); });
        b.index();
        let bad: Vec<String> = all.iter().map(|s| (s, b.mend(s, true, &windows).1)).filter(|m| !m.1.is_empty()).map(|(s, m)| format!("{m:?} in {s}")).collect();
        println!("{} words of theirs: {} of {}\n{}\n", b.terms.len(), bad.len(), all.len(), bad.join("\n"));
        let t = Instant::now();
        for s in &all { b.mend(s, true, &|_| true); }
        println!("\n{:?} a sentence", t.elapsed() / all.len() as u32);
        for w in ["zorbly", "wemimo", "quandry", "flumox", "gribble", "leaky", "hockey"] {
            let t = Instant::now();
            println!("{w}: {} after {:?}", windows(w), t.elapsed());
        }
    }
}
