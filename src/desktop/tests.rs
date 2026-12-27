use super::*;
mod qt;

// Optional on a shared desktop. Only the time of the last input is queried.
fn wait_for_idle_desktop() {
    use windows::Win32::System::SystemInformation::GetTickCount;
    if std::env::var("SLOGA_WAIT_IDLE").as_deref() != Ok("1") {
        return;
    }
    let mut last = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        ..Default::default()
    };
    for _ in 0..50 {
        let now = unsafe { GetTickCount() };
        assert!(unsafe { GetLastInputInfo(&mut last) }.as_bool());
        if (8_000..i32::MAX as u32).contains(&now.wrapping_sub(last.dwTime)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    panic!("Desktop is busy, no test window opened");
}

// Each fixture owns its UIA apartment. Release its proxies before starting
// the next provider, even if a test assertion unwinds.
pub(super) struct TestCom;
impl TestCom {
    pub(super) fn start() -> Self {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        }
        Self
    }
}
impl Drop for TestCom {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}

#[test]
fn codex_host_uses_the_same_profile_without_enabling_other_clients() {
    assert_eq!(
        profile_for_image(
            r"C:\Program Files\WindowsApps\OpenAI.Codex_1.2.3.4_x64__example\app\ChatGPT.exe"
        ),
        CODEX
    );
    assert_eq!(
        profile_for_image(r"D:\WindowsApps\OPENAI.CODEX_1.2_arm64__example\App\CHATGPT.EXE"),
        CODEX
    );
    assert_eq!(profile_for_image(r"C:\Apps\Codex.exe"), CODEX);
    assert_eq!(
        profile_for_image(
            r"C:\Program Files\WindowsApps\OpenAI.ChatGPT_1.2.3.4_x64__example\app\ChatGPT.exe"
        ),
        "chatgpt.exe"
    );
    assert_eq!(profile_for_image(r"C:\temp\ChatGPT.exe"), "chatgpt.exe");
}

#[test]
fn codex_message_field_only() {
    assert!(composer(UIA_EditControlTypeId, "", "", "textbox"));
    assert!(composer(
        UIA_GroupControlTypeId,
        "tiptap prosemirror",
        "",
        "textbox"
    ));
    assert!(!composer(UIA_GroupControlTypeId, "", "", "group"));
    assert!(composer(
        UIA_DocumentControlTypeId,
        "tiptap prosemirror",
        "",
        ""
    ));
    assert!(!composer(UIA_DocumentControlTypeId, "", "", "document"));
    for protected in [
        "xterm-helper-textarea",
        "terminal",
        "monaco-editor",
        "codemirror",
        "search",
        "password",
    ] {
        assert!(!composer(UIA_EditControlTypeId, protected, "", "textbox"));
    }
    assert_eq!(
        text_at_caret("older text\n\u{fffc}привет", 180, true),
        Some(("привет".into(), true))
    );
}
#[test]
fn stale_requests_do_not_wait_for_text_provider_retries() {
    let stale = GENERATION.load(Ordering::Relaxed).wrapping_add(1);
    assert!(!draft::wait_for(HWND::default(), stale, || panic!(
        "stale provider call"
    )));
}
#[test]
fn input_cadence_changes_deadlines_without_leaking_between_windows() {
    use crate::timing::Speed;
    let timing = Timing {
        speed: Speed::Adaptive,
        telegram: false,
        manual: 850,
    };
    let mut session = Session::default();
    let mut now = Instant::now();
    for stamp in 1..=12 {
        now += Duration::from_millis(32);
        session.signal(
            Signal {
                action: Action::Edit,
                hwnd: 10,
                stamp,
                now,
            },
            timing,
        );
    }
    let due = |ms| now + Duration::from_millis(ms);
    assert_eq!(session.pending.unwrap().0, due(150));
    session.signal(
        Signal {
            action: Action::Space,
            hwnd: 10,
            stamp: 13,
            now: due(35),
        },
        timing,
    );
    let (at, job) = session.pending.take().unwrap();
    assert!(matches!(job, Job::Boundary));
    assert_eq!(at, due(40));
    session.follow_up(job);
    assert_eq!(session.pending.unwrap().0, due(185));
    session.signal(
        Signal {
            action: Action::PossibleEnd,
            hwnd: 10,
            stamp: 14,
            now: due(70),
        },
        timing,
    );
    assert!(matches!(session.pending, Some((_, Job::Ending))));
    assert_eq!(session.pending.unwrap().0, due(100));
    session.signal(
        Signal {
            action: Action::Edit,
            hwnd: 10,
            stamp: 15,
            now: due(85),
        },
        timing,
    );
    assert!(matches!(session.pending, Some((_, Job::Pause))));
    assert_eq!(session.pending.unwrap().0, due(235));
    session.signal(
        Signal {
            action: Action::Edit,
            hwnd: 11,
            stamp: 16,
            now: due(100),
        },
        timing,
    );
    assert_eq!(session.pending.unwrap().0, due(320));
    session.signal(
        Signal {
            action: Action::Reset,
            hwnd: 11,
            stamp: 17,
            now: due(110),
        },
        timing,
    );
    assert!(session.pending.is_none());
}

