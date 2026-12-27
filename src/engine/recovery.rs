use super::{EN_LETTERS, Engine, Level, RU_LETTERS, agreement::Expectation, model::Context};

use std::{
    collections::VecDeque,
    hash::{BuildHasher, RandomState},
    sync::{Arc, Mutex},
};

const MAX_LEN: usize = 24;
const ALPHABET: usize = 64;

fn letter(c: char) -> usize {
    (c as usize) % ALPHABET
}
fn mask(word: &str) -> u64 {
    word.chars().fold(0, |bits, c| bits | (1 << letter(c)))
}

// Unrestricted Damerau–Levenshtein, including edits that overlap a swap.
// Callers pass lowercase words from a single alphabet only.
fn distance(a: &[char], b: &[char]) -> usize {
    let (n, m) = (a.len(), b.len());
    if n > MAX_LEN || m > MAX_LEN {
        return usize::MAX;
    }
    let mut matrix = [[0u8; MAX_LEN + 2]; MAX_LEN + 2];
    let mut last = [0usize; ALPHABET];
    let infinity = (n + m) as u8;
    for i in 0..=n {
        matrix[i + 1][0] = infinity;
        matrix[i + 1][1] = i as u8;
    }
    for j in 0..=m {
        matrix[0][j + 1] = infinity;
        matrix[1][j + 1] = j as u8;
    }
    matrix[0][0] = infinity;
    for i in 1..=n {
        let mut matched = 0;
        for j in 1..=m {
            let before = last[letter(b[j - 1])];
            let across = matched;
            let different = a[i - 1] != b[j - 1];
            if !different {
                matched = j;
            }
            let swap = matrix[before][across] + (i - before + j - across - 1) as u8;
            matrix[i + 1][j + 1] = (matrix[i][j] + u8::from(different))
                .min(matrix[i + 1][j] + 1)
                .min(matrix[i][j + 1] + 1)
                .min(swap);
        }
        last[letter(a[i - 1])] = i;
    }
    matrix[n + 1][m + 1] as usize
}

