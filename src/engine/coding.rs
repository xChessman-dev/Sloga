//! Syntax-aware corrections for selected languages. Code never goes through
//! the prose spelling model, punctuation, or automatic layout conversion.
use super::{Correction, Engine, Mode, Settings, protected_line};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Php,
    Laravel,
    Html,
    Css,
    Js,
    Ts,
    React,
    Vue,
    Java,
    Rust,
}
use Language::*;

pub(super) fn default_stack() -> BTreeSet<Language> {
    [Php, Laravel, Html, Css, Ts, React].into()
}

impl Language {
    fn includes(self, language: Language) -> bool {
        self == language
            || matches!(
                (self, language),
                (Laravel, Php) | (Ts | React | Vue, Js) | (React | Vue, Html) | (Vue, Css)
            )
    }
    fn fence(label: &str) -> Option<Self> {
        Some(match label {
            "php" => Php,
            "blade" | "laravel" => Laravel,
            "html" => Html,
            "css" => Css,
            "js" | "javascript" => Js,
            "typescript" | "ts" => Ts,
            "jsx" | "tsx" | "react" => React,
            "vue" => Vue,
            "java" => Java,
            "rs" | "rust" => Rust,
            _ => return None,
        })
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Keyword,
    Tag,
    Property,
    Directive,
    Hook,
    Macro,
    Attribute,
}
use Kind::*;

const RULES: &[(Language, Kind, &str)] = &[
    (
        Php,
        Keyword,
        "abstract class const declare echo elseif endif endforeach endfor endwhile endswitch extends final foreach function global implements include include_once interface namespace private protected public readonly require require_once static switch throw trait use match yield return break case catch continue default finally instanceof print try while else enum",
    ),
    (
        Laravel,
        Directive,
        "extends section endsection yield include foreach endforeach forelse endforelse empty endif elseif isset endisset unless endunless component endcomponent auth endauth guest endguest csrf method error enderror switch endswitch push endpush stack",
    ),
    (
        Js,
        Keyword,
        "async await break case catch class const continue debugger default delete else export extends finally function import instanceof let new return static switch throw typeof while yield from",
    ),
    (
        Ts,
        Keyword,
        "abstract declare enum implements infer interface keyof namespace override private protected public readonly satisfies type unknown",
    ),
    (
        Java,
        Keyword,
        "abstract boolean break byte case catch char class continue default double else enum extends final finally float implements import instanceof interface native package private protected public record return short static super switch synchronized throw throws transient void volatile while",
    ),
    (
        Rust,
        Keyword,
        "async await break const continue crate else enum extern impl let loop match move mut return static struct trait type unsafe use where while yield",
    ),
    (
        Rust,
        Macro,
        "println print eprintln eprint format assert assert_eq assert_ne panic debug_assert include_str matches stringify",
    ),
    (
        React,
        Hook,
        "useState useEffect useMemo useCallback useRef useContext useReducer useLayoutEffect useId useTransition useDeferredValue useImperativeHandle useSyncExternalStore forwardRef createContext createElement createRoot",
    ),
    (
        React,
        Attribute,
        "className htmlFor onClick onChange onSubmit onMouseEnter onMouseLeave onKeyDown onKeyUp dangerouslySetInnerHTML",
    ),
    (
        Vue,
        Hook,
        "computed reactive watch watchEffect createApp defineProps defineEmits defineComponent defineModel onMounted onUnmounted onUpdated nextTick provide inject",
    ),
    (
        Vue,
        Attribute,
        "v-if v-else v-else-if v-for v-model v-bind v-show v-slot v-html v-text v-on v-once v-pre v-cloak",
    ),
    (
        Html,
        Tag,
        "div span body head html main header footer section article aside nav button input select option label textarea form fieldset style script template title meta link table thead tbody video audio canvas picture source strong small details summary dialog",
    ),
    (
        Html,
        Attribute,
        "class href type name title value style hidden checked selected disabled placeholder required target rel width height charset autocomplete",
    ),
    (
        Css,
        Property,
        "display position color background background-color background-image border border-radius margin margin-left margin-right margin-top margin-bottom padding padding-left padding-right padding-top padding-bottom width height max-width max-height min-width min-height font-size font-weight font-family line-height text-align box-shadow box-sizing opacity overflow transform transition animation align-items justify-content flex-direction flex-wrap grid-template-columns grid-template-rows pointer-events visibility z-index cursor filter backdrop-filter",
    ),
];

fn allowed(languages: &BTreeSet<Language>, language: Language) -> bool {
    languages.iter().any(|selected| selected.includes(language))
}

// Adjacent transposition, doubled key or a missing interior letter. Do not
// expand a prefix ("retur") while the user is still typing or guess synonyms.
fn typo(input: &str, expected: &str) -> bool {
    if input == expected || input.len() < 3 || input.len().abs_diff(expected.len()) > 1 {
        return false;
    }
    if matches!(
        (input, expected),
        ("retun", "return")
            | ("retrn", "return")
            | ("cosnt", "const")
            | ("clas", "class")
            | ("v-iff", "v-if")
            | ("pubic", "public")
            | ("funtion", "function")
    ) {
        return true;
    }
    let a = input.as_bytes();
    let b = expected.as_bytes();
    let pos = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    match a.len().cmp(&b.len()) {
        std::cmp::Ordering::Equal => {
            pos + 1 < a.len()
                && a[pos] == b[pos + 1]
                && a[pos + 1] == b[pos]
                && a[pos + 2..] == b[pos + 2..]
        }
        std::cmp::Ordering::Less => {
            b.len() >= 6 && pos > 0 && pos < a.len() && a[pos..] == b[pos + 1..]
        }
        std::cmp::Ordering::Greater => pos > 0 && a[pos] == a[pos - 1] && a[pos + 1..] == b[pos..],
    }
}

fn lookup(word: &str, kind: Kind, languages: Option<&BTreeSet<Language>>) -> Option<&'static str> {
    if word.len() > 32 || !word.is_ascii() {
        return None;
    }
    let mut choice = None;
    for &(language, ty, words) in RULES {
        if ty != kind {
            continue;
        }
        for candidate in words.split_ascii_whitespace() {
            if candidate == word {
                return Some(candidate);
            }
            if languages.is_some_and(|s| !allowed(s, language)) || !typo(word, candidate) {
                continue;
            }
            if choice.is_some_and(|v| v != candidate) {
                return None;
            }
            choice = Some(candidate);
        }
    }
    choice
}

