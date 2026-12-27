//! Windows adapter. Key notifications convey timing and boundaries only.
//! Actual words come exclusively from a checked, focused UI Automation range.
mod assist;
mod draft;
mod keyboard_state;
pub(crate) use assist::commit;
use keyboard_state::caps_active;
pub(crate) use keyboard_state::{KeyboardChange, PendingKeys};
pub(crate) fn supported(text: &str) -> bool {
    draft::safe(text)
}
mod notepad;
#[cfg(test)]
mod tests;
mod wave;
use crate::{
    App, Event,
    engine::{Activity, Mode, Profile},
    palette,
    timing::{Cadence, Timing},
};
use std::sync::{
    OnceLock,
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc::{self, Receiver, Sender},
};
use std::time::{Duration, Instant};
use tao::event_loop::EventLoopProxy;
use windows::{
    Win32::{
        Foundation::*,
        System::{Com::*, Threading::*},
        UI::{Accessibility::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{Interface, PWSTR},
};

#[derive(Copy, Clone, Debug)]
enum Action {
    Edit,
    PossibleEnd,
    Accept,
    Menu,
    Apply,
    Paste,
    Space,
    Back,
    Reset,
    ShiftDown,
    ShiftUp,
}

struct Signal {
    action: Action,
    hwnd: isize,
    stamp: u64,
    now: Instant,
}
static QUEUE: OnceLock<Sender<Signal>> = OnceLock::new();
static GENERATION: AtomicU64 = AtomicU64::new(0);
static ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn reset() {
    notify(Action::Reset);
}
pub fn enable(enabled: bool) {
    if ACTIVE.swap(enabled, Ordering::Relaxed) != enabled {
        notify(Action::Reset);
    }
}

fn pressed(k: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(k.0 as i32) < 0 }
}
fn shortcut() -> bool {
    [VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
        .into_iter()
        .any(pressed)
}
fn notify(action: Action) {
    notify_for(action, unsafe { GetForegroundWindow().0 as isize });
}
fn notify_for(action: Action, hwnd: isize) {
    if let Some(q) = QUEUE.get() {
        assist::dismiss();
        let signal = Signal {
            action,
            hwnd,
            stamp: GENERATION.fetch_add(1, Ordering::Relaxed) + 1,
            now: Instant::now(),
        };
        let _ = q.send(signal);
    }
}
unsafe extern "system" fn keyboard(code: i32, msg: WPARAM, data: LPARAM) -> LRESULT {
    if code == 0 && ACTIVE.load(Ordering::Relaxed) {
        let key = unsafe { &*(data.0 as *const KBDLLHOOKSTRUCT) };
        if !key.flags.contains(LLKHF_INJECTED) {
            let up = key.flags.contains(LLKHF_UP);
            match VIRTUAL_KEY(key.vkCode as u16) {
                VK_LSHIFT | VK_RSHIFT | VK_SHIFT if shortcut() => {
                    if !up {
                        notify(Action::Reset);
                    }
                }
                VK_LSHIFT | VK_RSHIFT | VK_SHIFT => notify(if up {
                    Action::ShiftUp
                } else {
                    Action::ShiftDown
                }),
                _ if up => (),
                VK_TAB if !shortcut() && !pressed(VK_SHIFT) && assist::accept() => {
                    notify(Action::Accept);
                    return LRESULT(1);
                }
                VK_ESCAPE if assist::accept() => {
                    notify(Action::Reset);
                    return LRESULT(1);
                }
                VK_V if pressed(VK_CONTROL) && !pressed(VK_MENU) => notify(Action::Paste),
                VK_INSERT if pressed(VK_SHIFT) && !shortcut() => notify(Action::Paste),
                _ if shortcut() => notify(Action::Reset),
                VK_SPACE => notify(Action::Space),
                // Shift+1 and the common RU/EN question keys. Confirm the
                // actual mark in the focused field before using the short delay.
                VK_1 | VK_7 | VK_OEM_2 if pressed(VK_SHIFT) => notify(Action::PossibleEnd),
                VK_BACK => notify(Action::Back),
                k if matches!(k.0,0x30..=0x5a | 0x60..=0x6f | 0xba..=0xc0 | 0xdb..=0xde) => {
                    notify(Action::Edit)
                }
                _ => notify(Action::Reset),
            }
        }
    }
    unsafe { CallNextHookEx(None, code, msg, data) }
}
unsafe extern "system" fn mouse(code: i32, msg: WPARAM, data: LPARAM) -> LRESULT {
    if code == 0
        && ACTIVE.load(Ordering::Relaxed)
        && matches!(
            msg.0 as u32,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN
        )
    {
        notify(Action::Reset);
    }
    unsafe { CallNextHookEx(None, code, msg, data) }
}

fn automation() -> windows::core::Result<IUIAutomation> {
    // Slow UIA providers must not stall processing in unrelated windows.
    unsafe {
        if let Ok(client) =
            CoCreateInstance::<_, IUIAutomation2>(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
        {
            let _ = client.SetConnectionTimeout(1500);
            let _ = client.SetTransactionTimeout(1200);
            return client.cast();
        }
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
    }
}

pub fn start(app: App, proxy: EventLoopProxy<Event>) {
    let (tx, rx) = mpsc::channel();
    if QUEUE.set(tx).is_err() {
        return;
    }
    enable(app.enabled());
    let errors = proxy.clone();
    std::thread::spawn(move || unsafe {
        let Ok(_key) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), None, 0) else {
            let _ = errors.send_event(Event::Unavailable);
            return;
        };
        let Ok(_mouse) = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), None, 0) else {
            let _ = errors.send_event(Event::Unavailable);
            return;
        };
        let modifiers = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
        let _ = RegisterHotKey(None, 1, modifiers, VK_SPACE.0 as u32);
        let _ = RegisterHotKey(None, 2, modifiers, 0x50);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_HOTKEY {
                match msg.wParam.0 {
                    1 if ACTIVE.load(Ordering::Relaxed) => notify(Action::Menu),
                    2 => {
                        let _ = errors.send_event(Event::Pause);
                    }
                    _ => {}
                }
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
    std::thread::spawn(move || unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            let _ = proxy.send_event(Event::Unavailable);
            return;
        }
        if let Ok(uia) = automation() {
            worker(app, &proxy, &uia, rx);
        } else {
            let _ = proxy.send_event(Event::Unavailable);
        }
        CoUninitialize();
    });
}

