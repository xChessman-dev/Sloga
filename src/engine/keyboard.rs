//! Case and layout decisions for text. The Windows adapter alone changes the keyboard.
use super::{
    Correction, EN, Engine, Mode, RU, RU_LETTERS, Settings, coding, protected_line, upper_first,
};

pub(super) struct LayoutWord {
    pub bytes: usize,
    pub mapped: String,
    pub lang: u16,
    anchor: bool,
    plausible: bool,
    stop: bool,
}

impl Engine {
    fn layout_candidate(&self, chunk: &str, cfg: &Settings) -> Option<LayoutWord> {
        let front = chunk.trim_start_matches(['«', '"', '“', '(', '—', '‘']);
        let core =
            front.trim_end_matches(|c: char| c.is_whitespace() || ".,!?…;:»”\")".contains(c));
        if core.is_empty()
            || core.len() > 64
            || acronym(core)
            || (core.chars().skip(1).any(char::is_uppercase) && !upper(core))
        {
            return None;
        }
        let key = core.to_lowercase();
        if self.names.contains_key(&key)
            || cfg.words.contains_key(&key)
            || matches!(
                key.as_str(),
                "i" | "a"
                    | "ok"
                    | "lol"
                    | "idk"
                    | "brb"
                    | "thx"
                    | "тг"
                    | "хз"
                    | "крч"
                    | "щас"
                    | "спс"
            )
        {
            return None;
        }
        let source = self.rank.get(key.as_str()).copied();
        if core.chars().count() > 1 && source.is_some_and(|rank| rank < 1000) {
            return None;
        }
        if cfg.personalize && cfg.memory.preferred(&key).is_some() {
            return None;
        }
        let (bytes, mapped, lang, anchor) = if let Some((bytes, mapped)) =
            self.punctuated_layout(front)
        {
            (bytes, mapped, 0x419, true)
        } else {
            if !plain_word(core) {
                return None;
            }
            let (mapped, lang) = Self::map_layout(&key)?;
            let target = self
                .rank
                .get(mapped.as_str())
                .copied()
                .unwrap_or(usize::MAX);
            let name = self.names.contains_key(&mapped);
            let len = core.chars().count();
            let anchor = source.is_none() && (name || target <= Self::layout_limit(len));
            if !anchor {
                // Short tokens can be genuine words on either keyboard. They
                // need support from their neighbours and a common destination.
                let short_key = len <= 2
                    && matches!(
                        mapped.as_str(),
                        "я" | "а"
                            | "и"
                            | "с"
                            | "к"
                            | "в"
                            | "у"
                            | "о"
                            | "ты"
                            | "мы"
                            | "он"
                            | "же"
                            | "на"
                            | "не"
                            | "за"
                            | "по"
                            | "да"
                            | "бы"
                            | "то"
                            | "от"
                            | "до"
                            | "но"
                            | "ну"
                            | "из"
                            | "во"
                            | "ее"
                            | "её"
                            | "вы"
                            | "ли"
                            | "ка"
                            | "i"
                            | "a"
                            | "hi"
                            | "am"
                            | "is"
                            | "it"
                            | "to"
                            | "on"
                            | "do"
                            | "we"
                            | "or"
                            | "my"
                            | "be"
                            | "in"
                            | "at"
                            | "as"
                            | "me"
                            | "no"
                            | "of"
                            | "he"
                            | "an"
                            | "by"
                            | "so"
                            | "if"
                            | "go"
                            | "up"
                            | "us"
                            | "ok"
                    );
                if len <= 2 && !short_key
                    || len >= 3 && !name && target > if source.is_some() { 1200 } else { 120_000 }
                {
                    return None;
                }
                if let Some(rank) = source
                    && rank < target.saturating_mul(8)
                {
                    return None;
                }
            }
            (core.len(), mapped, lang, anchor)
        };
        let plausible = core.chars().count() >= 2
            && self
                .rank
                .get(mapped.as_str())
                .is_some_and(|&rank| rank <= 300)
            && source.is_none_or(|r| r > 5000);
        Some(LayoutWord {
            bytes,
            mapped,
            lang,
            anchor,
            plausible,
            stop: front[bytes..].contains(['.', '!', '?', '…', ';', ':']),
        })
    }

