//! Local cache stamps. Never feed these hashes into gameplay or saves.
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io,
    path::PathBuf,
};

/// The atlas supplies terrain, water and settlement anchors to regional
/// planning. Only exclude known consumers. Unknown and shared inputs
/// (including all authored data) conservatively affect both snapshots.
fn atlas_input(name: &str) -> bool {
    let Some(source) = name.strip_prefix("src/") else {
        return true;
    };
    let root = source.split('/').next().unwrap_or_default();
    !matches!(
        root.strip_suffix(".rs").unwrap_or(root),
        "regional"
            | "district"
            | "furnishing"
            | "storeys"
            | "hotel"
            | "hall_hotel"
            | "motel"
            | "studio"
            | "ecology"
            | "settlement"
    )
}

#[derive(Default)]
struct Revisions {
    atlas: DefaultHasher,
    region: DefaultHasher,
}

impl Revisions {
    fn add(&mut self, name: &str, contents: &str) {
        // These are reserved paths for test modules and binary entry points.
        // Inline tests stay in the stamp. Do not try to parse Rust with regex.
        if name.starts_with("src/")
            && name.ends_with(".rs")
            && (name.ends_with("/tests.rs")
                || name.contains("/tests/")
                || name.starts_with("src/bin/"))
        {
            return;
        }
        let text = contents.replace("\r\n", "\n");
        let record = (name, text);
        record.hash(&mut self.region);
        if atlas_input(name) {
            record.hash(&mut self.atlas);
        }
    }

    fn finish(self) -> (u64, u64) {
        (self.atlas.finish(), self.region.finish())
    }
}

pub fn revisions(paths: &mut [PathBuf]) -> io::Result<(u64, u64)> {
    paths.sort();
    let mut stamps = Revisions::default();
    for path in paths {
        let name = path.to_string_lossy().replace('\\', "/");
        stamps.add(&name, &fs::read_to_string(path)?);
    }
    Ok(stamps.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_layers_follow_their_generation_inputs() {
        let changed = |name, contents| {
            let mut s = Revisions::default();
            s.add(name, contents);
            s.finish()
        };
        let base = Revisions::default().finish();
        for path in [
            "src/regional/tests.rs",
            "src/region/tests/climate.rs",
            "src/bin/audit.rs",
        ] {
            assert_eq!(changed(path, "probe"), base, "{path}");
        }
        for path in ["src/regional.rs", "src/furnishing/bed.rs", "src/storeys.rs"] {
            let (atlas, region) = changed(path, "edited plan");
            assert_eq!(atlas, base.0, "{path}");
            assert_ne!(region, base.1, "{path}");
        }
        for path in [
            "src/lib.rs",
            "src/region/hydrology.rs",
            "src/new.rs",
            "../../assets/worldgen/tests/items.ron",
        ] {
            let (atlas, region) = changed(path, "terrain");
            assert_ne!(atlas, base.0, "{path}");
            assert_ne!(region, base.1, "{path}");
        }
        assert_eq!(
            changed("src/region.rs", "a\r\nb"),
            changed("src/region.rs", "a\nb")
        );
        assert_ne!(changed("src/region.rs", "a"), changed("src/geom.rs", "a"));
        assert_ne!(changed("src/region.rs", "a"), changed("src/region.rs", "b"));
    }

    #[test]
    fn a_directory_walk_may_return_inputs_in_any_order() {
        let mut paths = [PathBuf::from("src/region.rs"), PathBuf::from("src/lib.rs")];
        let original = revisions(&mut paths).unwrap();
        paths.reverse();
        assert_eq!(revisions(&mut paths).unwrap(), original);
    }
}
