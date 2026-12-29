//! Resolve the generator settings before placing a visitor. Keep the large
//! owned world in the selected placement call. Reserving a world in every
//! arm of StartSite can exhaust a Windows main stack in unoptimized builds.

pub(super) mod woodland;

use sandbox_world::Sandbox;
use worldgen::regional::{
    PCG_V2_REGION_GENERATOR_VERSION, PCG_V3_REGION_GENERATOR_VERSION,
    REAL_SCALE_BUILDINGS_REGION_GENERATOR_VERSION, REGION_GENERATOR_VERSION, RegionalWorld,
    WorldFeatures,
};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum VisitMap {
    Ordinary,
    Venues,
    NtsMicro,
    ThirdPlaces,
    Modular,
    Megaprojects,
    RealScale,
    Geology,
}

#[derive(Clone, Copy, Default, Eq, PartialEq)]
struct Layers {
    world_version: Option<u32>,
    pcg_v2: bool,
    venues_v2: bool,
    non_grid_towns: bool,
    megaprojects: bool,
    nts_micro: bool,
    urban_planning: bool,
    modular_variants: bool,
    macro_atlas_v2: bool,
    geology_v3: bool,
}

impl Layers {
    // Explicit switches only add to the generator defaults. Visits to the
    // real-scale fixtures always use that historical generator unmodified unless
    // the caller explicitly pinned `--world-version`.
    fn resolve(mut self, map: VisitMap) -> (u32, Option<WorldFeatures>) {
        if let Some(explicit_version) = self.world_version {
            match map {
                VisitMap::Ordinary | VisitMap::RealScale => {}
                VisitMap::Venues => self.venues_v2 = true,
                VisitMap::NtsMicro => self.nts_micro = true,
                VisitMap::ThirdPlaces => self.urban_planning = true,
                VisitMap::Modular => self.modular_variants = true,
                VisitMap::Megaprojects => self.megaprojects = true,
                VisitMap::Geology => {
                    self.pcg_v2 = true;
                    self.geology_v3 = true;
                }
            }
            let base = WorldFeatures::for_version(explicit_version);
            let mut f = base;
            f.venues_v2 |= self.venues_v2;
            f.non_grid_towns |= self.non_grid_towns;
            f.megaprojects |= self.megaprojects;
            f.nts_micro |= self.nts_micro;
            f.urban_planning_v1 |= self.urban_planning;
            f.modular_variants_v1 |= self.modular_variants;
            f.macro_atlas_v2 |= self.macro_atlas_v2;
            f.geology_v3 |= self.geology_v3;
            f.pcg_v2 |= self.pcg_v2 || self.macro_atlas_v2 || self.geology_v3;
            return (explicit_version, (f != base).then_some(f));
        }
        match map {
            VisitMap::Ordinary => {}
            VisitMap::RealScale => return (REAL_SCALE_BUILDINGS_REGION_GENERATOR_VERSION, None),
            VisitMap::Venues => self.venues_v2 = true,
            VisitMap::NtsMicro => self.nts_micro = true,
            VisitMap::ThirdPlaces => self.urban_planning = true,
            VisitMap::Modular => self.modular_variants = true,
            VisitMap::Megaprojects => self.megaprojects = true,
            VisitMap::Geology => {
                self.pcg_v2 = true;
                self.geology_v3 = true;
            }
        }
        if self == Self::default() {
            return (REGION_GENERATOR_VERSION, None);
        }
        let version = if self.pcg_v2 && self.non_grid_towns {
            PCG_V3_REGION_GENERATOR_VERSION
        } else if self.pcg_v2 || self.geology_v3 {
            PCG_V2_REGION_GENERATOR_VERSION
        } else {
            REGION_GENERATOR_VERSION
        };
        let mut f = WorldFeatures::for_version(version);
        f.venues_v2 |= self.venues_v2;
        f.non_grid_towns |= self.non_grid_towns;
        f.megaprojects |= self.megaprojects;
        f.nts_micro |= self.nts_micro;
        f.urban_planning_v1 |= self.urban_planning;
        f.modular_variants_v1 |= self.modular_variants;
        f.macro_atlas_v2 |= self.macro_atlas_v2;
        f.geology_v3 |= self.geology_v3;
        f.pcg_v2 |= self.macro_atlas_v2 || self.geology_v3;
        (version, Some(f))
    }
}

