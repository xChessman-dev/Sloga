mod agreement;
mod coding;
mod conversation;
mod hyphens;
mod keyboard;
mod model;
mod personal;
pub use personal::{Activity, Memory, Profile, Transform, valid_app};
mod recovery;
mod spacing;
use agreement::Expectation;
pub use coding::{CATALOG, Language};
use model::Context;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Careful,
    #[default]
    Smart,
    Maximum,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Light,
    Dark,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub enabled: bool,
    pub spelling: bool,
    pub level: Level,
    pub theme: Theme,
    pub punctuation: bool,
    pub capitals: bool,
    pub layout: bool,
    pub switch_layout: bool,
    pub smart_caps: bool,
    pub code: bool,
    pub fix_keywords: bool,
    pub languages: BTreeSet<Language>,
    pub stacks: BTreeMap<String, BTreeSet<Language>>,
    pub learn: bool,
    pub motion: bool,
    pub speed: crate::timing::Speed,
    pub delay: u64,
    pub telegram_delay: u64,
    pub apps: BTreeMap<String, bool>,
    pub words: BTreeMap<String, String>,
    pub other_apps: bool,
    pub profiles: BTreeMap<String, Profile>,
    pub templates: BTreeMap<String, String>,
    pub suggestions: bool,
    pub personalize: bool,
    pub statistics: bool,
    pub memory: Memory,
    pub local_model: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: true,
            spelling: true,
            level: Level::Smart,
            theme: Theme::Light,
            punctuation: true,
            capitals: true,
            layout: true,
            switch_layout: true,
            smart_caps: true,
            code: true,
            fix_keywords: true,
            languages: coding::default_stack(),
            stacks: BTreeMap::new(),
            learn: true,
            motion: true,
            speed: crate::timing::Speed::Adaptive,
            delay: 850,
            telegram_delay: 350,
            apps: [
                "codex.exe",
                "chatgpt.exe",
                "vk.exe",
                "discord.exe",
                "whatsapp.exe",
                "slack.exe",
                "ms-teams.exe",
                "outlook.exe",
                "code.exe",
                "cursor.exe",
                "vivaldi.exe",
                "librewolf.exe",
                "thunderbird.exe",
                "telegram.exe",
                "chrome.exe",
                "msedge.exe",
                "firefox.exe",
                "browser.exe",
                "brave.exe",
                "opera.exe",
                "winword.exe",
                "notepad.exe",
            ]
            .into_iter()
            .map(|name| (name.into(), true))
            .collect(),
            words: BTreeMap::new(),
            other_apps: true,
            profiles: BTreeMap::from([
                ("telegram.exe".into(), Profile::Chat),
                ("vk.exe".into(), Profile::Chat),
                ("codex.exe".into(), Profile::Technical),
                ("winword.exe".into(), Profile::Formal),
                ("code.exe".into(), Profile::Programming),
                ("cursor.exe".into(), Profile::Programming),
            ]),
            templates: [
                (";пр", "Привет, как дела?"),
                (";спс", "Спасибо большое!"),
                (";др", "С днём рождения!"),
                (";дата", "{дата}"),
            ]
            .into_iter()
            .map(|(a, b)| (a.into(), b.into()))
            .collect(),
            suggestions: true,
            personalize: false,
            statistics: true,
            memory: Memory::default(),
            local_model: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Correction {
    pub text: String,
    pub language: Option<u16>,
    pub caps_fixed: bool,
    #[serde(skip)]
    pub joins: usize,
    pub learn: Vec<String>,
}

#[derive(Copy, Clone, PartialEq)]
pub enum Mode {
    Boundary,
    ChatBoundary,
    Pause,
    Full,
}
impl Mode {
    fn punctuate(self) -> bool {
        matches!(self, Self::Pause | Self::Full)
    }
}

const EN: &str = "qwertyuiop[]asdfghjkl;'zxcvbnm,./\x60";
const RU: &str = "йцукенгшщзхъфывапролджэячсмитьбю.ё";
const RU_LETTERS: &str = "абвгдеёжзийклмнопрстуфхцчшщъыьэюя";
const EN_LETTERS: &str = "abcdefghijklmnopqrstuvwxyz";

pub struct Engine {
    words: Vec<&'static str>,
    search: recovery::Search,
    rank: HashMap<&'static str, usize>,
    names: HashMap<String, &'static str>,
}

fn upper_first(s: &str) -> String {
    let mut chars = s.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().collect::<String>() + chars.as_str())
        .unwrap_or_default()
}

