//! Apply narrowly scoped agreement constraints to dictionary forms.
use super::{
    Engine,
    model::{Context, Form},
};

#[derive(Default, Debug)]
pub(super) struct Expectation {
    past: u8,
    finite: u8,
    infinitive: bool,
    case_mask: u8,
    adjective: u8,
    english: u8,
}

impl Expectation {
    pub fn from(engine: &Engine, c: Context) -> Self {
        let mut result = Self::default();
        let subject = if matches!(
            c.prev,
            "уже"
                | "ещё"
                | "еще"
                | "не"
                | "вчера"
                | "сегодня"
                | "сейчас"
                | "недавно"
                | "тоже"
                | "скоро"
                | "только"
                | "часто"
                | "редко"
                | "снова"
                | "вместе"
                | "точно"
                | "просто"
                | "бы"
                | "always"
                | "often"
                | "usually"
                | "never"
        ) {
            c.older
        } else {
            c.prev
        };
        (result.past, result.finite) = match subject {
            "я" => (0, 6),
            "ты" => (0, 7),
            "он" => (2, 8),
            "она" => (3, 8),
            "оно" => (4, 8),
            "мы" => (5, 9),
            "вы" => (5, 10),
            "они" => (5, 11),
            _ => (0, 0),
        };
        result.english = match subject {
            "he" | "she" | "it" => 38,
            "i" | "we" | "you" | "they" | "to" | "can" | "could" | "should" | "would" | "must"
            | "will" => 37,
            _ => 0,
        };
        result.infinitive = matches!(
            subject,
            "хочу"
                | "хочешь"
                | "хочет"
                | "хотим"
                | "хотите"
                | "хотят"
                | "хотел"
                | "хотела"
                | "хотели"
                | "надо"
                | "нужно"
                | "можно"
                | "нельзя"
                | "должен"
                | "должна"
                | "должны"
                | "могу"
                | "можем"
                | "можешь"
                | "можете"
                | "могут"
                | "сможет"
                | "смогу"
                | "сможешь"
                | "сможем"
                | "решил"
                | "решила"
                | "решили"
                | "буду"
                | "будешь"
                | "будем"
                | "будете"
                | "будут"
                | "пора"
                | "пришлось"
                | "пытаюсь"
                | "планирую"
        );
        result.case_mask = match c.prev {
            "без" | "для" | "из" | "от" | "после" | "возле" | "около" | "вместо" | "ради"
            | "против" => 2,
            "к" | "ко" | "благодаря" | "вопреки" => 4,
            "перед" | "между" => 16,
            "об" | "о" | "обо" | "при" => 32,
            _ => 0,
        };
        let next = engine.form(c.next);
        if next.noun() && next.flags == 0 && next.cases & 1 != 0 {
            result.adjective = if next.plural() {
                28
            } else if next.gender != 0 {
                24 + next.gender
            } else {
                0
            };
        }
        result
    }

    fn target(&self, f: Form) -> u8 {
        if f.past() {
            self.past
        } else if f.finite() {
            self.finite
        } else if matches!(f.tag, 37 | 38) {
            self.english
        } else {
            0
        }
    }

    pub fn weight(&self, f: Form) -> f32 {
        if self.infinitive && matches!(f.tag, 1..=12) {
            return if f.tag == 1 { 3.8 } else { -2. };
        }
        let target = self.target(f);
        if target != 0 {
            return if target == f.tag { 4. } else { -4. };
        }
        if self.case_mask != 0 && f.noun() {
            return if self.case_mask & f.cases != 0 {
                3.
            } else {
                -2.
            };
        }
        if self.adjective != 0 && f.adjective() {
            return if self.adjective == f.tag { 3. } else { -1. };
        }
        0.
    }

    // Existing words may only change within their own paradigm.
    pub fn inflect(&self, engine: &Engine, key: &str) -> Option<&'static str> {
        let form = engine.form(key);
        if form.flags & 2 != 0 {
            return None;
        }
        let mut target = self.target(form);
        if self.infinitive && form.finite() && form.flags == 0 {
            target = 1;
        }
        if target != 0 && target != form.tag {
            if key.is_ascii()
                && matches!(
                    key,
                    "is" | "am" | "are" | "be" | "was" | "were" | "have" | "has"
                )
            {
                return None;
            }
            if form.flags & 1 != 0 && !form.past() {
                return None;
            }
            return engine.related(key, |v| v.tag == target);
        }
        if form.flags != 0 {
            return None;
        }
        if form.noun()
            && self.case_mask != 0
            && form.cases & 1 != 0
            && form.cases & self.case_mask == 0
        {
            return engine.related(key, |v| {
                v.plural() == form.plural() && v.cases & self.case_mask != 0
            });
        }
        if form.adjective() && self.adjective != 0 && form.cases & 1 != 0 {
            let agrees = |v: Form| {
                v.cases & 1 != 0
                    && (v.tag == self.adjective
                        || (self.adjective != 28 && v.gender == self.adjective - 24))
            };
            if !agrees(form) {
                let prefix = key
                    .chars()
                    .take(key.chars().count().saturating_sub(2))
                    .collect::<String>();
                return engine
                    .related(key, agrees)
                    .filter(|v| v.starts_with(&prefix));
            }
        }
        None
    }
}
