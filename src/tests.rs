use super::engine::*;
use std::sync::LazyLock;
static ENGINE: LazyLock<Engine> = LazyLock::new(Engine::new);
fn full(text: &str) -> String {
    ENGINE
        .correct(text, &Settings::default(), Mode::Full, true)
        .text
}
#[test]
fn spelling() {
    for (input, output) in [
        (
            "превет саша я думаю что всё получится",
            "Привет, Саша, я думаю, что всё получится",
        ),
        (
            "я сегодян поеду к максиму в москву",
            "Я сегодня поеду к Максиму в Москву",
        ),
        ("я напсиал прогу на rust", "Я написал прогу на Rust"),
        ("если будешь дома напиши", "Если будешь дома, напиши"),
        (
            "я не приду потому что заболел",
            "Я не приду, потому что заболел",
        ),
        ("я знаю что ты думаешь", "Я знаю, что ты думаешь"),
        ("я провреил почту", "Я проверил почту"),
        (
            "helo alex i think we can finish it tomorow",
            "Hello, Alex, I think we can finish it tomorrow",
        ),
        ("hello wrold! how are you", "Hello world! How are you?"),
        ("hey alex how are you", "Hey, Alex! How are you?"),
        ("я знаю что случилось", "Я знаю, что случилось"),
        ("привет саша как дела", "Привет, Саша! Как дела?"),
        ("привет мир как дела", "Привет, мир! Как дела?"),
        ("привет  мир   как дела  ", "Привет,  мир!   Как дела?  "),
        ("привет, мир! как дела?", "Привет, мир! Как дела?"),
        (
            "dont worry but i think youre right",
            "Don't worry, but I think you're right",
        ),
        ("Привет, Саша! Как дела?", "Привет, Саша! Как дела?"),
        (
            "я сегодян обновил laravel и теперь у меня ошибка в UserController",
            "Я сегодня обновил Laravel и теперь у меня ошибка в UserController",
        ),
    ] {
        assert_eq!(full(input), output, "{input}");
        assert_eq!(full(output), output);
    }
}
#[test]
fn layout() {
    for (input, output) in [
        ("ghbdtn rfr ltkf", "Привет, как дела?"),
        ("руддщ цщкдв", "Hello world"),
        ("Ghbdtn", "Привет"),
    ] {
        assert_eq!(full(input), output);
    }
}
#[test]
fn boundaries() {
    let cfg = Settings::default();
    assert_eq!(
        ENGINE
            .correct("я думаю что сегодян ", &cfg, Mode::Boundary, true)
            .text,
        "я думаю что сегодня "
    );
    assert_eq!(
        ENGINE
            .correct("Я думаю что сегодня ", &cfg, Mode::Pause, true)
            .text,
        "Я думаю, что сегодня "
    );
    assert_eq!(
        ENGINE.correct("сегодян ", &cfg, Mode::Boundary, false).text,
        "сегодня "
    );
    assert_eq!(full("привет  \nпока  "), "Привет  \nПока  ");
}
#[test]
fn protected() {
    for raw in [
        "let x = helo();",
        "https://exmaple.com/a?q=123",
        "my_email@site.ru",
        "C:\\temp\\file.rs",
        "UserController",
        "cargo build --release",
        "превет_саша",
        "fn main() { }",
        "git status",
        "@sasha",
        "😀",
        "  ",
        "",
    ] {
        assert_eq!(full(raw), raw);
    }
}
#[test]
fn preferences() {
    let mut cfg = Settings {
        capitals: false,
        layout: false,
        punctuation: false,
        ..Default::default()
    };
    assert_eq!(
        ENGINE
            .correct("ghbdtn я думаю что сегодян", &cfg, Mode::Full, true)
            .text,
        "ghbdtn я думаю что сегодня"
    );
    cfg.words.insert("сегодян".into(), "".into());
    cfg.words.insert("слога".into(), "Sloga".into());
    assert_eq!(
        ENGINE.correct("сегодян слога", &cfg, Mode::Full, true).text,
        "сегодян Sloga"
    );
    cfg.enabled = false;
    assert_eq!(
        ENGINE.correct("сегодян слога", &cfg, Mode::Full, true).text,
        "сегодян слога"
    );
}

#[test]
fn persists_preferences_and_only_explicit_words() {
    use crate::App;
    let path =
        std::env::temp_dir().join(format!("sloga-{}-settings-test.json", std::process::id()));
    assert!(!path.exists());
    let app = App::new(Some(path.clone())).unwrap();
    let mut cfg = app.config();
    cfg.apps.insert("telegram.exe".into(), false);
    cfg.words.insert("ларка".into(), String::new());
    cfg.words.insert("тк".into(), "так как".into());
    app.set(cfg.clone()).unwrap();
    cfg.delay = 1000;
    app.set(cfg.clone()).unwrap();
    let restored = App::new(Some(path.clone())).unwrap();
    assert_eq!(cfg, restored.config());
    std::fs::remove_file(path).unwrap();
}

#[test]
fn conservative_suggestions_and_learning() {
    let cfg = Settings::default();
    let correction = ENGINE.correct("сегодян ", &cfg, Mode::Boundary, true);
    assert_eq!(correction.learn.as_deref(), Some("сегодян"));
    assert_eq!(
        ENGINE.correct("думаю что", &cfg, Mode::Pause, true).learn,
        None
    );
    assert_eq!(
        ENGINE
            .correct("ghbdtn ", &cfg, Mode::Boundary, true)
            .language,
        Some(0x419)
    );
    assert_eq!(
        ENGINE
            .correct("руддщ ", &cfg, Mode::Boundary, true)
            .language,
        Some(0x409)
    );
    assert_eq!(full("Я скоро буду"), "Я скоро буду");
    assert_eq!(full("привет саша как дела!"), "Привет, Саша, как дела!");
    assert_eq!(
        full("Саша, зайди в UserController"),
        "Саша, зайди в UserController"
    );
}
