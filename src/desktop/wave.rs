//! Click-through light sweep. Only rectangles leave the UI Automation thread.
use super::*;
#[cfg(test)]
pub(super) static FRAMES: AtomicU64 = AtomicU64::new(0);
use windows::{
    Win32::{Graphics::Gdi::*, System::Ole::*},
    core::w,
};

#[derive(Clone, Copy, Debug)]
struct Line {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

fn bounds(range: &IUIAutomationTextRange) -> Option<Vec<Line>> {
    unsafe {
        let array = range.GetBoundingRectangles().ok()?;
        if array.is_null() {
            return None;
        }
        let result = (|| {
            if SafeArrayGetDim(array) != 1 || SafeArrayGetElemsize(array) != 8 {
                return None;
            }
            let lo = SafeArrayGetLBound(array, 1).ok()?;
            let hi = SafeArrayGetUBound(array, 1).ok()?;
            if hi < lo || hi - lo >= 32 || (hi - lo + 1) % 4 != 0 {
                return None;
            }
            let mut lines = Vec::new();
            for index in (lo..=hi).step_by(4) {
                let mut coords = [0f64; 4];
                for (offset, slot) in coords.iter_mut().enumerate() {
                    SafeArrayGetElement(
                        array,
                        &(index + offset as i32),
                        std::ptr::from_mut(slot).cast(),
                    )
                    .ok()?;
                }
                let [x, y, width, height] = coords;
                if !coords.iter().all(|c| c.is_finite() && c.abs() < 100_000.)
                    || !(1.0..=5000.).contains(&width)
                    || !(6.0..=150.).contains(&height)
                {
                    continue;
                }
                lines.push(Line {
                    x: x.floor() as i32 - 3,
                    y: y.floor() as i32 - 2,
                    width: width.ceil() as i32 + 6,
                    height: height.ceil() as i32 + 4,
                });
            }
            (!lines.is_empty()).then_some(lines)
        })();
        let _ = SafeArrayDestroy(array);
        result
    }
}

pub(super) fn anchor(field: &Field) -> Option<(i32, i32)> {
    unsafe {
        let range = field.caret.Clone().ok()?;
        range
            .MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -1)
            .ok()?;
        let line = *bounds(&range)?.last()?;
        Some((line.x + line.width - 3, line.y + line.height))
    }
}
fn extent(before: &str, after: &str) -> (usize, bool) {
    let common = before
        .chars()
        .zip(after.chars())
        .take_while(|(a, b)| a == b)
        .count();
    let prefix = after.chars().take(common).collect::<String>();
    let start = prefix
        .rfind(char::is_whitespace)
        .map_or(0, |i| i + prefix[i..].chars().next().unwrap().len_utf8());
    let tail = &after[start..];
    (tail.chars().count(), tail.split_whitespace().count() > 1)
}

pub(super) fn show(hwnd: HWND, stamp: u64, after: &Field, before: &str, reverse: bool) {
    let mut animate = 1i32;
    if !current(hwnd, stamp) {
        return;
    }
    let (len, long) = extent(before, &after.text);
    let lines = unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut animate).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        if animate == 0 {
            return;
        }
        let Ok(range) = after.caret.Clone() else {
            return;
        };
        if range
            .MoveEndpointByUnit(
                TextPatternRangeEndpoint_Start,
                TextUnit_Character,
                -(len as i32),
            )
            .is_err()
        {
            return;
        }
        let Some(lines) = bounds(&range) else {
            return;
        };
        lines
    };
    let parent = hwnd.0 as isize;
    // Do not block autocorrection while the light passes over the new text.
    let _ = std::thread::Builder::new()
        .name("sloga-wave".into())
        .spawn(move || {
            animate_lines(HWND(parent as _), stamp, &lines, long, reverse);
        });
}

struct Overlay {
    window: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u32,
    line: Line,
}
impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.window);
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