fn modifier(word: &str) -> bool {
    matches!(
        word,
        "public"
            | "protected"
            | "private"
            | "abstract"
            | "static"
            | "final"
            | "export"
            | "default"
            | "pub"
            | "async"
            | "unsafe"
            | "readonly"
            | "extern"
            | "declare"
            | "override"
            | "else"
    )
}

fn starts_code(line: &str) -> bool {
    let s = line.trim_start();
    if s.is_empty() {
        return false;
    }
    if ["//", "/*", "<!--", "<?", "{{--", "@", "$"]
        .iter()
        .any(|p| s.starts_with(p))
    {
        return true;
    }
    let head = s
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
        .next()
        .unwrap_or("");
    if head.is_empty() {
        return false;
    }
    let rest = s[head.len()..].trim_start();
    if matches!(
        head,
        "fn" | "let"
            | "pub"
            | "mut"
            | "var"
            | "int"
            | "npm"
            | "npx"
            | "git"
            | "cargo"
            | "composer"
            | "pnpm"
            | "yarn"
            | "artisan"
            | "rustc"
            | "javac"
            | "node"
            | "sudo"
            | "cd"
            | "docker"
            | "pip"
            | "curl"
            | "powershell"
    ) {
        return true;
    }
    if rest.starts_with('(') || (rest.starts_with('.') && rest.contains('(')) {
        return true;
    }
    if head.starts_with("v-") && lookup(head, Attribute, None).is_some() {
        return true;
    }
    if head == "php" && (rest.is_empty() || rest.starts_with("artisan")) {
        return true;
    }
    if rest.starts_with(':') && lookup(head, Property, None).is_some() {
        return true;
    }
    if rest.starts_with('!') && lookup(head, Macro, None).is_some() {
        return true;
    }
    if rest.is_empty() && lookup(head, Hook, None).is_some() {
        return true;
    }
    if matches!(
        head,
        "from"
            | "new"
            | "type"
            | "move"
            | "while"
            | "match"
            | "default"
            | "record"
            | "switch"
            | "throw"
            | "case"
            | "float"
    ) && !rest.is_empty()
        && !s.contains([';', '\'', '"', '{', '}', '$', '=', ':'])
    {
        return false;
    }
    lookup(head, Keyword, None).is_some()
}