#[test]
fn paste_debounces_and_does_not_follow_the_user_into_other_fields() {
    let mut session = Session::default();
    let mut stamp = 0;
    let mut send = |session: &mut Session, hwnd, action| {
        stamp += 1;
        session.signal(
            Signal {
                action,
                hwnd,
                stamp,
                now: Instant::now(),
            },
            Timing {
                speed: crate::timing::Speed::Manual,
                telegram: true,
                manual: 350,
            },
        )
    };
    send(&mut session, 12, Action::Paste);
    send(&mut session, 12, Action::Space);
    send(&mut session, 12, Action::Edit);
    assert!(matches!(session.pending, Some((_, Job::Paste))));
    send(&mut session, 12, Action::Reset);
    assert!(session.pending.is_none());
    send(&mut session, 12, Action::Paste);
    send(&mut session, 18, Action::Edit);
    assert!(matches!(session.pending, Some((_, Job::Pause))));
    assert!(!draft::safe("text\u{fffc}"));
    assert!(!draft::safe(&"я".repeat(MAX_DRAFT + 1)));
    assert!(!draft::safe("привет\tмир"));
    assert!(draft::safe(crate::tests::CHAT_SAMPLE));
}

#[test]
fn refuse_lost_words_and_inserted_spaces() {
    assert!(!preserves_words(
        "привет мир как дела",
        "Привет,          ",
        0
    ));
    assert!(!preserves_words(
        "привет мир как дела",
        "Привет, мир! Как?",
        0
    ));
    assert!(!preserves_words("привет мир", "Привет,   мир", 0));
    assert!(preserves_words(
        "привет  мир как дела ",
        "Привет,  мир! Как дела? ",
        0
    ));
    assert!(!preserves_words("что то", "что", 1));
    assert!(!preserves_words("что то", "что-то", 0));
    assert!(preserves_words("что то", "Что-то", 1));
    assert!(preserves_words(
        "ну ка найди что то",
        "Ну-ка найди что-то",
        2
    ));
    assert!(preserves_words("потомучто", "потому что", 0));
}

