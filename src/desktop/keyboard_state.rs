//! Keyboard changes are secondary to the confirmed text edit. Only affect
//! the input thread of the same focused control, never other applications.
use super::*;

#[derive(Clone, Copy, Default)]
pub(crate) struct KeyboardChange {
    focus: isize,
    layout: Option<(isize, isize)>,
    caps: bool,
}

fn focus(hwnd: HWND) -> Option<HWND> {
    unsafe {
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        GetGUIThreadInfo(0, &mut info).ok()?;
        let child = info.hwndFocus;
        (!child.is_invalid()
            && GetForegroundWindow() == hwnd
            && GetAncestor(child, GA_ROOT) == hwnd)
            .then_some(child)
    }
}
fn layout(child: HWND) -> isize {
    unsafe { GetKeyboardLayout(GetWindowThreadProcessId(child, None)).0 as isize }
}
fn installed() -> Vec<isize> {
    let mut list = [HKL::default(); 64];
    let n = unsafe { GetKeyboardLayoutList(Some(&mut list)) }.max(0) as usize;
    list.iter().take(n).map(|k| k.0 as isize).collect()
}
fn choose_layout(keys: &[isize], before: isize, lang: u16) -> Option<isize> {
    let primary = before as u16 & 0x3ff;
    if !matches!((primary, lang), (9, 0x419) | (0x19, 0x409)) {
        return None;
    }
    keys.iter()
        .copied()
        .find(|k| *k as u16 == lang)
        .or_else(|| {
            keys.iter()
                .copied()
                .find(|k| (*k as u16 & 0x3ff) == (lang & 0x3ff))
        })
}
fn switch(hwnd: HWND, child: HWND, stamp: u64, from: isize, to: isize) -> bool {
    if !current(hwnd, stamp) || focus(hwnd) != Some(child) || layout(child) != from || from == to {
        return false;
    }
    unsafe {
        // Sloga's own editor can share the window message pump. Waiting for
        // a posted message there would keep it queued until after the timeout.
        if GetWindowThreadProcessId(child, None) == GetCurrentThreadId() {
            SendMessageW(
                child,
                WM_INPUTLANGCHANGEREQUEST,
                Some(WPARAM(0)),
                Some(LPARAM(to)),
            );
        } else if PostMessageW(
            Some(child),
            WM_INPUTLANGCHANGEREQUEST,
            WPARAM(0),
            LPARAM(to),
        )
        .is_err()
        {
            return false;
        }
    }
    for ms in [0, 5, 10, 20, 40, 60] {
        std::thread::sleep(Duration::from_millis(ms));
        if layout(child) == to {
            return true;
        }
        if !current(hwnd, stamp) {
            return false;
        }
    }
    false
}

pub(super) fn caps_active() -> bool {
    unsafe {
        // Synchronize this worker's keyboard state with its input queue.
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, WM_KEYFIRST, WM_KEYLAST, PM_NOREMOVE);
        GetKeyState(VK_CAPITAL.0 as i32) & 1 != 0
    }
}
fn set_caps(hwnd: HWND, child: HWND, stamp: u64, on: bool) -> bool {
    if !current(hwnd, stamp)
        || focus(hwnd) != Some(child)
        || pressed(VK_CAPITAL)
        || caps_active() == on
    {
        return false;
    }
    let keys = [
        virtual_key(VK_CAPITAL, KEYBD_EVENT_FLAGS(0)),
        virtual_key(VK_CAPITAL, KEYEVENTF_KEYUP),
    ];
    let sent = unsafe { SendInput(&keys, size_of::<INPUT>() as i32) };
    if sent == 1 {
        unsafe {
            SendInput(&keys[1..], size_of::<INPUT>() as i32);
        }
    }
    if sent == 0 {
        return false;
    }
    for ms in [0, 5, 10, 20, 40] {
        std::thread::sleep(Duration::from_millis(ms));
        if caps_active() == on {
            return true;
        }
        if !current(hwnd, stamp) {
            break;
        }
    }
    false
}

