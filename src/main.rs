#![windows_subsystem = "windows"]
mod app;
mod desktop;
mod engine;
#[cfg(test)]
mod tests;

use app::App;
use engine::{Mode, Settings, Theme};
use serde::Deserialize;
use std::path::PathBuf;
use tao::{
    dpi::{LogicalSize, PhysicalPosition},
    event::{Event as TaoEvent, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::windows::WindowBuilderExtWindows,
    window::{Icon, WindowBuilder},
};
use tray_icon::{
    MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem},
};
use windows::{
    Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::*},
    core::{PCWSTR, w},
};
use wry::{NewWindowResponse, WebContext, WebViewBuilder, WebViewBuilderExtWindows};

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase")]
enum Request {
    Ready,
    Author,
    Drag,
    Hide,
    Minimize,
    Maximize,
    Quit,
    Save {
        cfg: Settings,
    },
    Correct {
        id: u32,
        input: String,
        mode: String,
        start: bool,
    },
    Learn {
        words: Vec<String>,
    },
}
enum Event {
    Request(Request),
    Show,
    Pause,
    Learn(Vec<String>),
    CodexCheck(desktop::Check, bool),
    Unavailable,
}

fn main() {
    if let Err(e) = launch() {
        let text: Vec<u16> = format!("Не удалось открыть Sloga.\n{e}\0")
            .encode_utf16()
            .collect();
        unsafe {
            MessageBoxW(
                None,
                PCWSTR(text.as_ptr()),
                w!("Sloga"),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}

fn page_html(theme: Theme) -> serde_json::Result<String> {
    // Paint the saved palette before the first WebView frame, including on restart.
    let html = include_str!("../ui/index.html")
        .replace(
            "{{THEME}}",
            if theme == Theme::Dark {
                "dark"
            } else {
                "light"
            },
        )
        .replace("<!--SKY-->", include_str!("../ui/sky.svg"))
        .replace("<!--NIGHT-->", include_str!("../ui/night.svg"))
        .replace("/*DARK*/", include_str!("../ui/dark.css"))
        .replace("/*GLASS*/", include_str!("../ui/glass.js"))
        .replace("<!--ICONS-->", include_str!("../ui/icons.svg"))
        .replace("<!--LICENSE-->", include_str!("../assets/Lucide-LICENSE"))
        .replace("/*STYLE*/", include_str!("../ui/style.css"))
        .replace("<!--LOGO-->", include_str!("../assets/logo.svg"))
        .replace("<!--KEYS-->", include_str!("../ui/keys.svg"))
        .replace("/*APP*/", include_str!("../ui/app.js"))
        .replace("/*CATALOG*/", &serde_json::to_string(engine::CATALOG)?);
    Ok(html)
}

fn launch() -> Result<(), Box<dyn std::error::Error>> {
    let preview = std::env::args().any(|a| a == "--preview");
    if !preview
        && let Ok(hwnd) = unsafe { FindWindowW(None, w!("Sloga — Автокоррекция")) }
    {
        unsafe {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        }
        return Ok(());
    }
    let dir = if preview {
        std::env::temp_dir().join("SlogaPreview")
    } else {
        PathBuf::from(std::env::var("LOCALAPPDATA")?).join("Sloga")
    };
    std::fs::create_dir_all(&dir)?;
    let app = App::new((!preview).then(|| dir.join("settings.json")))?;
    let event_loop = EventLoopBuilder::<Event>::with_user_event().build();
    let rgba = include_bytes!("../assets/icon.rgba");
    let window = WindowBuilder::new()
        .with_title(if preview {
            "Sloga — Проверка"
        } else {
            "Sloga — Автокоррекция"
        })
        .with_decorations(false)
        .with_undecorated_shadow(true)
        .with_window_icon(Some(Icon::from_rgba(rgba.to_vec(), 64, 64)?))
        .with_inner_size(LogicalSize::new(1060, 718))
        .with_min_inner_size(LogicalSize::new(740, 550))
        .with_visible(false)
        .build(&event_loop)?;
    if let Some(monitor) = window.current_monitor() {
        let bounds = monitor.size();
        let size = window.outer_size();
        let pos = monitor.position();
        window.set_outer_position(PhysicalPosition::new(
            pos.x + (bounds.width.saturating_sub(size.width) / 2) as i32,
            pos.y + (bounds.height.saturating_sub(size.height) / 2) as i32,
        ));
    }
    let menu = Menu::new();
    let show = MenuItem::new("Открыть Sloga", true, None);
    let toggle = MenuItem::new("Приостановить", true, None);
    let exit = MenuItem::new("Выйти", true, None);
    menu.append_items(&[&show, &toggle, &exit])?;
    let tray = TrayIconBuilder::new()
        .with_tooltip("Sloga")
        .with_icon(tray_icon::Icon::from_rgba(rgba.to_vec(), 64, 64)?)
        .with_menu_on_left_click(false)
        .with_menu(Box::new(menu))
        .build()?;
    let proxy = event_loop.create_proxy();
    let (a, b, c) = (show.id().clone(), toggle.id().clone(), exit.id().clone());
    MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
        let _ = proxy.send_event(if e.id == a {
            Event::Show
        } else if e.id == b {
            Event::Pause
        } else if e.id == c {
            Event::Request(Request::Quit)
        } else {
            return;
        });
    }));
    let proxy = event_loop.create_proxy();
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        if matches!(
            e,
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
        ) {
            let _ = proxy.send_event(Event::Show);
        }
    }));
    let proxy = event_loop.create_proxy();
    let mut context = WebContext::new(Some(dir.join("WebView")));
    let theme = app.config().theme;
    let html = page_html(theme)?;
    let web = WebViewBuilder::new_with_web_context(&mut context)
        .with_background_color(match theme {
            Theme::Light => (224, 235, 255, 255),
            Theme::Dark => (10, 15, 33, 255),
        })
        .with_html(html)
        .with_devtools(false)
        .with_default_context_menus(false)
        .with_navigation_handler(|s| s == "about:blank" || s.starts_with("data:text/html"))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_ipc_handler(move |req| {
            if let Ok(msg) = serde_json::from_str::<Request>(req.body()) {
                let _ = proxy.send_event(Event::Request(msg));
            }
        })
        .build(&window)?;
    if !preview {
        desktop::start(app.clone(), event_loop.create_proxy());
    }
    let mut available = true;
    let mut ready = false;
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        let _keep_alive = (&context, &tray);
        let send = |value: serde_json::Value| {
            let _ = web.evaluate_script(&format!("window.receive?.({value})"));
        };
        let action = match event {
            TaoEvent::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => Event::Request(Request::Hide),
            TaoEvent::UserEvent(action) => action,
            _ => return,
        };
        let mut cfg = app.config();
        let mut changed = false;
        match action {
            Event::Request(Request::Ready) => {
                ready = true;
                window.set_visible(true);
                window.set_focus();
            }
            Event::Show => {
                window.set_visible(true);
                window.set_minimized(false);
                window.set_focus();
            }
            Event::Unavailable => available = false,
            Event::CodexCheck(status, pasted) => {
                if ready {
                    send(serde_json::json!({"check":status,"pasted":pasted}));
                }
                return;
            }
            Event::Request(Request::Author) => {
                // This command has no URL parameter. Keep WebView navigation local.
                let result = unsafe {
                    ShellExecuteW(
                        None,
                        w!("open"),
                        w!("https://t.me/xchessman"),
                        PCWSTR::null(),
                        PCWSTR::null(),
                        SW_SHOWNORMAL,
                    )
                };
                if result.0 as isize <= 32 {
                    let _ = web.evaluate_script(
                        "toast('Не удалось открыть Telegram. Профиль @xchessman')",
                    );
                }
                return;
            }
            Event::Request(Request::Drag) => {
                let _ = window.drag_window();
                return;
            }
            Event::Request(Request::Minimize) => {
                window.set_minimized(true);
                return;
            }
            Event::Request(Request::Maximize) => {
                window.set_maximized(!window.is_maximized());
                return;
            }
            Event::Request(Request::Hide) if !preview => {
                window.set_visible(false);
                return;
            }
            Event::Request(Request::Quit | Request::Hide) => {
                *flow = ControlFlow::Exit;
                return;
            }
            Event::Request(Request::Save { cfg: next }) => {
                cfg = next;
                changed = true;
            }
            Event::Pause => {
                cfg.enabled = !cfg.enabled;
                changed = true;
            }
            Event::Learn(words) | Event::Request(Request::Learn { words }) => {
                changed = cfg.remember_undo(words);
            }
            Event::Request(Request::Correct {
                id,
                input,
                mode,
                start,
            }) => {
                if input.len() > 8192 {
                    return;
                }
                let which = match mode.as_str() {
                    "space" => Mode::Boundary,
                    "pause" => Mode::Pause,
                    _ => Mode::Full,
                };
                let corrected = app.engine.correct(&input, &cfg, which, start);
                send(serde_json::json!({"id":id,"result":corrected}));
                return;
            }
        }
        let failed = changed && app.set(cfg).is_err();
        if !preview {
            desktop::enable(available && app.enabled());
        }
        toggle.set_text(if app.enabled() {
            "Приостановить"
        } else {
            "Включить"
        });
        let _ = tray.set_tooltip(Some(if app.enabled() && available {
            "Sloga — Работает"
        } else {
            "Sloga — Пауза"
        }));
        if ready {
            send(serde_json::json!({"cfg":app.config(),"available":available,"failed":failed}));
        }
    });
}
