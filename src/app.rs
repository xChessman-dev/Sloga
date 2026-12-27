use crate::engine::{Activity, Engine, Settings, valid_app};
use crate::timing::Timing;
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, RwLock},
};

impl Settings {
    pub fn remember_undo(&mut self, words: Vec<String>) -> bool {
        if !self.learn {
            return false;
        }
        let previous = self.words.len();
        for word in words {
            if !word.is_empty() && word.len() <= 96 && word.chars().all(char::is_alphabetic) {
                self.words.entry(word.to_lowercase()).or_default();
            }
        }
        self.words.len() != previous
    }
}

#[derive(Clone)]
pub struct App {
    pub engine: Arc<Engine>,
    settings: Arc<RwLock<Settings>>,
    path: Option<PathBuf>,
}

impl App {
    pub fn new(path: Option<PathBuf>) -> Result<Self, Box<dyn std::error::Error>> {
        let mut cfg = match path.as_ref() {
            Some(p) if p.exists() => serde_json::from_slice(&fs::read(p)?)?,
            _ => Settings::default(),
        };
        // Serde's struct defaults do not fill missing entries in existing maps.
        for (exe, enabled) in Settings::default().apps {
            cfg.apps.entry(exe).or_insert(enabled);
        }
        Ok(Self {
            engine: Arc::new(Engine::new()),
            settings: Arc::new(RwLock::new(cfg)),
            path,
        })
    }
    pub fn config(&self) -> Settings {
        self.settings.read().unwrap().clone()
    }
    pub fn state(&self, telegram: bool) -> (bool, Timing) {
        let s = self.settings.read().unwrap();
        let delay = if telegram {
            s.telegram_delay.clamp(50, 1500)
        } else {
            s.delay.clamp(50, 2000)
        };
        (
            s.enabled,
            Timing {
                speed: s.speed,
                telegram,
                manual: delay,
            },
        )
    }
    pub fn allows(&self, name: &str) -> bool {
        self.settings.read().unwrap().allows(name)
    }
    pub fn enabled(&self) -> bool {
        self.settings.read().unwrap().enabled
    }
    pub fn memory(&self) -> crate::engine::Memory {
        self.settings.read().unwrap().memory.clone()
    }
    pub fn record(&self, activity: Activity) {
        self.settings.write().unwrap().record(activity);
    }
    pub fn flush(&self) -> std::io::Result<()> {
        self.persist(&self.config())
    }
    fn persist(&self, cfg: &Settings) -> std::io::Result<()> {
        if let Some(path) = &self.path {
            let tmp = path.with_extension("tmp");
            let bytes = serde_json::to_vec_pretty(cfg)?;
            if bytes.len() > MAX_BYTES {
                return Err(invalid());
            }
            fs::write(&tmp, bytes)?;
            fs::rename(tmp, path)?;
        }
        Ok(())
    }
    pub fn restore(&self, bytes: &[u8]) -> std::io::Result<()> {
        let cfg = unpack(bytes)?;
        if let Some(p) = &self.path {
            fs::write(
                p.with_file_name("before-import.json"),
                pack(&self.config())?,
            )?;
        }
        self.set(cfg)
    }
    pub fn set(&self, mut cfg: Settings) -> std::io::Result<()> {
        if !valid(&cfg) {
            return Err(invalid());
        }
        cfg.delay = cfg.delay.clamp(50, 2000);
        cfg.telegram_delay = cfg.telegram_delay.clamp(50, 1500);
        for (name, on) in Settings::default().apps {
            cfg.apps.entry(name).or_insert(on);
        }
        cfg.stacks.retain(|title, stack| {
            !title.trim().is_empty() && title.chars().count() <= 40 && !stack.is_empty()
        });
        cfg.words.retain(|k, v| {
            !k.is_empty()
                && k.len() <= 96
                && k.chars().all(char::is_alphabetic)
                && v.len() <= 96
                && v.chars().all(|c| c.is_alphabetic() || "-' ".contains(c))
        });
        self.persist(&cfg)?;
        *self.settings.write().unwrap() = cfg;
        Ok(())
    }
}

pub const MAX_BYTES: usize = 4 * 1024 * 1024;
fn invalid() -> std::io::Error {
    std::io::Error::other("Неверный формат или размер профиля Sloga")
}
fn valid(cfg: &Settings) -> bool {
    cfg.words.len() <= 10000
        && cfg.stacks.len() <= 100
        && cfg.profiles.len() <= 256
        && cfg.apps.len() <= 256
        && cfg
            .apps
            .keys()
            .chain(cfg.profiles.keys())
            .all(|s| valid_app(s))
        && cfg.templates.len() <= 256
        && cfg.templates.iter().all(|(k, v)| {
            k.starts_with(';')
                && (2..=24).contains(&k.chars().count())
                && k[1..].chars().all(char::is_alphanumeric)
                && !v.trim().is_empty()
                && v.chars().count() <= 140
                && !v
                    .chars()
                    .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{fffc}'))
        })
        && cfg.memory.valid()
        && cfg.local_model.len() <= 96
        && cfg
            .local_model
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ":._-/".contains(c))
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Backup {
    sloga: u32,
    profile: Settings,
}
pub fn pack(cfg: &Settings) -> std::io::Result<Vec<u8>> {
    let bytes = serde_json::to_vec_pretty(&Backup {
        sloga: 1,
        profile: cfg.clone(),
    })?;
    if bytes.len() > MAX_BYTES || !valid(cfg) {
        return Err(invalid());
    }
    Ok(bytes)
}
pub fn unpack(bytes: &[u8]) -> std::io::Result<Settings> {
    if bytes.len() > MAX_BYTES {
        return Err(invalid());
    }
    let data: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| invalid())?;
    let payload = data.get("profile").unwrap_or(&data);
    if !["apps", "words", "enabled", "delay"]
        .iter()
        .all(|k| payload.get(*k).is_some())
    {
        return Err(invalid());
    }
    let settings = if data.get("profile").is_some() {
        let b: Backup = serde_json::from_value(data).map_err(|_| invalid())?;
        if b.sloga != 1 {
            return Err(invalid());
        }
        b.profile
    } else {
        serde_json::from_value(data).map_err(|_| invalid())?
    };
    if !valid(&settings)
        || settings.words.iter().any(|(k, v)| {
            k.is_empty()
                || k.len() > 96
                || !k.chars().all(char::is_alphabetic)
                || v.len() > 96
                || !v.chars().all(|c| c.is_alphabetic() || "-' ".contains(c))
        })
    {
        return Err(invalid());
    }
    Ok(settings)
}
