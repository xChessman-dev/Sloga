use super::engine::*;

// Use a disposable WebView with a recording bridge. No request goes to the
// real settings store, keyboard handler, Telegram or the default browser.
#[test]
#[ignore = "requires WebView2 on Windows"]
fn catalog_and_author_link() {
    use std::time::{Duration, Instant};
    use tao::{
        event::Event,
        event_loop::{ControlFlow, EventLoopBuilder},
        platform::{run_return::EventLoopExtRunReturn, windows::EventLoopBuilderExtWindows},
        window::WindowBuilder,
    };
    let mut events = EventLoopBuilder::<String>::with_user_event()
        .with_any_thread(true)
        .build();
    let win = WindowBuilder::new()
        .with_title("Sloga UI test")
        .with_visible(false)
        .build(&events)
        .unwrap();
    let proxy = events.create_proxy();
    let mut context = wry::WebContext::new(Some(
        std::env::temp_dir().join("SlogaPreview").join("Catalog"),
    ));
    let web = wry::WebViewBuilder::new_with_web_context(&mut context)
        .with_html(crate::page_html(Theme::Light).unwrap())
        .with_navigation_handler(|s| s == "about:blank" || s.starts_with("data:text/html"))
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_ipc_handler(move |message| {
            let _ = proxy.send_event(message.into_body());
        })
        .build(&win)
        .unwrap();
    let end = Instant::now() + Duration::from_secs(12);
    let mut author = false;
    let mut saved = Vec::new();
    let mut themes = Vec::new();
    let mut report = None;
    events.run_return(|event,_,flow|{
        *flow=ControlFlow::WaitUntil(Instant::now()+Duration::from_millis(100));
        if Instant::now()>end{*flow=ControlFlow::Exit;return;}
        if let Event::UserEvent(data)=event {
            match serde_json::from_str::<crate::Request>(&data){
                Ok(crate::Request::Ready)=>{
                    let state=serde_json::json!({"cfg":Settings{motion:false,..Settings::default()},"available":true});
                    let example=serde_json::to_string(CHAT_SAMPLE).unwrap();
                    web.evaluate_script(&format!("window.receive({state});window.testDraft={example};")).unwrap();
                    web.evaluate_script(r#"
                       (()=>{
                         const author=document.getElementById('author');
                         author.click();
                         const search=document.getElementById('find-language');
                         const input=value=>{
                           search.value=value;
                           search.dispatchEvent(new Event('input'));
                           return [...document.querySelectorAll('[data-tech]:not([hidden])')].map(el=>el.dataset.tech);
                         };
                         const queries=['.py','C++','питон','Rust','шарп','zzzzzz'].map(input);
                         input('.py');
                         document.getElementById('select-all').click();
                         input('');
                         document.getElementById('category').value='mobile';
                         document.getElementById('category').dispatchEvent(new Event('change'));
                         document.getElementById('select-all').click();
                         document.getElementById('clear-filters').click();
                         document.getElementById('select-all').click();
                         const looks=['dark','light'].map(theme=>{
                            document.querySelector('[data-look='+theme+']').click();
                            return [document.documentElement.dataset.theme,
                              document.querySelector('#themes [aria-pressed=true]').dataset.look,
                              getComputedStyle(document.querySelector('.sky.night')).display!=='none',
                              getComputedStyle(document.querySelector('.sky:not(.night)')).display!=='none'];
                         });
                         window.receive({check:'changed',pasted:true});
                         const openPage=id=>document.querySelector('[data-page="'+id+'"]').click();
                         openPage('stats');
                         const bars=document.querySelectorAll('#chart i').length;
                         openPage('settings');
                         const speeds=['instant','fast','calm','manual','adaptive'].map(speed=>{
                           document.querySelector('[data-speed="'+speed+'"]').click();
                           const panel=document.getElementById('manual-delays');
                           const active=document.querySelector('[data-speed][aria-pressed=true]').dataset.speed;
                           return [active,panel.hidden,document.getElementById(panel.hidden?'speed-other':'delay-value').textContent];
                         });
                         const marker=getComputedStyle(document.querySelector('summary')).listStyleType;
                         const startup=document.querySelector('#startup').getAttribute('aria-checked');
                         openPage('apps');
                         const profile=document.querySelector('[data-exe="telegram.exe"]').closest('.setting').querySelector('select').value;
                         openPage('home');
                         window.testReport={speeds,bars,marker,startup,profile,
                            href:author.href,credit:author.textContent,icons:author.querySelectorAll('svg,img').length,
                            status:document.querySelector('#app-list [role=status]').textContent,
                            category:getComputedStyle(document.getElementById('category')).appearance,queries,looks
                         };
                         const box=document.getElementById('editor');
                         box.value=window.testDraft;
                         box.setSelectionRange(box.value.length,box.value.length);
                         box.dispatchEvent(new InputEvent('input',{inputType:'insertFromPaste'}));
                       })()
                    "#).unwrap();
                }
                Ok(crate::Request::Author)=>author=true,
                Ok(crate::Request::Correct{id,input,mode,start,..})=>{
                    assert!(matches!(mode.as_str(),"paste"|"all"));
                    let result=ENGINE.correct(&input,&Settings{code:false,..Settings::default()},Mode::Full,start);
                    let msg=serde_json::json!({"id":id,"result":result});
                    web.evaluate_script(&format!("window.receive({msg});")).unwrap();
                    if mode=="paste"{
                        assert_eq!(input,CHAT_SAMPLE);
                        web.evaluate_script("window.testReport.automatic=document.getElementById('result').textContent;document.getElementById('apply').click();").unwrap();
                    }else{
                        assert_eq!(input,CHAT_RESULT);
                        web.evaluate_script("window.testReport.manual=document.getElementById('result').textContent;window.ipc.postMessage(JSON.stringify(window.testReport));").unwrap();
                    }
                }
                Ok(crate::Request::Save{cfg})=>{themes.push(cfg.theme);saved.push(cfg.languages);},
                _=>{report=serde_json::from_str::<serde_json::Value>(&data).ok();*flow=ControlFlow::Exit;}
            }
        }
    });
    let report = report.expect("UI did not respond");
    assert!(author);
    assert_eq!(report["bars"], 7);
    assert_eq!(report["marker"], "none");
    assert_eq!(report["startup"], "false");
    assert_eq!(report["profile"], "chat");
    assert_eq!(report["automatic"], "Исправлено");
    assert_eq!(report["manual"], "Уже исправлено");
    assert!(
        report["status"]
            .as_str()
            .unwrap()
            .ends_with("Вставка. Исправлено")
    );
    assert_eq!(report["href"], "https://t.me/xchessman");
    assert_eq!(report["credit"], "by xChessman");
    assert_eq!(report["icons"], 0);
    assert_eq!(report["category"], "base-select");
    assert_eq!(
        report["queries"],
        serde_json::json!([["python"], ["cpp"], ["python"], ["rust"], ["csharp"], []])
    );
    assert_eq!(
        report["looks"],
        serde_json::json!([
            ["dark", "dark", true, false],
            ["light", "light", false, true]
        ])
    );
    assert_eq!(saved.len(), 10);
    assert_eq!(
        report["speeds"],
        serde_json::json!([
            ["instant", true, "90 мс"],
            ["fast", true, "220 мс"],
            ["calm", true, "800 мс"],
            ["manual", false, "850 мс"],
            ["adaptive", true, "150–470 мс"]
        ])
    );
    assert_eq!(themes[3..5], [Theme::Dark, Theme::Light]);
    assert!(saved[0].contains(&Language::Python) && saved[0].contains(&Language::Laravel));
    assert!(saved[1].contains(&Language::Swift) && saved[1].contains(&Language::Python));
    assert_eq!(saved[2].len(), CATALOG.len());
}
use std::sync::LazyLock;
static ENGINE: LazyLock<Engine> = LazyLock::new(Engine::new);

pub(crate) const CHAT_SAMPLE: &str = "Да, блин привет как у тебя дела? \\\nПривет, как дела? \\\nА ыт, что думал мы не придём? \\\nНу крч хзщ когда идти, но с другой стороны зачем";
pub(crate) const CHAT_RESULT: &str = "Да, блин, привет! Как у тебя дела? \\\nПривет, как дела? \\\nА ты что думал, мы не придём? \\\nНу, крч, хз, когда идти, но, с другой стороны, зачем?";
#[test]
fn informal_multiline_prompt() {
    let (input, expected) = (CHAT_SAMPLE, CHAT_RESULT);
    for code in [false, true] {
        let cfg = Settings {
            code,
            ..Default::default()
        };
        for mode in [Mode::Full, Mode::Pause] {
            for newline in ["\n", "\r\n", " \\\n"] {
                let before = input.replace(" \\\n", newline);
                let after = expected.replace(" \\\n", newline);
                let fixed = ENGINE.correct(&before, &cfg, mode, true);
                assert_eq!(fixed.text, after, "code={code}");
                assert_eq!(
                    ENGINE.correct(&after, &cfg, mode, true).text,
                    after,
                    "must be idempotent"
                );
            }
        }
    }
}

#[test]
fn punctuation_keys_in_layout_are_dictionary_checked() {
    for (input, expected) in [
        ("gj;fkeqcnf", "Пожалуйста"),
        ("ghbdtn, rfr ltkf?", "Привет, как дела?"),
        (";bpym", "Жизнь"),
        ("[jhjij", "Хорошо"),
        (",eltn", "Будет"),
        ("k.,k.", "Люблю"),
        ("ctujlyz", "Сегодня"),
        ("hello, world!", "Hello, world!"),
        ("hello.", "Hello."),
        ("example.com", "example.com"),
        ("don't", "Don't"),
        ("[test]", "[test]"),
        ("const text = 'gj;fkeqcnf';", "const text = 'gj;fkeqcnf';"),
    ] {
        assert_eq!(full(input), expected, "{input}");
    }
}

#[test]
fn layout_phrases_work_on_space_and_pause() {
    let mut failures = Vec::new();
    for (input, when_typed, full, lang) in [
        (
            "ghbdtn rfr ltkf ",
            "Привет как дела ",
            "Привет, как дела? ",
            0x419,
        ),
        ("руддщ цщкдв ", "Hello world ", "Hello world ", 0x409),
        ("рщц фку нщг ", "How are you ", "How are you? ", 0x409),
        ("ш фь рщьу ", "I am home ", "I am home ", 0x409),
        ("z nt,z k.,k. ", "Я тебя люблю ", "Я тебя люблю ", 0x419),
        (
            "rfr e nt,z ltkf ",
            "Как у тебя дела ",
            "Как у тебя дела? ",
            0x419,
        ),
        ("z yt pyf. ", "Я не знаю ", "Я не знаю ", 0x419),
        ("ns ult ", "Ты где ", "Ты где? ", 0x419),
        ("'nj ntcn ", "Это тест ", "Это тест ", 0x419),
        (
            "руддщ рщц фку нщг ",
            "Hello how are you ",
            "Hello, how are you? ",
            0x409,
        ),
        ("rfr ns ", "Как ты ", "Как ты? ", 0x419),
        (
            "ghbdtn  rfr  ltkf ",
            "Привет  как  дела ",
            "Привет,  как  дела? ",
            0x419,
        ),
        ("vyt [jhjij ", "Мне хорошо ", "Мне хорошо ", 0x419),
        ("xnj nj yt nj ", "Что-то не то ", "Что-то не то ", 0x419),
    ] {
        for mode in [Mode::Boundary, Mode::ChatBoundary, Mode::Pause, Mode::Full] {
            let result = ENGINE.correct(input, &Settings::default(), mode, true);
            let expected = if matches!(mode, Mode::Boundary | Mode::ChatBoundary) {
                when_typed
            } else {
                full
            };
            if result.text != expected || result.language != Some(lang) {
                failures.push((input, expected, result.text, result.language));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn layout_phrases_stop_at_language_and_code_boundaries() {
    let cfg = Settings::default();
    for text in [
        "I need help ",
        "Hello world ",
        "API SQL HTML ",
        "GitHub Sloga ",
        "Yes, we can ",
        "Всё хорошо ",
        "My name is Alex ",
        "let test = 'ghbdtn rfr'; ",
        "test@example.com ",
        "https://host/ghbdtn ",
    ] {
        let c = ENGINE.correct(text, &cfg, Mode::Boundary, true);
        assert_eq!(c.text, text, "{text}");
        assert_eq!(c.language, None);
    }
    let edit = ENGINE.correct("I use Rust ghbdtn rfr ltkf ", &cfg, Mode::Boundary, true);
    assert_eq!(edit.text, "I use Rust привет как дела ");
    assert_eq!(edit.language, Some(0x419));
    let edit = ENGINE.correct("ghbdtn rfr ltkf GitHub", &cfg, Mode::Pause, true);
    assert_eq!(edit.language, None);
    assert!(edit.text.ends_with("GitHub"));
    let off = Settings {
        layout: false,
        capitals: false,
        spelling: false,
        punctuation: false,
        ..Default::default()
    };
    assert_eq!(
        ENGINE.correct("z nt,z k.,k.", &off, Mode::Full, true).text,
        "z nt,z k.,k."
    );
    let plain = Settings {
        code: false,
        ..cfg.clone()
    };
    assert_eq!(
        ENGINE.correct("[jhjij", &plain, Mode::Full, true).text,
        "Хорошо"
    );
    assert_eq!(
        ENGINE.correct("vyt [jhjij", &plain, Mode::Full, true).text,
        "Мне хорошо"
    );
    assert_eq!(
        ENGINE.correct("что то", &plain, Mode::Boundary, true).joins,
        1
    );
    let mut dict = cfg;
    dict.words.insert("ghbdtn".into(), String::new());
    assert_eq!(
        ENGINE
            .correct("ghbdtn rfr ltkf ", &dict, Mode::Boundary, true)
            .text,
        "ghbdtn как дела "
    );
}

#[test]
fn hyphens_in_prose_and_counterexamples() {
    let mut failures = Vec::new();
    for (input, expected) in [
        ("что то не то", "Что-то не то"),
        ("у меня что то есть", "У меня что-то есть"),
        ("ну ка что то покажи", "Ну-ка что-то покажи"),
        ("по моему плану", "По моему плану"),
        ("кое как", "Кое-как"),
        ("что-нибудь", "Что-нибудь"),
        ("что нибудь", "Что-нибудь"),
        ("чтото не то", "Что-то не то"),
        ("что-то не то", "Что-то не то"),
        ("а ну ка", "А ну-ка"),
        ("ну ка покажи", "Ну-ка покажи"),
        ("ну как дела", "Ну как дела"),
        ("я знаю что то интересное", "Я знаю что-то интересное"),
        (
            "я думаю что то решение верное",
            "Я думаю, что то решение верное",
        ),
        ("я знаю что то же самое", "Я знаю, что то же самое"),
        ("типа того", "Типа того"),
        ("как будто", "Как будто"),
        ("кто то пришёл", "Кто-то пришёл"),
        ("где то там", "Где-то там"),
        ("когда нибудь", "Когда-нибудь"),
        ("какой либо", "Какой-либо"),
        ("почему то не работает", "Почему-то не работает"),
        ("всё таки получилось", "Всё-таки получилось"),
        ("из за дождя", "Из-за дождя"),
        ("из под стола", "Из-под стола"),
        ("кое что", "Кое-что"),
        ("кое с кем", "Кое с кем"),
        ("по русски", "По-русски"),
        ("по моему мнению", "По моему мнению"),
        ("во первых", "Во-первых"),
        ("скажи ка", "Скажи-ка"),
        ("что  то", "Что  то"),
        ("что, то", "Что, то"),
        ("что то, где то", "Что-то, где-то"),
        ("что\u{a0}то", "Что-то"),
        ("const text = 'что то';", "const text = 'что то';"),
        ("https://example.com/что-то", "https://example.com/что-то"),
    ] {
        for source in [input, expected] {
            let result = full(source);
            if result != expected {
                failures.push((source, expected, result));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
    let cfg = Settings {
        spelling: false,
        ..Default::default()
    };
    assert_eq!(
        ENGINE.correct("что то", &cfg, Mode::Full, true).text,
        "Что то"
    );
}

#[test]
#[ignore = "optional engine CPU sample, no windows or input hooks"]
fn engine_load_sample() {
    if std::env::var("SLOGA_MEASURE").as_deref() != Ok("1") {
        return;
    }
    use std::time::{Duration, Instant};
    let app = crate::App::new(None).unwrap();
    let mut cfg = app.config();
    cfg.personalize = true;
    app.set(cfg).unwrap();
    let cases = [
        ("ghbdtn rfr ltkf ", "Привет, как дела? "),
        ("что то не то", "Что-то не то"),
        ("я думаю что всё получится", "Я думаю, что всё получится"),
        ("Z nt,z k.,k. ", "Я тебя люблю "),
        ("превет как дела?", "Привет, как дела?"),
        ("рщц фку нщг ", "How are you? "),
        ("из за дождя", "Из-за дождя"),
        ("кто то пришёл", "Кто-то пришёл"),
        ("как у тебя дела", "Как у тебя дела?"),
        ("ну ка покажи", "Ну-ка покажи"),
    ];
    let clock = Instant::now();
    let start = crate::tests::cpu_time();
    let mut cost = Duration::ZERO;
    for n in 0..100 {
        let (raw, expected) = cases[n % cases.len()];
        let at = Instant::now();
        let cfg = app.config().for_program("telegram.exe");
        let actual = app.engine.correct_input(raw, &cfg, Mode::Pause, true, 0);
        assert_eq!(actual.text, expected);
        std::hint::black_box(app.engine.suggest(&actual.text, &cfg));
        cost += at.elapsed();
        std::thread::sleep(
            (clock + Duration::from_millis((n + 1) as u64 * 100))
                .saturating_duration_since(Instant::now()),
        );
    }
    let elapsed = clock.elapsed().as_secs_f64();
    let cpu = (crate::tests::cpu_time() - start).as_secs_f64();
    let cores = std::thread::available_parallelism().unwrap().get();
    eprintln!(
        "100 checks in {elapsed:.2}s, engine CPU {cpu:.4}s over {cores} logical processors = {:.4}%, mean processing {:.3}ms",
        cpu * 100. / elapsed / cores as f64,
        cost.as_secs_f64() * 10.
    );
}
pub(crate) fn cpu_time() -> std::time::Duration {
    use windows::Win32::{
        Foundation::FILETIME,
        System::Threading::{GetCurrentProcess, GetProcessTimes},
    };
    let [mut created, mut exited, mut kernel, mut user] = [FILETIME::default(); 4];
    unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    }
    .unwrap();
    let ticks = |t: FILETIME| ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64;
    std::time::Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
}
fn full(text: &str) -> String {
    ENGINE
        .correct(text, &Settings::default(), Mode::Full, true)
        .text
}
#[test]
fn conversation_rules_are_scoped() {
    assert_eq!(full("перевет как дела?"), "Привет, как дела?");
    assert_eq!(full("перевет ка кдела?"), "Привет, как дела?");
    for (input, expected) in [
        (
            "с другой стороны дома есть вход",
            "С другой стороны дома есть вход",
        ),
        (
            "с другой стороны я не против",
            "С другой стороны, я не против",
        ),
        ("ну да", "Ну да"),
        ("ну крч я дома", "Ну, крч, я дома"),
        ("короче чем обычно", "Короче чем обычно"),
        ("ты что думал мы не придём?", "Ты что думал, мы не придём?"),
        ("он пишет что нет правок", "Он пишет, что нет правок"),
        (
            "он опят ничего не исправляет",
            "Он опять ничего не исправляет",
        ),
        ("много опят", "Много опят"),
        ("я не знаю зачем", "Я не знаю, зачем"),
        ("привет как дела\nкак ты", "Привет, как дела?\nКак ты?"),
        ("C:\\src\\hello.rs", "C:\\src\\hello.rs"),
    ] {
        assert_eq!(full(input), expected, "{input}");
    }
    let cfg = Settings {
        punctuation: false,
        spelling: false,
        ..Default::default()
    };
    assert_eq!(
        ENGINE.correct(CHAT_SAMPLE, &cfg, Mode::Full, true).text,
        CHAT_SAMPLE
    );
}
#[test]
fn misplaced_space_in_a_question() {
    for mode in [Mode::Full, Mode::Pause] {
        for input in [
            "Привет, мир ка кдела?",
            "привет мир ка кдела",
            "Привет, мир какд ела?",
            "Привет, мир как дела?",
            "Привет, мир! Как дела?",
        ] {
            let result = ENGINE.correct(input, &Settings::default(), mode, true);
            assert_eq!(result.text, "Привет, мир! Как дела?", "{input}");
            assert!(result.learn.is_empty());
        }
    }
}

#[test]
fn spacing_runs_before_spelling_and_keeps_real_separators() {
    let mut cfg = Settings::default();
    for level in [Level::Careful, Level::Smart, Level::Maximum] {
        cfg.level = level;
        for mode in [Mode::Boundary, Mode::ChatBoundary] {
            let edit = ENGINE.correct("Привет, мир ка кдела ", &cfg, mode, true);
            assert_eq!(edit.text, "Привет, мир как дела ");
            assert!(edit.learn.is_empty());
            assert_eq!(
                ENGINE.correct(&edit.text, &cfg, Mode::Pause, true).text,
                "Привет, мир! Как дела? "
            );
        }
    }
    cfg.level = Level::Smart;
    for (before, after) in [
        ("Ка кдела?", "Как дела?"),
        ("Приве тмир ка кдела?", "Привет мир как дела?"),
        ("какд ела", "как дела"),
        ("ка  кдела", "как  дела"),
        ("ка\u{a0}кдела?", "как\u{a0}дела?"),
        ("чт онового", "что нового"),
        ("hell oworld!", "hello world!"),
    ] {
        assert_eq!(
            ENGINE.repair_spaces(before, &cfg, Mode::Full),
            after,
            "{before}"
        );
    }
    for unchanged in [
        "как дела",
        "не знаю",
        "что бы",
        "на работу",
        "ка, кдела",
        "ка\tкдела",
        "ка\nкдела",
        "ка Кдела",
        "ка кдела.ru",
        "ка @кдела",
        "ка кдела_1",
    ] {
        assert_eq!(ENGINE.repair_spaces(unchanged, &cfg, Mode::Full), unchanged);
    }
    cfg.words.insert("кдела".into(), String::new());
    assert_eq!(full("let msg = 'ка кдела'"), "let msg = 'ка кдела'");
    assert_eq!(
        ENGINE.correct("Ка кдела?", &cfg, Mode::Full, true).text,
        "Ка кдела?"
    );
    cfg.words.clear();
    cfg.spelling = false;
    assert_eq!(
        ENGINE.correct("Ка кдела?", &cfg, Mode::Full, true).text,
        "Ка кдела?"
    );
}

#[test]
fn restore_words_in_context() {
    let pairs = [
        (
            "ривет саша я сгодня хочу написат письмо",
            "Привет, Саша, я сегодня хочу написать письмо",
        ),
        ("ривет", "Привет"),
        ("привт", "Привет"),
        ("сгодня", "Сегодня"),
        ("спсибо", "Спасибо"),
        ("пжалуйста", "Пожалуйста"),
        ("рабтает", "Работает"),
        ("я хочу написат", "Я хочу написать"),
        ("я сегодн работаю", "Я сегодня работаю"),
        ("она пришл домой", "Она пришла домой"),
        ("мы поехал домой", "Мы поехали домой"),
        ("ты работаеш", "Ты работаешь"),
        ("она вчера работал", "Она вчера работала"),
        ("они пришел домой", "Они пришли домой"),
        ("мы смотрит фильм", "Мы смотрим фильм"),
        ("она написала письмо", "Она написала письмо"),
        ("они уже закончил проект", "Они уже закончили проект"),
        ("хочу сделат это", "Хочу сделать это"),
        ("я хочу прочитат книгу", "Я хочу прочитать книгу"),
        ("он уже написал", "Он уже написал"),
        ("я была дома", "Я была дома"),
        ("без ошибка", "Без ошибки"),
        ("он подошёл к дом", "Он подошёл к дому"),
        ("новый книга", "Новая книга"),
        ("красивая письмо", "Красивое письмо"),
        ("he write code", "He writes code"),
        ("they writes code", "They write code"),
        ("ello alex", "Hello, Alex"),
        ("thank you for the messge", "Thank you for the message"),
        ("я работю дома", "Я работаю дома"),
        ("ривет как дела", "Привет, как дела?"),
        ("ты пришла домой", "Ты пришла домой"),
        ("я буду работать", "Я буду работать"),
    ];
    let mut failures = Vec::new();
    for (input, expected) in pairs {
        let actual = full(input);
        if actual != expected {
            failures.push((input, actual, expected));
        }
        let again = full(expected);
        if again != expected {
            failures.push((expected, again, expected));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn levels_are_distinct_and_optional() {
    let check = |word: &str, level| {
        ENGINE
            .correct(
                word,
                &Settings {
                    level,
                    ..Default::default()
                },
                Mode::Full,
                true,
            )
            .text
    };
    assert_eq!(Settings::default().level, Level::Smart);
    assert_eq!(check("мы поехал домой", Level::Careful), "Мы поехал домой");
    assert_eq!(check("мы поехал домой", Level::Smart), "Мы поехали домой");
    assert_eq!(check("сгдня", Level::Smart), "Сгдня");
    assert_eq!(check("сгдня", Level::Maximum), "Сегодня");
    for level in [Level::Careful, Level::Smart, Level::Maximum] {
        for word in [
            "щас",
            "крч",
            "спс",
            "норм",
            "UserService",
            "https://example.com",
            "name@mail.com",
            "let a = 1;",
            "fn main() {}",
        ] {
            assert_eq!(check(word, level), word);
        }
    }
    let mut cfg = Settings {
        spelling: false,
        ..Default::default()
    };
    assert_eq!(
        ENGINE
            .correct("мы поехал ривет", &cfg, Mode::Full, true)
            .text,
        "Мы поехал ривет"
    );
    cfg.spelling = true;
    cfg.words.insert("ривет".to_string(), String::new());
    assert_eq!(
        ENGINE.correct("ривет", &cfg, Mode::Full, true).text,
        "ривет"
    );
    assert_eq!(
        ENGINE
            .correct("я хочу написат", &cfg, Mode::Pause, true)
            .text,
        "Я хочу написат"
    );
    assert_eq!(
        ENGINE
            .correct("я хочу написат ", &cfg, Mode::ChatBoundary, true)
            .text,
        "Я хочу написать "
    );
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
fn chat_typos_and_questions() {
    for (input, expected) in [
        ("в тг прохо работает", "В тг плохо работает"),
        (
            "проверь пунктуцию и исправления",
            "Проверь пунктуацию и исправления",
        ),
        ("првет кка длеа", "Привет, как дела?"),
        ("привет как дила", "Привет, как дела?"),
        ("превет как у тебя дла", "Привет, как у тебя дела?"),
        (
            "привет как дела что делаешь",
            "Привет, как дела? Что делаешь?",
        ),
        ("саш как дела", "Саш, как дела?"),
        ("как у тебя дела сегодня", "Как у тебя дела сегодня?"),
        (
            "подскажи пожалуйста когда ты будешь дома",
            "Подскажи, пожалуйста, когда ты будешь дома",
        ),
        ("я надеюсь что ты придеш", "Я надеюсь, что ты придёшь"),
        ("привет как ты там", "Привет, как ты там?"),
        (
            "я хочу узнать как у тебя дела",
            "Я хочу узнать, как у тебя дела",
        ),
        ("он спросил как дела", "Он спросил, как дела"),
        ("может быть завтра", "Может быть, завтра"),
        ("ты сегодян будеш дома", "Ты сегодня будешь дома?"),
        ("я думаю что прохо написал", "Я думаю, что плохо написал"),
        (
            "вот ссылка https://example.com/a_b",
            "Вот ссылка https://example.com/a_b",
        ),
    ] {
        assert_eq!(full(input), expected, "{input}");
        assert_eq!(full(expected), expected, "second pass: {input}");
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
fn chat_boundaries_and_partial_words() {
    let settings = Settings::default();
    let check = |input: &str, mode| ENGINE.correct(input, &settings, mode, true);
    assert_eq!(
        check("я провреил сегодян почту ", Mode::ChatBoundary).text,
        "Я проверил сегодня почту "
    );
    assert_eq!(check("я сегодн", Mode::Pause).text, "Я сегодн");
    assert_eq!(check("Я сегодн ", Mode::ChatBoundary).text, "Я сегодня ");
    assert_eq!(
        check("Я думаю что всё хорошо ", Mode::ChatBoundary).text,
        "Я думаю что всё хорошо "
    );
    assert_eq!(
        check("Я думаю что всё хорошо ", Mode::Pause).text,
        "Я думаю, что всё хорошо "
    );
    assert_eq!(
        check("fn main() { let x = true; }", Mode::ChatBoundary).text,
        "fn main() { let x = true; }"
    );
    assert_eq!(
        check("Я знаю как дела у тебя", Mode::Pause).text,
        "Я знаю, как дела у тебя"
    );
    assert_eq!(
        check("когда придёшь напиши", Mode::Pause).text,
        "Когда придёшь, напиши"
    );
}
#[test]
fn older_settings_keep_user_preferences() {
    let cfg: Settings = serde_json::from_str(r#"{"delay":1200,"words":{"првет":""}}"#).unwrap();
    assert_eq!(cfg.speed, crate::timing::Speed::Adaptive);
    assert_eq!(cfg.delay, 1200);
    assert_eq!(cfg.telegram_delay, 350);
    assert_eq!(cfg.theme, Theme::Light);
    assert!(cfg.words.contains_key("првет"));
}
#[test]
fn upgrade_preserves_app_overrides_and_stacks() {
    use crate::App;
    let path = std::env::temp_dir().join(format!("sloga-{}-upgrade-test.json", std::process::id()));
    assert!(!path.exists());
    std::fs::write(
        &path,
        r#"{"level":"maximum","apps":{"telegram.exe":false},"words":{"кст":""}}"#,
    )
    .unwrap();
    let app = App::new(Some(path.clone())).unwrap();
    let mut cfg = app.config();
    assert!(cfg.apps["codex.exe"]);
    assert!(!cfg.apps["telegram.exe"]);
    assert_eq!(cfg.level, Level::Maximum);
    assert!(cfg.words.contains_key("кст"));
    cfg.apps.insert("codex.exe".into(), false);
    cfg.languages = [Language::Rust, Language::Java, Language::Vue].into();
    cfg.stacks
        .insert("Мой проект".into(), cfg.languages.clone());
    app.set(cfg.clone()).unwrap();
    assert_eq!(App::new(Some(path.clone())).unwrap().config(), cfg);
    std::fs::remove_file(path).unwrap();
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
    cfg.speed = crate::timing::Speed::Manual;
    cfg.telegram_delay = 80;
    cfg.delay = 110;
    cfg.theme = Theme::Dark;
    app.set(cfg.clone()).unwrap();
    let restored = App::new(Some(path.clone())).unwrap();
    assert_eq!(cfg, restored.config());
    assert_eq!(restored.state(true).1.delays(80).pause, 80);
    assert_eq!(restored.state(false).1.delays(80).pause, 110);
    assert_eq!(
        crate::app::unpack(&crate::app::pack(&cfg).unwrap()).unwrap(),
        cfg
    );
    let page = crate::page_html(restored.config().theme).unwrap();
    assert!(page.contains(r#"<html lang="ru" data-theme="dark">"#));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn conservative_suggestions_and_learning() {
    let cfg = Settings::default();
    let correction = ENGINE.correct("сегодян ", &cfg, Mode::Boundary, true);
    assert_eq!(correction.learn, ["сегодян"]);
    assert!(
        ENGINE
            .correct("думаю что", &cfg, Mode::Pause, true)
            .learn
            .is_empty()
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
#[test]
fn remembers_only_reverted_words() {
    let mut cfg = Settings::default();
    let input = "ривет я хочу написат письмо";
    let edit = ENGINE.correct(input, &cfg, Mode::Full, true);
    assert_eq!(edit.learn, ["ривет", "написат"]);
    assert!(cfg.remember_undo(edit.learn));
    let saved: Settings = serde_json::from_slice(&serde_json::to_vec(&cfg).unwrap()).unwrap();
    assert_eq!(ENGINE.correct(input, &saved, Mode::Full, true).text, input);
    assert_eq!(saved.words.len(), 2);
    cfg.learn = false;
    assert!(
        ENGINE
            .correct("сгодня", &cfg, Mode::Full, true)
            .learn
            .is_empty()
    );
    assert!(!cfg.remember_undo(vec!["сгодня".into()]));
}

#[test]
fn desktop_profiles_and_sensitive_processes() {
    let mut cfg = Settings::default();
    assert!(cfg.allows("my chat.exe"));
    for s in [
        "keepassxc.exe",
        "bitwarden.exe",
        "cmd.exe",
        "pwsh.exe",
        "explorer.exe",
        "a/xx.exe",
        "server.bat",
        "windowsterminal.exe",
    ] {
        assert!(!cfg.allows(s), "{s}");
    }
    cfg.apps.insert("my chat.exe".into(), false);
    assert!(!cfg.allows("my chat.exe"));
    cfg.other_apps = false;
    assert!(!cfg.allows("example.exe"));
    cfg.apps.insert("example.exe".into(), true);
    assert!(cfg.allows("example.exe"));
    let formal = cfg.clone().for_program("winword.exe");
    let chat = cfg.clone().for_program("telegram.exe");
    assert_eq!(
        ENGINE.correct("я щас", &formal, Mode::Full, true).text,
        "Я сейчас"
    );
    assert_eq!(
        ENGINE.correct("я щас", &chat, Mode::Full, true).text,
        "Я щас"
    );
    let tech = cfg.for_program("codex.exe");
    assert_eq!(
        ENGINE
            .correct("перевет как дела?", &tech, Mode::Full, true)
            .text,
        "Привет, как дела?"
    );
    assert_eq!(
        ENGINE
            .correct("я использую github", &tech, Mode::Full, true)
            .text,
        "Я использую GitHub"
    );
}
#[test]
fn corrections_in_context_and_commands() {
    for (a, b) in [
        ("я незнаю че делать", "Я не знаю, че делать"),
        ("мне нравиться эта игра", "Мне нравится эта игра"),
        ("мне будет нравиться", "Мне будет нравиться"),
        ("если хочешь можем пойти", "Если хочешь, можем пойти"),
        ("я думаю что он придет", "Я думаю, что он придёт"),
    ] {
        assert_eq!(full(a), b, "{a}");
        assert_eq!(full(b), b);
    }
    let cfg = Settings::default();
    assert_eq!(
        ENGINE.transform("ghbdtn", &cfg, Transform::Layout),
        "привет"
    );
    assert_eq!(
        ENGINE.transform("пРИВЕТ МИР", &cfg, Transform::Case),
        "Привет мир"
    );
    assert_eq!(
        ENGINE.transform("привет как дела", &cfg, Transform::Punctuation),
        "привет, как дела?"
    );
    assert_eq!(
        ENGINE.transform("привет", &cfg, Transform::Formal),
        "Здравствуйте"
    );
    assert_eq!(
        ENGINE.correct(";пр ", &cfg, Mode::Boundary, true).text,
        "Привет, как дела? "
    );
    assert_eq!(cfg.expand(";дата ").unwrap().len(), 11);
    assert!(cfg.expand(";пр").is_none());
    assert!(cfg.expand("const x = 1; ;пр ").is_none());
    assert_eq!(
        ENGINE.suggest("Давай сегодня встр", &cfg).unwrap(),
        "етимся вечером"
    );
    assert_eq!(ENGINE.suggest("https://test.com/встр", &cfg), None);
}
#[test]
fn portable_profile_preserves_learning_and_rejects_bad_input() {
    let mut cfg = Settings {
        personalize: true,
        ..Default::default()
    };
    cfg.apps.insert("signal.exe".into(), false);
    cfg.profiles.insert("signal.exe".into(), Profile::Chat);
    cfg.words.insert("слога".into(), "Sloga".into());
    cfg.templates
        .insert(";почта".into(), "example@example.org".into());
    for _ in 0..3 {
        let mut a = Activity {
            typed: 1,
            changed: true,
            typos: vec!["превет".into()],
            ..Default::default()
        };
        ENGINE.observe("завтра зайди ФлюгельТест ", &mut a);
        cfg.record(a);
    }
    let bytes = crate::app::pack(&cfg).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("завтра зайди"));
    let fresh = crate::App::new(None).unwrap();
    fresh.restore(&bytes).unwrap();
    assert_eq!(fresh.config(), cfg);
    assert_eq!(
        ENGINE.suggest("зайди фл", &fresh.config()).as_deref(),
        Some("югельтест")
    );
    for bad in [
        b"{}".as_slice(),
        br#"{"sloga":2,"profile":{}}"#,
        b"not a profile",
    ] {
        assert!(fresh.restore(bad).is_err());
        assert_eq!(fresh.config(), cfg);
    }
    let mut invalid = cfg.clone();
    invalid
        .templates
        .insert(";bad".into(), "send\nenter".into());
    assert!(crate::app::pack(&invalid).is_err());
    let mut off = Settings::default();
    let mut a = Activity::default();
    ENGINE.observe("test privateword", &mut a);
    off.record(a);
    assert!(off.memory.terms.is_empty() && off.memory.pairs.is_empty());
}

#[test]
fn migrate_legacy_settings_and_keep_a_recoverable_copy() {
    let dir = std::env::temp_dir().join(format!("sloga-restore-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("settings.json");
    let app = crate::App::new(Some(path.clone())).unwrap();
    let mut before = app.config();
    before.words.insert("прога".into(), "".into());
    app.set(before.clone()).unwrap();
    let mut legacy = serde_json::to_value(&before).unwrap();
    legacy.as_object_mut().unwrap().remove("memory");
    legacy.as_object_mut().unwrap().remove("templates");
    legacy["words"] = serde_json::json!({"гор":"гора"});
    app.restore(&serde_json::to_vec(&legacy).unwrap()).unwrap();
    let reopened = crate::App::new(Some(path.clone())).unwrap();
    assert_eq!(reopened.config().words["гор"], "гора");
    let backup = dir.join("before-import.json");
    let saved = std::fs::read(&backup).unwrap();
    assert_eq!(crate::app::unpack(&saved).unwrap(), before);
    assert!(reopened.restore(br#"{"sloga":987}"#).is_err());
    assert_eq!(saved, std::fs::read(&backup).unwrap());
    assert_eq!(reopened.config().words["гор"], "гора");
    std::fs::remove_file(backup).unwrap();
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn accidental_caps_is_scoped_to_the_current_typing_run() {
    let cfg = Settings::default();
    for (input, expected) in [
        (
            "Я ПЕЧАТАЮ ТЕКСТ СЛУЧАЙНО С ВКЛ КАПСОМ",
            "Я печатаю текст случайно с вкл капсом",
        ),
        ("Я ПЕЧАТАЮ ТЕКСТ ", "Я печатаю текст "),
        ("пРИВЕТ", "Привет"),
        ("пРИВЕТ КАК ДЕЛА", "Привет, как дела?"),
        ("Я СЕГОДНЯ ПИШУ САШЕ", "Я сегодня пишу Саше"),
        ("Я СЕГОДНЯ В МОСКВЕ", "Я сегодня в Москве"),
        ("Я СЕГОДНЯ ПИШУ API ДЛЯ HTML", "Я сегодня пишу API для HTML"),
        (
            "I AM TYPING WITH CAPS LOCK ON",
            "I am typing with caps lock on",
        ),
        ("THIS IS A TEST", "This is a test"),
        ("I THINK IT WORKS", "I think it works"),
        ("Я ИДУ ПО УЛИЦЕ", "Я иду по улице"),
        ("Скажи Я ПЕЧАТАЮ ТЕКСТ", "Скажи я печатаю текст"),
    ] {
        let change = ENGINE.correct_input(input, &cfg, Mode::Pause, true, input.chars().count());
        assert!(change.caps_fixed, "{input}: {:?}", change.text);
        assert_eq!(change.text, expected, "{input}");
        let repeat = ENGINE.correct_input(expected, &cfg, Mode::Pause, true, 0);
        assert!(!repeat.caps_fixed);
    }
    for text in [
        "ДА",
        "ВАЖНО",
        "СРОЧНО ПОМОГИТЕ!",
        "API SQL HTML CSS",
        "Я В РФ",
        "ООО МГУ РЖД",
        "ПРИВЕТ МИР",
        "Я ОЧЕНЬ РАД!",
        "SELECT NAME FROM USERS",
        "const TITLE = 'THIS IS A TEST'",
        "https://example.org/THIS IS A TEST",
        "test@host.ru Я ПЕЧАТАЮ ТЕКСТ",
        "GitHub",
        "iPhone",
        "ПРИВЕТ ИЗ США",
        "ОЧЕНЬ ВАЖНОЕ ОБЪЯВЛЕНИЕ",
    ] {
        assert!(
            !ENGINE
                .correct_input(text, &cfg, Mode::Pause, true, text.chars().count())
                .caps_fixed,
            "{text}"
        );
    }
    for count in [0, 1, 6] {
        assert!(
            !ENGINE
                .correct_input("Я ПЕЧАТАЮ ТЕКСТ", &cfg, Mode::Pause, true, count)
                .caps_fixed
        );
    }
    let off = Settings {
        smart_caps: false,
        ..cfg.clone()
    };
    assert!(
        !ENGINE
            .correct_input("Я ПЕЧАТАЮ ТЕКСТ", &off, Mode::Pause, true, 15)
            .caps_fixed
    );
    let code = cfg.for_program("code.exe");
    assert!(
        !ENGINE
            .correct_input("THIS IS A TEST", &code, Mode::Pause, true, 14)
            .caps_fixed
    );
}
#[test]
fn keyboard_modes_cover_both_directions() {
    for level in [Level::Careful, Level::Smart, Level::Maximum] {
        let cfg = Settings {
            level,
            ..Default::default()
        };
        for mode in [Mode::ChatBoundary, Mode::Boundary, Mode::Full, Mode::Pause] {
            for (input, expected, language) in [
                ("ghbdtn ", "Привет ", 0x419),
                ("руддщ ", "Hello ", 0x409),
                ("Ghbdtn ", "Привет ", 0x419),
                ("Руддщ ", "Hello ", 0x409),
            ] {
                let result = ENGINE.correct(input, &cfg, mode, true);
                assert_eq!(
                    (result.text.as_str(), result.language),
                    (expected, Some(language)),
                    "{input} {level:?}"
                );
                let disabled = Settings {
                    layout: false,
                    ..cfg.clone()
                };
                assert_eq!(ENGINE.correct(input, &disabled, mode, true).language, None);
            }
            for text in [
                "API ",
                "hello ",
                "привет ",
                "GitHub ",
                "https://github.com ",
                "test@example.com ",
                "вот ghbdtn hello ",
            ] {
                assert_eq!(
                    ENGINE.correct(text, &cfg, mode, true).language,
                    None,
                    "{text}"
                );
            }
        }
        for (src, dst) in [
            ("Ghbdtn, rfr ltkf?", "Привет, как дела?"),
            ("руддщ, цщкдв!", "hello, world!"),
            ("ghbdtn.", "привет."),
            ("ghbdtn  rfr\nltkf", "привет  как\nдела"),
            ("ghbdtn https://example.com", "привет https://example.com"),
        ] {
            assert_eq!(ENGINE.transform(src, &cfg, Transform::Layout), dst);
        }
    }
}
