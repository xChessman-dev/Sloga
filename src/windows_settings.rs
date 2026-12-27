use crate::{
    app::{self, App},
    engine::Settings,
};
use std::{
    io,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::PathBuf,
};
use windows::{
    Win32::{
        Foundation::*,
        System::Registry::*,
        UI::{Controls::Dialogs::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, PWSTR, w},
};
const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
fn command() -> io::Result<Vec<u16>> {
    let path = std::env::current_exe()?;
    let cmd: Vec<_> = "\""
        .encode_utf16()
        .chain(path.as_os_str().encode_wide())
        .chain("\" --tray\0".encode_utf16())
        .collect();
    if cmd.len() > 260 {
        return Err(io::Error::other("Слишком длинный путь к Sloga"));
    }
    Ok(cmd)
}
pub fn startup() -> bool {
    let Ok(command) = command() else {
        return false;
    };
    let mut buffer = [0u16; 300];
    let mut size = size_of_val(&buffer) as u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            w!("Sloga"),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        ) == ERROR_SUCCESS
            && buffer.get(..size as usize / 2) == Some(&command)
    }
}
pub fn set_startup(on: bool) -> io::Result<()> {
    unsafe {
        let error = if on {
            let cmd = command()?;
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                w!("Sloga"),
                REG_SZ.0,
                Some(cmd.as_ptr().cast()),
                (cmd.len() * 2) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("Sloga"))
        };
        if error != ERROR_SUCCESS && (on || error != ERROR_FILE_NOT_FOUND) {
            return Err(io::Error::from_raw_os_error(error.0 as i32));
        }
    }
    if startup() != on {
        return Err(io::Error::other("Проверьте автозагрузку в Windows"));
    }
    Ok(())
}
fn pick(owner: HWND, save: bool) -> io::Result<Option<PathBuf>> {
    let mut buf = vec![0u16; 32768];
    if save {
        for (v, c) in buf.iter_mut().zip("Sloga-profile.json".encode_utf16()) {
            *v = c;
        }
    }
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: w!("Профиль Sloga (*.json)\0*.json\0"),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrDefExt: w!("json"),
        lpstrTitle: if save {
            w!("Экспорт профиля Sloga")
        } else {
            w!("Импорт профиля Sloga")
        },
        Flags: OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | OFN_DONTADDTORECENT
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            },
        ..Default::default()
    };
    unsafe {
        let ok = if save {
            GetSaveFileNameW(&mut dialog)
        } else {
            GetOpenFileNameW(&mut dialog)
        };
        if !ok.as_bool() {
            return if CommDlgExtendedError().0 == 0 {
                Ok(None)
            } else {
                Err(io::Error::other("Не удалось открыть окно выбора файла"))
            };
        }
    }
    let len = buf.iter().position(|&n| n == 0).unwrap_or_default();
    Ok(Some(std::ffi::OsString::from_wide(&buf[..len]).into()))
}
pub fn transfer(app: &App, owner: HWND, save: bool) -> io::Result<Option<&'static str>> {
    let Some(file) = pick(owner, save)? else {
        return Ok(None);
    };
    if save {
        if !file
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("json"))
        {
            return Err(io::Error::other("Используйте расширение .json"));
        }
        if let Some(dir) = std::env::var_os("LOCALAPPDATA")
            && file.parent().is_some_and(|p| {
                p.as_os_str()
                    .eq_ignore_ascii_case(PathBuf::from(dir).join("Sloga").as_os_str())
            })
        {
            return Err(io::Error::other(
                "Выберите папку вне рабочего профиля Sloga",
            ));
        }
        std::fs::write(file, app::pack(&app.config())?)?;
        Ok(Some("Профиль экспортирован"))
    } else {
        use io::Read;
        let mut bytes = Vec::new();
        std::fs::File::open(file)?
            .take((app::MAX_BYTES + 1) as u64)
            .read_to_end(&mut bytes)?;
        let Settings {
            words,
            memory,
            templates,
            ..
        } = app::unpack(&bytes)?;
        let question:Vec<_>=format!("Заменить текущий профиль?\n\nСловарь — {}. Шаблоны — {}. Изученные слова и пары — {}.\n\nПрежние данные сохранятся в %LOCALAPPDATA%\\Sloga\\before-import.json. Автозагрузка не изменится.\0",words.len(),templates.len(),memory.terms.len()+memory.pairs.len()).encode_utf16().collect();
        if unsafe {
            MessageBoxW(
                Some(owner),
                PCWSTR(question.as_ptr()),
                w!("Импорт профиля"),
                MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
            )
        } != IDYES
        {
            return Ok(None);
        }
        app.restore(&bytes)?;
        Ok(Some("Профиль и обучение восстановлены"))
    }
}