fn restore_case(original: &str, corrected: &str) -> String {
    if original.chars().all(char::is_uppercase) && original.chars().count() > 1 {
        corrected.to_uppercase()
    } else if original.starts_with(char::is_uppercase) {
        upper_first(corrected)
    } else {
        corrected.into()
    }
}

// A Markdown hard break at the end of prose is not a Windows path.
fn prose_body(text: &str) -> &str {
    let tail = text.trim_end();
    tail.strip_suffix('\\')
        .filter(|s| s.ends_with(char::is_whitespace))
        .unwrap_or(tail)
}

fn protected_line(text: &str) -> bool {
    let text = prose_body(text);
    let plain;
    let text = if text.contains("://") || text.contains('@') {
        plain = text
            .split_whitespace()
            .filter(|s| !s.contains("://") && !s.contains('@'))
            .collect::<Vec<_>>()
            .join(" ");
        plain.as_str()
    } else {
        text
    };
    [
        "=>",
        "->",
        "::",
        "==",
        "!=",
        ":=",
        "()",
        ");",
        "&&",
        "||",
        "/*",
        "*/",
        " #include",
        "let ",
        "const ",
        "fn ",
        "def ",
        "function ",
        "var ",
        "return ",
        "import ",
        "pub ",
        "<?",
        "</",
        "SELECT ",
        "use std",
        "git ",
        "npm ",
        "cargo ",
        "php artisan ",
    ]
    .iter()
    .any(|marker| {
        if marker.ends_with(' ') {
            text.trim_start().starts_with(marker)
        } else {
            text.contains(marker)
        }
    }) || text.contains([
        '{', '}', '_', '$', '\\', '[', ']', '~', '|', '^', '=', '<', '>', '\u{60}',
    ]) || text.trim_start().starts_with(['/', '#'])
}

fn explicit(word: &str) -> Option<&'static str> {
    Some(match word {
        "превет" | "првиет" | "приветт" | "привте" | "приет" | "приыет" | "пирвет" | "првет"
        | "пивет" | "привт" | "привкт" | "приевет" | "превит" | "привнт" | "приветс" => {
            "привет"
        }
        "перевет" => "привет",
        "незнаю" => "не знаю",
        "непонимаю" => "не понимаю",
        "нехочу" => "не хочу",
        "немогу" => "не могу",
        "невижу" => "не вижу",
        "придет" => "придёт",
        "кка" | "какк" | "каак" => "как",
        "ыт" => "ты",
        "хзщ" | "хзз" => "хз",
        "встаил" => "вставил",
        "испроавляет" => "исправляет",
        "прохо" | "плхо" | "плозо" | "плхоо" => "плохо",
        "пунктуция" | "пунктуацыя" => "пунктуация",
        "пунктуцию" | "пунктуацыю" => "пунктуацию",
        "ошипка" | "ошыбка" => "ошибка",
        "ошипки" | "ошыбки" => "ошибки",
        "придеш" | "придёш" => "придёшь",
        "пишеш" => "пишешь",
        "живеш" | "живёш" => "живёшь",
        "идеш" | "идёш" => "идёшь",
        "поедеш" => "поедешь",
        "скажеш" => "скажешь",
        "поможеш" => "поможешь",
        "приедеш" => "приедешь",
        "работаеш" => "работаешь",
        "сегодян" | "сегоня" | "сегодя" | "сеогдня" | "сегоднч" | "сегдня" | "сиводня"
        | "севодня" | "сегодн" => "сегодня",
        "завтро" | "звтра" | "завтар" => "завтра",
        "спосибо" | "спасибр" | "спсаибо" | "спасбио" | "спаисбо" => {
            "спасибо"
        }
        "пожалуйсто" | "пожалуста" | "пожалуйства" => "пожалуйста",
        "напсиал" | "написла" => "написал",
        "напсанную" => "написанную",
        "напши" => "напиши",
        "хачу" | "хочуь" => "хочу",
        "потмоу" | "патому" | "потомуч" => "потому",
        "потомучто" | "потомушто" => "потому что",
        "придти" => "прийти",
        "вообщем" => "в общем",
        "врядли" => "вряд ли",
        "будеш" => "будешь",
        "знаеш" => "знаешь",
        "сможеш" => "сможешь",
        "успееш" => "успеешь",
        "делаеш" => "делаешь",
        "хочеш" => "хочешь",
        "кароче" => "короче",
        "извените" => "извините",
        "извени" => "извини",
        "тожеже" => "тоже",
        "хорошшо" | "хоршо" | "хорошр" => "хорошо",
        "програма" => "программа",
        "програму" => "программу",
        "зделать" => "сделать",
        "зделал" => "сделал",
        "вобщем" => "в общем",
        "девченки" => "девчонки",
        "здесьь" | "сдесь" => "здесь",
        "учавствовать" => "участвовать",
        "какбы" => "как бы",
        "придеться" => "придётся",
        "можетбыть" => "может быть",
        "щас" | "крч" | "спс" | "хз" | "че" | "инет" | "прога" | "прогу" | "ларка" | "деплой"
        | "запушить" => return None,
        "helo" | "helllo" | "hlelo" | "hellp" | "helloo" => "hello",
        "wrold" | "wrld" | "wolrd" | "worldd" => "world",
        "teh" | "hte" => "the",
        "thier" => "their",
        "taht" => "that",
        "adn" => "and",
        "wiht" => "with",
        "tomorow" | "tommorow" | "tommorrow" => "tomorrow",
        "becuase" | "becouse" | "beacuse" => "because",
        "recieve" => "receive",
        "definately" => "definitely",
        "seperate" => "separate",
        "tahnks" | "thnaks" => "thanks",
        "plese" => "please",
        "dont" => "don't",
        "doesnt" => "doesn't",
        "isnt" => "isn't",
        "wont" => "won't",
        "cant" => "can't",
        "youre" => "you're",
        "didnt" => "didn't",
        "couldnt" => "couldn't",
        "im" => "I'm",
        _ => return None,
    })
}