// Manual opt-in integration case. Only the single disposable Notepad document
// named by the test and containing exactly our fixture is ever eligible.
#[test]
#[ignore = "requires SLOGA_TEST_FILE with the test fixture focused in Notepad"]
fn notepad_roundtrip() {
    let Ok(file) = std::env::var("SLOGA_TEST_FILE") else {
        return;
    };
    assert!(file.starts_with("Sloga-QA-") && file.ends_with(".txt"));
    let input = "привет мир как дела";
    let expected = "Привет, мир! Как дела?";
    let engine = crate::engine::Engine::new();
    let result = engine.correct(
        input,
        &crate::engine::Settings::default(),
        Mode::Pause,
        true,
    );
    assert_eq!(result.text, expected);
    unsafe {
        let _com = TestCom::start();
        let uia = automation().unwrap();
        let hwnd = GetForegroundWindow();
        assert_eq!(
            process_name(hwnd).as_deref(),
            Some("notepad.exe"),
            "Notepad is not active"
        );
        let mut title = [0u16; 300];
        let n = GetWindowTextW(hwnd, &mut title);
        assert!(
            String::from_utf16_lossy(&title[..n as usize]).contains(file.trim_end_matches(".txt")),
            "Not the test document"
        );
        let ctrl = uia.GetFocusedElement().unwrap();
        let pattern = ctrl
            .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            .unwrap();
        assert!(!ctrl.CurrentIsPassword().unwrap().as_bool());
        let matches = |value: &str| {
            pattern
                .DocumentRange()
                .unwrap()
                .GetText(80)
                .unwrap()
                .to_string()
                .trim_end_matches(['\r', '\n'])
                == value
        };
        assert!(matches(input), "Test document or contents changed");
        let before = field(&uia, 180, "notepad.exe").expect("Expected caret at end of test line");
        assert!(before.text == input);
        assert!(replace(&uia, hwnd, 1, &before, expected, "notepad.exe").is_none());
        assert!(
            matches(input),
            "A stale request should never touch the document"
        );
        let capitalized = "Привет мир как дела";
        let leading =
            replace(&uia, hwnd, 0, &before, capitalized, "notepad.exe").expect("First word");
        let after =
            replace(&uia, hwnd, 0, &leading, expected, "notepad.exe").expect("Replace failed");
        assert!(matches(expected));
        wave::show(hwnd, 0, &after, capitalized, false);
        std::thread::sleep(Duration::from_millis(480));
        assert!(matches(expected));
        let restored = replace(&uia, hwnd, 0, &after, input, "notepad.exe").expect("Undo failed");
        assert!(matches(input));
        wave::show(hwnd, 0, &restored, expected, true);
        std::thread::sleep(Duration::from_millis(420));
        assert!(matches(input));
        let frames = wave::FRAMES.load(Ordering::Relaxed);
        let phrase = "ривет она пришл домой";
        assert_eq!(GetForegroundWindow(), hwnd);
        let broken =
            replace(&uia, hwnd, 0, &restored, phrase, "notepad.exe").expect("Insert test phrase");
        let edit = engine.correct(
            phrase,
            &crate::engine::Settings::default(),
            Mode::Full,
            true,
        );
        assert_eq!(edit.text, "Привет, она пришла домой");
        let fixed = replace(&uia, hwnd, 0, &broken, &edit.text, "notepad.exe")
            .expect("Recover missing letters");
        assert!(matches(&edit.text));
        replace(&uia, hwnd, 0, &fixed, input, "notepad.exe").expect("Restore scratch document");
        assert!(matches(input));
        eprintln!("Notepad overlay: {frames} frames in motion");
        let mut enabled = 1i32;
        if SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut enabled).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
            && enabled != 0
        {
            assert!(frames > 1, "No visible light sweep");
        }
    }
}
use tao::{
    event::Event as WindowEvent,
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::{
        run_return::EventLoopExtRunReturn,
        windows::{EventLoopBuilderExtWindows, WindowExtWindows},
    },
    window::WindowBuilder,
};

#[test]
fn shift_twice_only_without_other_keys() {
    let mut session = Session::default();
    let mut now = Instant::now();
    for action in [
        Action::Edit,
        Action::Space,
        Action::ShiftDown,
        Action::ShiftUp,
        Action::Edit,
        Action::ShiftDown,
        Action::ShiftUp,
    ] {
        now += Duration::from_millis(45);
        session.signal(
            Signal {
                action,
                hwnd: 1,
                stamp: 1,
                now,
            },
            Timing {
                speed: crate::timing::Speed::Manual,
                telegram: false,
                manual: 850,
            },
        );
    }
    assert!(matches!(session.pending, Some((_, Job::Pause))));
    for action in [Action::ShiftDown, Action::ShiftUp] {
        now += Duration::from_millis(45);
        session.signal(
            Signal {
                action,
                hwnd: 1,
                stamp: 1,
                now,
            },
            Timing {
                speed: crate::timing::Speed::Manual,
                telegram: false,
                manual: 850,
            },
        );
    }
    assert!(matches!(session.pending, Some((_, Job::Undo))));
    session.signal(
        Signal {
            action: Action::Reset,
            hwnd: 1,
            stamp: 1,
            now,
        },
        Timing {
            speed: crate::timing::Speed::Manual,
            telegram: false,
            manual: 850,
        },
    );
    assert_eq!(session.count, 0);
    assert!(session.pending.is_none());
}

