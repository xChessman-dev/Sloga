use super::*;
use windows::Win32::System::SystemInformation::GetLocalTime;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Profile {
    #[default]
    General,
    Chat,
    Technical,
    Formal,
    Programming,
}

pub fn valid_app(s: &str) -> bool {
    s.len() <= 96
        && s.strip_suffix(".exe")
            .is_some_and(|stem| !stem.trim().is_empty())
        && s.chars()
            .all(|c| c.is_alphanumeric() || " ._()-+".contains(c))
        && s == s.to_ascii_lowercase()
        && s.trim() == s
}
pub fn blocked_app(s: &str) -> bool {
    !valid_app(s)
        || matches!(
            s,
            "sloga.exe"
                | "cmd.exe"
                | "powershell.exe"
                | "pwsh.exe"
                | "windowsterminal.exe"
                | "conhost.exe"
                | "mintty.exe"
                | "wezterm-gui.exe"
                | "wsl.exe"
                | "wt.exe"
                | "runas.exe"
                | "mstsc.exe"
                | "explorer.exe"
                | "credentialuibroker.exe"
                | "logonui.exe"
                | "consent.exe"
                | "searchhost.exe"
                | "steam.exe"
                | "steamwebhelper.exe"
                | "cs2.exe"
                | "dota2.exe"
                | "javaw.exe"
                | "gta5.exe"
        )
        || [
            "keepass",
            "1password",
            "bitwarden",
            "lastpass",
            "dashlane",
            "protonpass",
            "nordpass",
            "rustdesk",
            "anydesk",
            "teamviewer",
            "-win64-shipping",
            "valorant",
        ]
        .iter()
        .any(|name| s.contains(name))
}
fn word(s: &str) -> bool {
    (2..=24).contains(&s.chars().count())
        && (s.chars().all(|c| c.is_ascii_alphabetic())
            || s.to_lowercase().chars().all(|c| RU_LETTERS.contains(c)))
}
fn date() -> String {
    let now = unsafe { GetLocalTime() };
    format!("{:04}-{:02}-{:02}", now.wYear, now.wMonth, now.wDay)
}
fn bump(counts: &mut BTreeMap<String, u32>, label: &str, limit: usize) {
    if counts.len() >= limit
        && !counts.contains_key(label)
        && let Some(key) = counts
            .iter()
            .min_by_key(|(_, n)| *n)
            .map(|(k, _)| k.clone())
    {
        counts.remove(&key);
    }
    let n = counts.entry(label.into()).or_default();
    *n = n.saturating_add(1);
}

