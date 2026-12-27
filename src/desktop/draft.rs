//! Multi-line edits for plain drafts. Never paste from the clipboard or simulate
//! Enter. A replacement is limited to one confirmed text range at a time.
use super::*;

pub(super) fn read(range: &IUIAutomationTextRange) -> Option<String> {
    let s = unsafe { range.GetText((MAX_DRAFT * 2 + 2) as i32) }
        .ok()?
        .to_string();
    Some(
        s.replace("\r\n", "\n")
            .replace(['\r', '\u{2028}', '\u{2029}'], "\n"),
    )
}
pub(super) fn safe(s: &str) -> bool {
    s.split('\n').all(plain_ltr) && s.chars().count() <= MAX_DRAFT
}
fn equivalent(a: &str, b: &str) -> bool {
    a.replace('\u{a0}', " ") == b.replace('\u{a0}', " ")
}
fn matches_focus(uia: &IUIAutomation, hwnd: HWND, stamp: u64, original: &Field) -> bool {
    if !current(hwnd, stamp) {
        return false;
    }
    unsafe {
        let Ok(el) = uia.GetFocusedElement() else {
            return false;
        };
        uia.CompareElements(&original.element, &el)
            .is_ok_and(|b| b.as_bool())
            && el.CurrentIsPassword().is_ok_and(|b| !b.as_bool())
            && el.CurrentHasKeyboardFocus().is_ok_and(|b| b.as_bool())
    }
}
fn range_at(
    doc: &IUIAutomationTextRange,
    line: &str,
    offset: usize,
) -> Option<IUIAutomationTextRange> {
    // UIA providers count paragraph boundaries differently. Starting from the
    // document end, locate both endpoints by their actual text prefixes.
    unsafe {
        let full = read(doc)?;
        let end = offset.checked_add(line.len())?;
        if full.get(offset..end)? != line {
            return None;
        }
        let at = |index: usize| -> Option<IUIAutomationTextRange> {
            let prefix = doc.Clone().ok()?;
            let back = full[index..].chars().count() as i32;
            if back > 0 {
                prefix
                    .MoveEndpointByUnit(TextPatternRangeEndpoint_End, TextUnit_Character, -back)
                    .ok()?;
            }
            for _ in 0..=24 {
                let got = read(&prefix)?;
                if got == full[..index] {
                    return Some(prefix);
                }
                let step = if got.len() < index { 1 } else { -1 };
                if prefix
                    .MoveEndpointByUnit(TextPatternRangeEndpoint_End, TextUnit_Character, step)
                    .ok()?
                    == 0
                {
                    break;
                }
            }
            None
        };
        let start = at(offset)?;
        let span = at(end)?;
        span.MoveEndpointByRange(
            TextPatternRangeEndpoint_Start,
            &start,
            TextPatternRangeEndpoint_End,
        )
        .ok()?;
        (read(&span)? == line).then_some(span)
    }
}
pub(super) fn selected(p: &IUIAutomationTextPattern, offset: usize, old: &str) -> bool {
    unsafe {
        let Ok(ranges) = p.GetSelection() else {
            return false;
        };
        if ranges.Length().ok() != Some(1) {
            return false;
        }
        let Ok(actual) = ranges.GetElement(0) else {
            return false;
        };
        // Text ranges recreated by the renderer may have different identities
        // at the same paragraph boundary. Check text and absolute offset.
        if read(&actual).as_deref() != Some(old) {
            return false;
        }
        let Ok(prefix) = p.DocumentRange() else {
            return false;
        };
        prefix
            .MoveEndpointByRange(
                TextPatternRangeEndpoint_End,
                &actual,
                TextPatternRangeEndpoint_Start,
            )
            .is_ok()
            && read(&prefix).is_some_and(|s| s.len() == offset)
    }
}
pub(super) fn wait_for(hwnd: HWND, stamp: u64, mut condition: impl FnMut() -> bool) -> bool {
    for wait in [0, 6, 12, 24, 40, 70, 100] {
        if !wait_current(hwnd, stamp, wait) {
            return false;
        }
        if condition() {
            return true;
        }
    }
    false
}

