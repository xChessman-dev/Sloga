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
