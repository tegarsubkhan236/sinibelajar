use crate::model::{Step, StepStatus, Steps};

const ORDER: [Step; 4] = [Step::Narration, Step::Audio, Step::Video, Step::Combine];

fn position(step: Step) -> usize {
    ORDER
        .iter()
        .position(|s| *s == step)
        .expect("step is in ORDER")
}

/// A step can run once the step before it is `Done` (narration can always run).
pub fn can_run(s: &Steps, step: Step) -> bool {
    match position(step) {
        0 => true,
        i => s.get(ORDER[i - 1]).status == StepStatus::Done,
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
        for step in [Step::Narration, Step::Audio, Step::Video, Step::Combine] {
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
        assert!(!can_run(&s, Step::Audio));
        s.narration.status = StepStatus::Done;
        assert!(can_run(&s, Step::Audio));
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
    fn failure_keeps_previous_result() {
        let mut s = all_done();
        fail(&mut s, Step::Video, "x".to_string());
        assert_eq!(s.video.status, StepStatus::Done);
        assert_eq!(s.video.error.as_deref(), Some("x"));
        succeed(&mut s, Step::Video);
        assert_eq!(s.video.error, None);
    }
}