fn is_address(s: &str) -> bool {
    matches!(
        s,
        "саш"
            | "саша"
            | "саня"
            | "вань"
            | "ваня"
            | "макс"
            | "маша"
            | "маш"
            | "дим"
            | "дима"
            | "лёш"
            | "леш"
            | "лёша"
            | "леша"
            | "аня"
            | "ань"
            | "катя"
            | "кать"
            | "артём"
            | "артем"
            | "андрей"
            | "олег"
            | "миша"
            | "миш"
            | "игорь"
            | "серёга"
            | "серега"
            | "никита"
            | "савелий"
            | "алексей"
            | "максим"
            | "alex"
            | "john"
            | "mike"
            | "james"
            | "sarah"
            | "anna"
            | "tom"
            | "kate"
            | "peter"
            | "друзья"
            | "ребята"
            | "коллеги"
    )
}

fn comma(prev: &str, current: &str, next: &str, index: usize, first: &str) -> bool {
    let greet = |w: &str| {
        matches!(
            w,
            "привет"
                | "здравствуй"
                | "здравствуйте"
                | "спасибо"
                | "пока"
                | "hello"
                | "hi"
                | "hey"
                | "thanks"
        )
    };
    let intro = |w: &str| {
        matches!(
            w,
            "пожалуйста"
                | "конечно"
                | "наверное"
                | "возможно"
                | "кстати"
                | "кажется"
                | "например"
                | "однако"
                | "извини"
                | "извините"
        )
    };
    (greet(prev) && is_address(current))
        || (index == 2 && greet(first) && is_address(prev) && !matches!(current, "и" | "and"))
        || (index == 1
            && (intro(prev)
                || matches!(
                    prev,
                    "да" | "нет"
                        | "yes"
                        | "no"
                        | "well"
                        | "however"
                        | "unfortunately"
                        | "привет"
                        | "здравствуйте"
                        | "здравствуй"
                )))
        || (index == 1
            && is_address(first)
            && matches!(
                current,
                "я" | "ты"
                    | "как"
                    | "когда"
                    | "если"
                    | "напиши"
                    | "привет"
                    | "скажи"
                    | "пожалуйста"
                    | "можешь"
                    | "can"
                    | "could"
                    | "please"
                    | "i"
                    | "if"
            ))
        || (matches!(current, "но" | "зато" | "однако" | "but")
            && !matches!(prev, "и" | "а" | "не" | "and"))
        || (current == "а"
            && !matches!(
                prev,
                "ну" | "буква" | "пункт" | "класс" | "группа" | "вариант"
            ))
        || (matches!(current, "потому" | "так")
            && matches!((current, next), ("потому", "что") | ("так", "как")))
        || (matches!(
            current,
            "что"
                | "че"
                | "чё"
                | "как"
                | "когда"
                | "где"
                | "кто"
                | "почему"
                | "сколько"
                | "зачем"
                | "куда"
                | "чтобы"
        ) && matches!(
            prev,
            "думаю"
                | "думал"
                | "думала"
                | "думаешь"
                | "знаю"
                | "знал"
                | "знаешь"
                | "знаем"
                | "узнать"
                | "узнал"
                | "узнала"
                | "спросил"
                | "спросила"
                | "спрошу"
                | "спроси"
                | "интересно"
                | "видел"
                | "слышала"
                | "забыла"
                | "пиши"
                | "забудь"
                | "уточни"
                | "посмотри"
                | "проверь"
                | "сказал"
                | "сказала"
                | "говорит"
                | "говорят"
                | "пишет"
                | "пишут"
                | "написал"
                | "написала"
                | "написали"
                | "показывает"
                | "объясни"
                | "объяснил"
                | "поясни"
                | "понимаю"
                | "понимаешь"
                | "понял"
                | "поняла"
                | "вижу"
                | "считаю"
                | "кажется"
                | "надеюсь"
                | "помню"
                | "уверен"
                | "уверена"
                | "похоже"
                | "чувствую"
                | "слышал"
                | "скажи"
                | "напиши"
                | "подскажи"
                | "расскажи"
                | "забыл"
                | "покажи"
                | "решил"
                | "жду"
                | "важно"
                | "видно"
                | "рад"
                | "хорошо"
                | "значит"
                | "понятно"
                | "нужно"
                | "хочу"
                | "главное"
                | "смотри"
        ))
        || (matches!(prev, "не знаю" | "не понимаю" | "не вижу")
            && matches!(
                current,
                "что" | "как" | "че" | "чё" | "кто" | "где" | "когда" | "почему" | "зачем"
            ))
        || (first == "если"
            && matches!(prev, "хочешь" | "хотите" | "сможешь" | "сможете")
            && matches!(
                current,
                "давай" | "можем" | "можно" | "я" | "мы" | "приходи" | "пойдём" | "пойдем"
            ))
        || (current == "потому что")
        || (index == 1
            && matches!(first, "hey" | "hi" | "hello")
            && matches!(current, "how" | "what" | "can" | "could"))
        || (current == "and"
            && index >= 3
            && matches!(next, "i" | "he" | "she" | "they" | "we" | "you"))
        || (matches!(
            current,
            "если"
                | "хотя"
                | "чтобы"
                | "который"
                | "которые"
                | "которая"
                | "которое"
                | "которого"
                | "которую"
                | "которых"
        ) && !matches!(
            prev,
            "и" | "а"
                | "но"
                | "даже"
                | "только"
                | "то"
                | "что"
                | "для"
                | "того"
                | "чем"
                | "в"
                | "на"
                | "из"
                | "с"
                | "без"
                | "за"
                | "до"
                | "к"
                | "при"
                | "особенно"
        ))
        || (current == "пожалуйста" && !matches!(prev, "и" | "ну" | "скажи-ка"))
        || (prev == "пожалуйста" && !matches!(current, "и" | "или"))
        || (matches!(first, "если" | "когда")
            && index >= 2
            && matches!(
                current,
                "то" | "напиши" | "позвони" | "скажи" | "дай" | "заходи"
            ))
}