fn process_name(hwnd: HWND) -> Option<String> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == std::process::id() {
            return None;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut path = [0u16; 1024];
        let mut size = path.len() as u32;
        let result = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_FORMAT(0),
            PWSTR(path.as_mut_ptr()),
            &mut size,
        );
        let _ = CloseHandle(process);
        result.ok()?;
        Some(profile_for_image(&String::from_utf16_lossy(
            &path[..size as usize],
        )))
    }
}

// Some Windows releases host the Codex UI in OpenAI.Codex_*\app\ChatGPT.exe.
// The executable in resources is a separate worker. Never opt unrelated
// ChatGPT installations into the Codex profile just because of the file name.
fn profile_for_image(path: &str) -> String {
    let path = path.to_ascii_lowercase();
    let mut parts = path.rsplit(['\\', '/']);
    let file = parts.next().unwrap_or_default();
    if file == "chatgpt.exe"
        && parts.next() == Some("app")
        && parts.next().is_some_and(|p| p.starts_with("openai.codex_"))
        && parts.next() == Some("windowsapps")
    {
        return CODEX.to_owned();
    }
    file.to_owned()
}

struct Field {
    element: IUIAutomationElement,
    caret: IUIAutomationTextRange,
    text: String,
    start: bool,
}

const TELEGRAM: &str = "telegram.exe";
const CODEX: &str = "codex.exe";
const MAX_CONTEXT: usize = 180;
const MAX_DRAFT: usize = 1600;

#[derive(Default, Copy, Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Check {
    #[default]
    Waiting,
    Protected,
    Unavailable,
    Selection,
    TooLong,
    Unchanged,
    Unconfirmed,
    Changed,
    Undone,
}

fn text_at_caret(before: &str, count: usize, rich_text: bool) -> Option<(String, bool)> {
    let line = before.rsplit(['\r', '\n', '\u{2028}', '\u{2029}']).next()?;
    // Telegram represents inline emoji, stickers and some rich objects by
    // U+FFFC. Only the plain text *after* such an object is safe to replace.
    let plain = if rich_text {
        line.rsplit(|c: char| {
            c == '\u{fffc}'
                || c.len_utf16() != 1
                || matches!(c, '\u{200d}' | '\u{fe0f}' | '\u{200b}' | '\u{feff}')
        })
        .next()?
    } else {
        line
    };
    let drop_count = plain.chars().count().saturating_sub(count);
    let start = drop_count == 0
        && !line[..line.len() - plain.len()]
            .chars()
            .any(char::is_alphabetic)
        || drop_count > 0
            && plain
                .chars()
                .nth(drop_count - 1)
                .is_some_and(|c| ".!?…".contains(c));
    let mut text: String = plain.chars().skip(drop_count).collect();
    if drop_count > 0 && !plain.chars().nth(drop_count - 1)?.is_whitespace() && !start {
        text = text[text.find(char::is_whitespace)?..].to_string();
    }
    if text.trim().is_empty()
        || text
            .chars()
            .any(|c| c.is_control() || c.len_utf16() != 1 || c == '\u{fffc}')
    {
        return None;
    }
    Some((text, start))
}

fn field(uia: &IUIAutomation, limit: usize, app: &str) -> Option<Field> {
    inspect_field(uia, limit, app, &mut Check::Waiting)
}

