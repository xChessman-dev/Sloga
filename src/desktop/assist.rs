use super::*;
use std::sync::{Mutex, atomic::AtomicIsize};
use windows::{
    Win32::Graphics::Gdi::*,
    core::{PCWSTR, w},
};

static VISIBLE: AtomicIsize = AtomicIsize::new(0);
static RESULT: Mutex<Option<(u64, String)>> = Mutex::new(None);
pub(super) fn dismiss() {
    VISIBLE.store(0, Ordering::Release);
}
pub(super) fn accept() -> bool {
    let hwnd = VISIBLE.swap(0, Ordering::AcqRel);
    hwnd != 0 && hwnd == unsafe { GetForegroundWindow().0 as isize }
}
pub(super) struct Hint {
    pub tail: String,
    element: IUIAutomationElement,
    original: String,
}
impl Hint {
    pub fn matches(&self, uia: &IUIAutomation, f: &Field) -> bool {
        f.text == self.original
            && unsafe {
                uia.CompareElements(&self.element, &f.element)
                    .is_ok_and(|b| b.as_bool())
            }
    }
}
pub(super) fn hint(
    app: &App,
    cfg: &crate::Settings,
    hwnd: HWND,
    stamp: u64,
    field: &Field,
) -> Option<Hint> {
    let tail = app.engine.suggest(&field.text, cfg)?;
    if tail.chars().count() + field.text.chars().count() > MAX_CONTEXT || !current(hwnd, stamp) {
        return None;
    }
    let (x, y) = wave::anchor(field)?;
    let parent = hwnd.0 as isize;
    let label = format!("  {tail}    ⇥ Tab  ");
    std::thread::Builder::new()
        .name("sloga-hint".into())
        .spawn(move || unsafe {
            let hwnd = HWND(parent as _);
            if !current(hwnd, stamp) {
                return;
            }
            let width = (label.chars().count() as i32 * 9 + 16).min(460);
            let mut monitor = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(
                MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST),
                &mut monitor,
            )
            .as_bool()
            {
                return;
            }
            let work = monitor.rcWork;
            let x = x.min(work.right - width - 6).max(work.left);
            let y = if y + 34 >= work.bottom { y - 60 } else { y + 4 };
            let text: Vec<_> = label.encode_utf16().chain([0]).collect();
            let Ok(win) = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST,
                w!("STATIC"),
                PCWSTR(text.as_ptr()),
                WS_POPUP | WINDOW_STYLE(0x201),
                x,
                y,
                width,
                30,
                None,
                None,
                None,
                None,
            ) else {
                return;
            };
            let region = CreateRoundRectRgn(0, 0, width + 1, 31, 20, 20);
            if SetWindowRgn(win, Some(region), true) == 0 {
                let _ = DeleteObject(region.into());
            }
            let _ = SetLayeredWindowAttributes(win, COLORREF(0), 228, LWA_ALPHA);
            let _ = ShowWindow(win, SW_SHOWNOACTIVATE);
            let _ = UpdateWindow(win);
            let start = Instant::now();
            if current(hwnd, stamp) {
                VISIBLE.store(parent, Ordering::Release);
            }
            while start.elapsed() < Duration::from_secs(5)
                && current(hwnd, stamp)
                && VISIBLE.load(Ordering::Acquire) == parent
            {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, Some(win), 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            if GENERATION.load(Ordering::Relaxed) == stamp {
                dismiss();
            }
            let _ = DestroyWindow(win);
        })
        .ok()?;
    Some(Hint {
        tail,
        element: field.element.clone(),
        original: field.text.clone(),
    })
}

