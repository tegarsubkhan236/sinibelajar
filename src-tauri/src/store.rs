use crate::model::{NarrationStyle, Project, Step, StepStatus, Steps, Workspace};
use serde::{Serialize, de::DeserializeOwned};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const WORKSPACE_FILE: &str = "workspace.json";
const PROJECT_FILE: &str = "project.json";
/// The run record the removed Lemo engine left in a project whose video it made.
const LEMO_RECORD_FILE: &str = "lemo.json";

fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Library on disk: `<root>/<workspace-id>/workspace.json` and
/// `<root>/<workspace-id>/<project-id>/project.json`.
/// Names live only inside the JSON; folder names are generated ids.
pub struct Store {
    root: PathBuf,
}

/// Ids are `[a-z0-9-]` only, so they can never escape the library folder.
fn check_id(id: &str) -> Result<(), String> {
    let ok = !id.is_empty()
        && id.len() <= 80
        && !id.starts_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if ok {
        Ok(())
    } else {
        Err(format!("ID tidak valid: {id:?}"))
    }
}

pub(crate) fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-');
    let out: String = out.chars().take(40).collect();
    let out = out.trim_end_matches('-');
    if out.is_empty() {
        "item".to_string()
    } else {
        out.to_string()
    }
}

/// `<slug>-<base36 millis>`, with a numeric suffix if that folder already exists.
fn new_id(parent: &Path, name: &str) -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let mut stamp = String::new();
    let mut n = millis;
    while n > 0 {
        stamp.insert(0, char::from_digit((n % 36) as u32, 36).unwrap());
        n /= 36;
    }
    let base = format!("{}-{}", slug(name), stamp);
    let mut id = base.clone();
    let mut counter = 2;
    while parent.join(&id).exists() {
        id = format!("{base}-{counter}");
        counter += 1;
    }
    id
}

fn io(context: &str, e: std::io::Error) -> String {
    format!("{context}: {e}")
}

impl Store {
    pub fn new(root: PathBuf) -> Store {
        Store { root }
    }

    pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
        let text = fs::read_to_string(path)
            .map_err(|e| io(&format!("Gagal membaca {}", path.display()), e))?;
        serde_json::from_str(&text).map_err(|e| format!("File rusak {}: {e}", path.display()))
    }

    /// Writes to a `.tmp` sibling first, then renames over the target.
    pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| io("Gagal membuat folder", e))?;
        }
        let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, text).map_err(|e| io("Gagal menulis file", e))?;
        fs::rename(&tmp, path).map_err(|e| io("Gagal menyimpan file", e))
    }

    pub(crate) fn workspace_dir(&self, ws: &str) -> Result<PathBuf, String> {
        check_id(ws)?;
        Ok(self.root.join(ws))
    }

    pub fn project_dir(&self, ws: &str, id: &str) -> Result<PathBuf, String> {
        check_id(id)?;
        Ok(self.workspace_dir(ws)?.join(id))
    }

    /// Reads `<child>/<file>` for every subfolder of `dir`, skipping unreadable ones.
    fn read_children<T: DeserializeOwned>(dir: &Path, file: &str) -> Vec<T> {
        let Ok(entries) = fs::read_dir(dir) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter(|e| e.path().is_dir())
            .filter_map(|e| Self::read_json::<T>(&e.path().join(file)).ok())
            .collect()
    }

    pub fn load_workspace(&self, ws: &str) -> Result<Workspace, String> {
        Self::read_json(&self.workspace_dir(ws)?.join(WORKSPACE_FILE))
    }

    pub fn list_workspaces(&self) -> Result<Vec<Workspace>, String> {
        let mut all: Vec<Workspace> = Self::read_children(&self.root, WORKSPACE_FILE);
        all.sort_by_key(|w| (w.name.to_lowercase(), w.id.clone()));
        Ok(all)
    }

    /// An empty `id` creates a new workspace; otherwise the existing one is updated.
    pub fn save_workspace(&self, mut w: Workspace) -> Result<Workspace, String> {
        if w.id.is_empty() {
            fs::create_dir_all(&self.root).map_err(|e| io("Gagal membuat folder library", e))?;
            w.id = new_id(&self.root, &w.name);
        }
        let dir = self.workspace_dir(&w.id)?;
        Self::write_json(&dir.join(WORKSPACE_FILE), &w)?;
        Ok(w)
    }

    pub fn delete_workspace(&self, ws: &str) -> Result<(), String> {
        fs::remove_dir_all(self.workspace_dir(ws)?).map_err(|e| io("Gagal menghapus workspace", e))
    }

    pub fn list_projects(&self, ws: &str) -> Result<Vec<Project>, String> {
        let ws_dir = self.workspace_dir(ws)?;
        let mut all: Vec<Project> = Self::read_children(&ws_dir, PROJECT_FILE);
        for p in &mut all {
            let _ = Self::forget_lemo_film(&ws_dir.join(&p.id), p);
        }
        all.sort_by_key(|p| (p.name.to_lowercase(), p.id.clone()));
        Ok(all)
    }

    pub fn create_project(&self, ws: &str, name: &str) -> Result<Project, String> {
        let ws_dir = self.workspace_dir(ws)?;
        if !ws_dir.join(WORKSPACE_FILE).is_file() {
            return Err("Workspace tidak ditemukan".to_string());
        }
        let project = Project {
            id: new_id(&ws_dir, name),
            name: name.to_string(),
            prompt: String::new(),
            narration_style: NarrationStyle::default(),
            steps: Steps::default(),
            fallback_scenes: Vec::new(),
            for_kids: false,
        };
        self.save_project(ws, &project)?;
        Ok(project)
    }

    pub fn load_project(&self, ws: &str, id: &str) -> Result<Project, String> {
        let dir = self.project_dir(ws, id)?;
        let mut project: Project = Self::read_json(&dir.join(PROJECT_FILE))?;
        Self::forget_lemo_film(&dir, &mut project)?;
        Self::undo_audience_switch(&dir, &mut project)?;
        Ok(project)
    }

    /// For one day (Dec 19, 2026) ticking "Untuk anak" marked a finished narration and every
    /// later step as needing a new run, and unticking did not undo it. Nothing else ever marks
    /// the narration out of date, so a stale narration is that switch: the narration is done
    /// again, and each later step too while its result is newer than what it was made from
    /// (the first one that is not stays out of date, with everything after it).
    fn undo_audience_switch(dir: &Path, project: &mut Project) -> Result<(), String> {
        let steps = &mut project.steps;
        if steps.narration.status != StepStatus::Stale {
            return Ok(());
        }
        let narration = dir.join(crate::narration::FILE);
        let Some(text) = modified(&narration) else {
            return Ok(());
        };
        let cast = dir.join(crate::cast::FILE);
        let audio = modified(&dir.join(crate::tts::AUDIO_FILE));
        let video = modified(&dir.join("video.mp4"));
        let finished = modified(&dir.join(crate::combine::FINAL_FILE));
        let newer = |file: Option<SystemTime>, inputs: &[Option<SystemTime>]| {
            file.is_some_and(|f| inputs.iter().all(|i| i.is_some_and(|i| f >= i)))
        };
        let speakers = Self::read_json::<crate::narration::NarrationFile>(&narration)
            .map(|n| crate::narration::speakers(&n.scenes))
            .unwrap_or_default();
        let cast_time = modified(&cast);
        let cast_ok = match cast_time {
            Some(t) => t >= text,
            // A plain narration has no speakers and its actor step writes nothing to compare.
            None => speakers.is_empty(),
        };
        let after_cast: Vec<Option<SystemTime>> = [Some(text), cast_time]
            .into_iter()
            .filter(|t| t.is_some())
            .collect();
        let fresh = [
            (Step::Cast, cast_ok),
            (Step::Audio, newer(audio, &after_cast)),
            (Step::Video, newer(video, &[audio])),
            (Step::Combine, newer(finished, &[video, audio])),
            (
                Step::Caption,
                newer(modified(&dir.join(crate::caption::FILE)), &[Some(text)]),
            ),
            (
                Step::Upload,
                newer(modified(&dir.join(crate::upload::RESULT_FILE)), &[finished]),
            ),
        ];
        steps.narration.status = StepStatus::Done;
        for (step, ok) in fresh {
            let state = steps.get_mut(step);
            if state.status == StepStatus::Stale {
                if !ok {
                    break;
                }
                state.status = StepStatus::Done;
            }
        }
        Self::write_json(&dir.join(PROJECT_FILE), project)
    }

    /// The Lemo engine is gone, so a project whose video it made becomes a plain Remotion
    /// project once: its silent film no longer counts as the video step's result (the files
    /// stay until the video step replaces them), so audio, video and combine run as usual and
    /// combine never puts a voice over the old film. Narration, actors, caption and upload keep
    /// their state. The Lemo run record is removed so this happens only once.
    fn forget_lemo_film(dir: &Path, project: &mut Project) -> Result<(), String> {
        let record = dir.join(LEMO_RECORD_FILE);
        if !record.is_file() {
            return Ok(());
        }
        if project.steps.video.status != StepStatus::Empty {
            project.steps.video.status = StepStatus::Empty;
            project.steps.video.error = None;
            Self::write_json(&dir.join(PROJECT_FILE), project)?;
        }
        fs::remove_file(&record).map_err(|e| io("Gagal merapikan project Lemo lama", e))
    }

    pub fn save_project(&self, ws: &str, p: &Project) -> Result<(), String> {
        Self::write_json(&self.project_dir(ws, &p.id)?.join(PROJECT_FILE), p)
    }

    pub fn delete_project(&self, ws: &str, id: &str) -> Result<(), String> {
        fs::remove_dir_all(self.project_dir(ws, id)?).map_err(|e| io("Gagal menghapus project", e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Aspect, Step, StepStatus, Workspace};
    use std::fs;

    fn workspace(name: &str) -> Workspace {
        Workspace {
            id: String::new(),
            name: name.to_string(),
            narration_rules: "aturan narasi".to_string(),
            visual_rules: "aturan visual".to_string(),
            caption_rules: String::new(),
            language: "Indonesia".to_string(),
            aspect: Aspect::Landscape,
            voice_id: "voice-1".to_string(),
            dialogue: false,
        }
    }

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path().join("library"));
        (dir, store)
    }

    fn valid_id(id: &str) -> bool {
        !id.is_empty()
            && id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    }

    /// A finished project whose steps the "Untuk anak" switch marked out of date (Dec 19).
    fn switched(store: &Store, files: &[&str]) -> (String, String) {
        let ws = store.save_workspace(workspace("Kiko")).unwrap();
        let mut p = store.create_project(&ws.id, "Kupu-kupu").unwrap();
        let dir = store.project_dir(&ws.id, &p.id).unwrap();
        for name in files {
            // Written one after another, as the steps do.
            std::thread::sleep(std::time::Duration::from_millis(15));
            let body = if *name == "narration.json" {
                r#"{"scenes":[{"title":"a","narration":"b","visual":"c"}]}"#
            } else {
                "{}"
            };
            fs::write(dir.join(name), body).unwrap();
        }
        for step in [
            Step::Narration,
            Step::Cast,
            Step::Audio,
            Step::Video,
            Step::Combine,
            Step::Caption,
        ] {
            p.steps.get_mut(step).status = StepStatus::Stale;
        }
        store.save_project(&ws.id, &p).unwrap();
        (ws.id, p.id)
    }

    #[test]
    fn steps_marked_out_of_date_by_the_kids_switch_come_back() {
        let (_dir, store) = store();
        let (ws, id) = switched(
            &store,
            &[
                "narration.json",
                "audio.json",
                "video.mp4",
                "final.mp4",
                "caption.json",
            ],
        );
        let p = store.load_project(&ws, &id).unwrap();
        for step in [
            Step::Narration,
            Step::Cast,
            Step::Audio,
            Step::Video,
            Step::Combine,
            Step::Caption,
        ] {
            assert_eq!(p.steps.get(step).status, StepStatus::Done, "{step:?}");
        }
        assert_eq!(p.steps.upload.status, StepStatus::Empty);
        // Saved, so it happens once.
        let saved: Project =
            Store::read_json(&store.project_dir(&ws, &id).unwrap().join(PROJECT_FILE)).unwrap();
        assert_eq!(saved.steps, p.steps);
    }

    #[test]
    fn a_step_older_than_its_input_stays_out_of_date_with_the_rest() {
        let (_dir, store) = store();
        // The video was made before the latest voice.
        let (ws, id) = switched(
            &store,
            &[
                "narration.json",
                "video.mp4",
                "audio.json",
                "final.mp4",
                "caption.json",
            ],
        );
        let p = store.load_project(&ws, &id).unwrap();
        assert_eq!(p.steps.narration.status, StepStatus::Done);
        assert_eq!(p.steps.audio.status, StepStatus::Done);
        assert_eq!(p.steps.video.status, StepStatus::Stale);
        assert_eq!(p.steps.combine.status, StepStatus::Stale);
        assert_eq!(p.steps.caption.status, StepStatus::Stale);
    }

    #[test]
    fn round_trips_workspace_and_project() {
        let (_dir, store) = store();
        let ws = store.save_workspace(workspace("IPA SMP")).unwrap();
        assert_eq!(store.list_workspaces().unwrap(), vec![ws.clone()]);

        let mut p = store.create_project(&ws.id, "Fotosintesis").unwrap();
        p.prompt = "Jelaskan fotosintesis".to_string();
        p.steps.narration.status = StepStatus::Done;
        p.fallback_scenes = vec![1, 3];
        store.save_project(&ws.id, &p).unwrap();

        assert_eq!(store.load_project(&ws.id, &p.id).unwrap(), p);
        assert_eq!(store.list_projects(&ws.id).unwrap(), vec![p.clone()]);

        store.delete_project(&ws.id, &p.id).unwrap();
        assert!(store.list_projects(&ws.id).unwrap().is_empty());
        store.delete_workspace(&ws.id).unwrap();
        assert!(store.list_workspaces().unwrap().is_empty());
    }

    #[test]
    fn name_with_forbidden_chars_works() {
        let (_dir, store) = store();
        let ws = store.save_workspace(workspace("IPA: Bab 1/2")).unwrap();
        assert!(valid_id(&ws.id), "id was {:?}", ws.id);
        let p = store.create_project(&ws.id, "Sel: \"hidup\"?").unwrap();
        assert!(valid_id(&p.id), "id was {:?}", p.id);
        assert_eq!(store.list_workspaces().unwrap()[0].name, "IPA: Bab 1/2");
        assert_eq!(
            store.load_project(&ws.id, &p.id).unwrap().name,
            "Sel: \"hidup\"?"
        );
    }

    #[test]
    fn load_workspace_finds_by_id_and_rejects_bad_id() {
        let (_dir, store) = store();
        let ws = store.save_workspace(workspace("W")).unwrap();
        assert_eq!(store.load_workspace(&ws.id).unwrap(), ws);
        assert!(store.load_workspace("tidak-ada").is_err());
        assert!(store.load_workspace("..").is_err());
    }

    #[test]
    fn same_name_gets_distinct_ids() {
        let (_dir, store) = store();
        let a = store.save_workspace(workspace("Sama")).unwrap();
        let b = store.save_workspace(workspace("Sama")).unwrap();
        assert_ne!(a.id, b.id);
        assert_eq!(store.list_workspaces().unwrap().len(), 2);
    }

    #[test]
    fn rejects_traversal_id() {
        let (_dir, store) = store();
        assert!(store.project_dir("..", "x").is_err());
        assert!(store.project_dir("a", "..\\b").is_err());
        assert!(store.project_dir("a", "../b").is_err());
        assert!(store.project_dir("a", "").is_err());
        assert!(store.delete_workspace("..").is_err());
        assert!(store.load_project("a", "C:\\x").is_err());
    }

    #[test]
    fn leftover_staging_is_ignored() {
        let (_dir, store) = store();
        let ws = store.save_workspace(workspace("W")).unwrap();
        let p = store.create_project(&ws.id, "P").unwrap();
        let staging = store.project_dir(&ws.id, &p.id).unwrap().join("staging");
        fs::create_dir_all(&staging).unwrap();
        fs::write(staging.join("video.mp4.part"), b"half").unwrap();
        fs::write(staging.join("project.json"), b"{ broken").unwrap();

        assert_eq!(store.load_project(&ws.id, &p.id).unwrap(), p);
        assert_eq!(store.list_projects(&ws.id).unwrap(), vec![p]);
    }

    #[test]
    fn corrupt_project_does_not_hide_others() {
        let (_dir, store) = store();
        let ws = store.save_workspace(workspace("W")).unwrap();
        let good = store.create_project(&ws.id, "Bagus").unwrap();
        let bad = store.create_project(&ws.id, "Rusak").unwrap();
        let path = store
            .project_dir(&ws.id, &bad.id)
            .unwrap()
            .join("project.json");
        fs::write(path, b"{ not json").unwrap();

        assert_eq!(store.list_projects(&ws.id).unwrap(), vec![good]);
        assert!(store.load_project(&ws.id, &bad.id).is_err());
    }

    #[test]
    fn a_project_made_with_lemo_loads_once_as_a_remotion_project() {
        let (_d, s) = store();
        let w = s.save_workspace(workspace("Sains")).unwrap();
        let mut p = s.create_project(&w.id, "Film").unwrap();
        for step in [
            crate::model::Step::Narration,
            crate::model::Step::Video,
            crate::model::Step::Caption,
        ] {
            p.steps.get_mut(step).status = StepStatus::Done;
        }
        s.save_project(&w.id, &p).unwrap();
        let dir = s.project_dir(&w.id, &p.id).unwrap();
        fs::write(dir.join("lemo.json"), "{}").unwrap();
        fs::write(dir.join("video.mp4"), "film").unwrap();

        let listed = s.list_projects(&w.id).unwrap();
        assert_eq!(listed[0].steps.video.status, StepStatus::Empty);
        let loaded = s.load_project(&w.id, &p.id).unwrap();
        assert_eq!(
            loaded.steps.video.status,
            StepStatus::Empty,
            "the film no longer counts"
        );
        assert_eq!(loaded.steps.narration.status, StepStatus::Done);
        assert_eq!(loaded.steps.caption.status, StepStatus::Done);
        assert!(!dir.join("lemo.json").exists());
        assert!(
            dir.join("video.mp4").exists(),
            "the file stays until the video step replaces it"
        );

        // Only once: a new Remotion video afterwards stays done.
        let mut again = loaded;
        again.steps.video.status = StepStatus::Done;
        s.save_project(&w.id, &again).unwrap();
        assert_eq!(
            s.load_project(&w.id, &p.id).unwrap().steps.video.status,
            StepStatus::Done
        );
    }
}