    // Only form runs with a single target language. Real words, names, code
    // and personal exclusions split the run. Whitespace is never rewritten.
    pub(super) fn layout_groups(&self, chunks: &[&str], cfg: &Settings) -> Vec<Option<LayoutWord>> {
        if !cfg.layout || chunks.len() < 2 {
            return Vec::new();
        }
        let mut words: Vec<Option<LayoutWord>> =
            std::iter::repeat_with(|| None).take(chunks.len()).collect();
        let mut run: Vec<(usize, LayoutWord)> = Vec::new();
        let finish = |run: &mut Vec<(usize, LayoutWord)>, words: &mut [Option<LayoutWord>]| {
            let strong = run.iter().any(|(_, w)| w.anchor);
            let likely = run.iter().filter(|(_, w)| w.plausible).count();
            if run.len() >= 2 && (strong || likely >= 2) {
                for (idx, word) in run.drain(..) {
                    words[idx] = Some(word);
                }
            } else {
                run.clear();
            }
        };
        for (i, &chunk) in chunks.iter().enumerate() {
            if chunk.trim().is_empty() && !chunk.contains('\t') {
                continue;
            }
            if let Some(word) = self.layout_candidate(chunk, cfg) {
                if run.last().is_some_and(|(_, last)| last.lang != word.lang) {
                    finish(&mut run, &mut words);
                }
                let stop = word.stop;
                run.push((i, word));
                if stop {
                    finish(&mut run, &mut words);
                }
            } else {
                finish(&mut run, &mut words);
            }
        }
        finish(&mut run, &mut words);
        words
    }

    pub(super) fn layout_not_code(&self, text: &str, cfg: &Settings) -> bool {
        if !cfg.layout
            || !text.contains(['[', ']', ';', '\x60'])
            || text.contains('[') && text.contains(']')
            || text.matches('\x60').count() > 1
        {
            return false;
        }
        let token = text.trim();
        if token.starts_with([';', '[', '\x60']) && self.punctuated_layout(token).is_some() {
            return true;
        }
        let chunks: Vec<_> = text.split_whitespace().collect();
        let group = self.layout_groups(&chunks, cfg);
        !group.is_empty() && group.iter().all(Option::is_some)
    }
}

fn acronym(raw: &str) -> bool {
    matches!(
        raw,
        "РФ" | "РБ"
            | "СНГ"
            | "ЕС"
            | "США"
            | "СССР"
            | "ООО"
            | "ОАО"
            | "АО"
            | "ИП"
            | "МГУ"
            | "МВД"
            | "ГОСТ"
            | "ЕГЭ"
            | "ГИБДД"
            | "ИНН"
            | "СНИЛС"
            | "МФЦ"
            | "ФНС"
            | "ЖКХ"
            | "СМИ"
            | "МЧС"
            | "МФТИ"
            | "РЖД"
            | "НАТО"
            | "ООН"
            | "ВУЗ"
            | "РАН"
            | "НДС"
            | "ФЗ"
            | "ТЗ"
            | "БД"
            | "ОС"
            | "ИТ"
            | "ИИ"
            | "ВК"
            | "ТГ"
            | "ПК"
            | "ПЗУ"
            | "ОЗУ"
            | "ДС"
            | "АД"
            | "ЧП"
            | "QA"
            | "AI"
            | "UI"
            | "UX"
            | "HR"
            | "US"
            | "UK"
            | "EU"
            | "USA"
            | "CEO"
            | "ID"
            | "PC"
            | "OK"
            | "API"
            | "CPU"
            | "GPU"
            | "USB"
            | "RAM"
            | "SSD"
            | "HDD"
            | "BIOS"
            | "DNS"
            | "IP"
            | "TCP"
            | "HTTP"
            | "HTTPS"
            | "SSH"
            | "VPN"
            | "URL"
            | "URI"
            | "UUID"
            | "JWT"
            | "REST"
            | "CRUD"
            | "SDK"
            | "CLI"
            | "IDE"
            | "SQL"
            | "PHP"
            | "HTML"
            | "CSS"
            | "JS"
            | "TS"
            | "XML"
            | "JSON"
            | "YAML"
            | "PDF"
            | "PNG"
            | "JPG"
            | "SVG"
            | "DLL"
            | "EXE"
            | "CRM"
            | "ООП"
            | "FAQ"
            | "UTC"
            | "GMT"
            | "SMS"
            | "QR"
            | "GPT"
            | "LLM"
    )
}
fn upper(s: &str) -> bool {
    !s.is_empty() && s.chars().all(char::is_uppercase)
}
fn reversed(s: &str) -> bool {
    s.chars().count() >= 5
        && s.starts_with(char::is_lowercase)
        && s.chars().skip(1).all(char::is_uppercase)
}
fn plain_word(s: &str) -> bool {
    !s.is_empty()
        && (s.chars().all(|c| c.is_ascii_alphabetic())
            || s.to_lowercase().chars().all(|c| RU_LETTERS.contains(c)))
}