impl Overlay {
    fn new(line: Line) -> Option<Self> {
        unsafe {
            let window = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST,
                w!("STATIC"),
                None,
                WS_POPUP,
                line.x,
                line.y,
                line.width,
                line.height,
                None,
                None,
                None,
                None,
            )
            .ok()?;
            let dc = CreateCompatibleDC(None);
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: line.width,
                    biHeight: -line.height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                let _ = DestroyWindow(window);
                let _ = DeleteDC(dc);
                return None;
            };
            let previous = SelectObject(dc, bitmap.into());
            let overlay = Self {
                window,
                dc,
                bitmap,
                previous,
                bits: bits.cast(),
                line,
            };
            if previous.is_invalid() || bits.is_null() {
                return None;
            }
            Some(overlay)
        }
    }
    fn paint(&mut self, t: f32, reverse: bool) {
        let Line {
            x,
            y,
            width,
            height,
        } = self.line;
        let progress = if reverse { 1. - t } else { t };
        let center = (progress * 1.6 - 0.3) * width as f32;
        let spread = (width as f32 * 0.35).clamp(12., 115.);
        let fade = (t.min(1. - t) * 7.).clamp(0., 1.);
        let pixels =
            unsafe { std::slice::from_raw_parts_mut(self.bits, (width * height) as usize) };
        pixels.fill(0);
        let x1 = ((center - spread).floor() as i32).max(0);
        let x2 = ((center + spread).ceil() as i32).min(width);
        for col in x1..x2 {
            let dx = (col as f32 - center) / spread;
            let peak = (1. - dx.abs()).max(0.);
            let edge = (col.min(width - col) as f32 / 4.).min(1.);
            let color = [
                137. + dx * 103.,
                100. + (-dx).max(0.) * 90.,
                255. - dx.max(0.) * 39.,
            ];
            for row in 0..height {
                let v = row as f32 / height as f32;
                let underline = (1. - ((v - 0.87) * 11.).abs()).max(0.);
                let alpha = fade * edge * peak * (0.39 * (4. * v * (1. - v)) + 0.55 * underline);
                pixels[(row * width + col) as usize] = ((255. * alpha) as u32) << 24
                    | ((color[0] * alpha) as u32) << 16
                    | ((color[1] * alpha) as u32) << 8
                    | (color[2] * alpha) as u32;
            }
        }
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            let _drawn = UpdateLayeredWindow(
                self.window,
                None,
                Some(&POINT { x, y }),
                Some(&SIZE {
                    cx: width,
                    cy: height,
                }),
                Some(self.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            #[cfg(test)]
            if _drawn.is_ok() && t > 0.1 && t < 0.9 {
                FRAMES.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}
fn animate_lines(hwnd: HWND, stamp: u64, lines: &[Line], long: bool, reverse: bool) {
    if !current(hwnd, stamp) {
        return;
    }
    let mut overlays: Vec<_> = lines.iter().copied().filter_map(Overlay::new).collect();
    if overlays.is_empty() {
        return;
    }
    let duration = if long { 0.35 } else { 0.15 };
    let started = Instant::now();
    for overlay in &mut overlays {
        overlay.paint(0., reverse);
        unsafe {
            let _ = ShowWindow(overlay.window, SW_SHOWNOACTIVATE);
        }
    }
    while current(hwnd, stamp) {
        let t = started.elapsed().as_secs_f32() / duration;
        if t >= 1. {
            break;
        }
        for overlay in &mut overlays {
            overlay.paint(t, reverse);
        }
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(Duration::from_millis(12));
    }
}

#[test]
fn sweep_extent_starts_at_changed_word() {
    assert_eq!(extent("Я сегодян ", "Я сегодня "), (8, false));
    assert_eq!(extent("Я там саша ", "Я там Саша "), (5, false));
    assert_eq!(
        extent("Привет мир как дела", "Привет, мир! Как дела?"),
        (22, true)
    );
}
