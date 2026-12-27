use super::*;
use std::sync::LazyLock;
static ENGINE: LazyLock<Engine> = LazyLock::new(Engine::new);
fn settings(langs: &[Language]) -> Settings {
    Settings {
        languages: langs.iter().copied().collect(),
        ..Default::default()
    }
}
fn fix(text: &str, cfg: &Settings) -> String {
    ENGINE.correct(text, cfg, Mode::Full, true).text
}

#[test]
fn language_specific_corrections() {
    for (lang, raw, corrected) in [
        (
            Php,
            "publci functoin getUser($id) { retrun $id; }",
            "public function getUser($id) { return $id; }",
        ),
        (
            Laravel,
            "@forech ($users as $user)",
            "@foreach ($users as $user)",
        ),
        (Laravel, "@endforecah", "@endforeach"),
        (Js, "cosnt value = 10;", "const value = 10;"),
        (Js, "lte active = true;", "let active = true;"),
        (React, "useSatte", "useState"),
        (Vue, "v-fi=\"active\"", "v-if=\"active\""),
        (
            Js,
            "asnyc funciton run() { retrun value; }",
            "async function run() { return value; }",
        ),
        (
            Ts,
            "export interafce User { readolny id: number; }",
            "export interface User { readonly id: number; }",
        ),
        (
            React,
            "const [i, setI] = useSatte(0);",
            "const [i, setI] = useState(0);",
        ),
        (
            React,
            "<button classNmae=\"x\" onClcik={send}>ok</button>",
            "<button className=\"x\" onClick={send}>ok</button>",
        ),
        (
            Vue,
            "<dvi v-fi=\"ready\" v-mdoel=\"text\"></dvi>",
            "<div v-if=\"ready\" v-model=\"text\"></div>",
        ),
        (
            Vue,
            "const props = definePorps();",
            "const props = defineProps();",
        ),
        (
            Java,
            "pulbic statci viod main(String[] args) {}",
            "public static void main(String[] args) {}",
        ),
        (
            Rust,
            "pub strcut Entry { value: i32 }",
            "pub struct Entry { value: i32 }",
        ),
        (
            Rust,
            "let result = macth value { _ => 0 };",
            "let result = match value { _ => 0 };",
        ),
        (Rust, "pritnln!(\"retrun\");", "println!(\"retrun\");"),
        (
            Html,
            "<butotn tpye=\"button\">Text</butotn>",
            "<button type=\"button\">Text</button>",
        ),
        (
            Css,
            ".box { dispaly: flex; backgroud-color: red; }",
            ".box { display: flex; background-color: red; }",
        ),
    ] {
        let cfg = settings(&[lang]);
        assert_eq!(fix(raw, &cfg), corrected, "{lang:?}: {raw}");
        assert_eq!(fix(corrected, &cfg), corrected);
        assert_eq!(fix(raw, &settings(&[])), raw, "no languages: {raw}");
    }
}

#[test]
fn guard_literals_identifiers_and_other_languages() {
    let cfg = settings(&[Php, Laravel, Ts, React, Rust, Vue, Java, Css, Html]);
    for raw in [
        "const retrun = 1;",
        "function retrun() {}",
        "let mut retrun = 42;",
        "return retrun;",
        "const object = { retrun: 12 };",
        "$retrun = $user->functoin();",
        "const x = retrun;",
        "console.log('retrun text');",
        "user.useSatte(3);",
        "let x = \"cosnt\"; // retrun foo",
        "// cosnt foo = 123;",
        "/* hello\nretrun 42;\n*/",
        "const log = \x60retrun text\x60;",
        "https://example.com/retrun",
        "npm run dev",
        "php artisan migrate",
        "fn main() { let x = 1; }",
        "// как дила",
        "const value = 'превет';",
        "const thing = { className: 'useSatte(' };",
    ] {
        assert_eq!(fix(raw, &cfg), raw);
    }
    assert_eq!(fix("useSatte(0)", &settings(&[Java])), "useSatte(0)");
    assert_eq!(
        fix("pub strcut Test {}", &settings(&[React])),
        "pub strcut Test {}"
    );
    let mut protected = cfg.clone();
    protected.fix_keywords = false;
    assert_eq!(
        fix("const val = useSatte(0);", &protected),
        "const val = useSatte(0);"
    );
    protected.fix_keywords = true;
    protected.words.insert("retrun".into(), String::new());
    assert_eq!(fix("retrun $id;", &protected), "retrun $id;");
}