#[derive(Clone, Copy)]
pub(crate) struct PendingKeys {
    window: isize,
    focus: isize,
    stamp: u64,
    before: isize,
    language: Option<u16>,
    caps: bool,
}
impl PendingKeys {
    pub(super) fn for_edit(
        hwnd: HWND,
        stamp: u64,
        language: Option<u16>,
        caps: bool,
    ) -> Option<Self> {
        if language.is_none() && !caps {
            return None;
        }
        let child = focus(hwnd)?;
        Some(Self {
            window: hwnd.0 as isize,
            focus: child.0 as isize,
            stamp,
            before: layout(child),
            language,
            caps: caps && caps_active(),
        })
    }
    pub(crate) fn editor(window: isize, language: Option<u16>, caps: bool) -> Option<Self> {
        Self::for_edit(
            HWND(window as _),
            GENERATION.load(Ordering::Relaxed),
            language,
            caps,
        )
    }
    pub(crate) fn apply(self) -> KeyboardChange {
        let hwnd = HWND(self.window as _);
        let child = HWND(self.focus as _);
        let caps = self.caps && set_caps(hwnd, child, self.stamp, false);
        let layout = self.language.and_then(|lang| {
            let to = choose_layout(&installed(), self.before, lang)?;
            switch(hwnd, child, self.stamp, self.before, to).then_some((self.before, to))
        });
        KeyboardChange {
            focus: self.focus,
            layout,
            caps,
        }
    }
}
impl KeyboardChange {
    pub(super) fn restored_caps(self) -> bool {
        self.caps
    }
    pub(super) fn undo(self, hwnd: HWND, stamp: u64) {
        let child = HWND(self.focus as _);
        if self.caps {
            set_caps(hwnd, child, stamp, true);
        }
        if let Some((before, after)) = self.layout
            && installed().contains(&before)
        {
            switch(hwnd, child, stamp, after, before);
        }
    }
    pub(crate) fn undo_editor(self, hwnd: isize) {
        self.undo(HWND(hwnd as _), GENERATION.load(Ordering::Relaxed));
    }
}

#[test]
fn language_choice_respects_variants_and_other_input_languages() {
    let uk = 0x08090809;
    let us = 0x04090409;
    let ru = 0x04190419;
    assert_eq!(choose_layout(&[uk, ru], ru, 0x409), Some(uk));
    assert_eq!(choose_layout(&[uk, us, ru], ru, 0x409), Some(us));
    assert_eq!(choose_layout(&[uk, ru], uk, 0x419), Some(ru));
    assert_eq!(choose_layout(&[uk, ru], uk, 0x409), None);
    assert_eq!(choose_layout(&[uk, ru], 0x407, 0x419), None);
    assert_eq!(choose_layout(&[us], us, 0x419), None);
}