#[test]
#[ignore = "requires an interactive desktop for an isolated WebView2 test field"]
fn webview_edit_and_undo() {
    wait_for_idle_desktop();
    // Verify that the two notification sources can be registered on this desktop.
    // ACTIVE stays false and no user input is processed during the test.
    unsafe {
        let key = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), None, 0).unwrap();
        UnhookWindowsHookEx(key).unwrap();
        let pointer = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), None, 0).unwrap();
        UnhookWindowsHookEx(pointer).unwrap();
    }
    let mut events = EventLoopBuilder::<usize>::with_user_event()
        .with_any_thread(true)
        .build();
    let win = WindowBuilder::new()
        .with_title("Sloga — тест поля Windows")
        .with_inner_size(tao::dpi::LogicalSize::new(500, 180))
        .build(&events)
        .unwrap();
    let hwnd = win.hwnd();
    let proxy = events.create_proxy();
    let mut ctx =
        wry::WebContext::new(Some(std::env::temp_dir().join("SlogaPreview").join("Test")));
    let web=wry::WebViewBuilder::new_with_web_context(&mut ctx).with_html(
        r#"<!doctype html><meta charset="utf-8"><textarea id="testSloga" style="width:440px;font:22px Segoe UI" autofocus>превет </textarea>
        <input type="password" id="secure" value="dummy">
        <div id="chatSloga" contenteditable="true" role="textbox">я думаю что всё получится</div>
        <div id="composeSloga" class="tiptap ProseMirror" contenteditable="true" role="textbox" aria-multiline="true"><p>превет саша</p></div>
        <div id="techSloga" class="ProseMirror" contenteditable="true" role="textbox" style="white-space:pre-wrap"><p>const x = useSatte(false); </p></div>
        <div id="pasteSloga" class="ProseMirror" contenteditable="true" role="textbox" aria-multiline="true" style="white-space:pre-wrap"></div>
        <script>testSloga.focus();testSloga.setSelectionRange(7,7)</script>"#
    ).build(&win).unwrap();
    win.set_focus();
    web.focus().unwrap();
    let join = std::thread::spawn(move || unsafe {
        let _com = TestCom::start();
        let uia = automation().unwrap();
        let hwnd = HWND(hwnd as _);
        let wait = |id: &str| {
            for _ in 0..40 {
                std::thread::sleep(Duration::from_millis(80));
                if GetForegroundWindow() == hwnd
                    && uia
                        .GetFocusedElement()
                        .ok()
                        .is_some_and(|el| el.CurrentAutomationId().is_ok_and(|s| s == id))
                {
                    return;
                }
            }
            panic!("test control did not obtain focus");
        };
        wait("testSloga");
        let before = field(&uia, 7, "chrome.exe").expect("UIA caret");
        assert_eq!(before.text, "превет ");
        replace(&uia, hwnd, 0, &before, "Привет ", "chrome.exe").expect("replace in test window");
        std::thread::sleep(Duration::from_millis(200));
        wait("testSloga");
        let after = field(&uia, 7, "chrome.exe").expect("UIA caret after replacement");
        assert_eq!(after.text, "Привет ");
        replace(&uia, hwnd, 0, &after, &before.text, "chrome.exe").expect("undo");
        std::thread::sleep(Duration::from_millis(200));
        wait("testSloga");
        assert_eq!(field(&uia, 7, "chrome.exe").unwrap().text, before.text);
        proxy.send_event(1).unwrap();
        wait("secure");
        assert!(field(&uia, 7, "chrome.exe").is_none());
        assert!(field(&uia, 7, CODEX).is_none());
        proxy.send_event(3).unwrap();
        wait("chatSloga");
        let chat = field(&uia, 50, "chrome.exe").expect("contenteditable caret");
        assert_eq!(chat.text, "я думаю что всё получится");
        let corrected = "Я думаю, что всё получится";
        let changed = replace(&uia, hwnd, 0, &chat, corrected, "chrome.exe");
        if changed.is_none() {
            let mut reason = Check::Waiting;
            let visible =
                inspect_field(&uia, 50, "chrome.exe", &mut reason).map(|f| f.text == corrected);
            panic!(
                "chat replacement, current={}, state={reason:?}, matches={visible:?}",
                current(hwnd, 0)
            );
        }
        std::thread::sleep(Duration::from_millis(200));
        wait("chatSloga");
        assert_eq!(
            field(&uia, 50, "chrome.exe")
                .unwrap()
                .text
                .replace('\u{a0}', " "),
            corrected
        );
        proxy.send_event(4).unwrap();
        wait("composeSloga");
        let app = App::new(None).unwrap();
        let mut cfg = app.config();
        cfg.motion = false;
        app.set(cfg).unwrap();
        let mut session = Session {
            hwnd: hwnd.0 as isize,
            count: 1,
            ..Default::default()
        };
        let result = session.apply_in(&app, &uia, Job::Pause, CODEX, |_| {});
        result.expect("Prompt correction");
        assert_eq!(
            field(&uia, 180, CODEX).unwrap().text.replace('\u{a0}', " "),
            "Привет, Саша"
        );
        std::thread::sleep(Duration::from_millis(100));
        wait("composeSloga");
        session
            .apply_in(&app, &uia, Job::Undo, CODEX, |_| {})
            .expect("Prompt undo");
        assert_eq!(
            field(&uia, 180, CODEX).unwrap().text.replace('\u{a0}', " "),
            "превет саша"
        );
        proxy.send_event(5).unwrap();
        wait("techSloga");
        session = Session {
            hwnd: hwnd.0 as isize,
            count: 1,
            ..Default::default()
        };
        session
            .apply_in(&app, &uia, Job::Boundary, CODEX, |_| {})
            .expect("Keyword in a rich composer");
        assert_eq!(
            field(&uia, 180, CODEX).unwrap().text.replace('\u{a0}', " "),
            "const x = useState(false); "
        );
        let mut cfg = app.config();
        cfg.apps.insert(CODEX.to_owned(), false);
        app.set(cfg).unwrap();
        assert!(
            session
                .apply_in(&app, &uia, Job::Undo, CODEX, |_| {})
                .is_none()
        );
        proxy.send_event(6).unwrap();
        wait("pasteSloga");
        let mut cfg = app.config();
        cfg.apps.insert(CODEX.to_owned(), true);
        cfg.code = false;
        app.set(cfg).unwrap();
        session.signal(
            Signal {
                action: Action::Paste,
                hwnd: hwnd.0 as isize,
                stamp: 0,
                now: Instant::now(),
            },
            Timing {
                speed: crate::timing::Speed::Manual,
                telegram: true,
                manual: 350,
            },
        );
        let (_, job) = session.pending.take().unwrap();
        assert!(job == Job::Paste);
        let applied = session.apply_in(&app, &uia, job, CODEX, |_| {});
        assert!(applied.is_some(), "paste failed: {:?}", session.check);
        assert_eq!(
            field(&uia, MAX_DRAFT, CODEX)
                .unwrap()
                .text
                .replace('\u{a0}', " "),
            crate::tests::CHAT_RESULT
        );
        session
            .apply_in(&app, &uia, Job::Undo, CODEX, |_| {})
            .expect("undo paste");
        assert_eq!(
            field(&uia, MAX_DRAFT, CODEX)
                .unwrap()
                .text
                .replace('\u{a0}', " "),
            crate::tests::CHAT_SAMPLE
        );
        // Use the same live control under a name absent from both catalogs.
        let unknown = "sloga-fixture.exe";
        assert!(!app.config().apps.contains_key(unknown));
        session
            .apply_in(&app, &uia, Job::Paste, unknown, |_| {})
            .expect("paste outside catalog");
        assert_eq!(
            field(&uia, MAX_DRAFT, unknown)
                .unwrap()
                .text
                .replace('\u{a0}', " "),
            crate::tests::CHAT_RESULT
        );
        session
            .apply_in(&app, &uia, Job::Undo, unknown, |_| {})
            .expect("undo outside catalog");
        proxy.send_event(7).unwrap();
        wait("testSloga");
        session = Session {
            hwnd: hwnd.0 as isize,
            count: 4,
            typed: 1,
            ..Default::default()
        };
        session
            .apply_in(&app, &uia, Job::Boundary, unknown, |_| {})
            .expect("template");
        assert_eq!(
            field(&uia, 180, unknown).unwrap().text,
            "Привет, как дела? "
        );
        assert_eq!(session.activity.take().unwrap().typed, 1);
        session
            .apply_in(&app, &uia, Job::Undo, unknown, |_| {})
            .expect("undo template");
        assert_eq!(field(&uia, 180, unknown).unwrap().text, ";пр ");
        proxy.send_event(8).unwrap();
        wait("testSloga");
        session = Session {
            hwnd: hwnd.0 as isize,
            count: 18,
            ..Default::default()
        };
        session.apply_in(&app, &uia, Job::Pause, unknown, |_| {});
        assert_eq!(
            session.hint.as_ref().map(|h| h.tail.as_str()),
            Some("етимся вечером")
        );
        session
            .apply_in(&app, &uia, Job::Accept, unknown, |_| {})
            .expect("accept suggestion");
        assert_eq!(
            field(&uia, 180, unknown).unwrap().text,
            "Давай сегодня встретимся вечером"
        );
        session
            .apply_in(&app, &uia, Job::Undo, unknown, |_| {})
            .expect("undo suggestion");
        assert_eq!(
            field(&uia, 180, unknown).unwrap().text,
            "Давай сегодня встр"
        );
        // One boundary event can represent a burst of missed keystrokes.
        proxy.send_event(9).unwrap();
        wait("testSloga");
        let mut cfg = app.config();
        cfg.switch_layout = false;
        app.set(cfg).unwrap();
        let original = "xnj nj yt nj ";
        assert_eq!(field(&uia, 180, unknown).unwrap().text, original);
        session = Session {
            hwnd: hwnd.0 as isize,
            count: 1,
            ..Default::default()
        };
        session
            .apply_in(&app, &uia, Job::Boundary, unknown, |_| {})
            .expect("multiword layout and hyphen");
        assert_eq!(field(&uia, 180, unknown).unwrap().text, "Что-то не то ");
        session
            .apply_in(&app, &uia, Job::Undo, unknown, |_| {})
            .expect("undo complete phrase");
        assert_eq!(field(&uia, 180, unknown).unwrap().text, original);
        let mut cfg = app.config();
        cfg.other_apps = false;
        app.set(cfg).unwrap();
        assert!(
            session
                .apply_in(&app, &uia, Job::Boundary, unknown, |_| {})
                .is_none()
        );
        proxy.send_event(2).unwrap();
    });
    let end = Instant::now() + Duration::from_secs(25);
    let mut timed_out = false;
    events.run_return(|event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(150));
        if let WindowEvent::UserEvent(1) = event {
            web.evaluate_script("secure.focus()").unwrap();
        }
        if let WindowEvent::UserEvent(3)=event{
            web.evaluate_script("chatSloga.focus();getSelection().selectAllChildren(chatSloga);getSelection().collapseToEnd()").unwrap();
        }
        if let WindowEvent::UserEvent(4)=event{
            web.evaluate_script("composeSloga.focus();getSelection().selectAllChildren(composeSloga.firstChild);getSelection().collapseToEnd()").unwrap();
        }
        if let WindowEvent::UserEvent(5)=event{
            web.evaluate_script("techSloga.focus();getSelection().selectAllChildren(techSloga.firstChild);getSelection().collapseToEnd()").unwrap();
        }
        if let WindowEvent::UserEvent(6)=event{
            let rows=serde_json::to_string(&crate::tests::CHAT_SAMPLE.lines().collect::<Vec<_>>()).unwrap();
            web.evaluate_script(&format!("for(const text of {rows}){{let p=document.createElement('p');p.textContent=text;pasteSloga.append(p)}};pasteSloga.focus();getSelection().selectAllChildren(pasteSloga.lastChild);getSelection().collapseToEnd()")).unwrap();
        }
        if let WindowEvent::UserEvent(7)=event{
            web.evaluate_script("testSloga.value=';пр ';testSloga.focus();testSloga.setSelectionRange(4,4)").unwrap();
        }
        if let WindowEvent::UserEvent(8)=event{
            web.evaluate_script("testSloga.value='Давай сегодня встр';testSloga.focus();testSloga.setSelectionRange(18,18)").unwrap();
        }
        if let WindowEvent::UserEvent(9)=event{
            web.evaluate_script("testSloga.value='xnj nj yt nj ';testSloga.focus();testSloga.setSelectionRange(testSloga.value.length,testSloga.value.length)").unwrap();
        }
        timed_out=Instant::now()>end;
        if join.is_finished() || timed_out {
            *flow = ControlFlow::Exit;
        }
    });
    assert!(!timed_out, "WebView2 test timed out");
    join.join().unwrap();
}