#[test]
fn code_and_prose() {
    let cfg = settings(&[Laravel, React, Ts, Html, Css]);
    assert_eq!(
        fix("напши пример: retrun $id;", &cfg),
        "Напиши пример: return $id;"
    );
    assert_eq!(
        fix(
            "\x60\x60\x60php\nuseSatte(0);\nretrun $id;\n\x60\x60\x60",
            &cfg
        ),
        "\x60\x60\x60php\nuseSatte(0);\nreturn $id;\n\x60\x60\x60"
    );
    assert_eq!(
        fix("провреь \x60retrun $id;\x60 и напши ответ", &cfg),
        "Проверь \x60return $id;\x60 и напиши ответ"
    );
    assert_eq!(
        fix(
            "превет саша\n\x60\x60\x60php\nretrun $id;\n\x60\x60\x60\nя сегодян дома",
            &cfg
        ),
        "Привет, Саша\n\x60\x60\x60php\nreturn $id;\n\x60\x60\x60\nЯ сегодня дома"
    );
    assert_eq!(
        fix("\x60\x60\x60rust\nretrun value;\n\x60\x60\x60", &cfg),
        "\x60\x60\x60rust\nretrun value;\n\x60\x60\x60"
    );
    assert_eq!(
        fix("превет саша я думаю что всё получится", &cfg),
        "Привет, Саша, я думаю, что всё получится"
    );
    assert_eq!(
        ENGINE
            .correct("cosnt ", &cfg, Mode::ChatBoundary, true)
            .text,
        "const "
    );
    assert_eq!(
        ENGINE.correct("cosnt", &cfg, Mode::Pause, true).text,
        "cosnt"
    );
    assert_eq!(
        ENGINE.correct("retrun $x;", &cfg, Mode::Full, true).learn,
        ["retrun"]
    );
}

#[test]
fn catalog_is_consistent() {
    let mut ids = BTreeSet::new();
    for &(id, label, category, aliases) in CATALOG {
        assert!(ids.insert(id), "duplicate {id}");
        let variant: Language = serde_json::from_value(id.into()).unwrap();
        assert_eq!(serde_json::to_value(variant).unwrap(), id);
        assert!(matches!(
            category,
            "web" | "general" | "mobile" | "systems" | "data" | "tools" | "scripts"
        ));
        assert!(
            RULES.iter().any(|(lang, _, _)| *lang == variant),
            "missing {id}"
        );
        for alias in aliases.split_whitespace().chain([label, id]) {
            assert_eq!(
                Language::fence(&alias.to_ascii_lowercase()),
                Some(variant),
                "fence {alias}"
            );
        }
    }
    assert!(ids.len() >= 50);
}

