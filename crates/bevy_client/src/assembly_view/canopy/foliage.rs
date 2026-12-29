//! Seasonal pigments are shared by every model and cutaway of the same tree.
//! Keep material handles stable when the season changes under a loaded chunk.
use super::{
    CanopyDitherCache, CanopyDitherMaterial, Expedition, TreeAssets, TreeSurface, build_fade_steps,
};
use bevy::prelude::*;
use sandbox_world::Season;

#[derive(Clone, Copy)]
pub(super) enum LeafKind {
    Oak,
    Birch,
    Maple,
}

impl LeafKind {
    pub(super) fn tint(self, season: Season) -> Color {
        // The birch spray transmits considerably more light than oak.
        // These are linear multipliers on the leaf scans. Maple shares oak UVs.
        let [r, g, b] = match (self, season) {
            (Self::Oak, Season::Spring) => [0.43, 0.69, 0.72],
            (Self::Oak, Season::Summer) => [0.33, 0.54, 0.73],
            (Self::Oak, Season::Autumn) => [0.64, 0.45, 0.51],
            (Self::Oak, Season::Winter) => [0.39, 0.34, 0.79],
            (Self::Birch, Season::Spring) => [0.38, 0.43, 0.44],
            (Self::Birch, Season::Summer) => [0.27, 0.33, 0.48],
            (Self::Birch, Season::Autumn) => [0.90, 0.37, 0.32],
            (Self::Birch, Season::Winter) => [0.34, 0.19, 0.54],
            (Self::Maple, Season::Spring) => [0.55, 0.56, 0.57],
            (Self::Maple, Season::Summer) => [0.38, 0.59, 0.52],
            (Self::Maple, Season::Autumn) => [0.96, 0.32, 0.26],
            (Self::Maple, Season::Winter) => [0.46, 0.34, 0.71],
        };
        Color::linear_rgb(r, g, b)
    }
}

#[derive(Clone)]
pub(super) struct Leaves {
    pub surface: TreeSurface,
    pub fade: [Handle<StandardMaterial>; 3],
}

impl Leaves {
    pub(super) fn new(materials: &mut Assets<StandardMaterial>, surface: TreeSurface) -> Self {
        let fade = build_fade_steps(materials, &surface.foliage);
        Self { surface, fade }
    }

    pub(super) fn maple(materials: &mut Assets<StandardMaterial>, oak: &TreeSurface) -> Self {
        let mut maple = materials.get(&oak.foliage).expect("oak foliage").clone();
        maple.base_color = LeafKind::Maple.tint(Season::Summer);
        let foliage = materials.add(maple);
        Self::new(
            materials,
            TreeSurface {
                bark: oak.bark.clone(),
                foliage,
            },
        )
    }

    fn apply(
        &self,
        change: impl Fn(&mut StandardMaterial),
        materials: &mut Assets<StandardMaterial>,
        cache: &CanopyDitherCache,
        dither: &mut Assets<CanopyDitherMaterial>,
    ) {
        let solid = &self.surface.foliage;
        for handle in std::iter::once(solid).chain(&self.fade) {
            if let Some(mut m) = materials.get_mut(handle) {
                change(&mut m);
            }
        }
        // Already bound screen-door materials survive a season change.
        // Later cutaways clone the newly tinted solid automatically.
        if let Some(set) = cache.sets.get(&solid.id()) {
            for handle in set {
                if let Some(mut m) = dither.get_mut(handle) {
                    change(&mut m.base);
                }
            }
        }
    }
}

/// Keep both sprays once used. Summer launches do not request snow assets.
#[derive(Default)]
pub(super) struct SeasonalState {
    last: Option<(Season, bool)>,
    sprays: [Option<StandardMaterial>; 2],
}

fn use_spray(target: &mut StandardMaterial, spray: &StandardMaterial) {
    // Keep the opacity cutoff, depth bias and tint of each cutaway.
    target
        .base_color_texture
        .clone_from(&spray.base_color_texture);
    target
        .normal_map_texture
        .clone_from(&spray.normal_map_texture);
    target
        .occlusion_texture
        .clone_from(&spray.occlusion_texture);
    target
        .metallic_roughness_texture
        .clone_from(&spray.metallic_roughness_texture);
    target.reflectance = spray.reflectance;
    target.diffuse_transmission = spray.diffuse_transmission;
}