#[derive(Clone, Copy)]
pub(super) struct VisitRegion {
    seed: u64,
    layers: Layers,
}

impl VisitRegion {
    pub(super) fn new(seed: u64, pcg_v2: bool, venues_v2: bool, non_grid_towns: bool) -> Self {
        Self {
            seed,
            layers: Layers {
                pcg_v2,
                venues_v2,
                non_grid_towns,
                ..Default::default()
            },
        }
    }

    pub(super) fn from_options(options: &super::Options) -> Self {
        let world_version = options
            .world_version
            .or_else(|| options.classic_atlas.then_some(REGION_GENERATOR_VERSION));
        Self {
            seed: options.seed,
            layers: Layers {
                world_version,
                pcg_v2: options.pcg_v2,
                venues_v2: options.venues_v2,
                non_grid_towns: options.non_grid_towns,
                megaprojects: options.megaprojects,
                nts_micro: options.nts_micro,
                urban_planning: options.urban_planning,
                modular_variants: options.modular_variants,
                macro_atlas_v2: options.macro_atlas_v2,
                geology_v3: options.geology_v3,
            },
        }
    }

    #[inline]
    pub(super) fn seed(self) -> u64 {
        self.seed
    }

    /// Add required modern layers (`pcg_v2`, `non_grid_towns`) for presets that depend on them
    /// unless the caller explicitly pinned an older `--world-version` or `--classic-atlas`.
    pub(super) fn with_required_layers(mut self, pcg_v2: bool, non_grid_towns: bool) -> Self {
        if self.layers.world_version.is_none() {
            self.layers.pcg_v2 |= pcg_v2;
            self.layers.non_grid_towns |= non_grid_towns;
        }
        self
    }

    #[cfg(test)]
    pub(super) fn resolve_version(self, map: VisitMap) -> u32 {
        self.layers.resolve(map).0
    }

    pub(super) fn load(self, map: VisitMap) -> Option<RegionalWorld> {
        let (version, features) = self.layers.resolve(map);
        // Cargo integration tests run from crates/bevy_client. Follow the
        // workspace cache only when the workspace has opted in to one.
        let cache = if std::path::Path::new("../../Cargo.toml").is_file()
            && std::path::Path::new("../../local").is_dir()
        {
            "../../local/cache"
        } else {
            "local/cache"
        };
        RegionalWorld::load_or_build_cached_with_features(
            self.seed,
            version,
            features.unwrap_or_else(|| WorldFeatures::for_version(version)),
            cache,
        )
    }

    pub(super) fn enter(
        self,
        map: VisitMap,
        place: impl FnOnce(RegionalWorld) -> Option<Sandbox>,
    ) -> Option<Sandbox> {
        place(self.load(map)?)
    }