#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Memory {
    pub typed: u64,
    pub changes: u64,
    pub undone: u64,
    pub saved: u64,
    pub daily: BTreeMap<String, u32>,
    pub typos: BTreeMap<String, u32>,
    pub terms: BTreeMap<String, u32>,
    pub pairs: BTreeMap<String, u32>,
}
#[derive(Default, Debug)]
pub struct Activity {
    pub typed: usize,
    pub changed: bool,
    pub undone: bool,
    pub saved: usize,
    pub typos: Vec<String>,
    pub term: Option<String>,
    pub pair: Option<String>,
}
impl Memory {
    pub(super) fn preferred(&self, key: &str) -> Option<&str> {
        self.terms
            .get_key_value(key)
            .filter(|(_, n)| **n >= 3)
            .map(|(k, _)| k.as_str())
            .or_else(|| {
                self.terms
                    .iter()
                    .find(|(k, n)| **n >= 3 && k.to_lowercase() == key)
                    .map(|(k, _)| k.as_str())
            })
    }
    pub fn valid(&self) -> bool {
        self.daily.len() <= 31
            && self
                .daily
                .keys()
                .all(|s| s.len() == 10 && s.chars().all(|c| c.is_ascii_digit() || c == '-'))
            && self.typos.len() <= 128
            && self.terms.len() <= 512
            && self.pairs.len() <= 1024
            && self.typos.keys().chain(self.terms.keys()).all(|s| word(s))
            && self
                .pairs
                .keys()
                .all(|s| s.split_once(' ').is_some_and(|(a, b)| word(a) && word(b)))
    }
}
impl Settings {
    pub fn allows(&self, name: &str) -> bool {
        self.enabled
            && !blocked_app(name)
            && self.apps.get(name).copied().unwrap_or(self.other_apps)
    }
    pub fn profile(&self, name: &str) -> Profile {
        self.profiles.get(name).copied().unwrap_or_default()
    }
    pub fn for_program(mut self, name: &str) -> Self {
        match self.profile(name) {
            Profile::Technical => {
                self.fix_keywords &= self.code;
                self.code = true;
                for name in [
                    "GitHub",
                    "Sloga",
                    "Codex",
                    "WebView",
                    "OpenAI",
                    "ChatGPT",
                    "TypeScript",
                    "JavaScript",
                    "PowerShell",
                    "Docker",
                ] {
                    self.words
                        .entry(name.to_lowercase())
                        .or_insert_with(|| name.into());
                }
            }
            Profile::Programming => {
                self.fix_keywords &= self.code;
                self.code = true;
                self.capitals = false;
                self.spelling = false;
                self.punctuation = false;
                self.layout = false;
                self.suggestions = false;
                self.personalize = false;
                self.templates.clear();
                self.words.clear();
            }
            Profile::Formal => {
                self.level = Level::Smart;
                self.formal_terms();
            }
            Profile::Chat => {
                for s in [
                    "щас",
                    "крч",
                    "спс",
                    "че",
                    "чё",
                    "пж",
                    "плиз",
                    "хз",
                    "лол",
                    "го",
                    "ок",
                    "сорян",
                    "изи",
                    "жиза",
                    "имба",
                    "кек",
                    "нзч",
                    "кста",
                    "бро",
                ] {
                    self.words.entry(s.into()).or_default();
                }
            }
            Profile::General => {}
        }
        self
    }
    fn formal_terms(&mut self) {
        for (a, b) in [
            ("щас", "сейчас"),
            ("че", "что"),
            ("чё", "что"),
            ("спс", "спасибо"),
            ("пж", "пожалуйста"),
            ("плиз", "пожалуйста"),
            ("прога", "программа"),
            ("прогу", "программу"),
            ("инет", "интернет"),
        ] {
            self.words.entry(a.into()).or_insert_with(|| b.into());
        }
    }
    pub fn record(&mut self, a: Activity) {
        let m = &mut self.memory;
        if self.statistics {
            m.typed = m.typed.saturating_add(a.typed as u64);
            m.saved = m.saved.saturating_add(a.saved as u64);
            m.changes = m.changes.saturating_add(a.changed as u64);
            m.undone = m.undone.saturating_add(a.undone as u64);
            if a.changed {
                bump(&mut m.daily, &date(), 32);
                while m.daily.len() > 31 {
                    m.daily.pop_first();
                }
            }
        }
        if self.personalize {
            for s in a.typos {
                if word(&s) {
                    bump(&mut m.typos, &s, 128);
                }
            }
            if let Some(s) = a.term.filter(|s| word(s)) {
                bump(&mut m.terms, &s, 512);
            }
            if let Some(s) = a
                .pair
                .filter(|s| s.split_once(' ').is_some_and(|(a, b)| word(a) && word(b)))
            {
                bump(&mut m.pairs, &s, 1024);
            }
        }
    }
    pub fn expand(&self, text: &str) -> Option<String> {
        let body = text.trim_end_matches([' ', '\u{a0}']);
        if body == text || protected_line(body) {
            return None;
        }
        let token = body.split_whitespace().next_back()?;
        if !token.starts_with(';') {
            return None;
        }
        let template = self.templates.get(&token.to_lowercase())?;
        let today = unsafe { GetLocalTime() };
        let value = template.replace(
            "{дата}",
            &format!("{:02}.{:02}.{}", today.wDay, today.wMonth, today.wYear),
        );
        Some(format!(
            "{}{}{}",
            &body[..body.len() - token.len()],
            value,
            &text[body.len()..]
        ))
    }
}