impl Engine {
    // Only the contiguous run typed with Caps Lock can be normalized. Neither
    // old text in the same field nor clipboard data is evidence of a stuck key.
    fn normalize_caps(
        &self,
        text: &str,
        cfg: &Settings,
        typed: usize,
        start: bool,
    ) -> Option<String> {
        if !cfg.smart_caps || typed == 0 || !cfg.enabled {
            return None;
        }
        let line = text.rsplit('\n').next()?;
        if protected_line(line)
            || line.contains(['@', '/', '!', '*', ';', '+', '#'])
            || line.trim_end().ends_with(':')
            || coding::starts_code(line) && !line.starts_with("I ")
        {
            return None;
        }
        let end = text.trim_end();
        let lower_bound = text
            .char_indices()
            .rev()
            .nth(typed - 1)
            .map_or(0, |(i, _)| i);
        let mut begin = end.len();
        let mut ordinary = 0;
        let mut long = 0;
        let mut letters = 0;
        let mut inverted = false;
        let mut phrase = false;
        let mut scan = end;
        while !scan.is_empty() {
            let at = scan
                .rfind(char::is_whitespace)
                .map_or(0, |i| i + scan[i..].chars().next().unwrap().len_utf8());
            if at < lower_bound || at < text.len() - line.len() {
                break;
            }
            let token = &scan[at..];
            if begin != end.len() && token.ends_with(['.', '?', '…']) {
                break;
            }
            let raw = token.trim_matches(|c| ".,?…:«»“”\"()".contains(c));
            if !plain_word(raw) || !(upper(raw) || reversed(raw)) {
                break;
            }
            let key = raw.to_lowercase();
            let known = self.rank.contains_key(key.as_str()) || self.names.contains_key(&key);
            if !acronym(raw) && !cfg.words.contains_key(&key) && known {
                let n = raw.chars().count();
                ordinary += 1;
                letters += n;
                long += usize::from(n >= 3);
                let form = self.form(&key);
                phrase |= form.finite()
                    || form.past()
                    || matches!(
                        key.as_str(),
                        "я" | "мы"
                            | "он"
                            | "она"
                            | "они"
                            | "ты"
                            | "вы"
                            | "мне"
                            | "тебе"
                            | "уже"
                            | "в"
                            | "с"
                            | "как"
                            | "что"
                            | "это"
                            | "когда"
                            | "почему"
                            | "сегодня"
                            | "сейчас"
                            | "случайно"
                            | "привет"
                            | "нужно"
                            | "хочу"
                            | "i"
                            | "my"
                            | "we"
                            | "you"
                            | "he"
                            | "she"
                            | "they"
                            | "this"
                            | "that"
                            | "the"
                            | "is"
                            | "am"
                            | "are"
                            | "was"
                            | "have"
                            | "with"
                            | "how"
                            | "hello"
                            | "please"
                            | "can"
                            | "to"
                            | "for"
                    );
                inverted |= reversed(raw);
            }
            begin = at;
            if reversed(raw) {
                break;
            }
            scan = scan[..at].trim_end();
        }
        if !(inverted || (phrase && ordinary >= 3 && long >= 2 && letters >= 10)) {
            return None;
        }
        let prefix = &text[..begin];
        let first = if prefix
            .rsplit('\n')
            .next()
            .is_none_or(|s| s.trim().is_empty())
        {
            start || prefix.contains('\n')
        } else {
            prefix.trim_end().ends_with(['.', '!', '?', '…'])
        };
        let tail = self.case_words(&text[begin..], cfg, first, true);
        (tail != text[begin..]).then(|| format!("{prefix}{tail}"))
    }

    // On a standard RU keyboard, several letters share punctuation keys
    // with US English. Keep a trailing mark unless the dictionary needs it.
    pub(super) fn punctuated_layout(&self, token: &str) -> Option<(usize, String)> {
        let body = token.trim_end_matches(|c: char| c.is_whitespace() || "!?…:»”\")".contains(c));
        if !(3..=24).contains(&body.len())
            || !body.is_ascii()
            || !body.contains([',', '.', ';', '\'', '[', ']', '\x60'])
            || body.contains('[') && body.contains(']')
            || body.chars().filter(char::is_ascii_alphabetic).count() < 2
            || body
                .chars()
                .any(|c| !c.is_ascii_alphabetic() && !",.;'[]\x60".contains(c))
        {
            return None;
        }
        let base = body.trim_end_matches([',', '.', ';']);
        let key = base.to_ascii_lowercase();
        if self.rank.contains_key(key.as_str())
            || self.names.contains_key(&key)
            || key.rsplit_once('\'').is_some_and(|(_, ending)| {
                matches!(ending, "t" | "m" | "ll" | "re" | "ve" | "d" | "s")
            })
            || acronym(base)
            || [
                ".com", ".net", ".org", ".ru", ".io", ".dev", ".exe", ".rs", ".js",
            ]
            .iter()
            .any(|suffix| key.ends_with(suffix))
        {
            return None;
        }
        if base.chars().all(|c| c.is_ascii_alphabetic()) && self.layout(&key).is_some() {
            return None;
        }
        for candidate in [base, body] {
            if let Some((mapped, 0x419)) = self.layout(&candidate.to_ascii_lowercase()) {
                return Some((candidate.len(), mapped));
            }
        }
        None
    }