    pub(super) fn expedition(options: &super::Options) -> Option<Sandbox> {
        let trip = Self::from_options(options);
        trip.enter(VisitMap::Ordinary, |region| {
            let start = if options.non_grid_towns {
                region.non_grid_start_point()
            } else {
                region.spawn()
            };
            Sandbox::from_region_at(region, start)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_and_historical_visits_keep_their_cache_versions() {
        assert_eq!(
            Layers::default().resolve(VisitMap::Ordinary),
            (REGION_GENERATOR_VERSION, None)
        );
        let layers = VisitRegion::new(42, true, true, true).layers;
        assert_eq!(
            layers.resolve(VisitMap::RealScale),
            (REAL_SCALE_BUILDINGS_REGION_GENERATOR_VERSION, None)
        );
        let (v, features) = layers.resolve(VisitMap::Ordinary);
        assert_eq!(v, PCG_V3_REGION_GENERATOR_VERSION);
        let f = features.unwrap();
        assert!(f.non_grid_towns && f.venues_v2);
    }

    #[test]
    fn destinations_add_only_the_requested_layer_to_the_existing_defaults() {
        for map in [
            VisitMap::Venues,
            VisitMap::NtsMicro,
            VisitMap::ThirdPlaces,
            VisitMap::Modular,
            VisitMap::Megaprojects,
            VisitMap::Geology,
        ] {
            let layers = VisitRegion::new(42, false, false, true).layers;
            let (v, actual) = layers.resolve(map);
            assert_eq!(
                v,
                if map == VisitMap::Geology {
                    PCG_V3_REGION_GENERATOR_VERSION
                } else {
                    REGION_GENERATOR_VERSION
                }
            );
            let mut f = WorldFeatures::for_version(v);
            f.non_grid_towns = true;
            match map {
                VisitMap::Venues => f.venues_v2 = true,
                VisitMap::NtsMicro => f.nts_micro = true,
                VisitMap::ThirdPlaces => f.urban_planning_v1 = true,
                VisitMap::Modular => f.modular_variants_v1 = true,
                VisitMap::Megaprojects => f.megaprojects = true,
                VisitMap::Geology => {
                    f.pcg_v2 = true;
                    f.geology_v3 = true;
                }
                _ => unreachable!(),
            }
            assert_eq!(actual, Some(f));
        }
    }

    #[test]
    fn explicit_geology_and_a_geology_visit_keep_distinct_generation_rules() {
        let layers = Layers {
            non_grid_towns: true,
            geology_v3: true,
            ..Default::default()
        };
        let (v, features) = layers.resolve(VisitMap::Ordinary);
        assert_eq!(v, PCG_V2_REGION_GENERATOR_VERSION);
        assert!(features.unwrap().pcg_v2);
        assert_eq!(
            layers.resolve(VisitMap::Geology).0,
            PCG_V3_REGION_GENERATOR_VERSION
        );
    }

    #[test]
    fn cli_visit_presets_promote_to_v400_by_default_and_honor_explicit_world_version() {
        let parse = |args: &str| {
            crate::Options::parse_args(args.split_whitespace().map(String::from)).unwrap()
        };
        for (cli, map) in [
            ("--visit wet-puddles", VisitMap::ThirdPlaces),
            ("--visit civic-group-circle", VisitMap::ThirdPlaces),
            ("--visit civic-plaza", VisitMap::ThirdPlaces),
            ("--visit cable-bridge", VisitMap::Megaprojects),
            ("--visit car-cutaway", VisitMap::Ordinary),
            ("--visit woodland-edge", VisitMap::Ordinary),
            ("--visit winter-snow", VisitMap::Ordinary),
        ] {
            let opts = parse(cli);
            let trip = VisitRegion::from_options(&opts);
            assert_eq!(
                trip.resolve_version(map),
                PCG_V3_REGION_GENERATOR_VERSION,
                "`{cli}` must promote to modern v400 instead of falling back to v215"
            );
        }

        for (cli, expected) in [
            ("--visit grid-breakfast-1", PCG_V2_REGION_GENERATOR_VERSION),
            ("--visit grid-bath-1", PCG_V2_REGION_GENERATOR_VERSION),
            (
                "--visit grid-breakfast --world-version 400",
                PCG_V3_REGION_GENERATOR_VERSION,
            ),
            (
                "--visit grid-breakfast --classic-atlas",
                REGION_GENERATOR_VERSION,
            ),
        ] {
            let trip = VisitRegion::from_options(&parse(cli));
            assert_eq!(trip.resolve_version(VisitMap::Ordinary), expected, "{cli}");
        }

        // Explicit `--world-version` and `--classic-atlas` are strictly honored without overriding.
        let v215 = parse("--visit wet-puddles --world-version 215");
        assert_eq!(
            VisitRegion::from_options(&v215).resolve_version(VisitMap::ThirdPlaces),
            REGION_GENERATOR_VERSION
        );
        let classic = parse("--visit wet-puddles --classic-atlas");
        assert_eq!(
            VisitRegion::from_options(&classic).resolve_version(VisitMap::ThirdPlaces),
            REGION_GENERATOR_VERSION
        );
        let v300 = parse("--visit cable-bridge --world-version 300");
        assert_eq!(
            VisitRegion::from_options(&v300).resolve_version(VisitMap::Megaprojects),
            PCG_V2_REGION_GENERATOR_VERSION
        );
    }
}
