//! Native edit controls accept an entire Unicode replacement as a single undoable edit.
use super::*;
use windows::Win32::UI::Controls::{EM_GETSEL, EM_REPLACESEL, EM_SETSEL};

fn focused_editor(parent: HWND) -> Option<HWND> {
    unsafe {
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        GetGUIThreadInfo(0, &mut info).ok()?;
        let edit = info.hwndFocus;
        if edit.is_invalid() || GetAncestor(edit, GA_ROOT) != parent {
            return None;
        }
        let mut class = [0u16; 80];
        let n = GetClassNameW(edit, &mut class);
        let class = String::from_utf16_lossy(&class[..n as usize]).to_ascii_lowercase();
        (class == "edit" || class.starts_with("richedit")).then_some(edit)
    }
}

// These three system messages are marshalled by Windows across process boundaries.
unsafe fn send(edit: HWND, msg: u32, w: usize, l: isize) -> Option<()> {
    let result = unsafe {
        SendMessageTimeoutW(
            edit,
            msg,
            WPARAM(w),
            LPARAM(l),
            SMTO_ABORTIFHUNG | SMTO_BLOCK | SMTO_ERRORONEXIT,
            160,
            None,
        )
    };
    (result.0 != 0).then_some(())
}
fn selection(edit: HWND) -> Option<(u32, u32)> {
    let (mut start, mut end) = (u32::MAX, u32::MAX);
    unsafe {
        send(
            edit,
            EM_GETSEL,
            (&raw mut start) as usize,
            (&raw mut end) as isize,
        )?;
    }
    (start <= end && end != u32::MAX).then_some((start, end))
}

pub(super) fn commit(hwnd: HWND, stamp: u64, old: &str, new: &str) -> Option<()> {
    let edit = focused_editor(hwnd)?;
    let (start, end) = selection(edit)?;
    let from = end.checked_sub(old.encode_utf16().count() as u32)?;
    let wide: Vec<_> = new.encode_utf16().chain([0]).collect();
    if start != end || !current(hwnd, stamp) {
        return None;
    }
    unsafe {
        send(edit, EM_SETSEL, from as usize, end as isize)?;
        if selection(edit) != Some((from, end))
            || focused_editor(hwnd) != Some(edit)
            || !current(hwnd, stamp)
        {
            // Do not leave text selected for the next physical keystroke.
            if selection(edit) == Some((from, end)) {
                let _ = send(edit, EM_SETSEL, end as usize, end as isize);
            }
            return None;
        }
        send(edit, EM_REPLACESEL, 1, wide.as_ptr() as isize)?;
    }
    let expected = from + wide.len() as u32 - 1;
    (selection(edit) == Some((expected, expected))).then_some(())
}
