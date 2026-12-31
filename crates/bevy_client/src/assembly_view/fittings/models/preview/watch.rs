//! One file read at a time, with no background thread owned by the workshop.
//! Dropping the app also drops its only pending task.
use super::{Draft, Edition, Library, Seen, read};
use bevy::tasks::{IoTaskPool, Task, block_on, futures_lite::future};
use std::{
    path::Path,
    sync::{Arc, RwLock},
    time::{Duration, Instant},
};

const INTERVAL: Duration = Duration::from_millis(350);
type Scan = (Option<Seen>, Result<Option<Draft>, String>);

pub(super) struct Watcher {
    path: Arc<Path>,
    shipped: Arc<Library>,
    seen: Option<Seen>,
    active_hash: blake3::Hash,
    failure: Option<String>,
    next: Instant,
    task: Option<Task<Scan>>,
}

impl Watcher {
    pub(super) fn new(
        path: &Path,
        shipped: Library,
        seen: Option<Seen>,
        active_hash: blake3::Hash,
    ) -> Self {
        Self {
            path: path.into(),
            shipped: Arc::new(shipped),
            seen,
            active_hash,
            failure: None,
            next: Instant::now() + INTERVAL,
            task: None,
        }
    }

    pub(super) fn tick(&mut self, active: &RwLock<Edition>) {
        if let Some(task) = self.task.as_mut() {
            if let Some((seen, result)) = block_on(future::poll_once(task)) {
                self.task = None;
                self.seen = seen;
                self.next = Instant::now() + INTERVAL;
                self.apply(active, result);
            }
        } else if Instant::now() >= self.next {
            let (path, shipped, mut seen) = (self.path.clone(), self.shipped.clone(), self.seen);
            self.task = Some(IoTaskPool::get().spawn(async move {
                let result = read(&path, &shipped, &mut seen);
                (seen, result)
            }));
        }
    }

    fn apply(&mut self, active: &RwLock<Edition>, result: Result<Option<Draft>, String>) {
        let draft = match result {
            Ok(Some(draft)) => draft,
            Ok(None) => return,
            Err(error) => {
                if self.failure.as_ref() != Some(&error) {
                    eprintln!(
                        "Keeping previous fittings for {}: {error}",
                        self.path.display()
                    );
                    self.failure = Some(error);
                }
                return;
            }
        };
        self.failure = None;
        if draft.hash == self.active_hash {
            return;
        }
        draft.report(&self.path);
        self.active_hash = draft.hash;
        let library = Arc::new(draft.library);
        let mut current = active.write().expect("workshop snapshot");
        current.revision += 1;
        current.library = library;
        eprintln!("Applied fittings revision {}", current.revision);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly_view::fittings::models::{ASSET, Model};
    use std::{fs, io::Write};

    #[test]
    fn interrupted_export_preserves_the_live_room_and_the_next_valid_edit_releases_it() {
        let path = std::env::temp_dir().join(format!("fittings-{}-watch.bin", std::process::id()));
        let mut file = fs::File::create_new(&path).unwrap();
        struct Cleanup<'a>(&'a Path);
        impl Drop for Cleanup<'_> {
            fn drop(&mut self) {
                let _ = fs::remove_file(self.0);
            }
        }
        let _remove = Cleanup(&path);
        file.write_all(ASSET).unwrap();
        drop(file);
        let shipped = Library::decode(ASSET).unwrap();
        let mut seen = None;
        let first = read(&path, &shipped, &mut seen).unwrap().unwrap();
        let old = Arc::new(first.library);
        let room = old.pieces[&Model::Basin].clone();
        let previous = Arc::downgrade(&old);
        let active = RwLock::new(Edition {
            library: old,
            revision: 0,
        });
        let mut watch = Watcher::new(&path, shipped, seen, first.hash);
        let scan = |watch: &mut Watcher| {
            let result = read(&watch.path, &watch.shipped, &mut watch.seen);
            watch.apply(&active, result);
        };

        fs::write(&path, &ASSET[..24]).unwrap();
        scan(&mut watch);
        assert!(watch.failure.is_some());
        assert!(previous.upgrade().is_some());
        assert_eq!(active.read().unwrap().revision, 0);
        fs::write(&path, ASSET).unwrap();
        scan(&mut watch);
        assert!(watch.failure.is_none());
        assert_eq!(active.read().unwrap().revision, 0);

        // A preserved timestamp and an equal length must not hide a colour edit.
        let mut changed = ASSET.to_vec();
        let header_len = u32::from_le_bytes(ASSET[8..12].try_into().unwrap()) as usize;
        let header: serde_json::Value =
            serde_json::from_slice(&ASSET[12..12 + header_len]).unwrap();
        let rgb = header["finishes"][0][1].as_str().unwrap().as_bytes();
        let pos = ASSET.windows(rgb.len()).position(|v| v == rgb).unwrap();
        changed[pos] = if rgb[0] == b'1' { b'2' } else { b'1' };
        fs::write(&path, changed).unwrap();
        let last = watch.seen.as_mut().unwrap();
        last.modified = path.metadata().unwrap().modified().ok();
        last.checked = Instant::now() - Duration::from_secs(5);
        scan(&mut watch);
        assert!(previous.upgrade().is_none());
        assert_eq!(room.name, Model::Basin);
        scan(&mut watch);
        let current = active.read().unwrap();
        assert_eq!(current.revision, 1);
        assert_ne!(current.library.swatches[0], watch.shipped.swatches[0]);
        assert!(!Arc::ptr_eq(&room, &current.library.pieces[&Model::Basin]));
    }
}