fn kind_at(prefix: &str, tail: &str, previous: &str) -> Option<Kind> {
    let left = prefix.trim_end();
    let right = tail.trim_start();
    if left.ends_with('@') {
        return Some(Directive);
    }
    if left.ends_with('<') || left.ends_with("</") {
        return Some(Tag);
    }
    if left.rfind('<') > left.rfind('>') && prefix.ends_with(char::is_whitespace) {
        return Some(Attribute);
    }
    if left.ends_with(['.', '$', '#', '-', '@']) || left.ends_with("::") || left.ends_with("->") {
        return None;
    }
    if right.starts_with(':')
        && !right.starts_with("::")
        && (left.is_empty() || left.ends_with(['{', ';']))
    {
        return Some(Property);
    }
    if right.starts_with('!') {
        return Some(Macro);
    }
    if right.starts_with('(')
        && !matches!(
            previous,
            "function" | "fn" | "class" | "interface" | "struct" | "trait"
        )
        && (left.is_empty() || left.ends_with(['=', ';', '(', '{', ',']) || previous == "return")
    {
        return Some(Hook);
    }
    if right.starts_with(['=', ':', '.'])
        || prefix.ends_with(|c: char| c.is_alphanumeric() || c == '_')
    {
        return None;
    }
    if left.is_empty()
        || left.ends_with([';', '{', '}'])
        || left.ends_with("<?php")
        || modifier(previous)
        || (left.ends_with('=') && !left.ends_with("=="))
    {
        return Some(Keyword);
    }
    None
}

#[derive(Default)]
struct Scanner {
    until: Option<&'static str>,
    fence: Option<(&'static str, BTreeSet<Language>)>,
}
impl Scanner {
    fn code(&mut self, text: &str, cfg: &Settings, mode: Mode, output: &mut Correction) {
        let languages = self.fence.as_ref().map_or(&cfg.languages, |(_, l)| l);
        let enabled = cfg.fix_keywords && !languages.is_empty();
        let mut copied = 0;
        let mut i = 0;
        let mut previous = "";
        let bytes = text.as_bytes();
        while i < bytes.len() {
            let rest = &text[i..];
            if let Some(close) = self.until {
                if let Some(n) = rest.find(close) {
                    i += n + close.len();
                    self.until = None;
                    previous = "";
                    continue;
                }
                break;
            }
            if rest.starts_with("//")
                || (rest.starts_with('#') && !rest.starts_with("#[") && !rest.contains('{'))
            {
                break;
            }
            if let Some((open, close)) = [("/*", "*/"), ("<!--", "-->"), ("{{--", "--}}")]
                .into_iter()
                .find(|(open, _)| rest.starts_with(open))
            {
                self.until = Some(close);
                i += open.len();
                continue;
            }
            if matches!(bytes[i], b'\'' | b'"' | b'\x60') {
                let quote = bytes[i];
                i += 1;
                while i < bytes.len() {
                    let c = bytes[i];
                    i += 1;
                    if c == quote {
                        break;
                    }
                    if c == b'\\' && i < bytes.len() {
                        i += 1;
                    }
                }
                previous = "";
                continue;
            }
            if !enabled || !(bytes[i].is_ascii_alphabetic() || bytes[i] == b'_') {
                i += rest.chars().next().unwrap().len_utf8();
                continue;
            }
            let start = i;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'_' | b'-'))
            {
                i += 1;
            }
            let word = &text[start..i];
            let prefix = &text[..start];
            let tail = &text[i..];
            let tag = if word.starts_with("v-") && prefix.trim().is_empty() {
                Some(Attribute)
            } else {
                kind_at(prefix, tail, previous)
            };
            previous = word;
            if mode == Mode::Pause && tail.is_empty()
                || cfg.words.contains_key(&word.to_ascii_lowercase())
            {
                continue;
            }
            let Some(tag) = tag else { continue };
            let found = lookup(word, tag, Some(languages)).or_else(|| {
                if tag == Hook
                    && (prefix.trim().is_empty() || prefix.trim_end().ends_with([';', '{']))
                {
                    lookup(word, Keyword, Some(languages))
                } else if tag == Keyword
                    && prefix.trim().is_empty()
                    && tail.trim().is_empty()
                    && word.chars().any(char::is_uppercase)
                {
                    lookup(word, Hook, Some(languages))
                } else {
                    None
                }
            });
            let Some(replacement) = found else { continue };
            if replacement == "from" && word == "form"
                || (replacement == "let" && word != "let" && !tail.contains('='))
            {
                continue;
            }
            if tag == Keyword
                && prefix.trim_end().ends_with('=')
                && !matches!(
                    replacement,
                    "match" | "async" | "await" | "function" | "new" | "typeof"
                )
            {
                continue;
            }
            previous = replacement;
            if replacement == word {
                continue;
            }
            output.text.push_str(&text[copied..start]);
            output.text.push_str(replacement);
            copied = i;
            if cfg.learn && word.chars().all(char::is_alphabetic) {
                let key = word.to_ascii_lowercase();
                if !output.learn.contains(&key) {
                    output.learn.push(key);
                }
            }
        }
        output.text.push_str(&text[copied..]);
    }
}

