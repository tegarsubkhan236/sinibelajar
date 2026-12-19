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

/// Marks `step` and every later step that is `Done` as `Stale` (its input changed outside a run).
pub fn make_stale(s: &mut Steps, step: Step) {
    for each in &ORDER[position(step)..] {
        let state = s.get_mut(*each);
        if state.status == StepStatus::Done {
            state.status = StepStatus::Stale;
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
    fn make_stale_touches_the_step_and_later_done_steps_only() {
        let mut s = all_done();
        s.combine.status = StepStatus::Empty;
        make_stale(&mut s, Step::Audio);
        assert_eq!(s.cast.status, StepStatus::Done);
        assert_eq!(s.audio.status, StepStatus::Stale);
        assert_eq!(s.video.status, StepStatus::Stale);
        assert_eq!(s.combine.status, StepStatus::Empty);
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