#[test]
fn expanded_language_profiles() {
    let mut errors = Vec::new();
    for (lang, raw, corrected) in [
        (Python, "improt pathlib", "import pathlib"),
        (C, "#incldue <stdio.h>", "#include <stdio.h>"),
        (Cpp, "namesapce app {", "namespace app {"),
        (CSharp, "usign System;", "using System;"),
        (Go, "pacakge main", "package main"),
        (Kotlin, "suspedn fun run()", "suspend fun run()"),
        (
            Swift,
            "gaurd ready else { return }",
            "guard ready else { return }",
        ),
        (Dart, "mixni Visible {}", "mixin Visible {}"),
        (Ruby, "resuce IOError", "rescue IOError"),
        (
            Sql,
            "SELETC * FORM users WHEER id = 1",
            "SELECT * FROM users WHERE id = 1",
        ),
        (Bash, "exprot APP=dev", "export APP=dev"),
        (Powershell, "Get-ChlidItem .", "Get-ChildItem ."),
        (Scala, "impilcit val x = 1", "implicit val x = 1"),
        (Lua, "locla count = 1", "local count = 1"),
        (R, "librray(stats)", "library(stats)"),
        (Perl, "forecah my $v (@a)", "foreach my $v (@a)"),
        (Haskell, "moduel Main where", "module Main where"),
        (Elixir, "defmoduel Test do", "defmodule Test do"),
        (Clojure, "(dfen greet [x] x)", "(defn greet [x] x)"),
        (
            ObjectiveC,
            "@interafce User : NSObject",
            "@interface User : NSObject",
        ),
        (Julia, "mutbale struct Item", "mutable struct Item"),
        (Matlab, "classdfe Example", "classdef Example"),
        (Fortran, "IMPLCIIT NONE", "IMPLICIT NONE"),
        (Groovy, "abstarct class User {}", "abstract class User {}"),
        (Zig, "comptimee {", "comptime {"),
        (Assembly, "psuh eax", "push eax"),
        (FSharp, "memebr this.X = 1", "member this.X = 1"),
        (
            VisualBasic,
            "Publci Funciton User()",
            "Public Function User()",
        ),
        (Pascal, "procedrue Demo;", "procedure Demo;"),
        (Solidity, "contrcat Token {", "contract Token {"),
        (Erlang, "-moduel(app).", "-module(app)."),
        (Graphql, "mutatoin Update {", "mutation Update {"),
        (Gdscript, "@exprot var speed = 0", "@export var speed = 0"),
        (Angular, "@Componnet({})", "@Component({})"),
        (Svelte, "onMuont(() => {});", "onMount(() => {});"),
        (Scss, "@mixni card {}", "@mixin card {}"),
        (Dockerfile, "WORKIDR /app", "WORKDIR /app"),
        (
            Terraform,
            "resuorce \"a\" \"b\" {}",
            "resource \"a\" \"b\" {}",
        ),
        (Yaml, "servcies:", "services:"),
        (
            Cmake,
            "add_exectuable(app main.c)",
            "add_executable(app main.c)",
        ),
        (Protobuf, "messgae User {}", "message User {}"),
    ] {
        let result = fix(raw, &settings(&[lang]));
        if result != corrected {
            errors.push((lang, raw, result, corrected));
        }
    }
    assert!(errors.is_empty(), "{errors:#?}");
}
#[test]
fn comments_prose_and_identifiers() {
    let cfg = settings(&[
        Python, Sql, Kotlin, Cpp, CSharp, Bash, Yaml, Clojure, Powershell,
    ]);
    for line in [
        "def retrun(value):",
        "var functoin = 'improt sys'",
        "# improt os",
        "private string retrun = \"publicc\";",
        "SELECT form FROM users",
        "SELECT * FROM users -- WHREE status",
        "text: 'retrun'",
        "$retrun = 1",
        "printf(\"retrun\");",
        "class MyClas {}",
    ] {
        assert_eq!(fix(line, &cfg), line);
    }
    assert_eq!(
        fix("hello alex how are you", &cfg),
        "Hello, Alex! How are you?"
    );
    assert_eq!(
        fix("i think we can ship it tomorow", &cfg),
        "I think we can ship it tomorrow"
    );
    assert_eq!(
        fix("select * form users wheer active = 1", &cfg),
        "select * from users where active = 1"
    );
    assert_eq!(
        fix("\x60\x60\x60py\nimprot os\n\x60\x60\x60", &cfg),
        "\x60\x60\x60py\nimport os\n\x60\x60\x60"
    );
    assert_eq!(
        fix(
            "\x60\x60\x60py\nimprot os\n\x60\x60\x60",
            &settings(&[Java])
        ),
        "\x60\x60\x60py\nimprot os\n\x60\x60\x60"
    );
}
#[test]
fn all_profiles_together_preserve_ordinary_text() {
    let cfg = settings(
        &CATALOG
            .iter()
            .map(|(id, _, _, _)| Language::fence(id).unwrap())
            .collect::<Vec<_>>(),
    );
    for (input, expected) in [
        ("contact me tomorrow", "Contact me tomorrow"),
        ("later i will call", "Later I will call"),
        ("dad is here", "Dad is here"),
        ("last year i studied", "Last year I studied"),
        ("using this program", "Using this program"),
        ("я сегодян пишу на python", "Я сегодня пишу на Python"),
        ("привет мир как дела", "Привет, мир! Как дела?"),
        (
            "const obj = { servcies: [] };",
            "const obj = { servcies: [] };",
        ),
        ("const x = user.retrun;", "const x = user.retrun;"),
        ("/* retrun 0; */", "/* retrun 0; */"),
        ("# improt math", "# improt math"),
        ("#include <string>", "#include <string>"),
        (
            "SELECT 'SELETC' AS form FROM users;",
            "SELECT 'SELETC' AS form FROM users;",
        ),
    ] {
        assert_eq!(fix(input, &cfg), expected, "{input}");
    }
}