fn active_caret(
    element: &IUIAutomationElement,
    pattern: &IUIAutomationTextPattern,
    _app: &str,
) -> Option<IUIAutomationTextRange> {
    unsafe {
        let selection = pattern.GetSelection().ok()?;
        let cursor = match selection.Length().ok()? {
            1 => selection.GetElement(0).ok()?,
            0 => {
                let extended = element
                    .GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id)
                    .ok()?;
                let mut active = windows::core::BOOL(0);
                let caret = extended.GetCaretRange(&mut active).ok()?;
                if !active.as_bool() {
                    return None;
                }
                caret
            }
            _ => return None,
        };
        (cursor
            .CompareEndpoints(
                TextPatternRangeEndpoint_Start,
                &cursor,
                TextPatternRangeEndpoint_End,
            )
            .ok()?
            == 0)
            .then_some(cursor)
    }
}

fn inspect_field(
    uia: &IUIAutomation,
    limit: usize,
    app: &str,
    status: &mut Check,
) -> Option<Field> {
    let (element, pattern) = focused(uia, app, status)?;
    *status = Check::Selection;
    let caret = active_caret(&element, &pattern, app)?;
    read_field(element, pattern, caret, limit, status)
}
fn focused(
    uia: &IUIAutomation,
    app: &str,
    status: &mut Check,
) -> Option<(IUIAutomationElement, IUIAutomationTextPattern)> {
    *status = Check::Unavailable;
    unsafe {
        let element = uia.GetFocusedElement().ok()?;
        let kind = element.CurrentControlType().ok()?;
        *status = Check::Protected;
        if !element.CurrentHasKeyboardFocus().ok()?.as_bool()
            || !element.CurrentIsEnabled().ok()?.as_bool()
            || element.CurrentIsPassword().ok()?.as_bool()
            || !(kind == UIA_EditControlTypeId
                || kind == UIA_DocumentControlTypeId
                || [UIA_GroupControlTypeId, UIA_CustomControlTypeId].contains(&kind))
        {
            return None;
        }
        let class = element
            .CurrentClassName()
            .unwrap_or_default()
            .to_string()
            .to_lowercase();
        if [
            "omnibox",
            "urlbar",
            "addressedit",
            "password",
            "passcode",
            "xterm",
            "terminal",
            "pinentry",
            "credit-card",
            "cardnumber",
            "one-time-code",
            "richeditd2dpt-password",
        ]
        .iter()
        .any(|k| class.contains(k))
        {
            return None;
        }
        let id = element
            .CurrentAutomationId()
            .unwrap_or_default()
            .to_string()
            .to_lowercase();
        {
            let role = element
                .CurrentAriaRole()
                .unwrap_or_default()
                .to_string()
                .to_ascii_lowercase();
            let trusted_document = matches!(
                app,
                "winword.exe" | "notepad.exe" | TELEGRAM | "outlook.exe"
            ) && kind == UIA_DocumentControlTypeId;
            let source_editor = matches!(app, "code.exe" | "cursor.exe")
                && kind == UIA_EditControlTypeId
                && class.contains("monaco")
                && !id.contains("terminal");
            if !trusted_document && !source_editor && !composer(kind, &class, &id, &role) {
                return None;
            }
        }
        if [
            "password",
            "addressedit",
            "urlbar",
            "address and search",
            "omnibox",
            "passwd",
            "passcode",
            "one-time-code",
            "otp-input",
            "credit-card",
            "cardnumber",
            "security-code",
            "addressbar",
            "api-key",
            "secret",
        ]
        .iter()
        .any(|s| id.contains(s))
        {
            return None;
        }
        let val = element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId);
        if let Ok(value) = &val
            && value.CurrentIsReadOnly().ok()?.as_bool()
        {
            return None;
        }
        *status = Check::Unavailable;
        let pattern = element
            .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            .ok()?;
        Some((element, pattern))
    }
}
fn read_field(
    element: IUIAutomationElement,
    pattern: IUIAutomationTextPattern,
    caret: IUIAutomationTextRange,
    limit: usize,
    status: &mut Check,
) -> Option<Field> {
    unsafe {
        // Chromium providers can move ranges across node boundaries.
        // Cap both endpoints to this field before requesting any text.
        let document = pattern.DocumentRange().ok()?;
        let after = caret.Clone().ok()?;
        after
            .MoveEndpointByUnit(TextPatternRangeEndpoint_End, TextUnit_Character, 1)
            .ok()?;
        if after
            .CompareEndpoints(
                TextPatternRangeEndpoint_End,
                &document,
                TextPatternRangeEndpoint_End,
            )
            .ok()?
            > 0
        {
            after
                .MoveEndpointByRange(
                    TextPatternRangeEndpoint_End,
                    &document,
                    TextPatternRangeEndpoint_End,
                )
                .ok()?;
        }
        if !after
            .GetText(2)
            .ok()?
            .to_string()
            .trim_matches(['\n', '\r', '\u{2028}', '\u{2029}', '\u{200b}', '\u{feff}'])
            .is_empty()
        {
            return None;
        }
        *status = Check::Unavailable;
        if limit > MAX_CONTEXT {
            let text = draft::read(&document)?;
            if text.chars().count() > MAX_DRAFT {
                *status = Check::TooLong;
                return None;
            }
            if text.trim().is_empty() {
                return None;
            }
            if !draft::safe(&text) {
                *status = Check::Protected;
                return None;
            }
            let prefix = document.Clone().ok()?;
            prefix
                .MoveEndpointByRange(
                    TextPatternRangeEndpoint_End,
                    &caret,
                    TextPatternRangeEndpoint_End,
                )
                .ok()?;
            if draft::read(&prefix)? != text {
                *status = Check::Selection;
                return None;
            }
            return Some(Field {
                element,
                caret,
                text,
                start: true,
            });
        }
        let range = caret.Clone().ok()?;
        let count = limit.min(MAX_CONTEXT);
        range
            .MoveEndpointByUnit(
                TextPatternRangeEndpoint_Start,
                TextUnit_Character,
                -(count as i32 + 1),
            )
            .ok()?;
        if range
            .CompareEndpoints(
                TextPatternRangeEndpoint_Start,
                &document,
                TextPatternRangeEndpoint_Start,
            )
            .ok()?
            < 0
        {
            range
                .MoveEndpointByRange(
                    TextPatternRangeEndpoint_Start,
                    &document,
                    TextPatternRangeEndpoint_Start,
                )
                .ok()?;
        }
        let before = range.GetText(384).ok()?.to_string();
        let (text, start) = text_at_caret(&before, count, true)?;
        Some(Field {
            element,
            caret,
            text,
            start,
        })
    }
}

