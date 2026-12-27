//! Syntax-aware corrections for selected languages. Code never goes through
//! the prose spelling model, punctuation, or automatic layout conversion.
use super::{Correction, Engine, Mode, Settings, protected_line};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
#[cfg(test)]
mod tests;

// The UI, persisted settings and Markdown fences use the same identifiers.
macro_rules! catalog {
    ($($variant:ident => ($id:literal, $label:literal, $group:literal, $aliases:literal)),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
        pub enum Language {
            $(#[serde(rename=$id)] $variant,)+
        }
        pub const CATALOG: &[(&str, &str, &str, &str)] = &[
            $(($id, $label, $group, $aliases),)+
        ];
        impl Language {
            fn fence(label:&str)->Option<Self>{
                if label.is_empty(){return None;}
                $(if label==$id || label.eq_ignore_ascii_case($label) || $aliases.split_ascii_whitespace().any(|a|a.eq_ignore_ascii_case(label)){
                    return Some(Self::$variant);
                })+
                None
            }
        }
    };
}
catalog! {
    Php => ("php","PHP","web","php8 пхп"),
    Laravel => ("laravel","Laravel","web","blade ларавел ларавель"),
    Html => ("html","HTML","web","html5 htm xhtml"),
    Css => ("css","CSS","web","css3"),
    Js => ("js","JavaScript","web","javascript node nodejs mjs cjs джаваскрипт"),
    Ts => ("ts","TypeScript","web","typescript mts cts тайпскрипт"),
    React => ("react","React","web","jsx tsx reactjs реакт"),
    Vue => ("vue","Vue","web","vuejs vue3 вью"),
    Angular => ("angular","Angular","web","ng angularjs ангуляр"),
    Svelte => ("svelte","Svelte","web","sveltekit свелт"),
    Scss => ("scss","SCSS","web","sass"),
    Solidity => ("solidity","Solidity","web","sol ethereum"),
    Java => ("java","Java","general","jvm джава"),
    Python => ("python","Python","general","py py3 python3 пайтон питон"),
    CSharp => ("csharp","C#","general","cs dotnet .net c-sharp шарп"),
    Go => ("go","Go","general","golang голанг"),
    Ruby => ("ruby","Ruby","general","rb rails руби"),
    Scala => ("scala","Scala","general","скала"),
    Groovy => ("groovy","Groovy","general","gradle груви"),
    FSharp => ("fsharp","F#","general","fs fsx f-sharp"),
    VisualBasic => ("visualbasic","Visual Basic","general","vb vb.net vbnet vba бейсик"),
    Haskell => ("haskell","Haskell","general","hs haskell98 хаскель"),
    Elixir => ("elixir","Elixir","general","ex exs эликсир"),
    Clojure => ("clojure","Clojure","general","clj cljs cljc"),
    Erlang => ("erlang","Erlang","general","erl hrl эрланг"),
    Pascal => ("pascal","Pascal","general","delphi pas dpr objectpascal паскаль делфи"),
    Kotlin => ("kotlin","Kotlin","mobile","kt kts android котлин"),
    Swift => ("swift","Swift","mobile","swiftui ios свифт"),
    Dart => ("dart","Dart","mobile","flutter дарт флаттер"),
    ObjectiveC => ("objectivec","Objective-C","mobile","objc obj-c objective-c ios-objc"),
    Sql => ("sql","SQL","data","postgres postgresql sqlite mysql mssql tsql plsql"),
    R => ("r","R","data","rscript rstats"),
    Julia => ("julia","Julia","data","jl джулия"),
    Matlab => ("matlab","MATLAB","data","octave матлаб"),
    Fortran => ("fortran","Fortran","data","f90 f95 f03 f08 фортран"),
    Graphql => ("graphql","GraphQL","data","gql graphqls"),
    Bash => ("bash","Bash","scripts","sh shell zsh ksh bashrc шелл баш"),
    Powershell => ("powershell","PowerShell","scripts","ps1 pwsh psm1"),
    Lua => ("lua","Lua","scripts","luau луа"),
    Perl => ("perl","Perl","scripts","pl pm перл"),
    Gdscript => ("gdscript","GDScript","scripts","gd godot годот"),
    Rust => ("rust","Rust","systems","rs cargo раст"),
    C => ("c","C","systems","h си"),
    Cpp => ("cpp","C++","systems","cxx cc hpp cplusplus плюсы"),
    Zig => ("zig","Zig","systems","зиг"),
    Assembly => ("assembly","Assembly","systems","asm nasm x86 x64 ассемблер"),
    Dockerfile => ("dockerfile","Dockerfile","tools","docker containerfile докер"),
    Terraform => ("terraform","Terraform","tools","tf hcl opentofu терраформ"),
    Yaml => ("yaml","YAML","tools","yml compose k8s"),
    Cmake => ("cmake","CMake","tools","cmakelists.txt cmakelists"),
    Protobuf => ("protobuf","Protobuf","tools","proto proto3 grpc"),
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
                (Laravel, Php)
                    | (Ts | React | Vue | Angular | Svelte, Js)
                    | (Angular, Ts)
                    | (React | Vue | Angular | Svelte, Html)
                    | (Vue | Angular | Svelte | Scss, Css)
                    | (Cpp | ObjectiveC, C)
            )
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Keyword,
    Preprocessor,
    SqlClause,
    LispForm,
    Command,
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
        Python,
        Keyword,
        "assert async await break class continue def del elif else except finally from global import lambda nonlocal pass raise return try while with yield",
    ),
    (
        Python,
        Hook,
        "print isinstance enumerate sorted reversed zip range input setattr getattr super",
    ),
    (
        C,
        Keyword,
        "auto break case char const continue default double else enum extern float inline long register restrict return short signed sizeof static struct switch typedef union unsigned void volatile while",
    ),
    (
        C,
        Preprocessor,
        "include define error elif endif ifdef ifndef pragma undef",
    ),
    (
        Cpp,
        Keyword,
        "alignas alignof catch class constexpr consteval constinit const_cast decltype delete dynamic_cast explicit export friend mutable namespace noexcept nullptr operator private protected public reinterpret_cast requires static_assert static_cast template throw typename using virtual override",
    ),
    (
        CSharp,
        Keyword,
        "abstract async await base bool break byte case catch char checked class const continue decimal default delegate double else enum event explicit extern finally float foreach implicit interface internal lock long namespace object operator override params partial private protected public readonly record return sealed short static string struct switch throw typeof unchecked unsafe using virtual void volatile while yield",
    ),
    (
        Go,
        Keyword,
        "break case chan const continue default defer else fallthrough func goto import interface map package range return select struct switch type",
    ),
    (
        Kotlin,
        Keyword,
        "abstract actual annotation break catch class companion const continue data else enum expect external final finally fun import inline interface internal lateinit object open operator override package private protected public return sealed suspend tailrec throw typealias val var when while",
    ),
    (
        Swift,
        Keyword,
        "actor associatedtype async await break case catch class continue default defer deinit else enum extension fileprivate final func guard import init inout internal let mutating nonisolated open override private protocol public return static struct switch throw throws typealias var where while",
    ),
    (
        Dart,
        Keyword,
        "abstract async await break case catch class const continue default else enum export extends extension external factory final finally implements import interface late library mixin operator override part required return static switch throw typedef void while yield",
    ),
    (
        Ruby,
        Keyword,
        "alias begin break case class def defined else elsif ensure include module private protected public raise require require_relative rescue retry return unless until when while yield",
    ),
    (
        Sql,
        Keyword,
        "select insert update delete create alter drop truncate declare begin commit rollback explain grant revoke replace merge with",
    ),
    (
        Sql,
        SqlClause,
        "from where group order having limit offset inner outer left right full join cross union distinct values into returning between like except intersect partition fetch",
    ),
    (
        Bash,
        Keyword,
        "break case continue declare done echo elif else esac eval exec exit export false function local printf read readonly return select shift source then trap true unset until while",
    ),
    (
        Powershell,
        Keyword,
        "begin break catch class continue data dynamicparam else elseif enum exit filter finally foreach function param process return switch throw trap until using while",
    ),
    (
        Powershell,
        Command,
        "Get-ChildItem Get-Command Get-Content Get-Help Get-Item Get-Location Get-Member Get-Process Get-Service Get-Variable Select-Object Sort-Object Where-Object ForEach-Object Write-Host Write-Output Write-Verbose Write-Warning Write-Error Test-Path Out-File Format-List Format-Table",
    ),
    (
        Scala,
        Keyword,
        "abstract case catch class def else enum export extends final finally given implicit import inline lazy match object opaque override package private protected return sealed throw trait transparent type val var while yield",
    ),
    (
        Lua,
        Keyword,
        "break else elseif false function goto local repeat return then true until while",
    ),
    (R, Keyword, "break else function next repeat return while"),
    (R, Hook, "library require print summary source"),
    (
        Perl,
        Keyword,
        "continue elsif foreach given last local next package print printf require return state sub unless until while",
    ),
    (
        Haskell,
        Keyword,
        "class data default deriving else foreign import infix infixl infixr instance let module newtype qualified then type where",
    ),
    (
        Elixir,
        Keyword,
        "alias case catch cond def defmodule defp defmacro defstruct else import quote raise receive require rescue unless with",
    ),
    (
        Clojure,
        LispForm,
        "def defn defmacro defonce doseq fn let loop require recur when unless throw try catch finally println future binding comment",
    ),
    (
        ObjectiveC,
        Directive,
        "interface implementation import protocol property synthesize dynamic class selector autoreleasepool available optional required",
    ),
    (
        Julia,
        Keyword,
        "abstract begin break catch const continue else elseif export finally function global import local macro module mutable primitive quote return struct using where while",
    ),
    (
        Matlab,
        Keyword,
        "break case catch classdef continue else elseif enumeration events function global methods otherwise persistent properties return switch while",
    ),
    (
        Groovy,
        Keyword,
        "abstract break case catch class continue default else enum extends final finally implements import interface package private protected public return static switch throw trait void while",
    ),
    (
        Zig,
        Keyword,
        "align allowzero async await break catch comptime const continue defer else enum errdefer error export extern inline noalias noinline nosuspend opaque orelse packed pub resume return struct suspend switch test threadlocal try union unreachable usingnamespace while",
    ),
    (
        Assembly,
        Keyword,
        "section segment global extern public align push pop call jmp leave enter syscall test xor lea mov add sub cmp inc dec",
    ),
    (
        Fortran,
        Keyword,
        "program subroutine function implicit integer character complex contains module parameter dimension interface procedure intent logical allocate deallocate recursive result return select while print write",
    ),
    (
        FSharp,
        Keyword,
        "abstract and assert begin class default delegate elif else exception extern finally function inherit inline interface internal let match member module mutable namespace open override private public return static struct then type while with yield",
    ),
    (
        VisualBasic,
        Keyword,
        "class module imports public private protected friend shared sub function return integer boolean string double decimal select case catch finally throw inherits namespace interface implements partial property structure while delegate readonly overrides",
    ),
    (
        Pascal,
        Keyword,
        "array begin break case class const constructor destructor else except exports file finalization finally function implementation inherited initialization interface label library object packed private procedure program property protected public record repeat result return string then type unit until uses while with",
    ),
    (
        Solidity,
        Keyword,
        "abstract address assert break bytes constant constructor contract continue delete else emit enum error event external fallback function immutable import indexed interface internal library mapping memory modifier override payable pragma private public pure receive require return returns revert storage struct unchecked using view virtual while",
    ),
    (
        Erlang,
        Keyword,
        "after begin case catch else receive throw when",
    ),
    (
        Erlang,
        Preprocessor,
        "module export import include include_lib define record behaviour compile spec callback type",
    ),
    (
        Graphql,
        Keyword,
        "directive enum extend fragment implements input interface mutation query scalar schema subscription type union",
    ),
    (
        Gdscript,
        Keyword,
        "await break class class_name const continue elif else enum extends func match pass return signal static super while yield",
    ),
    (
        Gdscript,
        Directive,
        "export export_range onready tool warning_ignore",
    ),
    (
        Angular,
        Directive,
        "Component Directive Injectable Input NgModule Output Pipe ViewChild HostListener",
    ),
    (
        Angular,
        Attribute,
        "ngClass ngStyle ngFor ngIf ngSwitch ngModel routerLink",
    ),
    (
        Svelte,
        Hook,
        "onMount onDestroy beforeUpdate afterUpdate createEventDispatcher setContext getContext hasContext tick writable readable derived",
    ),
    (
        Scss,
        Directive,
        "mixin include extend function return forward import content each else while debug error warn",
    ),
    (
        Dockerfile,
        Keyword,
        "from add arg copy cmd entrypoint env expose healthcheck label onbuild run shell stopsignal user volume workdir",
    ),
    (
        Terraform,
        Keyword,
        "resource variable provider terraform locals module output data moved import lifecycle backend required_providers required_version",
    ),
    (
        Yaml,
        Property,
        "services version volumes networks dependencies environment container_name restart depends_on command ports image include stages variables jobs steps runs-on permissions workflow_dispatch branches resources metadata apiVersion template",
    ),
    (
        Cmake,
        Hook,
        "cmake_minimum_required project add_library add_executable add_subdirectory target_link_libraries target_include_directories target_compile_definitions find_package include_directories set_target_properties configure_file install option message include function foreach",
    ),
    (
        Protobuf,
        Keyword,
        "syntax message service returns package import optional repeated required enum reserved option oneof extensions extend string bytes stream",
    ),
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
    let lower = word.to_ascii_lowercase();
    for &(language, ty, words) in RULES {
        if ty != kind || languages.is_some_and(|s| !allowed(s, language)) {
            continue;
        }
        let token = if matches!(
            language,
            Sql | Dockerfile | VisualBasic | Pascal | Fortran | Assembly | Powershell
        ) && ty == Keyword
            || ty == SqlClause
        {
            lower.as_str()
        } else {
            word
        };
        for candidate in words.split_ascii_whitespace() {
            if candidate == token {
                return Some(candidate);
            }
            if !typo(token, candidate) {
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
            | "sealed"
            | "internal"
            | "suspend"
            | "inline"
            | "open"
            | "data"
            | "shared"
            | "partial"
            | "virtual"
            | "mutable"
            | "implicit"
    )
}

pub(super) fn starts_code(line: &str) -> bool {
    let s = line.trim_start();
    if s.is_empty() {
        return false;
    }
    if ["//", "/*", "<!--", "<?", "{{--", "@", "$", "--", ";", "%"]
        .iter()
        .any(|p| s.starts_with(p))
    {
        return true;
    }
    if let Some(after) = s.strip_prefix('(') {
        let form = after
            .split(|c: char| !c.is_ascii_alphanumeric())
            .next()
            .unwrap_or("");
        return lookup(form, LispForm, None).is_some();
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
    if head.contains('-') && lookup(head, Command, None).is_some() {
        return true;
    }
    if head.starts_with("v-") && lookup(head, Attribute, None).is_some() {
        return true;
    }
    if head == "php" && (rest.is_empty() || rest.starts_with("artisan")) {
        return true;
    }
    if rest.strip_prefix(':').is_some_and(|value| {
        lookup(head, Property, None).is_some()
            || value.trim_start().starts_with(['\'', '"', '[', '{'])
    }) {
        return true;
    }
    if rest.starts_with('!') && lookup(head, Macro, None).is_some() {
        return true;
    }
    if rest.is_empty() && lookup(head, Hook, None).is_some() {
        return true;
    }
    let Some(token) = lookup(head, Keyword, None) else {
        return false;
    };
    // Avoid classifying everyday prose like "will you come", "form a group"
    // or "I think" as code just because a large vocabulary is installed.
    if head != token
        && matches!(
            head.to_ascii_lowercase().as_str(),
            "asset"
                | "form"
                | "later"
                | "driving"
                | "dad"
                | "contact"
                | "indeed"
                | "backed"
                | "steam"
                | "sue"
                | "teh"
                | "adn"
                | "thi"
                | "the"
                | "taht"
                | "nad"
                | "new"
                | "and"
                | "or"
                | "not"
        )
        && head != "FORM"
    {
        return false;
    }
    if rest.is_empty()
        || s.contains([';', '"', '{', '}', '$', '=', ':', '(', ')', '[', ']', '*'])
        || head.chars().all(|c| c.is_ascii_uppercase())
        || !head.eq_ignore_ascii_case(token)
    {
        return true;
    }
    !matches!(
        token,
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
            | "and"
            | "or"
            | "not"
            | "when"
            | "then"
            | "until"
            | "with"
            | "where"
            | "after"
            | "before"
            | "open"
            | "use"
            | "try"
            | "next"
            | "begin"
            | "break"
            | "continue"
            | "read"
            | "write"
            | "print"
            | "repeat"
            | "test"
            | "set"
            | "get"
            | "list"
            | "file"
            | "data"
            | "message"
            | "source"
            | "select"
            | "return"
            | "true"
            | "false"
            | "call"
            | "user"
            | "run"
            | "copy"
            | "exit"
            | "module"
            | "delete"
            | "update"
            | "create"
            | "replace"
            | "add"
            | "drop"
            | "explain"
            | "procedure"
            | "function"
            | "class"
            | "input"
            | "output"
            | "program"
            | "result"
            | "query"
            | "label"
            | "library"
            | "include"
            | "service"
            | "public"
            | "long"
            | "short"
            | "union"
            | "friend"
            | "private"
            | "using"
            | "event"
            | "range"
            | "final"
            | "fun"
            | "late"
            | "part"
            | "done"
            | "local"
            | "process"
            | "given"
            | "last"
            | "state"
            | "foreign"
            | "events"
            | "leave"
            | "character"
            | "member"
            | "property"
            | "view"
            | "super"
            | "finally"
            | "else"
    )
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
        let mut sql_statement = false;
        let mut sql_sources = false;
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
            let preprocessor = rest.strip_prefix('#').is_some_and(|tail| {
                let name = tail
                    .split(|c: char| !c.is_ascii_alphabetic())
                    .next()
                    .unwrap_or("");
                text[..i].trim().is_empty() && lookup(name, Preprocessor, Some(languages)).is_some()
            });
            if rest.starts_with("//")
                || rest.starts_with("--")
                || (rest.starts_with('#')
                    && !preprocessor
                    && !rest.starts_with("#[")
                    && !rest.contains('{'))
                || (rest.starts_with(';')
                    && languages.len() == 1
                    && (languages.contains(&Assembly) || languages.contains(&Clojure)))
                || (rest.starts_with('%')
                    && languages.len() == 1
                    && (languages.contains(&Erlang) || languages.contains(&Matlab)))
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
            let left = prefix.trim_end();
            if left.is_empty() || left.ends_with(';') {
                sql_statement = allowed(languages, Sql)
                    && lookup(word, Keyword, Some(languages)).is_some_and(|w| {
                        matches!(
                            w,
                            "select"
                                | "update"
                                | "insert"
                                | "delete"
                                | "alter"
                                | "create"
                                | "with"
                                | "merge"
                        )
                    });
                sql_sources = false;
            }
            let tag = if left == "#" || (left == "-" && allowed(languages, Erlang)) {
                Some(Preprocessor)
            } else if left.ends_with('(')
                && allowed(languages, Clojure)
                && text.trim_start().starts_with('(')
            {
                Some(LispForm)
            } else if left.is_empty()
                && word.contains('-')
                && allowed(languages, Powershell)
                && lookup(word, Command, Some(languages)).is_some()
            {
                Some(Command)
            } else if sql_statement
                && !left.is_empty()
                && !left.ends_with(['.', ',', ';', '('])
                && !tail.trim_start().starts_with(['=', ':'])
                && prefix.ends_with(char::is_whitespace)
            {
                Some(SqlClause)
            } else if word.starts_with("v-") && prefix.trim().is_empty()
                || left.ends_with('*') && word.starts_with("ng")
            {
                Some(Attribute)
            } else if previous == "local"
                || previous == "let"
                    && word.starts_with('m')
                    && allowed(languages, Rust)
                    && !tail.trim_start().starts_with('=')
                    && typo(word, "mut")
            {
                Some(Keyword)
            } else {
                kind_at(prefix, tail, previous)
            };
            let prior = previous;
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
            if tag == Property
                && !left.is_empty()
                && prefix.contains('=')
                && !prefix.contains("<style")
            {
                // A JS/TS object key is not a CSS declaration or a YAML option.
                continue;
            }
            if tag == SqlClause {
                let prev = prior.to_ascii_lowercase();
                if tail.trim().is_empty()
                    || matches!(prev.as_str(), "from" | "join" | "as" | "into" | "where")
                {
                    continue;
                }
                if replacement == "from" {
                    if prev == "select" && !left.ends_with('*')
                        || sql_sources
                        || tail
                            .split_ascii_whitespace()
                            .next()
                            .is_some_and(|s| s.eq_ignore_ascii_case("from"))
                    {
                        continue;
                    }
                    sql_sources = true;
                } else if !sql_sources
                    && !matches!(
                        replacement,
                        "into" | "values" | "distinct" | "where" | "returning" | "union"
                    )
                {
                    continue;
                }
            }
            if replacement == "from"
                && word.eq_ignore_ascii_case("form")
                && tag != SqlClause
                && (word != "FORM" || !allowed(languages, Dockerfile))
                || (replacement == "let" && word != "let" && !tail.contains('='))
            {
                continue;
            }
            if tag == Keyword && prior == "local" && replacement != "function" {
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
            if replacement.eq_ignore_ascii_case(word) {
                continue;
            }
            output.text.push_str(&text[copied..start]);
            if word.chars().all(|c| c.is_ascii_uppercase()) {
                output.text.push_str(&replacement.to_ascii_uppercase());
            } else if word.starts_with(|c: char| c.is_ascii_uppercase())
                && replacement.as_bytes()[0].is_ascii_lowercase()
            {
                output
                    .text
                    .push(replacement.as_bytes()[0].to_ascii_uppercase() as char);
                output.text.push_str(&replacement[1..]);
            } else {
                output.text.push_str(replacement);
            }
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
    pub fn keywords_only(&self, text: &str, cfg: &Settings, mode: Mode) -> Correction {
        let mut output = Correction::default();
        Scanner::default().code(text, cfg, mode, &mut output);
        output
    }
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
            if cfg.layout
                && scanner.until.is_none()
                && self.layout_not_code(trimmed, cfg)
                && cfg.expand(line).is_none()
            {
                let mut prose = self.prose(line, cfg, mode, first);
                output.text.push_str(&prose.text);
                output.language = prose.language;
                output.joins += prose.joins;
                output.learn.append(&mut prose.learn);
                continue;
            }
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
                    output.joins += prose.joins;
                    output.learn.append(&mut prose.learn);
                    scanner.code(example, cfg, mode, &mut output);
                } else if protected_line(part) || starts_code(part) {
                    scanner.code(part, cfg, mode, &mut output);
                } else if !part.is_empty() {
                    let mut prose = self.prose(part, cfg, mode, first);
                    output.text.push_str(&prose.text);
                    output.language = prose.language;
                    output.joins += prose.joins;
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