impl Engine {
    pub(super) fn with_code(
        &self,
        input: &str,
        cfg: &Settings,
        mode: Mode,
        sentence_start: bool,
    ) -> Correction {
        let mut output = Correction::default();
        let mut scanner = Scanner::default();
        for (i, line) in input.split_inclusive('\n').enumerate() {
            let trimmed = line.trim_start();
            if let Some((delimiter, _)) = &scanner.fence {
                if trimmed.starts_with(*delimiter) {
                    scanner = Scanner::default();
                    output.text.push_str(line);
                } else {
                    scanner.code(line, cfg, mode, &mut output);
                }
                continue;
            }
            if let Some(marker) = ["\x60\x60\x60", "~~~"]
                .into_iter()
                .find(|s| trimmed.starts_with(s))
            {
                let tag = trimmed[marker.len()..].trim().to_ascii_lowercase();
                let mut scope = BTreeSet::new();
                if tag.is_empty() {
                    scope = cfg.languages.clone();
                } else if let Some(language) = Language::fence(&tag)
                    && allowed(&cfg.languages, language)
                {
                    scope.insert(language);
                    if tag == "tsx" && cfg.languages.contains(&Ts) {
                        scope.insert(Ts);
                    }
                }
                scanner.fence = Some((marker, scope));
                output.text.push_str(line);
                continue;
            }
            if line.len() > 4096 {
                output.text.push_str(line);
                continue;
            }
            let mut first = sentence_start || i > 0;
            if scanner.until.is_some() || starts_code(line) {
                scanner.code(line, cfg, mode, &mut output);
                continue;
            }
            let mut inline = false;
            for piece in line.split_inclusive('\u{60}') {
                let part = piece.trim_end_matches('\u{60}');
                if inline {
                    Scanner::default().code(part, cfg, mode, &mut output);
                } else if let Some((intro, example)) = part.split_once(": ")
                    && !intro.is_empty()
                    && !protected_line(intro)
                    && (starts_code(example) || protected_line(example))
                {
                    let mut prose = self.prose(intro, cfg, mode, first);
                    output.text.push_str(&prose.text);
                    output.text.push_str(": ");
                    output.learn.append(&mut prose.learn);
                    scanner.code(example, cfg, mode, &mut output);
                } else if protected_line(part) || starts_code(part) {
                    scanner.code(part, cfg, mode, &mut output);
                } else if !part.is_empty() {
                    let mut prose = self.prose(part, cfg, mode, first);
                    output.text.push_str(&prose.text);
                    output.language = prose.language;
                    output.learn.append(&mut prose.learn);
                }
                if piece.ends_with('\u{60}') {
                    output.text.push('\u{60}');
                    inline = !inline;
                    first = false;
                    output.language = None;
                }
            }
        }
        output
    }
}