// Chromium can expose an editable message composer either as an Edit or
// as a Document. Never treat a generic document, terminal or source editor as one.
fn composer(kind: UIA_CONTROLTYPE_ID, class: &str, id: &str, role: &str) -> bool {
    if matches!(role, "searchbox" | "combobox")
        || [
            "terminal",
            "xterm",
            "monaco",
            "codemirror",
            "codeeditor",
            "ace_text",
            "password",
            "search",
            "find-input",
        ]
        .iter()
        .any(|key| class.contains(key) || id.contains(key))
    {
        return false;
    }
    kind == UIA_EditControlTypeId
        || ([
            UIA_DocumentControlTypeId,
            UIA_GroupControlTypeId,
            UIA_CustomControlTypeId,
        ]
        .contains(&kind)
            && (role == "textbox"
                || [
                    "prosemirror",
                    "composer",
                    "tiptap",
                    "lexical-editor",
                    "prompt-textarea",
                    "contenteditable",
                ]
                .iter()
                .any(|key| class.contains(key) || id.contains(key))))
}

fn current(hwnd: HWND, stamp: u64) -> bool {
    GENERATION.load(Ordering::Relaxed) == stamp
        && unsafe { GetForegroundWindow() == hwnd }
        && !shortcut()
        && !pressed(VK_SHIFT)
        && !pressed(VK_LBUTTON)
}
// A slow text provider should not hold the next keystroke behind a full
// retry schedule. No polling takes place while the worker is idle.
fn wait_current(hwnd: HWND, stamp: u64, millis: u64) -> bool {
    let deadline = Instant::now() + Duration::from_millis(millis);
    loop {
        if GENERATION.load(Ordering::Relaxed) != stamp {
            return false;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return current(hwnd, stamp);
        }
        std::thread::sleep(remaining.min(Duration::from_millis(8)));
    }
}
fn virtual_key(key: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

fn plain_ltr(text: &str) -> bool {
    text.chars().all(|c| {
        c.is_ascii_graphic()
            || matches!(c,' '|'\u{a0}'|'а'..='я'|'А'..='Я'|'ё'|'Ё'|'«'|'»'|'—'|'–'|'…'|'“'|'”'|'’')
    })
}

fn unicode_input(keys: &mut Vec<INPUT>, text: &str) {
    for unit in text.encode_utf16() {
        for flags in [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP] {
            keys.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wScan: unit,
                        dwFlags: flags,
                        ..Default::default()
                    },
                },
            });
        }
    }
}

