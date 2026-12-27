//! Punctuation for conversational clauses. Work on tokens, not byte offsets,
//! so double spaces and the user's original punctuation survive corrections.
use super::Engine;

type Item = (String, String, bool);

fn comma_after(raw: &mut String) {
    if raw.trim_end().ends_with(char::is_alphabetic) {
        raw.insert(raw.trim_end().len(), ',');
    }
}

fn filler(s: &str) -> bool {
    matches!(
        s,
        "бля" | "блин" | "чёрт" | "черт" | "эх" | "ой" | "крч" | "короче"
    )
}

pub(super) fn rhetorical(verb: &str) -> bool {
    matches!(
        verb,
        "думал"
            | "думала"
            | "думали"
            | "думаешь"
            | "думаете"
            | "хотел"
            | "хотела"
            | "хотели"
            | "ожидал"
            | "ожидала"
            | "ожидали"
    )
}

impl Engine {
    pub(super) fn conversational_commas(&self, items: &mut [Item]) {
        let mut start = 0;
        for i in 0..items.len() {
            if !items[i].2 && i + 1 < items.len() {
                continue;
            }
            let sentence = &mut items[start..=i];
            start = i + 1;
            let ids: Vec<_> = sentence
                .iter()
                .enumerate()
                .filter(|(_, t)| !t.1.is_empty())
                .map(|(i, _)| i)
                .collect();
            let words: Vec<_> = ids.iter().map(|&i| sentence[i].1.clone()).collect();
            let get = |j: usize| words.get(j).map_or("", String::as_str);
            for (p, &id) in ids.iter().enumerate() {
                let prev = if p == 0 { "" } else { get(p - 1) };
                let cur = get(p);
                let next = get(p + 1);
                if next.is_empty() {
                    continue;
                }
                let intro = filler(cur)
                    && (p == 0
                        || p <= 2 && matches!(prev, "да" | "ну" | "ой" | "эх" | "а" | "но" | "и"))
                    && !matches!(next, "чем" | "всех" | "него" | "неё" | "меня" | "тебя");
                let uncertain = cur == "хз"
                    && matches!(
                        next,
                        "что"
                            | "че"
                            | "чё"
                            | "кто"
                            | "где"
                            | "когда"
                            | "почему"
                            | "зачем"
                            | "сколько"
                            | "как"
                            | "куда"
                            | "откуда"
                            | "чем"
                            | "какой"
                    );
                if intro || uncertain || (cur == "ну" && filler(next)) {
                    comma_after(&mut sentence[id].0);
                }
                // Distinguish an aside from a location such as «с другой стороны дома».
                if cur == "с"
                    && matches!(next, "одной" | "другой")
                    && get(p + 2) == "стороны"
                    && !get(p + 3).is_empty()
                    && matches!(prev, "" | "но" | "а" | "и" | "однако")
                    && !sentence[ids[p + 1]].0.trim_end().ends_with(',')
                {
                    let following = self.form(get(p + 3));
                    if !(following.noun() && following.cases & 2 != 0) {
                        if p > 0 {
                            comma_after(&mut sentence[ids[p - 1]].0);
                        }
                        comma_after(&mut sentence[ids[p + 2]].0);
                    }
                }
                // In «ты что думал, ...?» the next clause has its own predicate.
                if matches!(cur, "ты" | "вы")
                    && next == "что"
                    && rhetorical(get(p + 2))
                    && (p == 0 || p == 1 && matches!(prev, "а" | "ну" | "и"))
                    && words.iter().skip(p + 3).take(7).any(|s| {
                        let f = self.form(s);
                        f.finite() || f.past()
                    })
                {
                    let raw = &mut sentence[id].0;
                    if let Some(head) = raw.trim_end().strip_suffix(',') {
                        raw.remove(head.len());
                    }
                    comma_after(&mut sentence[ids[p + 2]].0);
                }
            }
        }
    }
}
