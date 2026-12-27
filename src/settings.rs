use serde::{Deserialize, Serialize};
use std::{env, fs, path::PathBuf, ptr::null_mut};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{GetLastError, ERROR_NOT_FOUND},
        Security::Credentials::*,
        UI::Input::KeyboardAndMouse::*,
    },
};

pub const LANGUAGES: &[&str] = &[
    "Auto",
    "English",
    "Türkçe",
    "Deutsch",
    "Español",
    "Français",
    "Italiano",
    "Português",
    "Nederlands",
    "日本語",
    "한국어",
    "中文",
    "العربية",
    "Русский",
    "हिन्दी",
];

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Shortcut {
    pub modifiers: u32,
    pub key: u32,
}

impl Default for Shortcut {
    fn default() -> Self {
        Self {
            modifiers: MOD_CONTROL | MOD_SHIFT,
            key: VK_SPACE as u32,
        }
    }
}

impl Shortcut {
    pub fn usable(self) -> bool {
        let function = (0x70..=0x87).contains(&self.key) && self.key != VK_F12 as u32;
        let normal = matches!(self.key, 0x20 | 0x30..=0x39 | 0x41..=0x5a);
        let allowed = MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_WIN;
        self.modifiers & !allowed == 0 && (function || normal && self.modifiers & !MOD_SHIFT != 0)
    }

    pub fn label(self) -> String {
        let mut text = String::new();
        for (flag, label) in [
            (MOD_CONTROL, "Ctrl"),
            (MOD_ALT, "Alt"),
            (MOD_SHIFT, "Shift"),
            (MOD_WIN, "Win"),
        ] {
            if self.modifiers & flag != 0 {
                text.push_str(label);
                text.push_str(" + ");
            }
        }
        match self.key {
            0x70..=0x87 => text.push_str(&format!("F{}", self.key - 0x6f)),
            0x20 => text.push_str("Space"),
            n => text.push(char::from_u32(n).unwrap_or('?')),
        }
        text
    }
}

#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Provider {
    // Settings from v0.2 have no provider field. Keep the original destination.
    #[default]
    OpenRouter,
    Groq,
}

impl Provider {
    pub fn name(self) -> &'static str {
        match self {
            Self::OpenRouter => "OpenRouter",
            Self::Groq => "Groq",
        }
    }

    pub fn detect(value: &str) -> Option<Self> {
        let provider = if value.starts_with("sk-or-") {
            Self::OpenRouter
        } else if value.starts_with("gsk_") {
            Self::Groq
        } else {
            return None;
        };
        // Reject accidentally concatenated keys as well as header delimiters.
        ((15..=512).contains(&value.len())
            && value.bytes().all(|b| b.is_ascii_graphic())
            && !value[1..].contains("sk-or-")
            && !value[1..].contains("gsk_"))
        .then_some(provider)
    }

    pub fn key_hint(self) -> &'static str {
        match self {
            Self::OpenRouter => "Paste the full OpenRouter key starting with sk-or-.",
            Self::Groq => "Paste the full Groq key starting with gsk_.",
        }
    }

    fn target(self) -> *const u16 {
        match self {
            Self::OpenRouter => w!("SSAI/OpenRouter"),
            Self::Groq => w!("SSAI/Groq"),
        }
    }
}

#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Length {
    Minimal,
    #[default]
    Balanced,
    Detailed,
}

impl Length {
    pub const ALL: [Self; 3] = [Self::Minimal, Self::Balanced, Self::Detailed];
    pub fn label(self) -> &'static str {
        match self {
            Self::Minimal => "Minimal",
            Self::Balanced => "Balanced",
            Self::Detailed => "Detailed",
        }
    }
}

pub const PROMPT_LIMIT: usize = 2048;

#[derive(Default, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Settings {
    pub shortcut: Shortcut,
    pub language: usize,
    pub provider: Provider,
    pub length: Length,
    pub translate_to: usize,
    pub custom_prompt: String,
}

fn path() -> Option<PathBuf> {
    Some(
        PathBuf::from(env::var_os("LOCALAPPDATA")?)
            .join("SSAI")
            .join("settings.json"),
    )
}
impl Settings {
    pub fn translation_language(&self) -> &'static str {
        let index = if self.translate_to == 0 {
            self.language.max(1)
        } else {
            self.translate_to
        };
        LANGUAGES[index]
    }

    pub fn load() -> Self {
        path()
            .and_then(|p| fs::read(p).ok())
            .and_then(|v| serde_json::from_slice::<Self>(&v).ok())
            .filter(|s| s.shortcut.usable() && s.language < LANGUAGES.len())
            .map(|mut s| {
                if s.translate_to >= LANGUAGES.len() {
                    s.translate_to = 0;
                }
                if s.custom_prompt.encode_utf16().count() > PROMPT_LIMIT {
                    s.custom_prompt.clear();
                }
                s
            })
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), &'static str> {
        let msg = "Could not save settings in LocalAppData.";
        let path = path().ok_or(msg)?;
        fs::create_dir_all(path.parent().unwrap()).map_err(|_| msg)?;
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self).map_err(|_| msg)?).map_err(|_| msg)?;
        fs::rename(tmp, path).map_err(|_| msg)
    }
}

