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
    /// Extra notes for the 3D scenes. The flat-style text every workspace was once created
    /// with loads as empty, because it contradicts the 3D look.
    #[serde(deserialize_with = "visual_rules_without_old_default")]
    pub visual_rules: String,
    /// Style notes for titles and descriptions (tone, required hashtags, words to avoid).
    #[serde(default)]
    pub caption_rules: String,
    pub language: String,
    pub aspect: Aspect,
    pub voice_id: String,
    /// The narration is a conversation between actors (each with their own voice) instead of
    /// one narrator. Off for files from before actors existed.
    #[serde(default)]
    pub dialogue: bool,
}

/// The visual rules new workspaces got before animation styles existed.
const OLD_DEFAULT_VISUAL_RULES: &str = "Gaya datar dan bersih, latar terang, warna solid, teks besar \
yang mudah dibaca, diagram sederhana tanpa banyak hiasan.";

fn visual_rules_without_old_default<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let text = String::deserialize(d)?;
    Ok(if text.trim() == OLD_DEFAULT_VISUAL_RULES { String::new() } else { text })
}

/// The narration style picked per project before the narration is written. A conversation
/// workspace keeps its own form whatever is picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NarrationStyle {
    /// The narration rules of the workspace alone, as before the choice existed.
    #[default]
    Biasa,
    /// Storytelling like 3D explainer Shorts (`narration::GAYA_CERITA`).
    Cerita,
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
    /// How a one-narrator narration is told. Files from before the choice load as `Biasa`.
    #[serde(default)]
    pub narration_style: NarrationStyle,
    pub steps: Steps,
    /// Indexes of scenes rendered with the fallback template.
    #[serde(default)]
    pub fallback_scenes: Vec<usize>,
    /// The video is made for kids (YouTube's "made for kids", the pool YouTube Kids picks
    /// from): the narration, scenes, caption and thumbnail follow the rules in `kids`, and
    /// the upload declares it.
    #[serde(default)]
    pub for_kids: bool,
    /// Which audience the current narration was written for (`None`: before this existed).
    #[serde(default)]
    pub narration_for_kids: Option<bool>,
    /// Same, for the caption.
    #[serde(default)]
    pub caption_for_kids: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub title: String,
    /// Everything said in the scene. In a conversation: one "Name: text" line per spoken line,
    /// so the steps that only read text (such as caption) keep working.
    pub narration: String,
    pub visual: String,
    /// The spoken lines of a conversation, in order. Empty for a plain narrator scene.
    /// In a kids song (`sung`): one line per lyric line, all spoken by [`NARRATOR`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<Line>,
    /// A part of a kids song (verse, chorus...): the lines are sung by the uploaded song,
    /// not read by Fish Audio. See `song.rs`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sung: bool,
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
    fn a_project_from_before_the_style_choice_loads_with_the_usual_style() {
        let mut old = serde_json::json!({
            "id": "p",
            "name": "n",
            "prompt": "x",
            "steps": Steps::default(),
        });
        old.as_object_mut().unwrap().remove("narration_style");
        let p: Project = serde_json::from_value(old).unwrap();
        assert_eq!(p.narration_style, NarrationStyle::Biasa);
        assert_eq!(
            serde_json::to_string(&NarrationStyle::Cerita).unwrap(),
            "\"cerita\""
        );
    }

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
    fn workspace_with_an_old_animation_style_still_loads() {
        // The style choice is gone (every video is Dunia 3D); the old field is ignored.
        for style in ["notebook", "custom", "hilang"] {
            let ws: Workspace = serde_json::from_str(&format!(
                r#"{{"id":"a","name":"n","narration_rules":"","visual_rules":"","language":"Indonesia","aspect":"9:16","voice_id":"","animation_style":"{style}"}}"#,
            ))
            .unwrap();
            assert_eq!(ws.aspect, Aspect::Portrait);
            let saved = serde_json::to_string(&ws).unwrap();
            assert!(!saved.contains("animation_style"), "{saved}");
        }
    }

    #[test]
    fn the_old_flat_default_visual_rules_load_as_empty() {
        let load = |rules: &str| -> Workspace {
            serde_json::from_str(&format!(
                r#"{{"id":"a","name":"n","narration_rules":"","visual_rules":{},"language":"Indonesia","aspect":"16:9","voice_id":""}}"#,
                serde_json::to_string(rules).unwrap()
            ))
            .unwrap()
        };
        assert_eq!(load(OLD_DEFAULT_VISUAL_RULES).visual_rules, "");
        assert_eq!(load("Suasana senja.").visual_rules, "Suasana senja.");
    }

    #[test]
    fn files_from_the_lemo_and_lottie_days_still_load() {
        // A workspace that used the removed Lemo engine is a plain Remotion workspace now.
        let ws: Workspace = serde_json::from_str(
            r#"{"id":"a","name":"n","narration_rules":"","visual_rules":"","language":"Indonesia","aspect":"16:9","voice_id":"","video_engine":"lemo","lemo_style":"whiteboard"}"#,
        )
        .unwrap();
        let saved = serde_json::to_value(&ws).unwrap();
        assert!(saved.get("video_engine").is_none() && saved.get("lemo_style").is_none());
        let p: Project = serde_json::from_value(serde_json::json!({
            "id": "p", "name": "n", "prompt": "",
            "steps": serde_json::to_value(Steps::default()).unwrap(),
            "scene_assets": [["aaaaaaaaaaaa"]], "lottie_note": "LottieFiles belum terhubung"
        }))
        .unwrap();
        let saved = serde_json::to_value(&p).unwrap();
        assert!(saved.get("scene_assets").is_none() && saved.get("lottie_note").is_none());
    }
}