pub(super) fn sync(
    expedition: Res<Expedition>,
    trees: Res<TreeAssets>,
    server: Res<AssetServer>,
    mut state: Local<SeasonalState>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    cache: Res<CanopyDitherCache>,
    mut dither: ResMut<Assets<CanopyDitherMaterial>>,
) {
    let season = expedition.world.season();
    let (_, snow) = super::super::non_grid::surface_weather(&expedition.world);
    let snowy = snow.active;
    let previous = state.last.replace((season, snowy));
    if trees.is_changed() || previous.is_none_or(|(old, _)| old != season) {
        let [oak, birch] = &trees.grounded.leaves;
        for (leaves, kind) in [
            (oak, LeafKind::Oak),
            (birch, LeafKind::Birch),
            (&trees.maple, LeafKind::Maple),
        ] {
            let tint = kind.tint(season);
            leaves.apply(|m| m.base_color = tint, &mut materials, &cache, &mut dither);
        }
    }
    if trees.is_changed() || previous.is_none_or(|(_, old)| old != snowy) {
        let spray = state.sprays[usize::from(snowy)]
            .get_or_insert_with(|| super::needle_material(&server, snowy));
        trees
            .needles
            .apply(|m| use_spray(m, spray), &mut materials, &cache, &mut dither);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snow_and_thaw_reuse_the_crown_and_all_cutaways() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>();
        let server = app.world().resource::<AssetServer>();
        let mut materials = Assets::default();
        let mut dither = Assets::default();
        let mut cache = CanopyDitherCache::default();
        let dry = super::super::needle_material(server, false);
        let snow = super::super::needle_material(server, true);
        let bark = super::super::bark_material(server, "oak", 0.88);
        let texture = |image: &Option<Handle<Image>>| {
            let name = image
                .as_ref()
                .expect("texture")
                .path()
                .expect("path")
                .path();
            assert!(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../assets")
                    .join(name)
                    .is_file()
            );
        };
        texture(&bark.base_color_texture);
        texture(&bark.normal_map_texture);
        let foliage = materials.add(dry.clone());
        let solid = foliage.id();
        let leaves = Leaves::new(
            &mut materials,
            TreeSurface {
                bark: Handle::default(),
                foliage,
            },
        );
        let steps =
            super::super::get_or_build_dither_set(&mut cache, solid, &materials, &mut dither)
                .expect("cutaway materials")
                .clone();
        assert_ne!(dry.base_color_texture, snow.base_color_texture);
        for spray in [&snow, &dry] {
            texture(&spray.base_color_texture);
            texture(&spray.normal_map_texture);
            texture(&spray.occlusion_texture);
            leaves.apply(|m| use_spray(m, spray), &mut materials, &cache, &mut dither);
            let check = |m: &StandardMaterial, cutoff| {
                assert_eq!(m.base_color_texture, spray.base_color_texture);
                assert_eq!(m.normal_map_texture, spray.normal_map_texture);
                assert_eq!(m.metallic_roughness_texture, spray.occlusion_texture);
                assert_eq!(m.occlusion_texture, spray.occlusion_texture);
                assert_eq!(m.alpha_mode, AlphaMode::Mask(cutoff));
            };
            check(materials.get(solid).expect("crown"), 0.42);
            for h in &steps {
                check(&dither.get(h).expect("screen door").base, 0.42);
            }
            for (h, cutoff) in leaves.fade.iter().zip([0.86, 0.72, 0.56]) {
                check(materials.get(h).expect("cutout"), cutoff);
            }
        }
        assert_eq!((materials.len(), dither.len()), (4, 3));
    }

    #[test]
    fn cutaways_retain_coverage_and_track_the_live_solid_through_all_seasons() {
        let mut materials = Assets::<StandardMaterial>::default();
        let mut dither = Assets::<CanopyDitherMaterial>::default();
        let mut cache = CanopyDitherCache::default();
        for kind in [LeafKind::Oak, LeafKind::Birch, LeafKind::Maple] {
            let foliage = materials.add(StandardMaterial {
                alpha_mode: AlphaMode::Mask(0.36),
                ..default()
            });
            let solid = foliage.id();
            let leaves = Leaves::new(
                &mut materials,
                TreeSurface {
                    bark: Handle::default(),
                    foliage,
                },
            );
            for season in [
                Season::Summer,
                Season::Autumn,
                Season::Winter,
                Season::Spring,
                Season::Summer,
            ] {
                let tint = kind.tint(season);
                leaves.apply(|m| m.base_color = tint, &mut materials, &cache, &mut dither);
                assert_eq!(materials.get(solid).unwrap().base_color, tint);
                let steps = super::super::get_or_build_dither_set(
                    &mut cache,
                    solid,
                    &materials,
                    &mut dither,
                )
                .unwrap();
                for h in steps {
                    let base = &dither.get(h).unwrap().base;
                    assert_eq!(base.base_color, tint);
                    assert_eq!(base.alpha_mode, AlphaMode::Mask(0.36));
                }
                for (h, cutoff) in leaves.fade.iter().zip([0.86, 0.72, 0.56]) {
                    let m = materials.get(h).unwrap();
                    assert_eq!(m.base_color, tint);
                    assert_eq!(m.alpha_mode, AlphaMode::Mask(cutoff));
                }
            }
        }
        assert_eq!(cache.sets.len(), 3);
        assert_eq!(dither.len(), 3 * cache.sets.len());
    }
}
