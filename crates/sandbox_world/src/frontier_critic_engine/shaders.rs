//! Read live shader sources only when an audit is requested. A change to
//! a material must not invalidate the simulation library or its dependents.
use super::{collect_files_recursive, read_scan_text, strip_wgsl_comments};
use std::{collections::BTreeMap, path::Path};

pub(super) const PROCEDURAL: [&str; 5] = [
    "facade_weathering.wesl",
    "patchy_wetness.wesl",
    "facade_glass.wesl",
    "natural_soil.wesl",
    "water.wesl",
];

// Keep the earlier checks for deleted entry points while also scanning
// every new shader and shared module.
const OTHER_REQUIRED: [&str; 8] = [
    "cinema_sight.wesl",
    "clinical_exterior.wesl",
    "crowd_vat.wesl",
    "gpu_indirect_facade_vs2.wesl",
    "interior_visibility.wesl",
    "mill_gallery_sight.wesl",
    "parallax_city_facade.wesl",
    "parallax_interior_vs1.wgsl",
];

pub(super) struct Sources {
    pub complete: bool,
    pub files: BTreeMap<String, String>,
}

impl Sources {
    pub fn read(root: &Path) -> Self {
        let dir = root.join("assets/shaders");
        let mut paths = Vec::new();
        let mut complete = collect_files_recursive(&dir, &mut paths);
        let mut files = BTreeMap::new();
        for path in paths {
            if matches!(
                path.extension().and_then(|s| s.to_str()),
                Some("wesl" | "wgsl")
            ) {
                let name = path.strip_prefix(&dir).ok().and_then(Path::to_str);
                if let (Some(name), Some(raw)) = (name, read_scan_text(&path))
                    && !raw.trim().is_empty()
                {
                    files.insert(name.replace('\\', "/"), raw);
                } else {
                    complete = false;
                }
            }
        }
        Self { complete, files }
    }
}

pub(super) struct Grain {
    pub complete: bool,
    pub audited: usize,
    pub pcg_users: usize,
    pub hazards: Vec<String>,
}

impl Grain {
    pub fn workspace() -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        Self::inspect(Sources::read(&root))
    }

    fn inspect(mut sources: Sources) -> Self {
        for text in sources.files.values_mut() {
            *text = strip_wgsl_comments(text);
            text.retain(|c| !c.is_whitespace());
        }
        let files = &sources.files;
        let mut required = PROCEDURAL.iter().chain(&OTHER_REQUIRED);
        Self {
            complete: sources.complete && required.all(|&key| files.contains_key(key)),
            audited: files.len(),
            pcg_users: PROCEDURAL
                .iter()
                .filter(|&&key| files.get(key).is_some_and(|src| uses_pcg(src, files)))
                .count(),
            hazards: files
                .iter()
                .filter(|(_, src)| src.contains("fract(sin("))
                .map(|(file, _)| file.clone())
                .collect(),
        }
    }
}

// This checks calls and direct imports. The client shader tests compile
// the complete WESL graph for the forward and motion-vector passes.
fn uses_pcg(src: &str, files: &BTreeMap<String, String>) -> bool {
    let function = "fnpcg_u32(";
    let defines = src.contains(function);
    if src.matches("pcg_u32(").count() <= usize::from(defines) {
        return false;
    }
    defines
        || src.split(';').any(|line| {
            let Some((module, symbols)) = line
                .strip_prefix("importpackage::shaders::")
                .and_then(|s| s.rsplit_once("::"))
            else {
                return false;
            };
            let file = format!("{}.wesl", module.replace("::", "/"));
            symbols
                .trim_matches(['{', '}'])
                .split(',')
                .any(|s| s == "pcg_u32")
                && files.get(&file).is_some_and(|s| s.contains(function))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_checks_calls_imports_and_new_sources() {
        let live = Grain::workspace();
        assert!(live.complete);
        assert_eq!(live.pcg_users, PROCEDURAL.len());
        assert!(live.hazards.is_empty(), "{:?}", live.hazards);

        let mut sources = Sources::read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
        sources
            .files
            .insert("new.wesl".into(), "let h = fract (sin (q));".into());
        sources.files.insert(PROCEDURAL[0].into(),
            "// fn pcg_u32(x:u32) -> u32 { return x; }\nimport package::shaders::missing::pcg_u32; fn f(){let v=pcg_u32(1u);}".into());
        sources.files.remove(OTHER_REQUIRED[1]);
        let broken = Grain::inspect(sources);
        assert!(!broken.complete);
        assert_eq!(broken.pcg_users, PROCEDURAL.len() - 1);
        assert_eq!(broken.hazards, ["new.wesl"]);
    }
}
