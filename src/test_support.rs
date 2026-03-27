//! Shared test helpers for filesystem-driven unit tests.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TEST_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// Temporary directory that is removed automatically at the end of a test.
pub(crate) struct TestDir {
    pub(crate) path: PathBuf,
}

impl TestDir {
    /// Creates a unique temporary directory under the system temp location.
    pub(crate) fn new() -> Self {
        let mut path = env::temp_dir();
        let unique = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time should move forward")
            .as_nanos();
        path.push(format!("haddock-test-{}-{nanos}-{unique}", process::id()));
        fs::create_dir_all(&path).expect("failed to create temp dir");
        Self { path }
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}