    fn case_words(&self, text: &str, cfg: &Settings, mut first: bool, automatic: bool) -> String {
        let mut out = String::with_capacity(text.len());
        for part in text.split_inclusive(char::is_whitespace) {
            let raw =
                part.trim_matches(|c: char| c.is_whitespace() || ".,!?…:;«»“”\"()".contains(c));
            if !raw.is_empty() {
                let key = raw.to_lowercase();
                let abbreviation = acronym(raw)
                    || (raw == "IT" && !text.is_ascii())
                    || (raw == "ПО"
                        && matches!(
                            out.split_whitespace().next_back(),
                            Some(
                                "обновить"
                                    | "обновил"
                                    | "установить"
                                    | "разработка"
                                    | "разработку"
                                    | "лицензия"
                            )
                        ));
                let mut value = if !plain_word(raw)
                    || abbreviation
                    || cfg.words.contains_key(&key)
                    || (automatic && !upper(raw) && !reversed(raw))
                {
                    raw.to_owned()
                } else if let Some(name) = self.names.get(&key) {
                    name.to_string()
                } else if key == "i" || first && (cfg.capitals || !automatic) {
                    upper_first(&key)
                } else {
                    key
                };
                if automatic
                    && raw.chars().count() <= 5
                    && !self.rank.contains_key(raw.to_lowercase().as_str())
                    && !self.names.contains_key(&raw.to_lowercase())
                {
                    value = raw.into();
                }
                out.push_str(&part.replacen(raw, &value, 1));
                first = false;
            } else {
                out.push_str(part);
            }
            if part.ends_with('\n') || part.trim_end().ends_with(['.', '!', '?', '…']) {
                first = true;
            }
        }
        out
    }
    pub(super) fn sentence_case(&self, text: &str, cfg: &Settings) -> String {
        self.case_words(text, cfg, true, false)
    }

    pub fn correct_input(
        &self,
        input: &str,
        cfg: &Settings,
        mode: Mode,
        start: bool,
        caps_span: usize,
    ) -> Correction {
        let Some(fixed) = self.normalize_caps(input, cfg, caps_span, start) else {
            return self.correct(input, cfg, mode, start);
        };
        let mut change = self.correct(&fixed, cfg, mode, start);
        change.caps_fixed = change.text != input;
        change
    }

    pub(super) fn convert_selection(&self, text: &str) -> String {
        // Determine the direction from the letters in each token. A final
        // comma or period is usually punctuation, not a Russian б or ю.
        let mut out = String::new();
        for part in text.split_inclusive(char::is_whitespace) {
            let latin = part.chars().any(|c| c.is_ascii_alphabetic());
            let cyrillic = part.to_lowercase().chars().any(|c| RU_LETTERS.contains(c));
            if latin == cyrillic || part.contains(['@', '\\', '_']) || part.contains("://") {
                out.push_str(part);
                continue;
            }
            let (src, dst) = if latin { (EN, RU) } else { (RU, EN) };
            let body = part.trim_end();
            let last = body.trim_end_matches(['.', ',', ';', '!', '?', ':', '…']);
            let core = if latin
                && self.layout(&body.to_lowercase()).is_some()
                && self.layout(&last.to_lowercase()).is_none()
            {
                body
            } else {
                last
            };
            for c in core.chars() {
                let lower = c.to_lowercase().next().unwrap_or(c);
                let mapped = src
                    .chars()
                    .position(|k| k == lower)
                    .and_then(|i| dst.chars().nth(i))
                    .unwrap_or(c);
                if c.is_uppercase() {
                    out.extend(mapped.to_uppercase());
                } else {
                    out.push(mapped);
                }
            }
            out.push_str(&part[core.len()..]);
        }
        out
    }
}