pub(super) fn replace_lines(
    uia: &IUIAutomation,
    hwnd: HWND,
    stamp: u64,
    original: &Field,
    new: &str,
    app: &str,
) -> Option<Field> {
    if !safe(new) || !safe(&original.text) || new.trim().is_empty() {
        return None;
    }
    let mut lines: Vec<_> = original.text.split('\n').map(str::to_owned).collect();
    let target: Vec<_> = new.split('\n').collect();
    if lines.len() != target.len() {
        return None;
    }
    let modified: Vec<_> = (0..lines.len())
        .filter(|&i| lines[i] != target[i])
        .collect();
    if modified.is_empty() || modified.len() > 24 {
        return None;
    }
    let focus = || matches_focus(uia, hwnd, stamp, original);
    if !focus() {
        return None;
    }
    unsafe {
        let pattern = original
            .element
            .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            .ok()?;
        let doc = pattern.DocumentRange().ok()?;
        let live = active_caret(&original.element, &pattern, app)?;
        let to_cursor = doc.Clone().ok()?;
        to_cursor
            .MoveEndpointByRange(
                TextPatternRangeEndpoint_End,
                &live,
                TextPatternRangeEndpoint_End,
            )
            .ok()?;
        if read(&doc)? != original.text || read(&to_cursor)? != original.text {
            return None;
        }
        // Preflight every range before issuing the first edit.
        let mut offsets = Vec::new();
        for &i in &modified {
            if lines[i].trim().is_empty() || target[i].trim().is_empty() {
                return None;
            }
            let offset = lines[..i].iter().map(|s| s.len() + 1).sum();
            range_at(&doc, &lines[i], offset)?;
            offsets.push(offset);
        }
        for (&i, offset) in modified.iter().zip(offsets).rev() {
            if !focus() {
                return None;
            }
            let el = uia.GetFocusedElement().ok()?;
            let pattern = el
                .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
                .ok()?;
            let doc = pattern.DocumentRange().ok()?;
            if !equivalent(&read(&doc)?, &lines.join("\n")) {
                return None;
            }
            let span = range_at(&doc, &lines[i], offset)?;
            if !focus() {
                return None;
            }
            span.Select().ok()?;
            if !wait_for(hwnd, stamp, || {
                current(hwnd, stamp) && selected(&pattern, offset, &lines[i])
            }) || !focus()
                || !current(hwnd, stamp)
            {
                if focus() && selected(&pattern, offset, &lines[i]) {
                    let _ = original.caret.Select();
                }
                return None;
            }
            let mut keys = Vec::new();
            unicode_input(&mut keys, target[i]);
            if !current(hwnd, stamp) {
                return None;
            }
            if SendInput(&keys, size_of::<INPUT>() as i32) != keys.len() as u32 {
                return None;
            }
            lines[i] = target[i].to_owned();
            let expected = lines.join("\n");
            if !wait_for(hwnd, stamp, || {
                current(hwnd, stamp)
                    && pattern
                        .DocumentRange()
                        .ok()
                        .and_then(|d| read(&d))
                        .is_some_and(|s| equivalent(&s, &expected))
            }) {
                return None;
            }
            if !wait_current(hwnd, stamp, 60) {
                return None;
            }
        }
        if !focus() {
            return None;
        }
        let end = pattern.DocumentRange().ok()?;
        end.MoveEndpointByRange(
            TextPatternRangeEndpoint_Start,
            &end,
            TextPatternRangeEndpoint_End,
        )
        .ok()?;
        end.Select().ok()?;
        let mut result = None;
        wait_for(hwnd, stamp, || {
            if !focus() {
                return false;
            }
            result = field(uia, MAX_DRAFT, app).filter(|f| equivalent(&f.text, new));
            result.is_some()
        });
        result
    }
}
