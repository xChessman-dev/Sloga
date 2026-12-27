use crate::engine::{Engine, Settings};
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
    pub fn state(&self, telegram: bool) -> (bool, u64) {
        let s = self.settings.read().unwrap();
        let delay = if telegram {
            s.telegram_delay.clamp(200, 1500)
        } else {
            s.delay.clamp(400, 2000)
        };
        (s.enabled, delay)
    }
    pub fn enabled(&self) -> bool {
        self.settings.read().unwrap().enabled
    }
    pub fn set(&self, mut cfg: Settings) -> std::io::Result<()> {
        cfg.delay = cfg.delay.clamp(400, 2000);
        cfg.telegram_delay = cfg.telegram_delay.clamp(200, 1500);
        let allowed = Settings::default().apps;
        cfg.apps.retain(|name, _| allowed.contains_key(name));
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
        *self.settings.write().unwrap() = cfg.clone();
        if let Some(path) = &self.path {
            let tmp = path.with_extension("tmp");
            fs::write(&tmp, serde_json::to_vec_pretty(&cfg)?)?;
            fs::rename(tmp, path)?;
        }
        Ok(())
    }
}
