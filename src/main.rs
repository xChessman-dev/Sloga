#![windows_subsystem = "windows"]
mod app;
mod desktop;
mod engine;
mod palette;
#[cfg(test)]
mod tests;
mod timing;
mod windows_settings;

use app::App;
use engine::{Mode, Settings, Theme};
use serde::Deserialize;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use tao::platform::windows::WindowExtWindows;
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
use windows::Win32::Foundation::HWND;
use windows::{
    Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::*},
    core::{PCWSTR, w},
};
use wry::{
    MemoryUsageLevel, NewWindowResponse, WebContext, WebViewBuilder, WebViewBuilderExtWindows,
    WebViewExtWindows,
};

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase")]
enum Request {
    Ready,
    Startup {
        on: bool,
    },
    Export,
    Import,
    ResetMemory,
    ResetStats,
    Author,
    Drag,
    Hide,
    Minimize,
    Maximize,
    Quit,
    Save {
        cfg: Box<Settings>,
    },
    Correct {
        id: u32,
        input: String,
        mode: String,
        start: bool,
        #[serde(default)]
        caps_span: usize,
    },
    EditorApplied {
        id: u32,
    },
    EditorUndo {
        id: u32,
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
    Check(String, desktop::Check, bool),
    Activity(engine::Activity),
    Palette(palette::Input),
    PaletteAction(palette::Action),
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
        .replace("/*TIMING*/", &serde_json::to_string(&timing::catalog())?)
        .replace("/*CATALOG*/", &serde_json::to_string(engine::CATALOG)?);
    Ok(html)
}

fn settings_view(
    window: &tao::window::Window,
    context: &mut WebContext,
    theme: Theme,
    proxy: tao::event_loop::EventLoopProxy<Event>,
) -> Result<wry::WebView, Box<dyn std::error::Error>> {
    let html = page_html(theme)?;
    let web = WebViewBuilder::new_with_web_context(context)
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
        .build(window)?;
    Ok(web)
}

fn launch() -> Result<(), Box<dyn std::error::Error>> {
    let background = std::env::args().any(|a| a == "--tray");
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
    // Autostart only needs the engine and tray. No browser processes are
    // created until the first time the settings window is actually opened.
    let mut context = WebContext::new(Some(dir.join("WebView")));
    let mut web = if background {
        None
    } else {
        Some(settings_view(
            &window,
            &mut context,
            app.config().theme,
            event_loop.create_proxy(),
        )?)
    };
    let mut checks = std::collections::VecDeque::<(String, serde_json::Value)>::new();
    if !app.enabled() {
        toggle.set_text("Включить");
    }
    if !preview {
        desktop::start(app.clone(), event_loop.create_proxy());
    }
    let mut palette = None;
    let mut pending_editor = None;
    let mut editor_history: Vec<(u32, desktop::KeyboardChange)> = Vec::new();
    let mut flush_at = None;
    let mut available = true;
    let mut ready = false;
    let event_loop_proxy = event_loop.create_proxy();
    event_loop.run(move |event, target, flow| {
        if flush_at.is_some_and(|t|Instant::now()>=t) {
            flush_at=if app.flush().is_ok(){None}else{Some(Instant::now()+Duration::from_secs(30))};
        }
        *flow = flush_at.map_or(ControlFlow::Wait,ControlFlow::WaitUntil);
        let owner=HWND(window.hwnd() as _);
        if palette::handle(&event,&mut palette,&app,&event_loop_proxy,target){return;}
        let showing=matches!(&event,TaoEvent::UserEvent(Event::Show));
        let focused=matches!(&event,TaoEvent::WindowEvent{event:WindowEvent::Focused(true),..});
        if web.is_none() && (showing || focused || window.is_visible()) {
            match settings_view(&window,&mut context,app.config().theme,event_loop_proxy.clone()){
                Ok(view)=>web=Some(view),
                Err(err)=>{
                    window.set_visible(false);
                    let message:Vec<_>=format!("Не удалось открыть настройки Sloga.\n{err}\0").encode_utf16().collect();
                    unsafe {MessageBoxW(None,PCWSTR(message.as_ptr()),w!("Sloga"),MB_OK|MB_ICONERROR);}
                    return;
                }
            }
        }
        let send = |value: serde_json::Value| {
            if let Some(view)=&web{let _=view.evaluate_script(&format!("window.receive?.({value})"));}
        };
        if let Some(view)=&web{
            if showing||focused{
                let _=view.set_memory_usage_level(MemoryUsageLevel::Normal);
            }else if matches!(&event,TaoEvent::WindowEvent{event:WindowEvent::Focused(false),..}){
                let _=view.set_memory_usage_level(MemoryUsageLevel::Low);
            }
        }
        let action = match event {
            TaoEvent::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => Event::Request(Request::Hide),
            TaoEvent::UserEvent(action) => action,
            _ => return,
        };
        // Frequent notifications should not clone the full personal dictionary.
        match action {
            Event::Activity(a)=>{
                app.record(a);
                if flush_at.is_none(){flush_at=Some(Instant::now()+Duration::from_secs(15));}
                *flow=ControlFlow::WaitUntil(flush_at.unwrap());
                if ready && window.is_visible(){send(serde_json::json!({"stats":app.memory()}));}
                return;
            }
            Event::Check(name,status, pasted) => {
                let at=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
                let update=serde_json::json!({"program":name,"check":status,"pasted":pasted,"at":at});
                if ready {send(update);} else {
                    // Preserve only the last status per program, never its text.
                    checks.retain(|(app,_)|app!=&name);
                    if checks.len()>=64{checks.pop_front();}
                    checks.push_back((name,update));
                }
                return;
            }
            _=>{}
        }
        let mut cfg = app.config();
        let mut changed = false;
        match action {
            Event::Request(Request::Ready) => {
                ready = true;
                if !background {window.set_visible(true);window.set_focus();}
            }
            Event::Show => {
                window.set_visible(true);
                window.set_minimized(false);
                window.set_focus();
            }
            Event::Unavailable => available = false,
            Event::Palette(_)|Event::PaletteAction(_)|Event::Activity(_)|Event::Check(..)=>return,
            Event::Request(Request::Startup{on})=>{
                let result=if preview{Err(std::io::Error::other("Недоступно в режиме просмотра"))}else{windows_settings::set_startup(on)};
                let message=match result{Ok(()) if on=>"Sloga будет запускаться в трее".into(),Ok(())=>"Автозагрузка выключена".into(),Err(e)=>format!("Не удалось изменить автозагрузку. {e}")};
                send(serde_json::json!({"notice":message,"startup":windows_settings::startup()}));return;
            }
            Event::Request(cmd @ (Request::Export|Request::Import))=>{
                if preview{return;}
                let save=matches!(cmd,Request::Export);
                match windows_settings::transfer(&app,owner,save){
                    Ok(Some(message))=>{send(serde_json::json!({"notice":message,"restored":!save}));if !save{desktop::reset();}},
                    Ok(None)=>return,
                    Err(e)=>{send(serde_json::json!({"notice":format!("Не удалось перенести профиль. {e}")}));return;}
                }
            }
            Event::Request(Request::ResetMemory)=>{cfg.memory.terms.clear();cfg.memory.pairs.clear();cfg.memory.typos.clear();changed=true;}
            Event::Request(Request::ResetStats)=>{cfg.memory.typed=0;cfg.memory.changes=0;cfg.memory.saved=0;cfg.memory.undone=0;cfg.memory.daily.clear();changed=true;}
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
                    send(serde_json::json!({"notice":"Не удалось открыть Telegram. Профиль @xchessman"}));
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
                if let Some(view)=&web{
                    let _=view.set_memory_usage_level(MemoryUsageLevel::Low);
                    let _=view.evaluate_script("document.body.classList.add('sleep')");
                }
                window.set_visible(false);
                return;
            }
            Event::Request(Request::Quit | Request::Hide) => {
                if flush_at.is_some(){let _=app.flush();}
                *flow = ControlFlow::Exit;
                return;
            }
            Event::Request(Request::Save { cfg: next }) => {
                let memory=cfg.memory;
                cfg = *next;
                cfg.memory=memory;
                desktop::reset();
                changed = true;
            }
            Event::Pause => {
                cfg.enabled = !cfg.enabled;
                changed = true;
            }
            Event::Learn(words) | Event::Request(Request::Learn { words }) => {
                changed = cfg.remember_undo(words);
            }
            Event::Request(Request::EditorApplied{id})=>{
                if let Some((request,keys))=pending_editor.take() && request==id && app.enabled(){
                    let change=desktop::PendingKeys::apply(keys);
                    if editor_history.len()>=16{editor_history.remove(0);}
                    editor_history.push((id,change));
                }
                return;
            }
            Event::Request(Request::EditorUndo{id})=>{
                if let Some(pos)=editor_history.iter().position(|(key,_)|*key==id) && app.enabled(){
                    editor_history.remove(pos).1.undo_editor(window.hwnd());
                }
                return;
            }
            Event::Request(Request::Correct {
                id,
                input,
                mode,
                start,
                caps_span,
            }) => {
                if input.len() > 8192 {
                    return;
                }
                let which = match mode.as_str() {
                    "space" => Mode::Boundary,
                    "pause" => Mode::Pause,
                    _ => Mode::Full,
                };
                let live=matches!(which,Mode::Pause|Mode::Boundary);
                let span=if mode=="all" {input.chars().count()}else if live{caps_span.min(input.chars().count())}else{0};
                let corrected=app.engine.correct_input(&input,&cfg,which,start,span);
                pending_editor=if live && !preview && input!=corrected.text {
                    desktop::PendingKeys::editor(window.hwnd(),corrected.language.filter(|_|cfg.switch_layout),corrected.caps_fixed).map(|keys|(id,keys))
                }else{None};
                let hint=if which==Mode::Pause {app.engine.suggest(&corrected.text,&cfg)} else {None};
                send(serde_json::json!({"id":id,"result":corrected,"hint":hint}));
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
            send(serde_json::json!({"cfg":app.config(),"startup":!preview && windows_settings::startup(),"available":available,"failed":failed}));
            for (_,update) in checks.drain(..){send(update);}
        }
    });
}