fn question(line: &str) -> bool {
    let tail = line
        .rsplit(['.', '!', '?', '…'])
        .next()
        .unwrap_or("")
        .trim()
        .to_lowercase();
    let clause = tail.rsplit(',').next().unwrap_or("").trim();
    let greeting = tail.starts_with("привет,")
        || tail.starts_with("здравствуй,")
        || tail.starts_with("hello,")
        || tail.starts_with("hi,")
        || tail.starts_with("hey,");
    let address = tail.split(',').next().unwrap_or("");
    let aside = tail.rsplit_once(',').is_some_and(|(lead, _)| {
        lead.trim_end().ends_with("с другой стороны")
            || lead.trim_end().ends_with("с одной стороны")
    });
    if clause != tail
        && !greeting
        && !aside
        && !is_address(address)
        && !matches!(address, "а" | "ну" | "слушай")
    {
        return false;
    }
    let simplified = clause.split_whitespace().collect::<Vec<_>>().join(" ");
    let phrase = simplified.strip_prefix("а ").unwrap_or(&simplified);
    let bare = [" сегодня", " сейчас", " там", " завтра", " вечером", " уже"]
        .iter()
        .find_map(|s| phrase.strip_suffix(s))
        .unwrap_or(phrase);
    if [
        "что ты ",
        "почему ты ",
        "когда ты ",
        "когда мы ",
        "где ты ",
        "куда ты ",
        "сколько стоит ",
        "во сколько ",
        "как там ",
        "ты можешь ",
        "ты сможешь ",
        "можешь ли ты ",
        "ты знаешь ",
        "ты будешь ",
        "ты сегодня будешь ",
        "ты завтра будешь ",
        "ты не знаешь ",
        "can you ",
        "could you ",
        "do you ",
        "did you ",
        "are you ",
        "how do you ",
    ]
    .iter()
    .any(|prefix| phrase.starts_with(prefix) && phrase.len() > prefix.len())
        && !phrase.contains([',', ':', ';'])
    {
        return true;
    }
    matches!(
        bare,
        "зачем"
            | "почему"
            | "как так"
            | "как дела"
            | "как ты"
            | "как у тебя дела"
            | "что нового"
            | "ты где"
            | "ты дома"
            | "ты тут"
            | "как настроение"
            | "как прошёл день"
            | "как прошел день"
            | "что делаешь"
            | "как жизнь"
            | "который час"
            | "ты на связи"
            | "как у вас дела"
            | "как твои дела"
            | "как ваши дела"
            | "что у тебя нового"
            | "чем занимаешься"
            | "чем занят"
            | "что ты делаешь"
            | "что делаете"
            | "где ты"
            | "как у тебя"
            | "как сам"
            | "как сама"
            | "как прошла встреча"
            | "как прошла тренировка"
            | "ты свободен"
            | "ты свободна"
            | "ты занят"
            | "ты занята"
            | "ты на работе"
            | "когда будешь"
            | "когда приедешь"
            | "когда придёшь"
            | "когда придешь"
            | "ты придёшь"
            | "ты придешь"
            | "ты идёшь"
            | "ты идешь"
            | "ты будешь"
            | "ты понял"
            | "ты поняла"
            | "how are you doing"
            | "что случилось"
            | "ты как"
            | "how are you"
            | "what's up"
            | "how's it going"
            | "where are you"
            | "are you there"
            | "are you sure"
            | "what time is it"
    )
}

