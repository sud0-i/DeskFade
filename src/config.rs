use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

// Keep the temporary file on the same volume. Never truncate a previous
// configuration or follow a pre-existing temporary filename.
pub fn save_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    for i in 0..16 {
        let tmp = path.with_extension(format!("toml.{}.{i}.tmp", std::process::id()));
        let mut file = match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
        {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let result = file.write_all(bytes).and_then(|_| file.sync_all());
        drop(file);
        let result = result.and_then(|_| fs::rename(&tmp, path));
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        return result;
    }
    Err(io::Error::from(io::ErrorKind::AlreadyExists))
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub key: String,
    pub modifiers: Vec<String>,
    pub hotkey: bool,
    pub double_click: bool,
    pub idle_seconds: u32,
    pub hide_on_start: bool,
    pub show_on_drag: bool,
    pub tray: bool,
    // Accept v0.2 configurations without enabling Explorer style changes.
    #[serde(skip_serializing)]
    pub(crate) fade_ms: u32,
    pub language: String,
    pub theme: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            key: "D".into(),
            modifiers: vec!["Ctrl".into(), "Alt".into()],
            hotkey: true,
            double_click: true,
            idle_seconds: 0,
            hide_on_start: false,
            show_on_drag: false,
            tray: false,
            fade_ms: 0,
            language: "system".into(),
            theme: "system".into(),
        }
    }
}
impl Settings {
    pub fn binding(&self) -> Option<(u32, u32)> {
        let mut flags = 0;
        for name in &self.modifiers {
            let bit = match name.to_ascii_lowercase().as_str() {
                "alt" => 1,
                "ctrl" => 2,
                "shift" => 4,
                "win" => 8,
                _ => return None,
            };
            if flags & bit != 0 {
                return None;
            }
            flags |= bit;
        }
        let key = self.key.to_ascii_uppercase();
        let vk = match key.as_bytes() {
            [c] if c.is_ascii_alphanumeric() => *c as u32,
            _ => {
                let n = key.strip_prefix('F')?.parse::<u32>().ok()?;
                if !(1..=24).contains(&n) || n == 12 {
                    return None;
                }
                111 + n
            }
        };
        Some((flags, vk))
    }
    pub fn parse(raw: &str) -> Option<Self> {
        let cfg: Self = toml::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
        cfg.binding()?;
        (cfg.idle_seconds <= 86400
            && cfg.fade_ms <= 2000
            && matches!(cfg.language.as_str(), "ru" | "en" | "system")
            && matches!(cfg.theme.as_str(), "light" | "dark" | "system"))
        .then_some(cfg)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(usize)]
pub enum Command {
    Settings,
    Show,
    Hide,
    Toggle,
    Restore,
    Quit,
    Version,
}
impl Command {
    pub fn parse(arg: &str) -> Option<Self> {
        Some(match arg {
            "--settings" => Self::Settings,
            "--show" => Self::Show,
            "--hide" => Self::Hide,
            "--toggle" => Self::Toggle,
            "--restore" => Self::Restore,
            "--quit" => Self::Quit,
            "--version" => Self::Version,
            _ => return None,
        })
    }
    pub fn decode(n: usize) -> Option<Self> {
        [
            Self::Settings,
            Self::Show,
            Self::Hide,
            Self::Toggle,
            Self::Restore,
            Self::Quit,
        ]
        .get(n)
        .copied()
    }
}
pub type Click = (u32, i32, i32);
pub fn pair(a: Click, b: Click, ms: u32, dx: u32, dy: u32) -> bool {
    b.0.wrapping_sub(a.0) <= ms && a.1.abs_diff(b.1) <= dx && a.2.abs_diff(b.2) <= dy
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn locked_config_survives_failed_replacement() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!("deskfade-atomic-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("deskfade.toml");
        save_atomic(&path, b"key='D'").unwrap();
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .unwrap();
        assert!(save_atomic(&path, b"key='F9'").is_err());
        drop(lock);
        assert_eq!(fs::read(&path).unwrap(), b"key='D'");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        save_atomic(&path, b"key='F9'").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"key='F9'");
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn defaults() {
        assert_eq!(
            Settings::parse(include_str!("../deskfade.example.toml")),
            Some(Settings::default())
        );
        assert_eq!(Settings::parse("key='d'").unwrap().binding(), Some((3, 68)));
    }
    #[test]
    fn single() {
        assert_eq!(
            Settings::parse("key='F9'\nmodifiers=[]").unwrap().binding(),
            Some((0, 120))
        )
    }
    #[test]
    fn legacy_fade() {
        let cfg = Settings::parse("fade_ms=300\nidle_seconds=45").unwrap();
        assert_eq!(cfg.idle_seconds, 45);
        assert!(!toml::to_string(&cfg).unwrap().contains("fade_ms"));
    }
    #[test]
    fn invalid() {
        for s in [
            "key='F12'",
            "key='AB'",
            "modifiers=['Alt','alt']",
            "idle_seconds=86401",
            "theme='x'",
            "fade_ms=2001",
            "typo=true",
        ] {
            assert!(Settings::parse(s).is_none(), "{s}")
        }
    }
    #[test]
    fn commands() {
        for arg in [
            "--show",
            "--hide",
            "--restore",
            "--toggle",
            "--quit",
            "--settings",
        ] {
            let c = Command::parse(arg).unwrap();
            assert_eq!(Command::decode(c as usize), Some(c))
        }
        assert!(Command::parse("--oops").is_none());
        assert!(Command::decode(99).is_none());
    }
    #[test]
    fn clicks() {
        assert!(pair((u32::MAX, -2, 0), (35, -1, 0), 500, 2, 2));
        assert!(!pair((1, 1, 1), (503, 1, 1), 500, 2, 2));
        assert!(!pair((1, 1, 1), (10, 9, 1), 500, 2, 2));
    }
}