type Candidates = Arc<[&'static str]>;
const CACHE_SIZE: usize = 96;

pub(super) struct Search {
    fingerprints: RandomState,
    recent: Mutex<VecDeque<(u64, Level, Candidates)>>,
    prefixes: Vec<&'static str>,
    frequent: Vec<(u64, usize, &'static str)>,
}
impl Search {
    pub fn new(words: &[&'static str]) -> Self {
        let mut prefixes = words.to_vec();
        prefixes.sort_unstable();
        let frequent = words
            .iter()
            .take(24000)
            .chain(words.iter().skip(280000).take(14000))
            .copied()
            .filter(|w| w.len() >= 3)
            .map(|w| (mask(w), w.chars().count(), w))
            .collect();
        Self {
            prefixes,
            frequent,
            fingerprints: RandomState::new(),
            recent: Mutex::new(VecDeque::new()),
        }
    }
    fn endings(&self, key: &str, limit: usize, results: &mut Vec<&'static str>) {
        let start = self.prefixes.partition_point(|w| *w < key);
        for &word in self.prefixes[start..]
            .iter()
            .take_while(|w| w.starts_with(key))
            .take(256)
        {
            if (2..=limit).contains(&word[key.len()..].chars().count()) {
                results.push(word)
            }
        }
    }
    fn wider(&self, key: &str, input: &[char], results: &mut Vec<&'static str>) {
        let bits = mask(key);
        for &(sig, len, word) in &self.frequent {
            if key.is_ascii() != word.is_ascii()
                || len.abs_diff(input.len()) > 2
                || (bits ^ sig).count_ones() > 4
            {
                continue;
            }
            let candidate = word.chars().collect::<Vec<_>>();
            if distance(input, &candidate) == 2 {
                results.push(word)
            }
        }
    }
}

impl Engine {
    fn near(&self, input: &[char], english: bool) -> Vec<&'static str> {
        let mut result = Vec::new();
        let alphabet = if english { EN_LETTERS } else { RU_LETTERS };
        let mut chars = input.to_vec();
        let mut buffer = String::with_capacity(2 * input.len() + 4);
        let mut test = |letters: &[char]| {
            buffer.clear();
            buffer.extend(letters);
            if let Some((&word, _)) = self.rank.get_key_value(buffer.as_str()) {
                result.push(word)
            }
        };
        for i in 0..=input.len() {
            chars.insert(i, ' ');
            for c in alphabet.chars() {
                chars[i] = c;
                test(&chars);
            }
            chars.remove(i);
            if i == input.len() {
                break;
            }
            let removed = chars.remove(i);
            test(&chars);
            chars.insert(i, removed);
            for c in alphabet.chars() {
                if c != removed {
                    chars[i] = c;
                    test(&chars);
                }
            }
            chars[i] = removed;
            if i + 1 < input.len() {
                chars.swap(i, i + 1);
                test(&chars);
                chars.swap(i, i + 1);
            }
        }
        result
    }

    // Only dictionary candidates are reusable. Context, casing, user rules
    // and the confidence threshold must be evaluated for every occurrence.
    fn candidates(&self, key: &str, input: &[char], level: Level) -> Candidates {
        let fingerprint = self.search.fingerprints.hash_one(key);
        {
            let recent = self.search.recent.lock().unwrap();
            if let Some((_, _, words)) = recent
                .iter()
                .rev()
                .find(|(k, l, _)| *k == fingerprint && *l == level)
            {
                return Arc::clone(words);
            }
        }
        let n = input.len();
        let mut choices = self.near(input, key.is_ascii());
        if level != Level::Careful && n >= 5 {
            self.search.endings(
                key,
                if level == Level::Maximum { 3 } else { 2 },
                &mut choices,
            );
        }
        if level == Level::Maximum && n >= 5 {
            self.search.wider(key, input, &mut choices);
        }
        choices.sort_unstable();
        choices.dedup();
        let choices: Candidates = choices.into();
        let mut recent = self.search.recent.lock().unwrap();
        if recent.len() >= CACHE_SIZE {
            recent.pop_front();
        }
        recent.push_back((fingerprint, level, Arc::clone(&choices)));
        choices
    }

    pub(super) fn restore(&self, key: &str, ctx: Context, level: Level) -> Option<&'static str> {
        let input: Vec<_> = key.chars().collect();
        let n = input.len();
        if !(4..=20).contains(&n) {
            return None;
        }
        let choices = self.candidates(key, &input, level);
        if choices.is_empty() {
            return None;
        }
        let context = level != Level::Careful && (!ctx.prev.is_empty() || !ctx.next.is_empty());
        let logits = context.then(|| self.tag_scores(ctx));
        let maximum = logits
            .as_ref()
            .map_or(0., |p| p.iter().copied().fold(f32::NEG_INFINITY, f32::max));
        let agreement = Expectation::from(self, ctx);
        let mut winner = None;
        let mut best = f32::NEG_INFINITY;
        let mut second = best;
        for &word in choices.iter() {
            let form = self.form(word);
            if form.flags & 2 != 0 && !self.names.contains_key(word) {
                continue;
            }
            let rank = self.rank[word];
            let letters = word.chars().collect::<Vec<_>>();
            let d = distance(&input, &letters);
            let longer = letters.len() > n;
            let ending = longer && word.starts_with(key);
            let swap = letters.len() == n
                && d == 1
                && letters.iter().zip(&input).filter(|(a, b)| a != b).count() == 2;
            let doubled = letters.len() + 1 == n && input.windows(2).any(|p| p[0] == p[1]);
            let grammar = if context { agreement.weight(form) } else { 0. };
            if n == 4 && !(swap || doubled || (longer && rank < 1000) || level == Level::Maximum) {
                continue;
            }
            if d == 0 || d > 3 || (d > 1 && !ending && level != Level::Maximum) {
                continue;
            }
            if d > 1 && level == Level::Smart && grammar < 2. && rank > 1200 {
                continue;
            }
            if level == Level::Careful && (rank > 3000 || !(swap || doubled || longer)) {
                continue;
            }
            if !word.is_ascii() && form.tag == 0 && rank > 8000 {
                continue;
            }
            if rank > 55000 && n < 8 && grammar < 2. && level != Level::Maximum {
                continue;
            }
            let contextual = logits.as_ref().map_or(0., |scores| {
                if form.tag == 0 {
                    -0.9
                } else {
                    ((scores[form.tag as usize] - maximum) * 0.26).clamp(-2.2, 0.)
                }
            });
            let likelihood = if swap || doubled {
                2.0
            } else if longer {
                1.25
            } else if letters.len() < n {
                0.0
            } else {
                -0.45
            };
            let score = 13. - (rank as f32 + 150.).ln() + likelihood + grammar + contextual
                - (d - 1) as f32 * if ending { 1.25 } else { 2.55 };
            if score > best {
                second = best;
                best = score;
                winner = Some(word);
            } else {
                second = second.max(score);
            }
        }
        let (minimum, gap) = match level {
            Level::Careful => (6.2, 2.1),
            Level::Smart => (
                if n >= 8 {
                    0.25
                } else if n >= 6 {
                    1.6
                } else {
                    3.75
                },
                0.72,
            ),
            Level::Maximum => (0.12, 0.28),
        };
        if best >= minimum && best - second >= gap {
            winner
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cached_candidates_are_bounded_and_scoped_to_level() {
        let engine = Engine::new();
        let key = "сгдня";
        let input: Vec<_> = key.chars().collect();
        let smart = engine.candidates(key, &input, Level::Smart);
        let cached = engine.candidates(key, &input, Level::Smart);
        assert!(Arc::ptr_eq(&smart, &cached));
        let maximum = engine.candidates(key, &input, Level::Maximum);
        assert!(!Arc::ptr_eq(&smart, &maximum));
        assert!(maximum.contains(&"сегодня"));
        for i in 0..CACHE_SIZE {
            let word = format!("фраза{}", char::from_u32(0x410 + i as u32).unwrap());
            engine.candidates(&word, &word.chars().collect::<Vec<_>>(), Level::Careful);
        }
        assert_eq!(engine.search.recent.lock().unwrap().len(), CACHE_SIZE);
    }
    #[test]
    fn unrestricted_distance() {
        for (a, b, expected) in [
            ("ca", "abc", 2),
            ("дом", "дом", 0),
            ("ривет", "привет", 1),
            ("првиет", "привет", 1),
            ("сгдня", "сегодня", 2),
            ("", "два", 3),
            ("сделлать", "сделать", 1),
        ] {
            let a = a.chars().collect::<Vec<_>>();
            let b = b.chars().collect::<Vec<_>>();
            assert_eq!(distance(&a, &b), expected);
            assert_eq!(distance(&b, &a), expected);
        }
    }
}