fn replace(
    uia: &IUIAutomation,
    hwnd: HWND,
    stamp: u64,
    field: &Field,
    new: &str,
    app: &str,
) -> Option<Field> {
    if field.text.contains('\n')
        || field.text.chars().count() > MAX_CONTEXT
        || new.chars().count() > MAX_CONTEXT
    {
        return draft::replace_lines(uia, hwnd, stamp, field, new, app);
    }
    if new.chars().count() > MAX_CONTEXT || new.trim().is_empty() || field.text == new {
        return None;
    }
    let common = field
        .text
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .count()
        .min(
            field
                .text
                .chars()
                .count()
                .min(new.chars().count())
                .saturating_sub(1),
        );
    let old_tail: String = field.text.chars().skip(common).collect();
    let new_tail: String = new.chars().skip(common).collect();
    if old_tail.is_empty() || new_tail.is_empty() || new_tail.chars().any(char::is_control) {
        return None;
    }
    let native = app == "notepad.exe";
    let mut keys = Vec::new();
    let chromium = matches!(
        app,
        CODEX
            | "chrome.exe"
            | "msedge.exe"
            | "browser.exe"
            | "brave.exe"
            | "opera.exe"
            | "vivaldi.exe"
            | "discord.exe"
            | "slack.exe"
            | "chatgpt.exe"
            | "ms-teams.exe"
    );
    if chromium {
        // Rich editors can defer UIA Select() until after new input. Select
        // and type in one batch, only for verified single-unit LTR characters.
        if !plain_ltr(&old_tail) {
            return None;
        }
        keys.push(virtual_key(VK_SHIFT, KEYBD_EVENT_FLAGS(0)));
        for _ in old_tail.chars() {
            keys.push(virtual_key(VK_LEFT, KEYEVENTF_EXTENDEDKEY));
            keys.push(virtual_key(
                VK_LEFT,
                KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP,
            ));
        }
        keys.push(virtual_key(VK_SHIFT, KEYEVENTF_KEYUP));
    }
    if !native {
        unicode_input(&mut keys, &new_tail);
    }
    unsafe {
        // Re-read exactly the suffix we intend to replace. Never delete blind or touch the clipboard.
        let range = field.caret.Clone().ok()?;
        range
            .MoveEndpointByUnit(
                TextPatternRangeEndpoint_Start,
                TextUnit_Character,
                -(old_tail.chars().count() as i32),
            )
            .ok()?;
        if range.GetText(384).ok()? != old_tail.as_str()
            || !uia
                .CompareElements(&field.element, &uia.GetFocusedElement().ok()?)
                .ok()?
                .as_bool()
            || !current(hwnd, stamp)
        {
            return None;
        }
        // Verify that the live caret is still at the original position, even for
        // cursor changes without key events (autocomplete, IME or programmatic edits).
        let pattern = field
            .element
            .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            .ok()?;
        let live = active_caret(&field.element, &pattern, app)?;
        if !live.Compare(&field.caret).is_ok_and(|same| same.as_bool())
            && (live
                .CompareEndpoints(
                    TextPatternRangeEndpoint_End,
                    &field.caret,
                    TextPatternRangeEndpoint_End,
                )
                .ok()?
                != 0)
        {
            return None;
        }
        if !current(hwnd, stamp) {
            return None;
        }
        if native {
            notepad::commit(hwnd, stamp, &old_tail, &new_tail)?;
        } else if chromium {
            if SendInput(&keys, size_of::<INPUT>() as i32) != keys.len() as u32 {
                SendInput(
                    &[virtual_key(VK_SHIFT, KEYEVENTF_KEYUP)],
                    size_of::<INPUT>() as i32,
                );
                return None;
            }
        } else {
            // A re-render can recreate an equivalent range at a paragraph boundary.
            // Remember its verified position only for short text controls.
            let offset = pattern.DocumentRange().ok().and_then(|document| {
                document
                    .MoveEndpointByRange(
                        TextPatternRangeEndpoint_End,
                        &range,
                        TextPatternRangeEndpoint_Start,
                    )
                    .ok()?;
                draft::read(&document)
                    .filter(|s| s.chars().count() <= MAX_DRAFT)
                    .map(|s| s.len())
            });
            if !current(hwnd, stamp) {
                return None;
            }
            range.Select().ok()?;
            // Some Qt providers return success even when the editor rejected
            // the selection. Never inject text unless that exact range is live.
            let selected = draft::wait_for(hwnd, stamp, || {
                current(hwnd, stamp)
                    && (pattern
                        .GetSelection()
                        .and_then(|ranges| ranges.GetElement(0))
                        .is_ok_and(|r| {
                            r.GetText(384).is_ok_and(|v| v == old_tail.as_str())
                                && [TextPatternRangeEndpoint_Start, TextPatternRangeEndpoint_End]
                                    .into_iter()
                                    .all(|edge| r.CompareEndpoints(edge, &range, edge) == Ok(0))
                        })
                        || offset.is_some_and(|n| draft::selected(&pattern, n, &old_tail)))
            });
            if !selected
                || !uia
                    .CompareElements(&field.element, &uia.GetFocusedElement().ok()?)
                    .ok()?
                    .as_bool()
                || field.element.CurrentIsPassword().ok()?.as_bool()
                || !current(hwnd, stamp)
                || SendInput(&keys, size_of::<INPUT>() as i32) != keys.len() as u32
            {
                if GetForegroundWindow() == hwnd
                    && pattern
                        .GetSelection()
                        .ok()?
                        .GetElement(0)
                        .ok()?
                        .Compare(&range)
                        .ok()?
                        .as_bool()
                {
                    let _ = field.caret.Select();
                }
                return None;
            }
        }
    }
    // Providers may publish their new selection asynchronously. Retry only the
    // read, never the destructive edit, and stop immediately when typing resumes.
    for delay in [0, 8, 16, 30, 44, 80, 120] {
        if !wait_current(hwnd, stamp, delay) {
            return None;
        }
        if let Some(after) = self::field(uia, new.chars().count(), app)
            && unsafe {
                uia.CompareElements(&field.element, &after.element)
                    .ok()?
                    .as_bool()
            }
            && after.text.replace('\u{a0}', " ") == new.replace('\u{a0}', " ")
        {
            return Some(after);
        }
    }
    None
}

