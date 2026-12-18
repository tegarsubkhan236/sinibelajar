//! The brief handed to Claude for a Lemo film. Pure text: it takes the project's own data
//! and nothing secret (there is no field for a key, token or account).

pub struct PromptInput<'a> {
    /// Lemo style folder name, e.g. `whiteboard`.
    pub style: &'a str,
    pub topic: &'a str,
    pub language: &'a str,
    /// Free text from the workspace; guidance only, the style guide wins.
    pub direction_notes: &'a str,
    /// Per scene: seconds on screen, and the scene's narration text. There is no voice: the
    /// film is silent apart from its sound effects, so the text is shown on screen.
    pub scenes: &'a [(f64, String)],
    pub size: (u32, u32),
    /// Folder name under `films/`; the film is built only there.
    pub film_name: &'a str,
    /// The actors of a conversation: name and looks. Empty for a plain narration.
    pub actors: &'a [(String, String)],
}

fn quoted(text: &str) -> String {
    format!(
        "\"{}\"",
        text.trim().replace('"', "\\\"").replace('\n', " ")
    )
}

pub fn build(input: &PromptInput) -> String {
    let film = input.film_name;
    let (w, h) = input.size;
    let total: f64 = input.scenes.iter().map(|(secs, _)| secs).sum();
    let mut p = String::new();
    p.push_str("Read AGENTS.md in this folder and follow it (it is the Lemo-Opuscar library; this folder is the library root, dependencies are already installed: Node packages, headless browser, Python core tier in .venv).\n\n");
    p.push_str("This is a non-interactive run: nobody can answer questions, so do not ask any; pick sensible defaults and keep going. The brief is already complete:\n\n");
    p.push_str(&format!(
        "- Style: styles/{} (read its STYLE.md).\n",
        input.style
    ));
    p.push_str(&format!("- Topic: {}\n", quoted(input.topic)));
    p.push_str(&format!(
        "- Language: {} for everything on screen.\n",
        input.language
    ));
    p.push_str("- No voice-over: the film has no narration audio and none must be generated (no TTS). Show each scene's text on screen, readable and in the language above, so the viewer gets the whole lesson from the picture. Scenes play back to back with no gap:\n");
    for (i, (secs, text)) in input.scenes.iter().enumerate() {
        p.push_str(&format!("  {}. ({secs:.2} s): {}\n", i + 1, quoted(text)));
    }
    p.push_str(&format!(
        "  The film must be exactly {total:.2} seconds long in total, and each scene's text must stay on screen for its whole scene.\n"
    ));
    if !input.actors.is_empty() {
        p.push_str("- Characters: the scenes are a conversation; each scene text lists who says what as \"Name: line\". Draw a character sheet for every character first and keep each one looking exactly the same in every scene. Show who is speaking (for example their name beside their line, or the speaker in front). The characters:\n");
        for (name, looks) in input.actors {
            p.push_str(&format!("  - {}: {}\n", name.trim(), quoted(looks)));
        }
    }
    p.push_str(&format!("- Size: {w}x{h}, 30 fps.\n"));
    p.push_str("- No music (skip the score entirely to save time); a few simple sound effects are fine. No storyboard stop. No subtitles needed beyond what the style itself shows on screen.\n");
    p.push_str(&format!(
        "- Sound effects: besides whatever is in final.mp4, also write the effects you made as their own track, films/{film}/sfx.wav: only the sound effects (no voice, no music), the same length and timeline as the film, with silence between effects. The app puts this track under the film. If the film has no sound effects, skip this file.\n"
    ));
    p.push_str(&format!(
        "- Final deliverable: films/{film}/final.mp4 (no voice; the picture is what counts, the app adds the effects track itself).\n"
    ));
    if !input.direction_notes.trim().is_empty() {
        p.push_str(&format!(
            "- Direction notes from the channel owner (guidance only, the style guide wins): {}\n",
            quoted(input.direction_notes)
        ));
    }
    p.push_str(&format!(
        "\nRules: Work ONLY inside films/{film}/ in this folder (create it if missing; it may already hold earlier work to continue from). Never edit core/ or styles/. Do not touch anything outside this library folder. Do not install anything globally. Do not leave background processes running. At the end print a short report: what you built, how long each phase took, and any problems.\n"
    ));
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_effects_are_asked_for_as_their_own_track() {
        let text = build(&PromptInput {
            style: "whiteboard",
            topic: "t",
            language: "Indonesia",
            direction_notes: "",
            scenes: &[(1.0, "x".to_string())],
            size: (1280, 720),
            film_name: "film-1",
            actors: &[],
        });
        assert!(text.contains("films/film-1/sfx.wav"), "{text}");
        assert!(text.contains("no voice"), "{text}");
        assert!(text.contains("no music"), "{text}");
    }

    fn scenes() -> Vec<(f64, String)> {
        vec![
            (5.208, "Pernahkah kamu bertanya?".to_string()),
            (7.656, "Jawabannya adalah gravitasi.".to_string()),
        ]
    }

    fn input<'a>(scenes: &'a [(f64, String)], notes: &'a str) -> PromptInput<'a> {
        PromptInput {
            style: "whiteboard",
            topic: "Kenapa bola menggelinding?",
            language: "Indonesia",
            direction_notes: notes,
            scenes,
            size: (1280, 720),
            film_name: "film-1",
            actors: &[],
        }
    }

    #[test]
    fn prompt_names_every_scene_with_duration_and_text() {
        let s = scenes();
        let p = build(&input(&s, ""));
        assert!(!p.contains("input/"), "no audio files are handed over: {p}");
        assert!(p.contains("No voice-over"), "{p}");
        assert!(p.contains("on screen"), "{p}");
        assert!(!p.contains("MY OWN recording"), "{p}");
        assert!(p.contains("5.21 s"), "{p}");
        assert!(p.contains("7.66 s"), "{p}");
        assert!(p.contains("\"Pernahkah kamu bertanya?\""), "{p}");
        assert!(p.contains("\"Jawabannya adalah gravitasi.\""), "{p}");
        assert!(p.contains("12.86 seconds"), "total length: {p}");
    }

    #[test]
    fn prompt_states_size_fps_and_deliverable_path() {
        let s = scenes();
        let p = build(&input(&s, ""));
        assert!(p.contains("1280x720"), "{p}");
        assert!(p.contains("30 fps"), "{p}");
        assert!(p.contains("films/film-1/final.mp4"), "{p}");
        assert!(
            p.starts_with("Read AGENTS.md in this folder and follow it"),
            "{p}"
        );
        assert!(p.contains("styles/whiteboard"), "{p}");
        assert!(p.contains("Kenapa bola menggelinding?"), "{p}");
        assert!(p.contains("Indonesia"), "{p}");
    }

    #[test]
    fn prompt_forbids_editing_outside_film_folder() {
        let s = scenes();
        let p = build(&input(&s, ""));
        assert!(p.contains("Work ONLY inside films/film-1/"), "{p}");
        assert!(p.contains("Never edit core/ or styles/"), "{p}");
        assert!(p.contains("Do not install anything globally"), "{p}");
        assert!(
            p.contains("no questions") || p.contains("do not ask any"),
            "{p}"
        );
    }

    #[test]
    fn direction_notes_are_optional_and_marked_as_guidance() {
        let s = scenes();
        let without = build(&input(&s, "  "));
        assert!(!without.contains("Direction notes"), "{without}");
        let with = build(&input(&s, "Warna hangat, tanpa teks panjang."));
        assert!(with.contains("Direction notes"), "{with}");
        assert!(with.contains("Warna hangat, tanpa teks panjang."), "{with}");
        assert!(with.contains("the style guide wins"), "{with}");
    }

    #[test]
    fn quotes_in_narration_are_escaped() {
        let s = vec![(3.0, "Dia berkata \"halo\" lalu pergi.".to_string())];
        let p = build(&input(&s, ""));
        assert!(p.contains(r#""Dia berkata \"halo\" lalu pergi.""#), "{p}");
    }

    #[test]
    fn prompt_has_no_secret_like_text() {
        // `PromptInput` has no field for a key or token, so none can be passed in. This pins
        // the wording too: nothing in the fixed text may talk about credentials.
        let s = scenes();
        let p = build(&input(&s, ""));
        for word in [
            "FISH",
            "refresh_token",
            "client_secret",
            "API key",
            "Credential",
        ] {
            assert!(!p.contains(word), "{word} in prompt");
        }
    }

    #[test]
    fn a_conversation_lists_its_characters() {
        let actors = vec![("Raka".to_string(), "guru muda, kemeja biru".to_string())];
        let text = build(&PromptInput {
            style: "whiteboard",
            topic: "t",
            language: "Indonesia",
            direction_notes: "",
            scenes: &[(1.0, "Raka: Halo.".to_string())],
            size: (1280, 720),
            film_name: "film-1",
            actors: &actors,
        });
        assert!(text.contains("character sheet"));
        assert!(text.contains("  - Raka: \"guru muda, kemeja biru\""));
        let plain = build(&PromptInput {
            style: "whiteboard",
            topic: "t",
            language: "Indonesia",
            direction_notes: "",
            scenes: &[(1.0, "x".to_string())],
            size: (1280, 720),
            film_name: "film-1",
            actors: &[],
        });
        assert!(!plain.contains("Characters"));
    }
}
