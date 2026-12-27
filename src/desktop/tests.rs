use super::*;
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
            850,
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
            850,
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
        850,
    );
    assert_eq!(session.count, 0);
    assert!(session.pending.is_none());
}

#[test]
#[ignore = "requires an interactive desktop for an isolated WebView2 test field"]
fn webview_edit_and_undo() {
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
        .with_title("Sloga · тест поля Windows")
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
        <script>testSloga.focus();testSloga.setSelectionRange(7,7)</script>"#
    ).build(&win).unwrap();
    win.set_focus();
    web.focus().unwrap();
    let join = std::thread::spawn(move || unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        let uia: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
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
        replace(&uia, hwnd, 0, &before, "Привет ").expect("replace in test window");
        std::thread::sleep(Duration::from_millis(200));
        wait("testSloga");
        let after = field(&uia, 7, "chrome.exe").expect("UIA caret after replacement");
        assert_eq!(after.text, "Привет ");
        replace(&uia, hwnd, 0, &after, &before.text).expect("undo");
        std::thread::sleep(Duration::from_millis(200));
        wait("testSloga");
        assert_eq!(field(&uia, 7, "chrome.exe").unwrap().text, before.text);
        proxy.send_event(1).unwrap();
        wait("secure");
        assert!(field(&uia, 7, "chrome.exe").is_none());
        proxy.send_event(3).unwrap();
        wait("chatSloga");
        let chat = field(&uia, 50, "chrome.exe").expect("contenteditable caret");
        assert_eq!(chat.text, "я думаю что всё получится");
        let corrected = "Я думаю, что всё получится";
        replace(&uia, hwnd, 0, &chat, corrected).expect("chat replacement");
        std::thread::sleep(Duration::from_millis(200));
        wait("chatSloga");
        assert_eq!(
            field(&uia, 50, "chrome.exe")
                .unwrap()
                .text
                .replace('\u{a0}', " "),
            corrected
        );
        proxy.send_event(2).unwrap();
    });
    let end = Instant::now() + Duration::from_secs(14);
    events.run_return(|event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(150));
        if let WindowEvent::UserEvent(1) = event {
            web.evaluate_script("secure.focus()").unwrap();
        }
        if let WindowEvent::UserEvent(3)=event{
            web.evaluate_script("chatSloga.focus();getSelection().selectAllChildren(chatSloga);getSelection().collapseToEnd()").unwrap();
        }
        if matches!(event, WindowEvent::UserEvent(2)) || join.is_finished() || Instant::now() > end
        {
            *flow = ControlFlow::Exit;
        }
    });
    join.join().unwrap();
}
