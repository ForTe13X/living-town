//! Bounded, transactional persistence with a read-only legacy import path.
//! This module deliberately has no dependency on Bevy or the render thread.
use sandbox_world::{BINARY_SAVE_MAGIC, MAX_BINARY_SAVE_BYTES, Sandbox};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use worldgen::regional::default_region_cache_dir;

pub const MAX_SAVE_BYTES: usize = 16 * 1024 * 1024;
static SAVE_SEQ: AtomicU64 = AtomicU64::new(0);

fn extension(path: &Path, ext: &str) -> bool {
    path.extension()
        .is_some_and(|x| x.eq_ignore_ascii_case(ext))
}

/// Keep a named JSON checkpoint intact when upgrading to a playable slot.
pub(crate) fn play_path(path: &Path) -> PathBuf {
    if extension(path, "json") {
        path.with_extension("slsave")
    } else {
        path.to_owned()
    }
}

fn legacy_path(path: &Path) -> Option<PathBuf> {
    extension(path, "slsave").then(|| path.with_extension("json"))
}

pub(crate) fn slot_exists(path: &Path) -> bool {
    // An inaccessible preferred slot must surface its error, never select a different world.
    path.try_exists().unwrap_or(true)
        || legacy_path(path).is_some_and(|old| old.try_exists().unwrap_or(true))
}

fn read_bounded(file: File, limit: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > limit {
        return Err(format!("Save exceeds {} MiB", limit / 1024 / 1024));
    }
    Ok(bytes)
}

/// Compatibility API for historical JSON captures.
pub fn read_save(path: &Path) -> Result<String, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    String::from_utf8(read_bounded(file, MAX_SAVE_BYTES)?).map_err(|e| e.to_string())
}

fn decode(path: &Path, bytes: &[u8], current: Option<&Sandbox>) -> Result<Sandbox, String> {
    let result = if extension(path, "slsave") || bytes.starts_with(&BINARY_SAVE_MAGIC) {
        match current {
            Some(world) => world.restore_matching_binary(bytes),
            None => Sandbox::from_binary_cached(bytes, default_region_cache_dir()),
        }
    } else {
        if bytes.len() > MAX_SAVE_BYTES {
            return Err("Legacy save exceeds 16 MiB".into());
        }
        let json = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
        match current {
            Some(world) => world.restore_matching_json(json),
            None => Sandbox::from_json_cached(json, default_region_cache_dir()),
        }
    };
    result.map_err(|e| e.to_string())
}

