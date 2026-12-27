//! Recognize a closed set of Russian compounds before punctuation is inferred.
//! A join is one checked separator, not a general permission to delete words.
use super::{Engine, Settings, upper_first};

type Item = (String, String, bool);

fn indefinite(left: &str) -> bool {
    matches!(
        left,
        "кто"
            | "кого"
            | "кому"
            | "кем"
            | "ком"
            | "что"
            | "чего"
            | "чему"
            | "чем"
            | "чём"
            | "какой"
            | "какая"
            | "какое"
            | "какие"
            | "какого"
            | "какую"
            | "каких"
            | "какому"
            | "какими"
            | "каким"
            | "каком"
            | "чей"
            | "чья"
            | "чьё"
            | "чьи"
            | "чьего"
            | "чью"
            | "который"
            | "которая"
            | "которое"
            | "которые"
            | "которого"
            | "которых"
            | "как"
            | "где"
            | "когда"
            | "сколько"
            | "скольких"
            | "куда"
            | "откуда"
            | "почему"
            | "зачем"
            | "отчего"
    )
}
fn allowed(left: &str, right: &str) -> bool {
    match (left, right) {
        (_, "то" | "нибудь" | "либо") => indefinite(left),
        ("кое", _) => indefinite(right),
        ("из", "за" | "под")
        | ("все" | "всё", "таки")
        | ("во", "первых" | "вторых")
        | ("в", "третьих" | "четвёртых" | "четвертых" | "пятых")
        | (
            "по",
            "русски"
            | "английски"
            | "немецки"
            | "французски"
            | "испански"
            | "китайски"
            | "человечески"
            | "дружески"
            | "разному",
        )
        | ("чуть", "чуть")
        | ("еле", "еле")
        | ("давным", "давно") => true,
        (_, "ка") => matches!(
            left,
            "ну" | "дай"
                | "дайте"
                | "давай"
                | "давайте"
                | "погоди"
                | "подожди"
                | "постой"
                | "скажи"
                | "покажи"
                | "смотри"
                | "посмотри"
                | "глянь"
                | "проверь"
                | "сделай"
                | "повтори"
                | "попробуйте"
                | "попробуй"
                | "слушай"
                | "ответь"
                | "расскажи"
                | "иди"
                | "идём"
                | "пойдём"
                | "пойдем"
        ),
        _ => false,
    }
}

pub(super) fn fused(key: &str) -> Option<String> {
    if let Some((a, b)) = key.split_once('-') {
        return allowed(a, b).then(|| key.into());
    }
    for ending in ["нибудь", "либо", "то"] {
        if let Some(base) = key.strip_suffix(ending)
            && indefinite(base)
        {
            return Some(format!("{base}-{ending}"));
        }
    }
    if let Some(base) = key.strip_prefix("кое")
        && indefinite(base)
    {
        return Some(format!("кое-{base}"));
    }
    Some(
        match key {
            "нука" => "ну-ка",
            "изза" => "из-за",
            "изпод" => "из-под",
            "всётаки" => "всё-таки",
            "всетаки" => "все-таки",
            "порусски" => "по-русски",
            "поанглийски" => "по-английски",
            "вопервых" => "во-первых",
            "вовторых" => "во-вторых",
            _ => return None,
        }
        .into(),
    )
}

impl Engine {
    fn demonstrative(&self, items: &[Item], index: usize) -> bool {
        let at = |offset| {
            items
                .get(index + offset)
                .map(|t: &Item| t.1.as_str())
                .unwrap_or_default()
        };
        let next = at(2);
        // «Я знаю что-то важное» vs «Я знаю, что то решение верное».
        if matches!(next, "же" | "самое" | "самое-то") {
            return true;
        }
        let noun = |s: &str| {
            let f = self.form(s);
            f.noun() && f.gender == 3 && !f.plural()
        };
        if at(0) == "что" && (noun(next) || self.form(next).adjective() && noun(at(3))) {
            return true;
        }
        let prev = index
            .checked_sub(1)
            .map(|i| items[i].1.as_str())
            .unwrap_or_default();
        if matches!(prev, "так" | "потому" | "то" | "только") && at(0) == "что"
        {
            return true;
        }
        if matches!(
            prev,
            "думаю" | "говорит" | "сказал" | "говорят" | "уверен" | "считаю" | "если"
        ) && next.is_empty()
            && at(0) == "что"
        {
            return true;
        }
        // «Кто сделал, то ...» and other explicit punctuation are handled
        // by the separator check; respect an existing comma before «что то».
        at(0) == "что"
            && index > 0
            && items[index - 1].0.trim_end().ends_with(',')
            && next.is_empty()
    }

    pub(super) fn join_compounds(
        &self,
        items: &mut Vec<Item>,
        cfg: &Settings,
        sentence_start: bool,
    ) -> usize {
        if !cfg.spelling || items.len() < 2 {
            return 0;
        }
        let mut joins = 0;
        let mut first = sentence_start;
        let mut i = 0;
        while i + 1 < items.len() {
            let (left, a, _) = &items[i];
            let (right, b, ending) = &items[i + 1];
            let stem = left.trim_end();
            if !allowed(a, b)
                || cfg.words.contains_key(a)
                || cfg.words.contains_key(b)
                || !matches!(&left[stem.len()..], " " | "\u{a0}")
                || !stem.ends_with(char::is_alphabetic)
                || !right.starts_with(char::is_alphabetic)
                || right.starts_with(char::is_uppercase) && !stem.chars().all(char::is_uppercase)
                || b == "то" && self.demonstrative(items, i)
            {
                if !a.is_empty() {
                    first = items[i].2;
                }
                i += 1;
                continue;
            }
            let mut joined = format!("{stem}-{right}");
            if first
                && cfg.capitals
                && let Some(start) = joined.find(char::is_alphabetic)
            {
                joined.replace_range(start.., &upper_first(&joined[start..]));
            }
            let end = *ending;
            items[i] = (joined, format!("{a}-{b}"), end);
            items.remove(i + 1);
            joins += 1;
            first = end;
            i += 1;
        }
        joins
    }
}
