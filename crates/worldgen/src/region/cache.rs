//! Share a cold build among callers in the same process. Successful reads
//! never join the queue. Atomic publication still handles other processes.
use parking_lot::{Condvar, Mutex};
use rustc_hash::FxHashSet;
use std::{
    path::{Path, PathBuf},
    sync::LazyLock,
};

static BUILDING: LazyLock<Mutex<FxHashSet<PathBuf>>> = LazyLock::new(Mutex::default);
static PUBLISHED: Condvar = Condvar::new();

pub(crate) struct Build<'a>(Option<&'a Path>);

impl Drop for Build<'_> {
    fn drop(&mut self) {
        if let Some(path) = self.0 {
            BUILDING.lock().remove(path);
            PUBLISHED.notify_all();
        }
    }
}

pub(crate) fn load<'a, T>(
    path: &'a Path,
    kind: &str,
    read: impl Fn() -> Result<T, String>,
) -> Result<T, Build<'a>> {
    if let Ok(hit) = read() {
        return Ok(hit);
    }
    let mut building = BUILDING.lock();
    while building.contains(path) {
        // A builder may itself be waiting on this pool. Workers must be
        // able to make forward progress even when nested in a parallel job.
        if rayon::current_thread_index().is_some() {
            return Err(Build(None));
        }
        PUBLISHED.wait(&mut building);
    }
    building.insert(path.to_owned());
    drop(building);
    let guard = Build(Some(path));
    // A different caller may have published between reading and reserving.
    match read() {
        Ok(hit) => Ok(hit),
        Err(reason) => {
            if path.exists() {
                eprintln!(
                    "[worldgen] invalid {kind} cache {}: {reason}, rebuilding",
                    path.display()
                );
            }
            Err(guard)
        }
    }
}

#[cfg(test)]
mod tests;