const CRED_ERROR: &str = "Could not access Windows Credential Manager.";

pub fn key(provider: Provider) -> Result<String, &'static str> {
    unsafe {
        let mut cred = null_mut();
        if CredReadW(provider.target(), CRED_TYPE_GENERIC, 0, &mut cred) == 0 {
            return if GetLastError() == ERROR_NOT_FOUND {
                Ok(String::new())
            } else {
                Err(CRED_ERROR)
            };
        }
        let raw = (*cred).CredentialBlob;
        let size = (*cred).CredentialBlobSize as usize;
        let key = if !raw.is_null() && size <= 512 {
            String::from_utf8_lossy(std::slice::from_raw_parts(raw, size)).into_owned()
        } else {
            String::new()
        };
        CredFree(cred.cast());
        if Provider::detect(&key) == Some(provider) {
            Ok(key)
        } else {
            Err(provider.key_hint())
        }
    }
}

pub fn store_key(provider: Provider, value: &str) -> Result<(), &'static str> {
    unsafe {
        if value.is_empty() {
            if CredDeleteW(provider.target(), CRED_TYPE_GENERIC, 0) == 0
                && GetLastError() != ERROR_NOT_FOUND
            {
                return Err(CRED_ERROR);
            }
        } else {
            if Provider::detect(value) != Some(provider) {
                return Err(provider.key_hint());
            }
            let cred = CREDENTIALW {
                Type: CRED_TYPE_GENERIC,
                TargetName: provider.target().cast_mut(),
                UserName: match provider {
                    Provider::OpenRouter => w!("OpenRouter"),
                    Provider::Groq => w!("Groq"),
                }
                .cast_mut(),
                CredentialBlobSize: value.len() as u32,
                CredentialBlob: value.as_ptr().cast_mut(),
                Persist: CRED_PERSIST_LOCAL_MACHINE,
                ..Default::default()
            };
            if CredWriteW(&cred, 0) == 0 {
                return Err(CRED_ERROR);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcuts() {
        assert!(Shortcut::default().usable());
        assert_eq!(Shortcut::default().label(), "Ctrl + Shift + Space");
        let mut hotkey = Shortcut {
            modifiers: 0,
            key: 0x41,
        };
        assert!(!hotkey.usable());
        hotkey.key = VK_F8 as u32;
        assert!(hotkey.usable());
        assert_eq!(hotkey.label(), "F8");
    }
    #[test]
    fn header_safety() {
        for bad in [
            "sk-or-example01234\r\nX-Header: hi",
            "gsk_test01234567\r\nX: hi",
            "gsk_too_short",
            "unknown-prefix",
            "sk-or-123456789gsk_test01234567",
            "gsk_123456789sk-or-test01234567",
            "gsk_foo bar-01234567",
        ] {
            assert!(Provider::detect(bad).is_none());
        }
        assert_eq!(
            Provider::detect("sk-or-test-123456789"),
            Some(Provider::OpenRouter)
        );
        assert_eq!(Provider::detect("gsk_test0123456789"), Some(Provider::Groq));
        assert_ne!(Provider::Groq.target(), Provider::OpenRouter.target());
    }
    #[test]
    fn old_settings_keep_their_destination() {
        let mut s: Settings =
            serde_json::from_str(r#"{"shortcut":{"modifiers":2,"key":65},"language":2}"#).unwrap();
        assert_eq!(s.provider, Provider::OpenRouter);
        assert_eq!(s.length, Length::Balanced);
        assert_eq!(s.translation_language(), "Türkçe");
        assert_eq!(Settings::default().translation_language(), "English");
        s.translate_to = 3;
        s.length = Length::Detailed;
        s.custom_prompt = "Extract the dates.".into();
        assert_eq!(s.translation_language(), "Deutsch");
        assert_eq!(s.shortcut.label(), "Ctrl + A");
        assert_eq!(LANGUAGES[s.language], "Türkçe");
        s.provider = Provider::Groq;
        let json = serde_json::to_string(&s).unwrap();
        assert!(serde_json::from_str::<Settings>(&json).unwrap() == s);
    }
}