struct Undo {
    before: String,
    after: String,
    learn: Vec<String>,
    element: IUIAutomationElement,
    keyboard: KeyboardChange,
}
// Count only explicit space-to-hyphen joins vouched for by the engine.
fn preserves_words(before: &str, after: &str, joins: usize) -> bool {
    let words = |s: &str| s.split_whitespace().count();
    let spaces = |s: &str| s.chars().filter(|c| c.is_whitespace()).count();
    if joins > spaces(before) || joins > after.matches('-').count() {
        return false;
    }
    let Some(added) = (words(after) + joins).checked_sub(words(before)) else {
        return false;
    };
    spaces(after) + joins == spaces(before) + added
}
#[derive(Clone, Copy, PartialEq)]
enum Job {
    Accept,
    Boundary,
    Ending,
    Pause,
    Paste,
    Undo,
}
#[derive(Default)]
struct Session {
    hwnd: isize,
    stamp: u64,
    count: usize,
    pending: Option<(Instant, Job)>,
    phrase_due: Option<Instant>,
    cadence: Cadence,
    preserved: String,
    last_shift: Option<Instant>,
    shift_tap: bool,
    history: Vec<Undo>,
    last: Option<Instant>,
    check: Check,
    hint: Option<assist::Hint>,
    activity: Option<Activity>,
    typed: usize,
    live_chars: usize,
    keep_caps: bool,
}