fn read_existing(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let limit = if extension(path, "json") {
        MAX_SAVE_BYTES
    } else {
        MAX_BINARY_SAVE_BYTES
    };
    match File::open(path) {
        Ok(file) => read_bounded(file, limit).map(Some),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

pub(super) fn read_slot(path: &Path, current: Option<&Sandbox>) -> Result<Sandbox, String> {
    if let Some(bytes) = read_existing(path)? {
        return decode(path, &bytes, current);
    }
    if let Some(old) = legacy_path(path)
        && let Some(bytes) = read_existing(&old)?
    {
        return decode(&old, &bytes, current);
    }
    Err(format!("No save at {}", path.display()))
}

pub fn load_world(path: &Path) -> Result<Sandbox, String> {
    read_slot(path, None)
}

fn replace_synced(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let pid = std::process::id();
    for _ in 0..16 {
        let seq = SAVE_SEQ.fetch_add(1, Ordering::Relaxed);
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let temporary = path.with_file_name(format!(".expedition-{pid}-{nonce}-{seq}.tmp"));
        let mut file = match File::create_new(&temporary) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        };
        let result = file.write_all(bytes).and_then(|()| file.sync_all());
        drop(file);
        let result = result.and_then(|()| fs::rename(&temporary, path));
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        return result.map_err(|e| e.to_string());
    }
    Err("Could not allocate a temporary save".into())
}

pub fn save_world(world: &Sandbox, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    // The sidecar is stable across atomic renames. The OS releases the lock on exit.
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path.with_added_extension("lock"))
        .map_err(|e| e.to_string())?;
    lock.try_lock()
        .map_err(|e| format!("Save slot is busy: {e}"))?;

    let previous = read_existing(path)?;
    if let Some(old) = &previous {
        decode(path, old, Some(world)).map_err(|e| format!("Existing save preserved: {e}"))?;
    } else if let Some(legacy) = legacy_path(path)
        && let Some(old) = read_existing(&legacy)?
    {
        decode(&legacy, &old, Some(world)).map_err(|e| format!("Legacy save preserved: {e}"))?;
    }
    // Only the historical API writes JSON. Playable saves include the living world.
    let legacy = extension(path, "json");
    let bytes = if legacy {
        world.to_json().map_err(|e| e.to_string())?.into_bytes()
    } else {
        world.to_binary_serial().map_err(|e| e.to_string())?
    };
    // Verify before moving either file. Never substitute a stale backup on read failure.
    decode(path, &bytes, Some(world)).map_err(|e| format!("Save verification failed: {e}"))?;
    if let Some(old) = previous
        && !legacy
        && old != bytes
    {
        let backup = path.with_added_extension("previous");
        if let Some(older) = read_existing(&backup)? {
            decode(&backup, &older, Some(world)).map_err(|e| format!("Backup preserved: {e}"))?;
        }
        replace_synced(&backup, &old)?;
    }
    replace_synced(path, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandbox_world::stock::ItemKind;

    struct TestSlot(PathBuf);

    impl TestSlot {
        fn create() -> Self {
            let seq = SAVE_SEQ.fetch_add(1, Ordering::Relaxed);
            let id = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system time")
                .as_nanos();
            let dir = std::env::temp_dir().join(format!("slot-{}-{id}-{seq}", std::process::id()));
            fs::create_dir(&dir).expect("fresh temporary directory");
            Self(dir.join("trip.slsave"))
        }
    }

    impl Drop for TestSlot {
        fn drop(&mut self) {
            if let Some(dir) = self.0.parent() {
                let _ = fs::remove_dir_all(dir);
            }
        }
    }

    #[test]
    fn cold_and_quick_load_retain_real_trade_balances_stock_clock_and_ledger() {
        for seed in [42, 388] {
            let file = TestSlot::create();
            let mut world = Sandbox::new(seed);
            let shop = world.ensure_playable_town_loop_seeded();
            let before = world.player_cents();
            let cost = world
                .player_buy_item(shop, ItemKind::Bread, 1)
                .expect("purchase");
            assert!(cost > 0);
            world.set_clock_minute_of_day(1133);
            save_world(&world, &file.0).expect("save");
            assert!(
                fs::read(&file.0)
                    .expect("read")
                    .starts_with(&BINARY_SAVE_MAGIC)
            );
            for restored in [load_world(&file.0), read_slot(&file.0, Some(&world))] {
                let restored = restored.expect("reload");
                assert_eq!(restored.seed(), seed);
                assert_eq!(restored.world_clock().minute_of_day, 1133);
                assert_eq!(restored.player_cents(), before - cost);
                assert_eq!(restored.gameplay_loop().trades_executed, 1);
                assert_eq!(
                    restored.economy().spoilage.site_qty(shop, ItemKind::Bread),
                    world.economy().spoilage.site_qty(shop, ItemKind::Bread)
                );
                assert_eq!(
                    restored
                        .economy()
                        .spoilage
                        .site_qty(restored.player(), ItemKind::Bread),
                    1
                );
            }
        }
    }

    #[test]
    fn import_preserves_legacy_and_corrupt_binary_never_falls_back() {
        let file = TestSlot::create();
        let json = file.0.with_extension("json");
        let mut world = Sandbox::new(53);
        assert_eq!(play_path(&json), file.0);
        assert!(!slot_exists(&file.0));
        save_world(&world, &json).expect("JSON checkpoint");
        let original = read_save(&json).expect("read").into_bytes();
        assert!(slot_exists(&file.0));
        assert_eq!(load_world(&file.0).expect("legacy import").seed(), 53);
        assert!(save_world(&Sandbox::new(81), &file.0).is_err());
        assert!(!file.0.exists());
        world.set_clock_minute_of_day(112);
        save_world(&world, &file.0).expect("migration");
        assert_eq!(
            load_world(&file.0)
                .expect("new slot")
                .world_clock()
                .minute_of_day,
            112
        );
        assert_eq!(fs::read(&json).expect("legacy"), original);
        let mut bad = fs::read(&file.0).expect("raw");
        bad[32] ^= 1;
        fs::write(&file.0, &bad).expect("corruption fixture");
        assert!(load_world(&file.0).is_err());
        assert!(read_slot(&file.0, Some(&world)).is_err());
        assert!(save_world(&world, &file.0).is_err());
        assert_eq!(fs::read(&file.0).expect("preserved"), bad);
        assert_eq!(fs::read(&json).expect("legacy"), original);
    }

    #[test]
    fn busy_slot_wrong_world_and_bad_backup_refuse_writes() {
        let file = TestSlot::create();
        let mut world = Sandbox::new(71);
        let other = Sandbox::new(72);
        save_world(&world, &file.0).expect("save");
        let first = fs::read(&file.0).expect("bytes");
        assert!(read_slot(&file.0, Some(&other)).is_err());
        assert!(save_world(&other, &file.0).is_err());
        let lock = File::options()
            .write(true)
            .open(file.0.with_added_extension("lock"))
            .expect("lock");
        lock.try_lock().expect("external writer");
        assert!(save_world(&world, &file.0).is_err());
        drop(lock);
        assert_eq!(fs::read(&file.0).expect("first"), first);
        world.set_clock_minute_of_day(167);
        save_world(&world, &file.0).expect("second save");
        let backup = file.0.with_added_extension("previous");
        assert_eq!(fs::read(&backup).expect("previous"), first);
        assert_eq!(load_world(&backup).expect("recover").seed(), 71);
        let second = fs::read(&file.0).expect("second");
        assert_ne!(first, second);
        fs::write(&backup, b"unrelated").expect("unrelated content");
        world.set_clock_minute_of_day(777);
        assert!(save_world(&world, &file.0).is_err());
        assert_eq!(fs::read(&file.0).expect("preserved"), second);
        assert_eq!(fs::read(&backup).expect("preserved"), b"unrelated");
    }

    #[test]
    fn short_and_wrong_format_binary_files_are_rejected() {
        let file = TestSlot::create();
        let world = Sandbox::new(23);
        let bytes = world.to_binary_serial().expect("binary");
        assert_eq!(world.to_binary().expect("parallel"), bytes);
        for len in [0, 7, 79, bytes.len() - 1] {
            fs::write(&file.0, &bytes[..len]).expect("short fixture");
            assert!(load_world(&file.0).is_err());
            assert!(save_world(&world, &file.0).is_err());
        }
        fs::write(&file.0, world.to_json().expect("json")).expect("wrong format");
        assert!(load_world(&file.0).is_err());
    }
}