impl Engine {
    pub fn new() -> Self {
        let lists = [
            include_str!("../assets/ru.txt"),
            include_str!("../assets/en.txt"),
        ];
        let words: Vec<_> = lists.iter().flat_map(|list| list.lines()).collect();
        let search = recovery::Search::new(&words);
        let rank = lists
            .into_iter()
            .flat_map(|list| list.lines().enumerate().map(|(i, w)| (w, i + 1)))
            .collect();
        let names = include_str!("../assets/names.txt")
            .split_whitespace()
            .map(|name| (name.to_lowercase(), name))
            .collect();
        Self {
            rank,
            names,
            words,
            search,
        }
    }

    fn map_layout(word: &str) -> Option<(String, u16)> {
        let (from, to, lang) = if word.is_ascii() {
            (EN, RU, 0x419)
        } else {
            (RU, EN, 0x409)
        };
        let mapped: String = word
            .chars()
            .map(|c| to.chars().nth(from.chars().position(|k| k == c)?))
            .collect::<Option<_>>()?;
        Some((mapped, lang))
    }
    fn layout_limit(len: usize) -> usize {
        match len {
            0..=2 => 0,
            3 => 1600,
            4 => 15000,
            _ => 75000,
        }
    }
    fn layout(&self, word: &str) -> Option<(String, u16)> {
        let limit = Self::layout_limit(word.chars().count());
        if limit == 0 {
            return None;
        }
        let (mapped, lang) = Self::map_layout(word)?;
        if self.rank.get(mapped.as_str()).is_some_and(|r| *r <= limit)
            || self.names.contains_key(&mapped)
        {
            Some((mapped, lang))
        } else {
            None
        }
    }

