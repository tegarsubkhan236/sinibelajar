use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// What a running step receives: a cancel flag it must check, and a progress callback
/// (`value` 0.0..=1.0, plus a short message).
pub struct JobCtx {
    pub cancel: Arc<AtomicBool>,
    pub progress: Progress,
}

pub type Progress = Box<dyn Fn(f32, &str) + Send>;
type Slot = Mutex<Option<Arc<AtomicBool>>>;

/// At most one job runs at a time across the whole app.
#[derive(Default)]
pub struct Jobs(Slot);

impl Jobs {
    fn slot(&self) -> std::sync::MutexGuard<'_, Option<Arc<AtomicBool>>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Claims the single job slot and returns its cancel flag.
    pub fn start(&self) -> Result<Arc<AtomicBool>, String> {
        let mut slot = self.slot();
        if slot.is_some() {
            return Err("Masih ada proses yang berjalan".to_string());
        }
        let flag = Arc::new(AtomicBool::new(false));
        *slot = Some(flag.clone());
        Ok(flag)
    }

    /// A job holds the slot right now.
    pub fn busy(&self) -> bool {
        self.slot().is_some()
    }

    pub fn finish(&self) {
        *self.slot() = None;
    }

    pub fn cancel(&self) {
        if let Some(flag) = self.slot().as_ref() {
            flag.store(true, Ordering::SeqCst);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    #[test]
    fn second_job_rejected() {
        let jobs = Jobs::default();
        let _first = jobs.start().unwrap();
        assert_eq!(jobs.start().unwrap_err(), "Masih ada proses yang berjalan");
        jobs.finish();
        assert!(jobs.start().is_ok());
    }

    #[test]
    fn cancel_sets_flag_of_running_job() {
        let jobs = Jobs::default();
        let flag = jobs.start().unwrap();
        assert!(!flag.load(Ordering::SeqCst));
        jobs.cancel();
        assert!(flag.load(Ordering::SeqCst));
    }

    #[test]
    fn cancel_without_job_does_nothing() {
        let jobs = Jobs::default();
        jobs.cancel();
        assert!(jobs.start().is_ok());
    }
}
