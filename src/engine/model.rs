//! Quantized contextual classifiers and the morphological dictionary.
//! The table order, six input features and signed weights match assets/train.py.
use super::Engine;

const RU_WORDS: usize = 280_000;
const FREQUENT: usize = 1536;
const TAGS: usize = 48;
const WIDTH: usize = 32;
const STRIDE: usize = 2 * FREQUENT + 3 + TAGS;
const EMBEDDING_BYTES: usize = 3 * STRIDE * WIDTH;
const FORMS: &[u8; 370_000 * 8] = include_bytes!("../../assets/forms.bin");
const CONTEXT: &[u8; 8 + EMBEDDING_BYTES + TAGS * WIDTH] =
    include_bytes!("../../assets/context.bin");
const COMMA: &[u8; 8 + EMBEDDING_BYTES + 2 * WIDTH] = include_bytes!("../../assets/comma.bin");

#[derive(Clone, Copy, Default)]
pub(super) struct Context<'a> {
    pub older: &'a str,
    pub prev: &'a str,
    pub next: &'a str,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Form {
    pub tag: u8,
    pub gender: u8,
    pub cases: u8,
    pub flags: u8,
    next: u32,
}

impl Form {
    fn at(index: usize) -> Self {
        let record = &FORMS[index * 8..index * 8 + 8];
        Self {
            tag: record[0],
            gender: record[1],
            cases: record[2],
            flags: record[3],
            next: u32::from_le_bytes(record[4..8].try_into().unwrap()),
        }
    }
    pub fn noun(self) -> bool {
        matches!(self.tag, 13..=24)
    }
    pub fn adjective(self) -> bool {
        matches!(self.tag, 25..=29)
    }
    pub fn past(self) -> bool {
        matches!(self.tag, 2..=5)
    }
    pub fn finite(self) -> bool {
        matches!(self.tag, 6..=11)
    }
    pub fn plural(self) -> bool {
        matches!(self.tag, 19..=24 | 28)
    }
}

impl Engine {
    fn word_id(&self, w: &str) -> Option<usize> {
        self.rank
            .get(w)
            .map(|&r| r - 1 + if w.is_ascii() { RU_WORDS } else { 0 })
    }
    pub(super) fn form(&self, w: &str) -> Form {
        self.word_id(w).map(Form::at).unwrap_or_default()
    }

    pub(super) fn related(
        &self,
        word: &str,
        accept: impl Fn(Form) -> bool,
    ) -> Option<&'static str> {
        let id = self.word_id(word)?;
        let mut next = Form::at(id).next;
        let mut best = None;
        // A circular list of forms of the same lemma, indexed by dictionary position.
        for _ in 0..96 {
            if next == 0 || next as usize == id + 1 {
                break;
            }
            let i = next as usize - 1;
            let f = Form::at(i);
            let candidate = self.words[i];
            if accept(f)
                && f.flags & 2 == 0
                && candidate.chars().count() >= 2
                && best.is_none_or(|old| i < old)
            {
                best = Some(i);
            }
            next = f.next;
        }
        best.map(|i| self.words[i])
    }

    fn features(&self, word: &str) -> (usize, usize) {
        if word.is_empty() {
            return (0, 0);
        }
        let Some(&rank) = self.rank.get(word) else {
            return (1, 0);
        };
        let lang = word.is_ascii() as usize;
        let id = if rank <= FREQUENT {
            2 + rank + lang * FREQUENT
        } else {
            1 + lang
        };
        (id, self.form(word).tag as usize)
    }

    fn predict<const N: usize>(&self, net: &[u8], words: [&str; 3]) -> [f32; N] {
        let input_scale = f32::from_le_bytes(net[..4].try_into().unwrap());
        let output_scale = f32::from_le_bytes(
            net[4 + EMBEDDING_BYTES..8 + EMBEDDING_BYTES]
                .try_into()
                .unwrap(),
        );
        let mut sum = [0i16; WIDTH];
        for (slot, word) in words.iter().enumerate() {
            let (id, tag) = self.features(word);
            for offset in [id, STRIDE - TAGS + tag] {
                let base = 4 + (slot * STRIDE + offset) * WIDTH;
                for (acc, weight) in sum.iter_mut().zip(&net[base..base + WIDTH]) {
                    *acc += *weight as i8 as i16;
                }
            }
        }
        let hidden = sum.map(|s| (s as f32 * input_scale).tanh());
        std::array::from_fn(|i| {
            let base = 8 + EMBEDDING_BYTES + i * WIDTH;
            net[base..base + WIDTH]
                .iter()
                .zip(hidden)
                .map(|(weight, h)| *weight as i8 as f32 * h)
                .sum::<f32>()
                * output_scale
        })
    }

    pub(super) fn tag_scores(&self, c: Context) -> [f32; TAGS] {
        self.predict(CONTEXT, [c.older, c.prev, c.next])
    }

    pub(super) fn comma_score(&self, prev: &str, current: &str, next: &str) -> f32 {
        let [no, yes] = self.predict(COMMA, [prev, current, next]);
        1. / (1. + (no - yes).exp())
    }
}

#[test]
fn trained_weights_match_dictionary_and_features() {
    let e = Engine::new();
    assert_eq!(e.words[RU_WORDS], "the");
    assert_eq!(e.form("работать").tag, 1);
    assert_eq!(e.form("пришла").tag, 3);
    assert_eq!(e.form("поехали").tag, 5);
    let she = e.tag_scores(Context {
        prev: "она",
        ..Default::default()
    });
    let we = e.tag_scores(Context {
        prev: "мы",
        ..Default::default()
    });
    assert!(she[3] > she[2] && we[5] > we[2]);
    assert!(e.comma_score("день", "но", "это") > e.comma_score("я", "очень", "рад"));
}