impl Session {
    fn signal(&mut self, s: Signal, timing: Timing) {
        if self.hwnd != s.hwnd
            || self
                .last
                .is_some_and(|last| s.now.duration_since(last) > Duration::from_secs(60))
            || matches!(s.action, Action::Reset | Action::Paste)
        {
            *self = Self::default();
        }
        if !matches!(s.action, Action::Accept) {
            self.hint = None;
        }
        let typing = matches!(s.action, Action::Edit | Action::PossibleEnd | Action::Space);
        let gap = if typing {
            self.cadence.sample(s.now)
        } else {
            self.cadence.estimate()
        };
        let delays = timing.delays(gap);
        self.live_chars = match s.action {
            Action::Edit | Action::PossibleEnd | Action::Space => {
                (self.live_chars + 1).min(MAX_CONTEXT)
            }
            Action::Back => self.live_chars.saturating_sub(1),
            _ => self.live_chars,
        };
        self.last = Some(s.now);
        self.hwnd = s.hwnd;
        self.stamp = s.stamp;
        // A space or a few additional letters immediately after a paste
        // must not truncate the pending check to the last word.
        if matches!(
            s.action,
            Action::Edit | Action::PossibleEnd | Action::Space | Action::Back
        ) && matches!(self.pending, Some((_, Job::Paste)))
        {
            self.pending = Some((s.now + Duration::from_millis(delays.paste), Job::Paste));
            self.last_shift = None;
            self.shift_tap = false;
            return;
        }
        match s.action {
            Action::ShiftDown => self.shift_tap = true,
            Action::ShiftUp => {
                if self.shift_tap {
                    if self
                        .last_shift
                        .is_some_and(|t| s.now.duration_since(t) < Duration::from_millis(420))
                    {
                        self.pending = Some((s.now + Duration::from_millis(22), Job::Undo));
                        self.last_shift = None;
                    } else {
                        self.last_shift = Some(s.now);
                    }
                }
                self.shift_tap = false;
            }
            Action::Reset | Action::Menu | Action::Apply => (),
            Action::Accept => {
                self.pending = Some((s.now, Job::Accept));
            }
            Action::Paste => {
                self.count = 1;
                self.pending = Some((s.now + Duration::from_millis(delays.paste), Job::Paste));
            }
            Action::Back => {
                self.count = self.count.saturating_sub(1);
                self.pending = (self.count > 0)
                    .then_some((s.now + Duration::from_millis(delays.pause), Job::Pause));
                self.history.clear();
                self.preserved.clear();
                self.last_shift = None;
                self.shift_tap = false;
            }
            Action::Edit | Action::PossibleEnd | Action::Space => {
                self.count = (self.count + 1).min(MAX_CONTEXT);
                self.shift_tap = false;
                self.last_shift = None;
                let space = matches!(s.action, Action::Space);
                if space {
                    self.typed += 1;
                }
                let ending = matches!(s.action, Action::PossibleEnd)
                    || space && matches!(self.pending, Some((_, Job::Ending)));
                let (ms, job) = if ending {
                    (delays.end, Job::Ending)
                } else if space {
                    (delays.word, Job::Boundary)
                } else {
                    (delays.pause, Job::Pause)
                };
                self.phrase_due = Some(s.now + Duration::from_millis(delays.pause));
                self.pending = Some((s.now + Duration::from_millis(ms), job));
            }
        }
    }
    fn follow_up(&mut self, job: Job) {
        if matches!(job, Job::Boundary | Job::Ending) && self.count > 0 {
            self.pending = self.phrase_due.take().map(|due| (due, Job::Pause));
        }
    }
    fn apply(
        &mut self,
        app: &App,
        proxy: &EventLoopProxy<Event>,
        uia: &IUIAutomation,
        job: Job,
    ) -> Option<()> {
        let hwnd = HWND(self.hwnd as _);
        if !current(hwnd, self.stamp) || self.count == 0 {
            return None;
        }
        let name = process_name(hwnd)?;
        self.check = Check::Waiting;
        let result = self.apply_in(app, uia, job, &name, |words| {
            let _ = proxy.send_event(Event::Learn(words));
        });
        if let Some(a) = self.activity.take() {
            let _ = proxy.send_event(Event::Activity(a));
        }
        if self.check != Check::Waiting
            && current(hwnd, self.stamp)
            && (job != Job::Boundary || result.is_some())
        {
            let _ = proxy.send_event(Event::Check(name, self.check, job == Job::Paste));
        }
        result
    }
    fn apply_in(
        &mut self,
        app: &App,
        uia: &IUIAutomation,
        job: Job,
        name: &str,
        learn: impl FnOnce(Vec<String>),
    ) -> Option<()> {
        let hwnd = HWND(self.hwnd as _);
        self.activity = None;
        if !app.allows(name) {
            return None;
        }
        let cfg = app.config();
        let profile = cfg.profile(name);
        let cfg = cfg.for_program(name);
        // Qt can change the number of characters independently of keyboard
        // events. Re-read the end of the active draft instead of counting keys.
        let whole = job == Job::Paste
            || (job == Job::Undo
                && self.history.last().is_some_and(|u| {
                    u.after.contains('\n') || u.after.chars().count() > MAX_CONTEXT
                }));
        let limit = if whole { MAX_DRAFT } else { MAX_CONTEXT };
        let mut read = inspect_field(uia, limit, name, &mut self.check);
        for delay in [8, 20, 45] {
            // The first UIA snapshot can still be one event behind the space.
            let retry = match &read {
                Some(f) => {
                    job == Job::Boundary && !f.text.ends_with([' ', '\u{a0}']) && delay <= 20
                }
                None => matches!(self.check, Check::Unavailable | Check::Selection),
            };
            if !retry {
                break;
            }
            if !wait_current(hwnd, self.stamp, delay) {
                return None;
            }
            read = inspect_field(uia, limit, name, &mut self.check);
        }
        let field = read?;
        if job == Job::Ending {
            if !field.text.trim_end().ends_with(['!', '?']) {
                self.check = Check::Waiting;
                return None;
            }
            self.phrase_due = None;
        }
        self.check = Check::Unconfirmed;
        if job == Job::Undo {
            let undo = self.history.last()?;
            if !unsafe {
                uia.CompareElements(&field.element, &undo.element)
                    .ok()?
                    .as_bool()
            } || !field
                .text
                .replace('\u{a0}', " ")
                .starts_with(&undo.after.replace('\u{a0}', " "))
            {
                return None;
            }
            let restored = undo.before.clone()
                + &field
                    .text
                    .chars()
                    .skip(undo.after.chars().count())
                    .collect::<String>();
            let after = replace(uia, hwnd, self.stamp, &field, &restored, name)?;
            if cfg.motion && !whole {
                wave::show(hwnd, self.stamp, &after, &field.text, true);
            }
            if field.text == undo.after {
                undo.keyboard.undo(hwnd, self.stamp);
                self.keep_caps |= undo.keyboard.restored_caps();
            }
            self.live_chars = 0;
            if cfg.learn && !undo.learn.is_empty() {
                learn(undo.learn.clone());
            }
            self.count = restored.chars().count();
            self.preserved = restored.rsplit('\n').next().unwrap_or("").to_string();
            self.history.pop();
            self.check = Check::Undone;
            self.activity = Some(Activity {
                undone: true,
                ..Default::default()
            });
            return Some(());
        }
        if job == Job::Boundary && !field.text.ends_with([' ', '\u{a0}']) {
            return None;
        }
        let mut a = Activity::default();
        if !matches!(job, Job::Paste | Job::Accept) && self.typed > 0 {
            a.typed = std::mem::take(&mut self.typed);
            if cfg.personalize && field.text.ends_with([' ', '\u{a0}']) {
                app.engine.observe(&field.text, &mut a);
            }
        }
        let mode = match (job, name) {
            (Job::Paste, _) => Mode::Full,
            (Job::Boundary, TELEGRAM | CODEX) => Mode::ChatBoundary,
            (Job::Boundary, _) => Mode::Boundary,
            _ => Mode::Pause,
        };
        let suffix = field
            .text
            .strip_prefix(&self.preserved)
            .unwrap_or(&field.text);
        let prefix = &field.text[..field.text.len() - suffix.len()];
        let mut result = if job == Job::Accept {
            let hint = self.hint.take()?;
            if !hint.matches(uia, &field) || !cfg.suggestions {
                return None;
            }
            a.saved = hint.tail.chars().count();
            crate::engine::Correction {
                text: format!("{}{}", suffix, hint.tail),
                ..Default::default()
            }
        } else if profile == Profile::Programming {
            app.engine.keywords_only(suffix, &cfg, mode)
        } else {
            let caps_span = if cfg.smart_caps
                && !self.keep_caps
                && matches!(job, Job::Boundary | Job::Ending | Job::Pause)
                && self.live_chars > 0
                && caps_active()
            {
                self.live_chars
            } else {
                0
            };
            app.engine.correct_input(
                suffix,
                &cfg,
                mode,
                if prefix.is_empty() {
                    field.start
                } else {
                    prefix.trim_end().ends_with(['.', '!', '?'])
                },
                caps_span,
            )
        };
        result.text.insert_str(0, prefix);
        if a.typed > 0 && (cfg.statistics || cfg.personalize) {
            self.activity = Some(a);
        }
        if job == Job::Pause && result.text == field.text && field.text != self.preserved {
            self.hint = assist::hint(app, &cfg, hwnd, self.stamp, &field);
        }
        if result.text == field.text {
            self.check = if self
                .history
                .last()
                .is_some_and(|last| last.after == field.text)
            {
                Check::Changed
            } else {
                Check::Unchanged
            };
            return None;
        }
        let template = job == Job::Boundary && cfg.expand(suffix).is_some();
        if !app.enabled()
            || !template
                && job != Job::Accept
                && !preserves_words(&field.text, &result.text, result.joins)
            || !current(hwnd, self.stamp)
        {
            return None;
        }
        let keyboard = if matches!(job, Job::Boundary | Job::Ending | Job::Pause) {
            PendingKeys::for_edit(
                hwnd,
                self.stamp,
                result.language.filter(|_| cfg.switch_layout),
                result.caps_fixed,
            )
        } else {
            None
        };
        let Some(after) = replace(uia, hwnd, self.stamp, &field, &result.text, name) else {
            if GENERATION.load(Ordering::Relaxed) == self.stamp {
                // Keep the scheduled pause for an independent read of the
                // current draft. Do not retry the old replacement blindly.
                if !matches!(name, TELEGRAM | CODEX) || job != Job::Boundary {
                    self.count = 0;
                }
                self.history.clear();
                self.preserved.clear();
            }
            return None;
        };
        let keyboard = keyboard.map(PendingKeys::apply).unwrap_or_default();
        if result.caps_fixed {
            self.live_chars = 0;
        }
        if cfg.motion && !whole {
            wave::show(hwnd, self.stamp, &after, &field.text, false);
        }
        self.check = Check::Changed;
        if cfg.statistics || cfg.personalize {
            let change = self.activity.get_or_insert_with(Activity::default);
            change.changed = true;
            if change.term.is_some() && !result.learn.is_empty() {
                change.term = None;
                change.pair = None;
            }
            if job != Job::Paste {
                change.typos = result.learn.clone();
            }
            if template || job == Job::Accept {
                change.saved = after
                    .text
                    .chars()
                    .count()
                    .saturating_sub(field.text.chars().count());
            }
        }
        if template || job == Job::Accept {
            self.preserved = after.text.clone();
        }
        if job == Job::Pause && after.text != self.preserved {
            self.hint = assist::hint(app, &cfg, hwnd, self.stamp, &after);
        }
        self.count = result.text.chars().count().min(MAX_CONTEXT);
        if self.history.len() >= 12 {
            self.history.remove(0);
        }
        self.history.push(Undo {
            before: field.text,
            after: after.text,
            learn: result.learn,
            element: field.element,
            keyboard,
        });
        Some(())
    }
}

