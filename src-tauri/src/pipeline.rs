use crate::model::{Step, StepStatus, Steps};

const ORDER: [Step; 7] = [
    Step::Narration,
    Step::Cast,
    Step::Audio,
    Step::Video,
    Step::Combine,
    Step::Caption,
    Step::Upload,
];

fn position(step: Step) -> usize {
    ORDER
        .iter()
        .position(|s| *s == step)
        .expect("step is in ORDER")
}

/// Which steps a project goes through. A Lemo workspace makes a film without a voice: it has
/// no audio and no combine step, and its video step writes the final video itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    WithVoice,
    Voiceless,
}

impl Flow {
    pub fn uses(self, step: Step) -> bool {
        self == Flow::WithVoice || !matches!(step, Step::Audio | Step::Combine)
    }
}

/// Like [`can_run`], for the steps of `flow`: a step the flow does not use never runs, and
/// the others wait for the nearest earlier step the flow does use.
pub fn can_run_for(s: &Steps, step: Step, flow: Flow) -> bool {
    if flow == Flow::WithVoice {
        return can_run(s, step);
    }
    if !flow.uses(step) {
        return false;
    }
    match ORDER[..position(step)].iter().rev().find(|x| flow.uses(**x)) {
        None => true,
        Some(before) => s.get(*before).status == StepStatus::Done,
    }
}

/// A step can run once the step before it is `Done` (narration can always run).
/// Combine is the exception: it also accepts an out-of-date video, see below.
pub fn can_run(s: &Steps, step: Step) -> bool {
    match step {
        Step::Narration => true,
        // The video may be out of date after a new voice: combining it anyway is allowed
        // as long as it exists and the audio is current.
        Step::Combine => s.video.status != StepStatus::Empty && s.audio.status == StepStatus::Done,
        _ => s.get(ORDER[position(step) - 1]).status == StepStatus::Done,
    }
}

/// Marks `step` done, clears its error, and marks every later `Done` step `Stale`.
pub fn succeed(s: &mut Steps, step: Step) {
    let state = s.get_mut(step);
    state.status = StepStatus::Done;
    state.error = None;
    for later in &ORDER[position(step) + 1..] {
        let later = s.get_mut(*later);
        if later.status == StepStatus::Done {
            later.status = StepStatus::Stale;
        }
    }
}

/// Records the error but keeps the previous result and status.
pub fn fail(s: &mut Steps, step: Step, message: String) {
    s.get_mut(step).error = Some(message);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Step, StepStatus, Steps};

    fn all_done() -> Steps {
        let mut s = Steps::default();
        for step in ORDER {
            s.get_mut(step).status = StepStatus::Done;
        }
        s
    }

    #[test]
    fn narration_can_always_run() {
        assert!(can_run(&Steps::default(), Step::Narration));
    }

    #[test]
    fn step_locked_until_previous_done() {
        let mut s = Steps::default();
        assert!(!can_run(&s, Step::Audio));
        s.narration.status = StepStatus::Stale;
        assert!(!can_run(&s, Step::Cast));
        s.narration.status = StepStatus::Done;
        assert!(can_run(&s, Step::Cast));
        assert!(!can_run(&s, Step::Audio), "the actors come before the voice");
        s.cast.status = StepStatus::Done;
        assert!(can_run(&s, Step::Audio));
    }

    #[test]
    fn new_narration_makes_the_cast_stale() {
        let mut s = all_done();
        succeed(&mut s, Step::Narration);
        assert_eq!(s.cast.status, StepStatus::Stale);
        assert!(!can_run(&s, Step::Audio));
    }

    #[test]
    fn combine_may_use_a_stale_video_when_the_audio_is_fresh() {
        let mut s = all_done();
        s.audio.status = StepStatus::Done;
        s.video.status = StepStatus::Stale;
        assert!(can_run(&s, Step::Combine));
        s.video.status = StepStatus::Empty;
        assert!(!can_run(&s, Step::Combine), "no video to combine yet");
        s.video.status = StepStatus::Stale;
        s.audio.status = StepStatus::Stale;
        assert!(
            !can_run(&s, Step::Combine),
            "stale audio is not worth combining"
        );
    }

    #[test]
    fn video_still_needs_fresh_audio() {
        let mut s = all_done();
        s.audio.status = StepStatus::Stale;
        assert!(!can_run(&s, Step::Video));
    }

    #[test]
    fn caption_comes_after_combine_and_goes_stale_with_earlier_steps() {
        let mut s = all_done();
        s.combine.status = StepStatus::Empty;
        assert!(!can_run(&s, Step::Caption));
        s.combine.status = StepStatus::Done;
        assert!(can_run(&s, Step::Caption));
        succeed(&mut s, Step::Narration);
        assert_eq!(s.caption.status, StepStatus::Stale);
        assert_eq!(s.combine.status, StepStatus::Stale);
    }

    #[test]
    fn upload_needs_the_caption_and_goes_stale_with_earlier_steps() {
        let mut s = all_done();
        s.caption.status = StepStatus::Empty;
        assert!(!can_run(&s, Step::Upload));
        s.caption.status = StepStatus::Done;
        assert!(can_run(&s, Step::Upload));
        succeed(&mut s, Step::Caption);
        assert_eq!(s.upload.status, StepStatus::Stale);
    }

    #[test]
    fn rerun_marks_later_steps_stale() {
        let mut s = all_done();
        s.combine.status = StepStatus::Empty;
        succeed(&mut s, Step::Audio);
        assert_eq!(s.narration.status, StepStatus::Done);
        assert_eq!(s.audio.status, StepStatus::Done);
        assert_eq!(s.video.status, StepStatus::Stale);
        assert_eq!(s.combine.status, StepStatus::Empty);
    }

    #[test]
    fn without_voice_audio_and_combine_never_run_and_the_rest_skips_them() {
        let mut s = Steps::default();
        assert!(!can_run_for(&s, Step::Video, Flow::Voiceless));
        s.narration.status = StepStatus::Done;
        assert!(can_run_for(&s, Step::Cast, Flow::Voiceless), "a film without voice still has actors");
        assert!(!can_run_for(&s, Step::Video, Flow::Voiceless));
        s.cast.status = StepStatus::Done;
        assert!(!can_run_for(&s, Step::Audio, Flow::Voiceless));
        assert!(can_run_for(&s, Step::Video, Flow::Voiceless), "no audio needed");
        s.video.status = StepStatus::Done;
        assert!(!can_run_for(&s, Step::Combine, Flow::Voiceless));
        assert!(can_run_for(&s, Step::Caption, Flow::Voiceless), "no combine needed");
        s.video.status = StepStatus::Stale;
        assert!(!can_run_for(&s, Step::Caption, Flow::Voiceless));
        s.video.status = StepStatus::Done;
        s.caption.status = StepStatus::Done;
        assert!(can_run_for(&s, Step::Upload, Flow::Voiceless));
        // The usual flow is unchanged.
        assert!(!can_run_for(&s, Step::Caption, Flow::WithVoice));
        assert_eq!(can_run(&s, Step::Caption), can_run_for(&s, Step::Caption, Flow::WithVoice));
    }

    #[test]
    fn failure_keeps_previous_result() {
        let mut s = all_done();
        fail(&mut s, Step::Video, "x".to_string());
        assert_eq!(s.video.status, StepStatus::Done);
        assert_eq!(s.video.error.as_deref(), Some("x"));
        succeed(&mut s, Step::Video);
        assert_eq!(s.video.error, None);
    }
}
