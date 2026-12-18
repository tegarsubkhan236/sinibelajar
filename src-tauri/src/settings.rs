use crate::store::Store;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const DEFAULT_TTS_MODEL: &str = "s3-pro";

fn default_tts_model() -> String {
    DEFAULT_TTS_MODEL.to_string()
}

/// App-wide settings (the Fish Audio key is NOT here; see `secrets`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default = "default_tts_model")]
    pub tts_model: String,
    /// Empty means "the Claude CLI's own default model".
    #[serde(default)]
    pub claude_model: String,
    /// Add the best videos of the channel to the narration and caption prompts.
    #[serde(default = "default_true")]
    pub learn_from_channel: bool,
    /// Claude reads the style guide and Remotion skills itself while writing scenes.
    #[serde(default = "default_true")]
    pub claude_reads_skills: bool,
    /// Gemini image model for anime actors (used only when a Gemini key is saved).
    #[serde(default = "default_image_model")]
    pub gemini_image_model: String,
}

fn default_image_model() -> String {
    crate::gemini::DEFAULT_MODEL.to_string()
}

fn default_true() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            tts_model: default_tts_model(),
            claude_model: String::new(),
            learn_from_channel: true,
            claude_reads_skills: true,
            gemini_image_model: default_image_model(),
        }
    }
}

impl Settings {
    pub fn normalized(self) -> Settings {
        let tts = self.tts_model.trim();
        Settings {
            tts_model: if tts.is_empty() {
                default_tts_model()
            } else {
                tts.to_string()
            },
            claude_model: self.claude_model.trim().to_string(),
            learn_from_channel: self.learn_from_channel,
            claude_reads_skills: self.claude_reads_skills,
            gemini_image_model: match self.gemini_image_model.trim() {
                "" => default_image_model(),
                m => m.to_string(),
            },
        }
    }
}

/// A missing or unreadable file gives the defaults.
pub fn load(path: &Path) -> Settings {
    Store::read_json(path).unwrap_or_default()
}

pub fn save(path: &Path, settings: &Settings) -> Result<(), String> {
    Store::write_json(path, settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_use_s3_pro() {
        let s = Settings::default();
        assert_eq!(s.tts_model, "s3-pro");
        assert_eq!(s.claude_model, "");
    }

    #[test]
    fn missing_or_corrupt_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        assert_eq!(load(&path), Settings::default());
        std::fs::write(&path, "{ rusak").unwrap();
        assert_eq!(load(&path), Settings::default());
    }

    #[test]
    fn round_trips_and_fills_missing_fields() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join("settings.json");
        let s = Settings {
            tts_model: "s2.1-pro".to_string(),
            claude_model: "claude-sonnet-5-5".to_string(),
            learn_from_channel: false,
            claude_reads_skills: false,
            gemini_image_model: "gemini-3.1-flash-image".to_string(),
        };
        save(&path, &s).unwrap();
        assert_eq!(load(&path), s);

        std::fs::write(&path, r#"{"claude_model":"x"}"#).unwrap();
        let loaded = load(&path);
        assert_eq!(loaded.tts_model, "s3-pro");
        assert_eq!(loaded.claude_model, "x");
        assert!(loaded.learn_from_channel, "on unless switched off");
        assert!(loaded.claude_reads_skills, "on unless switched off");
    }

    #[test]
    fn normalize_trims_and_restores_blank_tts_model() {
        let s = Settings {
            tts_model: "  ".to_string(),
            claude_model: " opus ".to_string(),
            ..Settings::default()
        }
        .normalized();
        assert_eq!(s.tts_model, "s3-pro");
        assert_eq!(s.claude_model, "opus");
    }

    #[test]
    fn old_settings_file_keeps_working() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        // Files from when Lemo existed still load; the Lemo fields are dropped on the next save.
        std::fs::write(
            &path,
            r#"{"claude_model":"x","lemo_budget_usd":7.5,"lemo_consent":true}"#,
        )
        .unwrap();
        let loaded = load(&path);
        assert_eq!(loaded.claude_model, "x");
        assert!(!serde_json::to_string(&loaded).unwrap().contains("lemo"));
        assert_eq!(loaded.gemini_image_model, crate::gemini::DEFAULT_MODEL);
    }
}