pub(super) struct Selection {
    stamp: u64,
    hwnd: isize,
    field: Field,
    offset: usize,
}
pub(crate) fn commit(id: u64, hwnd: isize, text: String) {
    *RESULT.lock().unwrap() = Some((id, text));
    notify_for(Action::Apply, hwnd);
}
fn selected(uia: &IUIAutomation, name: &str) -> Option<(Field, usize)> {
    let (element, pattern) = focused(uia, name, &mut Check::Waiting)?;
    unsafe {
        let spans = pattern.GetSelection().ok()?;
        if spans.Length().ok()? != 1 {
            return None;
        }
        let caret = spans.GetElement(0).ok()?;
        let text = draft::read(&caret)?;
        if text.trim().is_empty() || !draft::safe(&text) {
            return None;
        }
        let prefix = pattern.DocumentRange().ok()?;
        prefix
            .MoveEndpointByRange(
                TextPatternRangeEndpoint_End,
                &caret,
                TextPatternRangeEndpoint_Start,
            )
            .ok()?;
        let offset = prefix.GetText(100_001).ok()?.len();
        if offset > 100_000 {
            return None;
        }
        Some((
            Field {
                element,
                caret,
                text,
                start: true,
            },
            offset,
        ))
    }
}
pub(super) fn dispatch(
    app: &App,
    proxy: &EventLoopProxy<Event>,
    uia: &IUIAutomation,
    signal: Signal,
    state: &mut Option<Selection>,
) -> Option<()> {
    let hwnd = HWND(signal.hwnd as _);
    // Foreground activation across GUI threads is asynchronous. Do not retry
    // the edit, only wait for the intended window to regain focus.
    if matches!(signal.action, Action::Apply) {
        for _ in 0..15 {
            if GENERATION.load(Ordering::Relaxed) != signal.stamp {
                return None;
            }
            if unsafe { GetForegroundWindow() } == hwnd {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    let name = process_name(hwnd)?;
    if !app.config().allows(&name) {
        return None;
    }
    for _ in 0..50 {
        if !shortcut() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if !current(hwnd, signal.stamp) {
        return None;
    }
    let Some((field, offset)) = selected(uia, &name) else {
        let _ = proxy.send_event(Event::Check(name, Check::Selection, false));
        return None;
    };
    if !current(hwnd, signal.stamp) {
        return None;
    }
    if matches!(signal.action, Action::Menu) {
        let input = palette::Input {
            id: signal.stamp,
            hwnd: signal.hwnd,
            text: field.text.clone(),
        };
        *state = Some(Selection {
            stamp: signal.stamp,
            hwnd: signal.hwnd,
            field,
            offset,
        });
        proxy.send_event(Event::Palette(input)).ok()?;
        return Some(());
    }
    let previous = state.take()?;
    let (id, output) = RESULT.lock().unwrap().take()?;
    if id != previous.stamp
        || previous.hwnd != signal.hwnd
        || offset != previous.offset
        || field.text != previous.field.text
        || !draft::safe(&output)
        || output.trim().is_empty()
        || output == field.text
    {
        return None;
    }
    unsafe {
        if !uia
            .CompareElements(&field.element, &previous.field.element)
            .ok()?
            .as_bool()
            || !current(hwnd, signal.stamp)
        {
            return None;
        }
        if output.contains('\n') || field.text.contains('\n') {
            let pattern = field
                .element
                .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
                .ok()?;
            let doc = pattern.DocumentRange().ok()?;
            let raw = draft::read(&doc)?;
            if !draft::safe(&raw) {
                return None;
            }
            let prefix = doc.Clone().ok()?;
            prefix
                .MoveEndpointByRange(
                    TextPatternRangeEndpoint_End,
                    &field.caret,
                    TextPatternRangeEndpoint_Start,
                )
                .ok()?;
            let start = draft::read(&prefix)?.len();
            if raw.get(start..start + field.text.len())? != field.text
                || !current(hwnd, signal.stamp)
            {
                return None;
            }
            let target = format!(
                "{}{}{}",
                &raw[..start],
                output,
                &raw[start + field.text.len()..]
            );
            if !draft::safe(&target) || target.lines().count() != raw.lines().count() {
                return None;
            }
            doc.MoveEndpointByRange(
                TextPatternRangeEndpoint_Start,
                &doc,
                TextPatternRangeEndpoint_End,
            )
            .ok()?;
            doc.Select().ok()?;
            let original = Field {
                element: field.element,
                caret: doc,
                text: raw,
                start: true,
            };
            draft::replace_lines(uia, hwnd, signal.stamp, &original, &target, &name)?;
        } else {
            let mut keys = Vec::new();
            unicode_input(&mut keys, &output);
            if !current(hwnd, signal.stamp)
                || SendInput(&keys, size_of::<INPUT>() as i32) != keys.len() as u32
            {
                return None;
            }
            if !draft::wait_for(hwnd, signal.stamp, || {
                if !current(hwnd, signal.stamp) {
                    return false;
                }
                let Some((element, p)) = focused(uia, &name, &mut Check::Waiting) else {
                    return false;
                };
                if !uia
                    .CompareElements(&element, &field.element)
                    .is_ok_and(|v| v.as_bool())
                {
                    return false;
                }
                let Some(end) = active_caret(&element, &p, &name) else {
                    return false;
                };
                end.MoveEndpointByUnit(
                    TextPatternRangeEndpoint_Start,
                    TextUnit_Character,
                    -(output.chars().count() as i32),
                )
                .is_ok()
                    && draft::read(&end)
                        .is_some_and(|s| s.replace('\u{a0}', " ") == output.replace('\u{a0}', " "))
            }) {
                return None;
            }
        }
    }
    let _ = proxy.send_event(Event::Check(name, Check::Changed, false));
    let _ = proxy.send_event(Event::Activity(Activity {
        changed: true,
        ..Default::default()
    }));
    Some(())
}
