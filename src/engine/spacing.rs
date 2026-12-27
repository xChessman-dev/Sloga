//! Repair a misplaced space before either fragment is treated as a spelling error.
use super::{Engine, Level, Mode, RU_LETTERS, Settings, question};
use std::borrow::Cow;

impl Engine {
    fn moved_space(&self, left: &str, right: &str, cfg: &Settings) -> Option<isize> {
        let a = left.chars().count();
        let b = right.chars().count();
        if !(2..=20).contains(&a)
            || !(2..=20).contains(&b)
            || left
                .chars()
                .skip(1)
                .chain(right.chars())
                .any(char::is_uppercase)
        {
            return None;
        }
        let first = left.to_lowercase();
        let key = first.as_str();
        let alphabet_ok = if key.is_ascii() {
            key.chars()
                .chain(right.chars())
                .all(|ch| ch.is_ascii_lowercase())
        } else {
            key.chars()
                .chain(right.chars())
                .all(|ch| RU_LETTERS.contains(ch))
        };
        if !alphabet_ok
            || cfg.words.contains_key(key)
            || cfg.words.contains_key(right)
            || self.names.contains_key(key)
            || self.names.contains_key(right)
            || self.rank.contains_key(key) && self.rank.contains_key(right)
        {
            return None;
        }
        let joined = first.clone() + right;
        let mut alternative = None;
        for offset in [-1isize, 1] {
            let at = a.checked_add_signed(offset)?;
            if at < 2 || a + b - at < 2 {
                continue;
            }
            let (l, r) = joined.split_at(joined.char_indices().nth(at)?.0);
            let (Some(&lr), Some(&rr)) = (self.rank.get(l), self.rank.get(r)) else {
                continue;
            };
            if self.names.contains_key(l) || self.names.contains_key(r) {
                continue;
            }
            // Recognised questions are safe even with a short word, e.g. «ты где».
            if question(&format!("{l} {r}")) {
                return Some(offset);
            }
            let limit = match cfg.level {
                Level::Careful => continue,
                Level::Smart => 8_000,
                Level::Maximum => 25_000,
            };
            if at < 3 || a + b - at < 3 || lr.max(rr) > limit || lr.min(rr) > 2500 {
                continue;
            }
            // Never guess between two possible splits.
            if alternative.is_some() {
                return None;
            }
            alternative = Some(offset);
        }
        alternative
    }

    pub(crate) fn repair_spaces<'a>(
        &self,
        line: &'a str,
        cfg: &Settings,
        mode: Mode,
    ) -> Cow<'a, str> {
        let mut output = Cow::Borrowed(line);
        if !cfg.spelling {
            return output;
        }
        let mut previous: Option<(&str, usize)> = None;
        let mut pos = 0;
        let last = line.trim_end().len();
        for chunk in line.split_inclusive(char::is_whitespace) {
            let start = pos;
            pos += chunk.len();
            let token = chunk.trim_end();
            if token.is_empty() {
                continue;
            }
            let end = start + token.len();
            let pair = previous.replace((token, end));
            if mode == Mode::Boundary && end != last {
                continue;
            }
            let Some((left, left_end)) = pair else {
                continue;
            };
            let gap = &line[left_end..start];
            if !gap.chars().all(|c| matches!(c, ' ' | '\u{a0}')) {
                continue;
            }
            let left = left.trim_start_matches(['«', '"', '“', '(', '—', '‘']);
            let right = token.trim_end_matches(|c| ".,!?…;:»”\")".contains(c));
            let Some(direction) = self.moved_space(left, right, cfg) else {
                continue;
            };
            // Swap exactly one Unicode letter with the original separator(s).
            // This preserves case, the byte offsets of later tokens, and punctuation.
            if direction > 0 {
                let c = right.chars().next().unwrap();
                output
                    .to_mut()
                    .replace_range(left_end..start + c.len_utf8(), &format!("{c}{gap}"));
            } else {
                let c = left.chars().next_back().unwrap();
                output
                    .to_mut()
                    .replace_range(left_end - c.len_utf8()..start, &format!("{gap}{c}"));
            }
            previous = None;
        }
        output
    }
}