impl Engine {
    // At most the last completed word and its neighbour. Never keep a draft.
    pub fn observe(&self, text: &str, activity: &mut Activity) {
        if protected_line(text) || text.contains(['@', '/', '\\']) {
            return;
        }
        let mut parts = text.split_whitespace().rev();
        let Some(last) = parts.next() else { return };
        let token = last.trim_end_matches(['.', ',', '?', '!']);
        if !word(token) {
            return;
        }
        let key = token.to_lowercase();
        if !self.rank.contains_key(key.as_str())
            && !self.names.contains_key(&key)
            && explicit(&key).is_none()
        {
            activity.term = Some(
                if token.chars().skip(1).any(char::is_uppercase)
                    || token != key && parts.clone().next().is_some()
                {
                    token.to_owned()
                } else {
                    key.clone()
                },
            );
        }
        if let Some(prev) = parts.next().filter(|s| word(s)) {
            activity.pair = Some(format!("{} {}", prev.to_lowercase(), key));
        }
    }
    pub fn suggest(&self, text: &str, cfg: &Settings) -> Option<String> {
        if !cfg.enabled
            || !cfg.suggestions
            || protected_line(text)
            || text.contains(['@', '/', '\\', ';'])
        {
            return None;
        }
        let mut parts = text.split_whitespace().rev();
        let token = if text.ends_with(' ') {
            ""
        } else {
            parts.next()?
        };
        let prev = parts
            .next()
            .unwrap_or_default()
            .trim_end_matches(',')
            .to_lowercase();
        let key = token.to_lowercase();
        if !token.is_empty() && (!word(token) || token.chars().all(char::is_uppercase)) {
            return None;
        }
        let tail = |s: &str| {
            s.to_lowercase()
                .strip_prefix(&key)
                .filter(|s| s.chars().count() >= 2)
                .map(str::to_string)
        };
        if cfg.personalize {
            if let Some(s) = cfg
                .memory
                .pairs
                .iter()
                .filter_map(|(k, n)| {
                    let (p, v) = k.split_once(' ')?;
                    (*n >= 2 && p == prev).then_some((*n, tail(v)?))
                })
                .max()
                .map(|(_, s)| s)
            {
                return Some(s);
            }
            if let Some((_, s)) = cfg
                .memory
                .terms
                .iter()
                .filter_map(|(k, n)| {
                    (*n >= 3).then_some((
                        *n,
                        k.strip_prefix(token)
                            .filter(|s| !token.is_empty() && s.len() >= 2)?
                            .to_string(),
                    ))
                })
                .max()
            {
                return Some(s);
            }
        }
        if token.is_empty() {
            return None;
        }
        for (left, right) in [
            ("сегодня", "встретимся вечером"),
            ("давай", "созвонимся"),
            ("добрый", "вечер"),
            ("большое", "спасибо"),
            ("спасибо", "большое"),
            ("как", "дела?"),
            ("хорошего", "дня"),
            ("see", "you tomorrow"),
            ("thank", "you very much"),
            ("good", "morning"),
        ] {
            if prev == left
                && let Some(s) = tail(right)
            {
                return Some(s);
            }
        }
        if key.chars().count() < 4 || self.rank.contains_key(key.as_str()) {
            return None;
        }
        cfg.words
            .keys()
            .map(String::as_str)
            .chain(
                self.words
                    .iter()
                    .take(20000)
                    .chain(self.words.iter().skip(280000).take(10000))
                    .copied(),
            )
            .find_map(tail)
    }
}

#[derive(Clone, Copy, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Transform {
    Correct,
    Punctuation,
    Layout,
    Polish,
    Formal,
    Case,
}
impl Engine {
    pub fn transform(&self, text: &str, cfg: &Settings, mode: Transform) -> String {
        let mut options = cfg.clone();
        options.layout = false;
        match mode {
            Transform::Layout => {
                return text
                    .chars()
                    .map(|c| {
                        let lower = c.to_ascii_lowercase().to_lowercase().next().unwrap_or(c);
                        let mut out = if lower.is_ascii() {
                            EN.chars()
                                .position(|k| k == lower)
                                .and_then(|i| RU.chars().nth(i))
                        } else {
                            RU.chars()
                                .position(|k| k == lower)
                                .and_then(|i| EN.chars().nth(i))
                        }
                        .unwrap_or(c);
                        if c.is_uppercase() {
                            out = out.to_uppercase().next().unwrap_or(out);
                        }
                        out
                    })
                    .collect();
            }
            Transform::Case => return upper_first(&text.to_lowercase()),
            Transform::Punctuation => {
                options.punctuation = true;
                options.spelling = false;
                options.capitals = false;
                options.words.clear();
                options.personalize = false;
                options.fix_keywords = false;
            }
            Transform::Correct => {
                options.spelling = true;
                options.punctuation = true;
                options.capitals = true;
            }
            Transform::Polish | Transform::Formal => {
                options.spelling = true;
                options.punctuation = true;
                options.capitals = true;
                options.level = Level::Maximum;
                if mode == Transform::Formal {
                    options.formal_terms();
                    for (a, b) in [
                        ("привет", "Здравствуйте"),
                        ("скинь", "пришлите"),
                        ("пришли", "пришлите"),
                        ("можешь", "можете"),
                        ("тебе", "вам"),
                        ("твой", "ваш"),
                        ("тебя", "вас"),
                    ] {
                        options.words.insert(a.into(), b.into());
                    }
                }
            }
        }
        let result = self.correct(text, &options, Mode::Full, true).text;
        if mode == Transform::Formal {
            upper_first(&result)
        } else {
            result
        }
    }
}
