use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Aspect {
    #[serde(rename = "16:9")]
    Landscape,
    #[serde(rename = "9:16")]
    Portrait,
    #[serde(rename = "1:1")]
    Square,
}

impl Aspect {
    /// Video size in pixels (width, height). The short side is always 720.
    pub fn size(&self) -> (u32, u32) {
        match self {
            Aspect::Landscape => (1280, 720),
            Aspect::Portrait => (720, 1280),
            Aspect::Square => (720, 720),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub narration_rules: String,
    pub visual_rules: String,
    /// Style notes for titles and descriptions (tone, required hashtags, words to avoid).
    #[serde(default)]
    pub caption_rules: String,
    pub language: String,
    pub aspect: Aspect,
    pub voice_id: String,
    /// Id from the style catalogue; files from before styles existed load as `custom`.
    #[serde(default = "custom_style")]
    pub animation_style: String,
    /// `remotion` (default) or `lemo`: which engine makes the video step.
    #[serde(default = "remotion_engine")]
    pub video_engine: String,
    /// Lemo style slug; only used when `video_engine` is `lemo`.
    #[serde(default)]
    pub lemo_style: String,
    /// The narration is a conversation between actors (each with their own voice) instead of
    /// one narrator. Off for files from before actors existed.
    #[serde(default)]
    pub dialogue: bool,
}

pub const ENGINE_REMOTION: &str = "remotion";
pub const ENGINE_LEMO: &str = "lemo";

impl Workspace {
    /// Only the exact value `lemo` selects the Lemo engine; anything else is Remotion.
    pub fn uses_lemo(&self) -> bool {
        self.video_engine == ENGINE_LEMO
    }

    /// A Lemo film has no voice, so its projects skip the audio and combine steps.
    pub fn flow(&self) -> crate::pipeline::Flow {
        if self.uses_lemo() {
            crate::pipeline::Flow::Voiceless
        } else {
            crate::pipeline::Flow::WithVoice
        }
    }
}

fn remotion_engine() -> String {
    ENGINE_REMOTION.to_string()
}

fn custom_style() -> String {
    crate::styles::CUSTOM.to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    Narration,
    /// Actors: who speaks the narration's lines, with their voice and illustration.
    Cast,
    Audio,
    Video,
    Combine,
    Caption,
    Upload,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StepStatus {
    #[default]
    Empty,
    Done,
    Stale,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct StepState {
    pub status: StepStatus,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Steps {
    pub narration: StepState,
    /// Projects from before actors existed load with an empty cast step.
    #[serde(default)]
    pub cast: StepState,
    pub audio: StepState,
    pub video: StepState,
    pub combine: StepState,
    #[serde(default)]
    pub caption: StepState,
    #[serde(default)]
    pub upload: StepState,
}

impl Steps {
    pub fn get(&self, step: Step) -> &StepState {
        match step {
            Step::Narration => &self.narration,
            Step::Cast => &self.cast,
            Step::Audio => &self.audio,
            Step::Video => &self.video,
            Step::Combine => &self.combine,
            Step::Caption => &self.caption,
            Step::Upload => &self.upload,
        }
    }

    pub fn get_mut(&mut self, step: Step) -> &mut StepState {
        match step {
            Step::Narration => &mut self.narration,
            Step::Cast => &mut self.cast,
            Step::Audio => &mut self.audio,
            Step::Video => &mut self.video,
            Step::Combine => &mut self.combine,
            Step::Caption => &mut self.caption,
            Step::Upload => &mut self.upload,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub prompt: String,
    pub steps: Steps,
    /// Indexes of scenes rendered with the fallback template.
    #[serde(default)]
    pub fallback_scenes: Vec<usize>,
    /// Ids of the Lottie assets each scene of the last Remotion video placed.
    #[serde(default)]
    pub scene_assets: Vec<Vec<String>>,
    /// What happened with the Lottie assets in the last video step, shown on the step card.
    #[serde(default)]
    pub lottie_note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub title: String,
    /// Everything said in the scene. In a conversation: one "Name: text" line per spoken line,
    /// so the steps that only read text (caption, Lemo's on-screen text) keep working.
    pub narration: String,
    pub visual: String,
    /// The spoken lines of a conversation, in order. Empty for a plain narrator scene.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<Line>,
}

/// The name the narration writer uses for lines that no actor speaks.
pub const NARRATOR: &str = "Narator";

/// One spoken line of a conversation. `speaker` is the name the narration uses
/// ([`NARRATOR`] for the narrator); the cast step links each name to an actor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub speaker: String,
    pub text: String,
}

impl Line {
    pub fn is_narrator(&self) -> bool {
        is_narrator(&self.speaker)
    }
}

pub fn is_narrator(name: &str) -> bool {
    name.trim().eq_ignore_ascii_case(NARRATOR)
}

/// A recurring character of a workspace (kept in `actors/actors.json` next to
/// `workspace.json`), so the same actor keeps one look and one voice across a series.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Actor {
    /// `[a-z0-9-]`, unique in the workspace; also the id scenes use in `<Aktor id="..."/>`.
    pub id: String,
    pub name: String,
    /// Looks, clothes, colours and age, in a few sentences: the brief for the illustration.
    pub appearance: String,
    /// How they talk and behave; helps the narration writer keep them in character.
    #[serde(default)]
    pub personality: String,
    /// Fish Audio voice; empty until the user picks one.
    #[serde(default)]
    pub voice_id: String,
    /// The voice's name, shown in the app.
    #[serde(default)]
    pub voice_title: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioTrack {
    pub file: String,
    pub duration_secs: f64,
    /// When each spoken line of a conversation plays, from the start of the scene.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<LineTiming>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LineTiming {
    pub speaker: String,
    pub start_secs: f64,
    pub end_secs: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aspect_sizes_are_720p() {
        assert_eq!(Aspect::Landscape.size(), (1280, 720));
        assert_eq!(Aspect::Portrait.size(), (720, 1280));
        assert_eq!(Aspect::Square.size(), (720, 720));
    }

    #[test]
    fn aspect_and_step_use_spec_names_in_json() {
        assert_eq!(
            serde_json::to_string(&Aspect::Landscape).unwrap(),
            "\"16:9\""
        );
        assert_eq!(
            serde_json::to_string(&Aspect::Portrait).unwrap(),
            "\"9:16\""
        );
        assert_eq!(serde_json::to_string(&Aspect::Square).unwrap(), "\"1:1\"");
        assert_eq!(
            serde_json::to_string(&Step::Combine).unwrap(),
            "\"combine\""
        );
        assert_eq!(
            serde_json::to_string(&Step::Caption).unwrap(),
            "\"caption\""
        );
        assert_eq!(
            serde_json::to_string(&StepStatus::Stale).unwrap(),
            "\"stale\""
        );
    }

    #[test]
    fn files_saved_before_captions_existed_still_load() {
        let steps: Steps = serde_json::from_str(
            r#"{"narration":{"status":"done","error":null},"audio":{"status":"empty","error":null},"video":{"status":"empty","error":null},"combine":{"status":"empty","error":null}}"#,
        )
        .unwrap();
        assert_eq!(steps.caption.status, StepStatus::Empty);
        let ws: Workspace = serde_json::from_str(
            r#"{"id":"a","name":"n","narration_rules":"","visual_rules":"","language":"Indonesia","aspect":"16:9","voice_id":""}"#,
        )
        .unwrap();
        assert_eq!(ws.caption_rules, "");
    }

    #[test]
    fn workspace_without_animation_style_loads_as_custom() {
        let ws: Workspace = serde_json::from_str(
            r#"{"id":"a","name":"n","narration_rules":"","visual_rules":"","language":"Indonesia","aspect":"16:9","voice_id":""}"#,
        )
        .unwrap();
        assert_eq!(ws.animation_style, "custom");
    }

    #[test]
    fn workspace_without_engine_fields_loads_as_remotion() {
        let ws: Workspace = serde_json::from_str(
            r#"{"id":"a","name":"n","narration_rules":"","visual_rules":"","language":"Indonesia","aspect":"16:9","voice_id":""}"#,
        )
        .unwrap();
        assert_eq!(ws.video_engine, ENGINE_REMOTION);
        assert_eq!(ws.lemo_style, "");
    }

    #[test]
    fn only_the_exact_lemo_engine_counts_as_lemo() {
        let mut ws: Workspace = serde_json::from_str(
            r#"{"id":"a","name":"n","narration_rules":"","visual_rules":"","language":"Indonesia","aspect":"16:9","voice_id":""}"#,
        )
        .unwrap();
        assert!(!ws.uses_lemo());
        ws.video_engine = ENGINE_LEMO.to_string();
        assert!(ws.uses_lemo());
        ws.video_engine = "sesuatu-lain".to_string();
        assert!(!ws.uses_lemo(), "unknown engines fall back to Remotion");
    }
}