fn worker(app: App, proxy: &EventLoopProxy<Event>, uia: &IUIAutomation, rx: Receiver<Signal>) {
    let mut session = Session::default();
    let mut timing_window = None;
    let mut telegram = false;
    let mut selection = None;
    loop {
        let wait = session
            .pending
            .map(|(at, _)| at.saturating_duration_since(Instant::now()))
            .unwrap_or(Duration::from_secs(60));
        match rx.recv_timeout(wait) {
            Ok(signal) => {
                if matches!(signal.action, Action::Menu | Action::Apply) {
                    session = Session::default();
                    let _ = assist::dispatch(&app, proxy, uia, signal, &mut selection);
                    continue;
                }
                if app.enabled() && timing_window != Some(signal.hwnd) {
                    timing_window = Some(signal.hwnd);
                    let name = process_name(HWND(signal.hwnd as _));
                    telegram = name.as_deref() == Some(TELEGRAM);
                }

                let (enabled, timing) = app.state(telegram);
                if enabled {
                    session.signal(signal, timing);
                } else {
                    session = Session::default();
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Some((_, mode)) = session.pending.take() {
                    if ((mode == Job::Paste && shortcut()) || pressed(VK_SHIFT))
                        && session
                            .last
                            .is_some_and(|t| t.elapsed() < Duration::from_secs(3))
                    {
                        session.pending = Some((Instant::now() + Duration::from_millis(12), mode));
                        continue;
                    }
                    session.apply(&app, proxy, uia, mode);
                    if app.enabled() && GENERATION.load(Ordering::Relaxed) == session.stamp {
                        session.follow_up(mode);
                    }
                } else {
                    session = Session::default();
                    timing_window = None;
                }
            }
        }
    }
}