    fn word(
        &self,
        raw: &str,
        start: bool,
        cfg: &Settings,
        context: Context,
    ) -> (String, Option<u16>, Option<String>) {
        let key = raw.to_lowercase();
        if let Some(custom) = cfg.words.get(&key) {
            return (
                if custom.is_empty() {
                    raw.to_owned()
                } else {
                    custom.clone()
                },
                None,
                None,
            );
        }
        if cfg.personalize
            && let Some(literal) = cfg.memory.preferred(&key)
        {
            return (
                if literal == key {
                    raw.to_string()
                } else {
                    literal.to_string()
                },
                None,
                None,
            );
        }
        if (cfg.spelling || key.contains('-'))
            && let Some(compound) = hyphens::fused(&key)
        {
            let mut word = restore_case(raw, &compound);
            if start && cfg.capitals {
                word = upper_first(&word);
            }
            let learn = (key != compound).then_some(key);
            return (word, None, learn);
        }
        if let Some((stem, ending)) = key.rsplit_once(['\'', '’'])
            && stem.chars().all(|c| c.is_ascii_alphabetic())
            && !stem.is_empty()
            && matches!(ending, "t" | "m" | "ll" | "re" | "ve" | "d" | "s")
        {
            return (
                if cfg.capitals && (start || stem == "i") {
                    upper_first(raw)
                } else {
                    raw.to_owned()
                },
                None,
                None,
            );
        }
        let mixed =
            raw.chars().skip(1).any(char::is_uppercase) && !raw.chars().all(char::is_uppercase);
        let same_alphabet = raw.chars().all(|c| c.is_ascii_alphabetic())
            || key.chars().all(|c| RU_LETTERS.contains(c));
        if !same_alphabet
            || mixed
            || matches!(
                key.as_str(),
                "крч"
                    | "норм"
                    | "пж"
                    | "ок"
                    | "спсб"
                    | "хех"
                    | "ахах"
                    | "чел"
                    | "тг"
                    | "лол"
                    | "имхо"
                    | "мб"
                    | "кст"
                    | "сори"
                    | "блин"
                    | "плиз"
                    | "чё"
                    | "збс"
                    | "bruh"
                    | "pls"
                    | "thx"
                    | "idk"
                    | "btw"
                    | "хз"
                    | "спс"
                    | "щас"
                    | "че"
                    | "прога"
                    | "прогу"
                    | "ларка"
                    | "деплой"
                    | "запушить"
                    | "lol"
                    | "omg"
                    | "brb"
            )
        {
            return (raw.into(), None, None);
        }
        let mut value = key.clone();
        let mut lang = None;
        let known = self.rank.contains_key(key.as_str()) || self.names.contains_key(&key);
        if cfg.spelling
            && key == "нравиться"
            && matches!(
                context.prev,
                "мне" | "тебе" | "нам" | "им" | "ему" | "ей" | "вам"
            )
            && !matches!(
                context.older,
                "должно" | "может" | "будет" | "начало" | "стало"
            )
        {
            value = "нравится".into();
        } else if cfg.spelling
            && key == "нравится"
            && matches!(
                context.prev,
                "будет" | "начинает" | "стало" | "должно" | "может" | "начало"
            )
        {
            value = "нравиться".into();
        } else if cfg.spelling
            && key == "ello"
            && start
            && (is_address(context.next) || context.next == "world")
        {
            value = "hello".into();
        } else if cfg.spelling
            && key == "опят"
            && matches!(
                context.next,
                "не" | "ничего" | "всё" | "снова" | "забыл" | "пропал"
            )
            && matches!(
                context.prev,
                "он" | "она" | "я" | "ты" | "мы" | "они" | "кодексе" | ""
            )
        {
            value = "опять".into();
        } else if cfg.spelling
            && let Some(v) = explicit(&key)
        {
            value = v.into();
        } else if known
            && cfg.spelling
            && cfg.level != Level::Careful
            && !self.names.contains_key(&key)
            && !raw.chars().all(char::is_uppercase)
            && let Some(form) = Expectation::from(self, context).inflect(self, &key)
        {
            value = form.to_string();
        } else if !known {
            if cfg.layout
                && let Some((mapped, l)) = self.layout(&key)
            {
                value = mapped;
                lang = Some(l)
            } else if cfg.spelling
                && !raw.chars().all(char::is_uppercase)
                && let Some(v) = self.restore(&key, context, cfg.level)
            {
                value = v.to_owned()
            }
        }
        let learn = (value != key).then_some(key);
        let mut result = restore_case(raw, &value);
        if cfg.capitals {
            if let Some(name) = self.names.get(&value)
                && !raw.chars().all(char::is_uppercase)
            {
                result = name.to_string();
            } else if start || value == "i" {
                result = upper_first(&result);
            }
        }
        (result, lang, learn)
    }

    pub fn correct(
        &self,
        input: &str,
        cfg: &Settings,
        mode: Mode,
        sentence_start: bool,
    ) -> Correction {
        if cfg.enabled
            && matches!(mode, Mode::ChatBoundary | Mode::Boundary)
            && let Some(text) = cfg.expand(input)
        {
            return Correction {
                text,
                ..Default::default()
            };
        }
        if cfg.enabled && cfg.code {
            return self.with_code(input, cfg, mode, sentence_start);
        }
        self.prose(input, cfg, mode, sentence_start)
    }