#[test]
#[ignore = "interactive Windows test, temporarily changes keyboard state only in a disposable editor"]
fn keyboard_roundtrip() {
    if std::env::var("SLOGA_TEST_KEYBOARD").as_deref() != Ok("1") {
        return;
    }
    use std::sync::atomic::AtomicBool;
    use tao::{
        event::Event as WindowEvent,
        event_loop::{ControlFlow, EventLoopBuilder},
        platform::{
            run_return::EventLoopExtRunReturn,
            windows::{EventLoopBuilderExtWindows, WindowExtWindows},
        },
        window::WindowBuilder,
    };
    let mut events = EventLoopBuilder::<usize>::with_user_event()
        .with_any_thread(true)
        .build();
    let win = WindowBuilder::new()
        .with_title("Sloga — проверка клавиатуры")
        .with_inner_size(tao::dpi::LogicalSize::new(518, 135))
        .build(&events)
        .unwrap();
    let id = win.hwnd();
    let proxy = events.create_proxy();
    let mut context = wry::WebContext::new(Some(
        std::env::temp_dir().join("SlogaPreview").join("Keyboard"),
    ));
    let web=wry::WebViewBuilder::new_with_web_context(&mut context)
       .with_html(r#"<!doctype html><meta charset="utf-8"><textarea id="capsTest" style="width:450px;font:22px Segoe UI" autofocus>Я ПЕЧАТАЮ ТЕКСТ </textarea><script>capsTest.focus();capsTest.setSelectionRange(16,16)</script>"#)
       .build(&win).unwrap();
    win.set_focus();
    web.focus().unwrap();
    let original = unsafe { GetKeyState(VK_CAPITAL.0 as i32) & 1 != 0 };
    let actual = std::sync::Arc::new(AtomicBool::new(original));
    let observed = actual.clone();
    let join = std::thread::spawn(move || {
        let hwnd = HWND(id as _);
        let _com = super::tests::TestCom::start();
        let uia = automation().unwrap();
        let name = "chrome.exe";
        let wait = |text: &str| {
            for _ in 0..50 {
                std::thread::sleep(Duration::from_millis(50));
                if current(hwnd, 0) && field(&uia, 180, name).is_some_and(|f| f.text == text) {
                    return;
                }
            }
            panic!("test field did not reach expected state");
        };
        let input = "Я ПЕЧАТАЮ ТЕКСТ ";
        wait(input);
        let child = focus(hwnd).expect("focused test editor");
        let initial = layout(child);
        struct Restore {
            hwnd: HWND,
            child: HWND,
            initial: isize,
            original: bool,
        }
        impl Drop for Restore {
            fn drop(&mut self) {
                let now = layout(self.child);
                if now != self.initial {
                    switch(self.hwnd, self.child, 0, now, self.initial);
                }
                if caps_active() != self.original {
                    set_caps(self.hwnd, self.child, 0, self.original);
                }
            }
        }
        let _restore = Restore {
            hwnd,
            child,
            initial,
            original,
        };
        assert_eq!(caps_active(), original);
        let app = App::new(None).unwrap();
        let mut cfg = app.config();
        cfg.motion = false;
        cfg.suggestions = false;
        app.set(cfg).unwrap();
        let mut session = Session {
            hwnd: id,
            count: 16,
            live_chars: 16,
            ..Default::default()
        };
        if !original {
            assert!(
                set_caps(hwnd, child, 0, true),
                "could not enable Caps Lock in fixture"
            );
        }
        std::thread::sleep(Duration::from_millis(80));
        assert!(observed.load(Ordering::Acquire));
        session
            .apply_in(&app, &uia, Job::Boundary, name, |_| {})
            .expect("caps correction");
        wait("Я печатаю текст ");
        assert!(
            !caps_active() && !observed.load(Ordering::Acquire),
            "Caps Lock stayed on"
        );
        session
            .apply_in(&app, &uia, Job::Undo, name, |_| {})
            .expect("caps undo");
        wait(input);
        assert!(
            caps_active() && observed.load(Ordering::Acquire),
            "Caps Lock undo failed"
        );
        assert!(set_caps(hwnd, child, 0, false));
        let langs = installed();
        let ru = langs
            .iter()
            .find(|k| **k as u16 == 0x419)
            .copied()
            .expect("RU layout");
        let en = langs
            .iter()
            .find(|k| (**k as u16 & 0x3ff) == 9)
            .copied()
            .expect("EN layout");
        for (msg, from, to, raw, fixed) in [
            (1, en, ru, "ghbdtn ", "Привет "),
            (2, ru, en, "руддщ ", "Hello "),
        ] {
            proxy.send_event(msg).unwrap();
            wait(raw);
            let active = layout(child);
            if active != from {
                assert!(switch(hwnd, child, 0, active, from), "prepare layout");
            }
            let mut session = Session {
                hwnd: id,
                count: 7,
                live_chars: 7,
                ..Default::default()
            };
            session
                .apply_in(&app, &uia, Job::Boundary, name, |_| {})
                .expect("layout correction");
            wait(fixed);
            assert_eq!(layout(child) as u16 & 0x3ff, to as u16 & 0x3ff);
            session
                .apply_in(&app, &uia, Job::Undo, name, |_| {})
                .expect("undo layout");
            wait(raw);
            assert_eq!(layout(child), from);
            session = Session {
                hwnd: id,
                count: 1,
                ..Default::default()
            };
            session
                .apply_in(&app, &uia, Job::Paste, name, |_| {})
                .expect("paste conversion");
            wait(fixed);
            assert_eq!(layout(child), from, "paste changed keyboard language");
            session
                .apply_in(&app, &uia, Job::Undo, name, |_| {})
                .expect("undo paste");
            wait(raw);
            let mut cfg = app.config();
            cfg.switch_layout = false;
            app.set(cfg).unwrap();
            session = Session {
                hwnd: id,
                count: 7,
                live_chars: 7,
                ..Default::default()
            };
            session
                .apply_in(&app, &uia, Job::Boundary, name, |_| {})
                .expect("text only");
            wait(fixed);
            assert_eq!(layout(child), from, "text only changed keyboard language");
            let mut cfg = app.config();
            cfg.switch_layout = true;
            app.set(cfg).unwrap();
        }
    });
    let end = Instant::now() + Duration::from_secs(22);
    events.run_return(|event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(10));
        actual.store(
            unsafe { GetKeyState(VK_CAPITAL.0 as i32) & 1 != 0 },
            Ordering::Release,
        );
        if let WindowEvent::UserEvent(n) = event {
            let value = if n == 1 { "ghbdtn " } else { "руддщ " };
            web.evaluate_script(&format!(
                "capsTest.value='{value}';capsTest.focus();capsTest.setSelectionRange(7,7)"
            ))
            .unwrap();
        }
        if join.is_finished() || Instant::now() > end {
            *flow = ControlFlow::Exit;
        }
    });
    assert!(join.is_finished(), "test timed out");
    join.join().unwrap();
}