    fn prose(&self, input: &str, cfg: &Settings, mode: Mode, sentence_start: bool) -> Correction {
        let mut out = Correction::default();
        for (i, raw_line) in input.split_inclusive('\n').enumerate() {
            if !cfg.enabled || raw_line.len() > 4096 {
                out.text.push_str(raw_line);
                continue;
            }
            if !cfg.code && protected_line(raw_line) && !self.layout_not_code(raw_line, cfg) {
                out.text.push_str(raw_line);
                continue;
            }
            let body = prose_body(raw_line);
            let tail = &raw_line[body.len()..];
            let line_start = out.text.len();
            let line = self.repair_spaces(body, cfg, mode);
            let chunks: Vec<_> = line.split_inclusive(char::is_whitespace).collect();
            let groups = self.layout_groups(&chunks, cfg);
            let last = chunks.iter().rposition(|w| !w.trim().is_empty());
            let mut items: Vec<(String, String, bool)> = Vec::new();
            let mut sentence = sentence_start || i > 0;
            for (j, &chunk) in chunks.iter().enumerate() {
                let front = chunk.trim_start_matches(['«', '"', '“', '(', '—', '‘']);
                let core = front
                    .trim_end_matches(|c: char| c.is_whitespace() || ".,!?…;:»”\")".contains(c));
                let prefix = &chunk[..chunk.len() - front.len()];
                let check_word = mode != Mode::Boundary || Some(j) == last;
                let grouped = groups.get(j).and_then(Option::as_ref);
                let punctuated = if grouped.is_none()
                    && cfg.layout
                    && check_word
                    && !cfg.words.contains_key(&core.to_lowercase())
                {
                    self.punctuated_layout(front)
                } else {
                    None
                };
                let core = if let Some(g) = grouped {
                    &front[..g.bytes]
                } else {
                    punctuated.as_ref().map_or(core, |(len, _)| &front[..*len])
                };
                let suffix = &front[core.len()..];
                if core.is_empty() {
                    items.push((chunk.to_string(), String::new(), false));
                    continue;
                }
                let typo = core.to_lowercase();
                let (word, lang, learn) = if let Some(g) = grouped {
                    let mut word = restore_case(core, &g.mapped);
                    if cfg.capitals {
                        if let Some(name) = self.names.get(&g.mapped) {
                            word = name.to_string();
                        } else if sentence || g.mapped == "i" {
                            word = upper_first(&word);
                        }
                    }
                    (word, Some(g.lang), None)
                } else if let Some((_, mapped)) = punctuated {
                    let mapped = if cfg.capitals && sentence {
                        upper_first(&mapped)
                    } else {
                        mapped
                    };
                    (restore_case(core, &mapped), Some(0x419), None)
                } else if check_word
                    && cfg.spelling
                    && !cfg.words.contains_key(&typo)
                    && matches!(
                        typo.as_str(),
                        "дила" | "дла" | "делв" | "длеа" | "деал" | "делп" | "делы"
                    )
                    && items
                        .iter()
                        .rev()
                        .take_while(|p| !p.2)
                        .filter(|p| !p.1.is_empty())
                        .take(3)
                        .any(|p| p.1 == "как")
                {
                    (restore_case(core, "дела"), None, Some(typo))
                } else if check_word {
                    let mut history = items
                        .iter()
                        .rev()
                        .take_while(|(part, _, end)| !*end && !part.contains([',', ';', ':']))
                        .filter(|item| !item.1.is_empty())
                        .map(|item| item.1.as_str());
                    let next = if suffix.contains([',', ';', ':', '.', '!', '?']) {
                        String::new()
                    } else {
                        chunks[j + 1..]
                            .iter()
                            .find(|c| !c.trim().is_empty())
                            .unwrap_or(&"")
                            .trim_matches(|c: char| !c.is_alphabetic())
                            .to_lowercase()
                    };
                    let ctx = Context {
                        prev: history.next().unwrap_or(""),
                        older: history.next().unwrap_or(""),
                        next: &next,
                    };
                    self.word(core, sentence, cfg, ctx)
                } else {
                    (core.to_string(), None, None)
                };
                // A short hesitation is not proof the last word has ended.
                // Wait for a delimiter before supplying a missing ending.
                let unfinished = mode == Mode::Pause
                    && tail.is_empty()
                    && suffix.is_empty()
                    && Some(j) == last
                    && lang.is_none()
                    && learn.is_some()
                    && word.to_lowercase().starts_with(&core.to_lowercase())
                    && word.len() > core.len();
                let word = if unfinished {
                    if sentence && cfg.capitals {
                        upper_first(core)
                    } else {
                        core.to_string()
                    }
                } else {
                    word
                };
                if let Some(k) = learn.filter(|_| !unfinished && cfg.learn)
                    && !out.learn.contains(&k)
                {
                    out.learn.push(k);
                }
                if Some(j) == last {
                    out.language = lang;
                }
                let ending = suffix.contains(['.', '?', '!', '…']);
                let decorated = format!("{prefix}{word}{suffix}");
                items.push((decorated, word.to_lowercase(), ending));
                sentence = ending;
            }
            out.joins += self.join_compounds(&mut items, cfg, sentence_start || i > 0);
            if mode.punctuate() && cfg.punctuation {
                self.conversational_commas(&mut items);
            }
            let mut first = "";
            let mut index = 0;
            let mut previous = "";
            for (j, (part, lower, end)) in items.iter().enumerate() {
                if lower.is_empty() {
                    out.text.push_str(part);
                    continue;
                }
                if index == 0 {
                    first = lower.as_str();
                }
                let next = items.get(j + 1).map(|p| p.1.as_str()).unwrap_or_default();
                let greeting_after_intro =
                    matches!(previous, "привет" | "здравствуйте" | "здравствуй")
                        && index > 1
                        && matches!(first, "бля" | "блин" | "да" | "ну" | "ой" | "эх");
                // A greeting followed by a separate direct question gets its own sentence.
                // Keep spacing and any punctuation the writer has already supplied.
                if mode.punctuate()
                    && cfg.punctuation
                    && (greeting_after_intro
                        || (index == 2
                            && matches!(
                                first,
                                "привет"
                                    | "здравствуй"
                                    | "здравствуйте"
                                    | "hi"
                                    | "hello"
                                    | "hey"
                            )
                            && (previous == "мир" || is_address(previous)))
                        || (matches!(
                            lower.as_str(),
                            "что" | "как" | "где" | "когда" | "чем" | "ты"
                        ) && question(out.text.rsplit('\n').next().unwrap_or(""))))
                    && !line.trim_end().ends_with('!')
                    && out.text.trim_end().ends_with(char::is_alphabetic)
                    && !items[j..]
                        .iter()
                        .any(|p| p.0.contains([',', ';', '!', '.']))
                    && question(
                        &items[j..]
                            .iter()
                            .map(|p| p.1.as_str())
                            .collect::<Vec<_>>()
                            .join(" "),
                    )
                {
                    let mark = if greeting_after_intro || is_address(previous) || previous == "мир"
                    {
                        '!'
                    } else {
                        '?'
                    };
                    out.text.insert(out.text.trim_end().len(), mark);
                    first = lower;
                    index = 0;
                    if cfg.capitals {
                        out.text.push_str(&upper_first(part));
                        previous = lower;
                        index = 1;
                        continue;
                    }
                }
                if mode.punctuate()
                    && cfg.punctuation
                    && index > 0
                    && out.text.ends_with([' ', '\u{a0}'])
                    && out.text.trim_end().ends_with(char::is_alphabetic)
                    && (comma(previous, lower, next, index, first)
                        || cfg.level != Level::Careful
                            && !(matches!(previous, "ты" | "вы")
                                && lower == "что"
                                && conversation::rhetorical(next))
                            && index >= 2
                            && !next.is_empty()
                            && matches!(
                                lower.as_str(),
                                "что"
                                    | "как"
                                    | "когда"
                                    | "где"
                                    | "почему"
                                    | "который"
                                    | "которая"
                                    | "чтобы"
                                    | "если"
                                    | "хотя"
                                    | "but"
                                    | "however"
                                    | "although"
                            )
                            && !matches!(
                                previous,
                                "потому"
                                    | "так"
                                    | "только"
                                    | "том"
                                    | "и"
                                    | "даже"
                                    | "а"
                                    | "но"
                                    | "то"
                                    | "для"
                                    | "того"
                            )
                            && self.comma_score(previous, lower, next)
                                > if cfg.level == Level::Maximum {
                                    0.82
                                } else {
                                    0.94
                                }
                        || index == 2
                            && first == "может"
                            && previous == "быть"
                            && !matches!(lower.as_str(), "и" | "или" | "что"))
                {
                    out.text.insert(out.text.trim_end().len(), ',');
                }
                out.text.push_str(part);
                previous = lower;
                index = if *end { 0 } else { index + 1 };
            }
            if cfg.punctuation && mode.punctuate() && question(&out.text[line_start..]) {
                out.text.insert(out.text.trim_end().len(), '?');
            }
            out.text.push_str(tail);
        }
        out
    }
}
