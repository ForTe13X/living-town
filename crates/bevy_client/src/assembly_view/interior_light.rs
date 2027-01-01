//! A cutaway removes roof pixels from the camera, but the roof still intercepts sunlight.
//! Local light sources follow the fitted floor and its open thresholds.
use super::*;
#[path = "interior_light/clinical_sight.rs"]
pub(super) mod clinical_sight;
#[path = "interior_light/envelope.rs"]
mod envelope;
pub(crate) use envelope::shop_window_axis;
pub(super) use envelope::solid_backing;
#[path = "interior_light/exterior.rs"]
mod exterior;
#[path = "interior_light/fittings.rs"]
mod fittings;
pub(super) mod landings;
mod occupancy;
#[cfg(test)]
pub(super) use occupancy::check_sleeping_room;
#[path = "interior_light/visibility.rs"]
mod visibility;
use visibility::{Mask, RoomShade};
/// Hard cap on pooled transient interaction `PointLight` entities (`#660` Track C).
pub const MAX_INTERACTION_LIGHTS: usize = 4;

/// Transient point-light impulse driven by per-SKU interactions (`ElectricalBulbGlow`,
/// `ClinicMedicineRelief`), smoothly fading and hiding in place with zero entity churn.
#[derive(Component, Clone, Copy, Debug)]
pub struct TransientInteractionLight {
    pub remaining_s: f32,
    pub total_s: f32,
    pub peak_intensity: f32,
    pub color: Color,
}

/// Bounded ring-recycled pool of `<= MAX_INTERACTION_LIGHTS` (`4`) transient interaction lights.
#[derive(Resource, Default, Debug)]
pub struct InteractionLightPool {
    entities: Vec<Entity>,
    cursor: usize,
}

impl InteractionLightPool {
    /// Number of pooled transient interaction light entities spawned (`<= MAX_INTERACTION_LIGHTS`).
    #[cfg(test)]
    pub(crate) fn pooled_count(&self) -> usize {
        self.entities.len()
    }

    /// Spawn or ring-recycle one transient interaction light at render-local `world_pos`.
    #[allow(clippy::too_many_arguments)]
    pub fn trigger<F: bevy::ecs::query::QueryFilter>(
        &mut self,
        commands: &mut Commands,
        lights: &mut Query<
            (
                &mut PointLight,
                &mut Transform,
                &mut Visibility,
                &mut TransientInteractionLight,
            ),
            F,
        >,
        world_pos: Vec3,
        color: Color,
        peak_intensity: f32,
        range: f32,
        duration_s: f32,
    ) {
        let dur = duration_s.clamp(0.15, 2.5);
        let intensity = peak_intensity.clamp(250.0, 24_000.0);
        let range = range.clamp(1.5, 8.0);
        let spec = TransientInteractionLight {
            remaining_s: dur,
            total_s: dur,
            peak_intensity: intensity,
            color,
        };
        if self.entities.len() < MAX_INTERACTION_LIGHTS {
            let ent = commands
                .spawn((
                    PointLight {
                        color,
                        intensity,
                        range,
                        radius: 0.14,
                        shadow_maps_enabled: false,
                        ..default()
                    },
                    Transform::from_translation(world_pos),
                    Visibility::Inherited,
                    spec,
                ))
                .id();
            self.entities.push(ent);
            return;
        }
        let slot = self.cursor % MAX_INTERACTION_LIGHTS;
        self.cursor = self.cursor.wrapping_add(1);
        let ent = self.entities[slot];
        if let Ok((mut pl, mut tf, mut vis, mut tr)) = lights.get_mut(ent) {
            pl.color = color;
            pl.intensity = intensity;
            pl.range = range;
            tf.translation = world_pos;
            *vis = Visibility::Inherited;
            *tr = spec;
        } else {
            commands.entity(ent).insert((
                PointLight {
                    color,
                    intensity,
                    range,
                    radius: 0.14,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_translation(world_pos),
                Visibility::Inherited,
                spec,
            ));
        }
    }
}

fn tick_interaction_lights(
    time: Res<Time>,
    mut lights: Query<
        (
            &mut PointLight,
            &mut Visibility,
            &mut TransientInteractionLight,
        ),
        Without<super::ambient_vfx::AmbientFlickerLight>,
    >,
) {
    let dt = time.delta_secs().clamp(0.0, 0.1);
    for (mut pl, mut vis, mut tr) in &mut lights {
        if tr.remaining_s <= 0.0 {
            if pl.intensity > 0.0 {
                pl.intensity = 0.0;
            }
            vis.set_if_neq(Visibility::Hidden);
            continue;
        }
        tr.remaining_s = (tr.remaining_s - dt).max(0.0);
        let frac = (tr.remaining_s / tr.total_s.max(0.05)).clamp(0.0, 1.0);
        // Smooth bell rise on first 18% then soft exponential-like tail so flashes never pop.
        let elapsed_frac = 1.0 - frac;
        let rise = (elapsed_frac / 0.18).clamp(0.0, 1.0);
        let env = rise * frac * frac.sqrt();
        pl.color = tr.color;
        pl.intensity = tr.peak_intensity * env;
        vis.set_if_neq(if tr.remaining_s > 0.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

pub(crate) fn install(app: &mut App) {
    super::storeys::install_mill_sight(app);
    super::fittings::illumination::install(app);
    app.init_resource::<InteractionLightPool>()
        .add_plugins((
            MaterialPlugin::<RoomShade>::default(),
            MaterialPlugin::<exterior::ExteriorShade>::default(),
        ))
        .add_systems(PostUpdate, tick_interaction_lights);
}

use bevy::camera::visibility::RenderLayers;
use std::collections::{BTreeSet, VecDeque};
use worldgen::{regional::CivicVenue, storeys::FloorEdgeKind};

// The normal camera sees layer zero. The sun also sees this
// shadow-caster layer, which keeps roofs out of the player's sightline.
const ENVELOPE_LAYER: usize = 12;
pub(super) fn caster_layer() -> RenderLayers {
    RenderLayers::layer(ENVELOPE_LAYER)
}
pub(crate) fn light_layers() -> RenderLayers {
    RenderLayers::from_layers(&[0, ENVELOPE_LAYER])
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Address {
    id: Point,
    seed: u64,
    version: u32,
    level: i8,
    origin: Point,
    archviz: bool,
}

struct Luminaire {
    point: Point,
    below: Option<StoreyPosition>,
    entity: Entity,
    rect_entity: Option<Entity>,
    rect_lumens: f32,
    gain: f32,
    lumens: f32,
    base_shadow: bool,
}

/// Marks active lighting root spawned for an occupied `v400` `NonGridBuilding` floor.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct NonGridInteriorLight(pub u64);

#[derive(Clone, Copy, PartialEq, Eq)]
struct NonGridLightAddress {
    building_id: u64,
    seed: u64,
    version: u32,
    level: i8,
    origin: Point,
    archviz: bool,
}

struct NonGridLuminaire {
    beds: Vec<StoreyPosition>,
    entity: Entity,
    rect_entity: Option<Entity>,
    lumens: f32,
    rect_lumens: f32,
}

#[derive(Default)]
pub(crate) struct NonGridLightState {
    address: Option<NonGridLightAddress>,
    root: Option<Entity>,
    lamps: Vec<NonGridLuminaire>,
    probe: Option<Entity>,
    power_on: bool,
    venue_open: bool,
    sleeping: bool,
}

#[derive(Default)]
pub(crate) struct Interior {
    restore_epoch: u64,
    address: Option<Address>,
    root: Option<Entity>,
    doors: Vec<(Point, Entity, bool)>,
    eye: Option<Point>,
    lamps: Vec<Luminaire>,
    mask: Option<Mask>,
    exterior: Option<exterior::Exterior>,
    grocery_sales: Option<BTreeSet<Point>>,
    probes: Vec<(i8, Entity)>,
    sleeping: bool,
    occupied_beds: Vec<Point>,
    lower_beds: Vec<Point>,
    venue_power_on: bool,
    venue_open: bool,
    non_grid: NonGridLightState,
}

/// Returns `true` for commercial, civic, and industrial `v400` non-grid building roles whose
/// overhead lamps dim outside staffed operating hours.
pub(crate) const fn non_grid_role_is_commercial_or_civic(
    role: worldgen::regional::NonGridBuildingRole,
) -> bool {
    use worldgen::regional::NonGridBuildingRole as R;
    !matches!(
        role,
        R::ResidentialHouse | R::ApartmentBlock | R::HotelLodging
    )
}

/// Compute live interior lamp intensity multiplier for a `v400` `NonGridBuilding` from district
/// utility power, staffed operating hours, and domestic sleep nightlight mode.
pub(crate) const fn non_grid_lamp_intensity_scale(
    role: worldgen::regional::NonGridBuildingRole,
    power_on: bool,
    venue_open: bool,
    sleeping: bool,
) -> f32 {
    if !power_on {
        return 0.0;
    }
    let domestic = !non_grid_role_is_commercial_or_civic(role);
    if sleeping && domestic {
        0.04
    } else if non_grid_role_is_commercial_or_civic(role) && !venue_open {
        0.18
    } else {
        1.0
    }
}

const INTERIOR_SHADOW_DEPTH_BIAS: f32 = 0.018;
const INTERIOR_SHADOW_NORMAL_BIAS: f32 = 0.08;
const INTERIOR_SHADOW_NEAR_Z: f32 = 0.10;

#[inline]
fn obb_contains_padded(obb: worldgen::OrientedBox, wx: f64, wz: f64, pad_m: f64) -> bool {
    let dx = wx - obb.center[0];
    let dz = wz - obb.center[1];
    let c = obb.angle_rad.cos();
    let s = obb.angle_rad.sin();
    let lx = dx * c + dz * s;
    let lz = -dx * s + dz * c;
    lx.abs() <= obb.half_extents[0] + pad_m && lz.abs() <= obb.half_extents[1] + pad_m
}

/// Sample a real outside tile of a generated patio. A point inside the
/// padded dining room would also pass if all patio handling were removed.
#[cfg(test)]
pub(super) fn tavern_with_patio(
    region: &worldgen::regional::RegionalWorld,
) -> (&worldgen::RotatedInteriorPlan, Point) {
    region
        .urban_ribbon_atlas()
        .interiors()
        .iter()
        .filter(|u| u.archetype == worldgen::RotatedInteriorArchetype::OakAndBrassTavern)
        .find_map(|tavern| {
            let patio = tavern.patio_obb?;
            let [x, y] = patio.center.map(|v| v.floor() as i32);
            let radius = patio.half_extents[0].hypot(patio.half_extents[1]).ceil() as i32;
            let point = (y - radius..=y + radius)
                .flat_map(|j| (x - radius..=x + radius).map(move |i| Point::new(i, j)))
                .filter(|p| {
                    let a = f64::from(p.x) + 0.5;
                    let b = f64::from(p.y) + 0.5;
                    obb_contains_padded(patio, a, b, 0.)
                        && !obb_contains_padded(tavern.frame.obb, a, b, 0.65)
                        && region.active_town_building_at(*p, None).is_none()
                })
                .min_by_key(|p| (p.x.abs_diff(x) + p.y.abs_diff(y), *p))?;
            Some((tavern, point))
        })
        .expect("tavern with a patio extending beyond the indoor mask")
}

/// Returns `true` when world horizontal coordinates `(wx, wz)` lie inside any enclosed `v400`
/// rotated interior (`OakAndBrassTavern` & peers), rural interior, or `NonGridBuilding` footprint.
pub(crate) fn is_world_xz_indoors(
    world: &sandbox_world::Sandbox,
    wx: f64,
    wz: f64,
    force_exterior: bool,
    pad_m: f64,
) -> bool {
    if force_exterior {
        return false;
    }
    let WorldSource::Region(region) = world.worldgen() else {
        return false;
    };
    let pt = Point::new(wx.floor() as i32, wz.floor() as i32);
    let pc = pt.chunk();
    for dz in -1..=1 {
        for dx in -1..=1 {
            let c = worldgen::ChunkCoord::new(pc.x + dx, pc.y + dz);
            for urb in region.urban_ribbon_atlas().interiors_in_chunk(c) {
                if obb_contains_padded(urb.frame.obb, wx, wz, pad_m) {
                    return true;
                }
            }
            let view = region.chunk_streaming_batch_view(c);
            for rural in view.rural_interiors {
                if obb_contains_padded(rural.frame.obb, wx, wz, pad_m) {
                    return true;
                }
            }
            if region.features().non_grid_towns {
                for b in region.non_grid_buildings_in_chunk(c) {
                    if b.use_kind != worldgen::regional::ParcelUse::PocketPark
                        && obb_contains_padded(b.obb, wx, wz, -0.15)
                    {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// Returns `true` whenever the player occupies ANY enclosed interior:
/// legacy grid `BuildingPlan`, `v400` `NonGridBuilding`, `RotatedInteriorPlan` (`OakAndBrassTavern`
/// & peers), or `OuterRuralInteriorPlan`.
pub(crate) fn is_viewer_indoors(world: &sandbox_world::Sandbox, force_exterior: bool) -> bool {
    if force_exterior {
        return false;
    }
    if world.is_indoors() {
        return true;
    }
    let p = world.player();
    is_world_xz_indoors(
        world,
        f64::from(p.x) + 0.5,
        f64::from(p.y) + 0.5,
        force_exterior,
        0.10,
    )
}

/// Returns `true` whenever EITHER the player OR the active ArchViz camera world position
/// occupies an enclosed interior (critical when a showcase/entry places the player on an exterior
/// apron while framing the ArchViz lens inside an enclosed room such as `OakAndBrassTavern`).
pub(crate) fn is_viewer_or_camera_indoors(
    world: &sandbox_world::Sandbox,
    cam_world_xz: Option<[f64; 2]>,
    force_exterior: bool,
) -> bool {
    if is_viewer_indoors(world, force_exterior) {
        return true;
    }
    if let Some([wx, wz]) = cam_world_xz {
        return is_world_xz_indoors(world, wx, wz, force_exterior, 0.10);
    }
    false
}

fn non_grid_role_lamp_spec(role: worldgen::regional::NonGridBuildingRole) -> (Color, f32, f32) {
    use worldgen::regional::NonGridBuildingRole as R;
    match role {
        R::ClinicApothecary => (Color::srgb(0.98, 0.99, 1.0), 56_000.0, 12.0),
        R::GroceryShop | R::CivicHall | R::WorkshopIndustrial | R::WarehouseDepot => {
            (Color::srgb(1.0, 0.92, 0.78), 55_000.0, 12.0)
        }
        R::DinerCafe | R::BarLounge | R::HotelLodging | R::CinemaEntertainment => {
            (Color::srgb(1.0, 0.72, 0.36), 56_000.0, 11.5)
        }
        R::ResidentialHouse | R::ApartmentBlock => (Color::srgb(1.0, 0.84, 0.58), 48_000.0, 10.5),
    }
}

/// Bound the change in perceived brightness, even when an occupied room
/// drops to a few percent of its daytime output. A paused simulation or a
/// render-only update has no time to spend on the transition.
#[derive(Clone, Copy)]
struct RoomDimmer {
    ratio: f32,
    powered: bool,
}

impl RoomDimmer {
    fn new(seconds: f32, powered: bool) -> Self {
        // Six stops per second takes a 2% nightlight to full in just under
        // a second, independently of frame rate and the fixture's wattage.
        Self {
            ratio: (6. * seconds).exp2(),
            powered,
        }
    }

    // An outage and a hidden source must cut immediately. Leave unchanged
    // lights untouched so Bevy can skip extracting them again.
    fn next(self, current: f32, target: f32) -> Option<f32> {
        if current == target {
            return None;
        }
        let next = if !self.powered || current <= 0. || target <= 0. {
            target
        } else if current < target {
            (current * self.ratio).min(target)
        } else {
            (current / self.ratio).max(target)
        };
        (next != current).then_some(next)
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn sync_non_grid_lights(
    commands: &mut Commands,
    expedition: &crate::Expedition,
    ng_state: &mut NonGridLightState,
    time: &Time,
    live: &mut Query<
        (&mut PointLight, Option<&GlobalTransform>, Option<&ChildOf>),
        Without<TransientInteractionLight>,
    >,
    live_rects: &mut Query<&mut bevy::light::RectLight>,
    live_probes: &mut Query<&mut bevy::light::EnvironmentMapLight>,
    images: &mut Assets<Image>,
    occupied_legacy: bool,
    tier: super::quality::QualityTier,
) {
    let world = &expedition.world;
    let ng_building = (!expedition.force_exterior && !occupied_legacy)
        .then(|| world.active_non_grid_building())
        .flatten();
    let archviz = expedition.is_archviz();
    let origin = expedition.render_origin;
    let (level, _) = expedition.town_floor_view();
    let address = ng_building.map(|b| NonGridLightAddress {
        building_id: b.id,
        seed: world.seed(),
        version: world.generation_version(),
        level,
        origin,
        archviz,
    });

    let compute_env = |b: worldgen::regional::NonGridBuilding| {
        let role = b.role().use_on_floor(level);
        let power_on = world.district_utilities_at(b.door_world).power_on;
        let minute = world.world_clock().minute_of_day % 1440;
        let venue_open = !non_grid_role_is_commercial_or_civic(role)
            || world.is_venue_open_and_staffed(b.door_world, minute);
        let sleeping = occupancy::viewer_asleep(world);
        let scale = non_grid_lamp_intensity_scale(role, power_on, venue_open, false);
        let night = non_grid_lamp_intensity_scale(role, power_on, venue_open, true);
        let domestic = !non_grid_role_is_commercial_or_civic(role);
        let target_probe = if !power_on {
            28.0
        } else if sleeping && domestic {
            42.0
        } else if !domestic && !venue_open {
            68.0
        } else if archviz {
            48.0
        } else {
            380.0
        };
        (power_on, venue_open, sleeping, scale, night, target_probe)
    };

    if ng_state.address != address {
        if let Some(root) = ng_state.root.take() {
            commands.entity(root).despawn();
        }
        *ng_state = NonGridLightState {
            address,
            ..default()
        };
        if let Some(b) = ng_building {
            let (power_on, venue_open, sleeping, scale, night, target_probe) = compute_env(b);
            let root = commands
                .spawn((
                    NonGridInteriorLight(b.id),
                    Transform::default(),
                    Visibility::Inherited,
                ))
                .id();
            ng_state.root = Some(root);
            ng_state.power_on = power_on;
            ng_state.venue_open = venue_open;
            ng_state.sleeping = sleeping;

            let floor_y = super::non_grid::non_grid_floor_y(world, &b, level);
            let storey_h = super::non_grid::non_grid_storey_height(&b);
            let lamp_y = floor_y + storey_h - 0.32;
            let cx = (b.obb.center[0] - f64::from(origin.x)) as f32;
            let cz = (b.obb.center[1] - f64::from(origin.y)) as f32;
            let center = Vec3::new(cx, 0.0, cz);
            let rot = Quat::from_rotation_y(-(b.obb.angle_rad as f32));
            let hw = (b.obb.half_extents[0] as f32).max(1.8);
            let hd = (b.obb.half_extents[1] as f32).max(1.8);
            let (lamp_color, base_lumens, max_range) =
                non_grid_role_lamp_spec(b.role().use_on_floor(level));
            let Some(floor) = world
                .active_non_grid_fixtures()
                .and_then(|fx| fx.floor(level))
            else {
                return;
            };
            let mut mounts = super::non_grid::interior::ceiling_mounts(floor);
            mounts.sort_by(|a, b| b.area_m2.total_cmp(&a.area_m2));
            let initial_vis = if scale > 0.0 {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            let shadow_budget = tier.max_shadowed_interior_lamps().min(3);
            for (slot_idx, mount) in mounts.into_iter().enumerate() {
                let beds = occupancy::town_beds(floor, mount.room, level);
                let scale = occupancy::town_scale(world, &beds, scale, night);
                let pos = center + rot * (mount.local + Vec3::Y * lamp_y);
                let coverage = (mount.area_m2 / 27.).clamp(0.23, 1.);
                let capped_lumens = (base_lumens * coverage).min(MAX_CEILING_LAMP_LUMENS);
                let lamp_range = (mount.area_m2.sqrt() * 1.35 + 1.8).min(max_range);
                let cast_shadow = slot_idx < shadow_budget && scale > 0.;
                let lamp_entity = commands
                    .spawn((
                        PointLight {
                            color: lamp_color,
                            intensity: capped_lumens * scale,
                            range: lamp_range,
                            radius: 0.16,
                            shadow_maps_enabled: cast_shadow,
                            contact_shadows_enabled: scale > 0.0,
                            soft_shadows_enabled: cast_shadow && tier.uses_pcss(),
                            shadow_depth_bias: INTERIOR_SHADOW_DEPTH_BIAS,
                            shadow_normal_bias: INTERIOR_SHADOW_NORMAL_BIAS,
                            shadow_map_near_z: INTERIOR_SHADOW_NEAR_Z,
                            ..default()
                        },
                        Transform::from_translation(pos),
                        initial_vis,
                        ChildOf(root),
                    ))
                    .id();
                let (rect_entity, rect_lumens) = if archviz {
                    // Subtle overhead ceiling bounce only so shadowed PointLight carves crisp
                    // chair, table, and wall shadows instead of being washed flat by RectLight.
                    let rl = capped_lumens * 0.12;
                    let rect = commands
                        .spawn((
                            bevy::light::RectLight {
                                color: lamp_color,
                                intensity: rl * scale,
                                range: lamp_range,
                                width: mount.width,
                                height: mount.depth,
                            },
                            Transform::IDENTITY.looking_at(Vec3::NEG_Y, rot * Vec3::Z),
                            ChildOf(lamp_entity),
                        ))
                        .id();
                    (Some(rect), rl)
                } else {
                    (None, 0.0)
                };
                ng_state.lamps.push(NonGridLuminaire {
                    beds,
                    entity: lamp_entity,
                    rect_entity,
                    lumens: capped_lumens,
                    rect_lumens,
                });
            }

            let probe_map = if archviz {
                // Cool-neutral indirect bounce contrasts against warm amber pendant pools.
                bevy::light::EnvironmentMapLight::hemispherical_gradient(
                    images,
                    Color::srgb(0.60, 0.69, 0.84),
                    Color::srgb(0.38, 0.41, 0.47),
                    Color::srgb(0.20, 0.18, 0.16),
                )
            } else {
                bevy::light::EnvironmentMapLight::hemispherical_gradient(
                    images,
                    Color::srgb(0.92, 0.89, 0.83),
                    Color::srgb(0.72, 0.68, 0.61),
                    Color::srgb(0.42, 0.38, 0.33),
                )
            };
            let probe_entity = commands
                .spawn((
                    bevy::light::LightProbe::default(),
                    bevy::camera::primitives::Aabb {
                        center: bevy::math::Vec3A::ZERO,
                        half_extents: bevy::math::Vec3A::splat(0.5),
                    },
                    bevy::light::ParallaxCorrection::Auto,
                    bevy::light::EnvironmentMapLight {
                        intensity: target_probe,
                        ..probe_map
                    },
                    Transform::from_xyz(cx, floor_y + storey_h * 0.5, cz)
                        .with_rotation(rot)
                        .with_scale(Vec3::new(
                            (hw * 2.0).max(4.0),
                            storey_h,
                            (hd * 2.0).max(4.0),
                        )),
                    ChildOf(root),
                ))
                .id();
            ng_state.probe = Some(probe_entity);
        }
        return;
    }

    let Some(b) = ng_building else {
        return;
    };
    let (power_on, venue_open, sleeping, scale, night, target_probe) = compute_env(b);
    let env_changed = ng_state.power_on != power_on
        || ng_state.venue_open != venue_open
        || ng_state.sleeping != sleeping;
    if env_changed {
        ng_state.power_on = power_on;
        ng_state.venue_open = venue_open;
        ng_state.sleeping = sleeping;
        let vis = if scale > 0.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        for lamp in &ng_state.lamps {
            commands.entity(lamp.entity).insert(vis);
        }
    }
    let fade = RoomDimmer::new(time.delta_secs(), power_on);
    for (rank, lamp) in ng_state.lamps.iter().enumerate() {
        let scale = occupancy::town_scale(world, &lamp.beds, scale, night);
        if let Ok((mut light, _, _)) = live.get_mut(lamp.entity) {
            if let Some(next) = fade.next(light.intensity, lamp.lumens * scale) {
                light.intensity = next;
            }
            let cast_shadow = scale > 0. && rank < tier.max_shadowed_interior_lamps().min(3);
            if light.shadow_maps_enabled != cast_shadow
                || light.contact_shadows_enabled != (scale > 0.)
            {
                light.shadow_maps_enabled = cast_shadow;
                light.contact_shadows_enabled = scale > 0.;
                light.soft_shadows_enabled = cast_shadow && tier.uses_pcss();
            }
        }
        if let Some(rect_entity) = lamp.rect_entity
            && let Ok(mut rect) = live_rects.get_mut(rect_entity)
            && let Some(next) = fade.next(rect.intensity, lamp.rect_lumens * scale)
        {
            rect.intensity = next;
        }
    }
    if let Some(probe_entity) = ng_state.probe
        && let Ok(mut probe) = live_probes.get_mut(probe_entity)
        && let Some(next) = fade.next(probe.intensity, target_probe)
    {
        probe.intensity = next;
    }
}

/// Returns `true` for commercial, civic, and industrial venues whose overhead lamps dim outside
/// staffed operating hours.
pub(crate) const fn is_commercial_or_civic_venue(kind: BuildingKind) -> bool {
    !matches!(
        kind,
        BuildingKind::House | BuildingKind::Apartment | BuildingKind::Hotel | BuildingKind::Motel
    )
}

/// Compute live interior lamp intensity multiplier from utility power, venue operating/staffed
/// state, and domestic sleep nightlight mode.
pub(crate) const fn venue_lamp_intensity_scale(
    kind: BuildingKind,
    power_on: bool,
    venue_open: bool,
    sleeping: bool,
) -> f32 {
    if !power_on {
        return 0.0;
    }
    let domestic_rest = matches!(
        kind,
        BuildingKind::House | BuildingKind::Apartment | BuildingKind::Hotel | BuildingKind::Motel
    );
    if sleeping && domestic_rest {
        0.02
    } else if is_commercial_or_civic_venue(kind) && !venue_open {
        0.14
    } else {
        1.0
    }
}

pub(crate) const MAX_CEILING_LAMP_LUMENS: f32 = 60_000.0;

impl Interior {
    fn add_lamp(
        &mut self,
        commands: &mut Commands,
        root: Entity,
        location: impl Into<landings::Location>,
        position: Vec3,
        lamp: PointLight,
        rect_strip: Option<(f32, f32)>,
    ) -> Entity {
        let base_shadow = lamp.shadow_maps_enabled;
        let capped_intensity = lamp.intensity.min(MAX_CEILING_LAMP_LUMENS);
        let entity = commands
            .spawn((
                PointLight {
                    intensity: 0.,
                    ..lamp
                },
                Transform::from_translation(position),
                ChildOf(root),
            ))
            .id();
        // A shadowed lamp sees the physical envelope even when the camera cuts it away.
        if base_shadow {
            commands.entity(entity).insert(light_layers());
        }
        let (rect_entity, rect_lumens) = if let Some((width, height)) = rect_strip {
            let lumens = capped_intensity * 0.42;
            let rect = commands
                .spawn((
                    bevy::light::RectLight {
                        color: lamp.color,
                        intensity: 0.,
                        range: lamp.range,
                        width,
                        height,
                    },
                    Transform::IDENTITY.looking_at(Vec3::NEG_Y, Vec3::Z),
                    ChildOf(entity),
                ))
                .id();
            (Some(rect), lumens)
        } else {
            (None, 0.)
        };
        let location = location.into();
        self.lamps.push(Luminaire {
            point: location.at,
            below: location.below,
            entity,
            rect_entity,
            rect_lumens,
            gain: 0.,
            lumens: capped_intensity,
            base_shadow,
        });
        entity
    }
}

fn neighbours(p: Point) -> [Point; 4] {
    [
        Point::new(p.x + 1, p.y),
        Point::new(p.x - 1, p.y),
        Point::new(p.x, p.y + 1),
        Point::new(p.x, p.y - 1),
    ]
}

fn components(f: &FloorPlan, exterior: impl Fn(Point) -> bool) -> Vec<(RoomKind, Vec<Point>)> {
    let mut rooms = vec![];
    let mut assigned = BTreeSet::new();
    for cell in &f.cells {
        let FloorCellKind::Room(kind) = cell.kind else {
            continue;
        };
        if exterior(cell.point) || assigned.contains(&cell.point) {
            continue;
        }
        let points = f.room_region(cell.point, |p| !exterior(p));
        assigned.extend(points.iter().copied());
        rooms.push((kind, points.into_iter().collect()));
    }
    rooms
}

pub(super) fn lit_cells(
    f: &FloorPlan,
    eye: Point,
    open: impl Fn(Point) -> bool,
) -> BTreeSet<Point> {
    lit_cells_through(f, eye, open, |_| false)
}

fn lit_cells_through(
    f: &FloorPlan,
    eye: Point,
    open: impl Fn(Point) -> bool,
    rail: impl Fn(Point) -> bool,
) -> BTreeSet<Point> {
    let mut seen = BTreeSet::from([eye]);
    let mut queue = VecDeque::from([eye]);
    while let Some(p) = queue.pop_front() {
        for q in neighbours(p) {
            if seen.contains(&q) {
                continue;
            }
            let clear = match f.cell(q) {
                Some(FloorCellKind::Room(_)) => true,
                Some(FloorCellKind::Door) => open(q) || rail(q),
                Some(FloorCellKind::Wall) => rail(q),
                _ => false,
            } && match f.edge_between(p, q).map(|e| e.kind) {
                Some(FloorEdgeKind::Wall) => false,
                Some(FloorEdgeKind::Door { anchor }) => open(anchor),
                _ => true,
            };
            if clear {
                seen.insert(q);
                queue.push_back(q);
            }
        }
    }
    seen
}

fn lamp_positions(points: &[Point], spacing: i32) -> Vec<Point> {
    let count = points.len() as i64;
    let cx = points.iter().map(|p| i64::from(p.x)).sum::<i64>() / count;
    let cy = points.iter().map(|p| i64::from(p.y)).sum::<i64>() / count;
    let mut candidates = points.to_vec();
    candidates.sort_unstable_by_key(|p| {
        (
            (i64::from(p.x) - cx).pow(2) + (i64::from(p.y) - cy).pow(2),
            *p,
        )
    });
    let mut lamps: Vec<Point> = vec![];
    for p in candidates {
        if lamps
            .iter()
            .all(|q| (q.x - p.x).pow(2) + (q.y - p.y).pow(2) >= spacing * spacing)
        {
            lamps.push(p);
        }
    }
    lamps
}

fn room_lamp(building: BuildingKind, kind: RoomKind, cinema: bool) -> (PointLight, bool) {
    let strip = matches!(
        kind,
        RoomKind::Workshop
            | RoomKind::Examination
            | RoomKind::Nursing
            | RoomKind::Reception
            | RoomKind::Retail
            | RoomKind::Service
    );
    let theatre = cinema && kind == RoomKind::Meeting;
    let ward = building == BuildingKind::Hospital && kind == RoomKind::Ward;
    let (color, intensity) = if theatre {
        (Color::srgb(0.90, 0.93, 1.), 175_000.)
    } else if ward {
        (Color::srgb(1., 0.90, 0.83), 390_000.)
    } else if strip {
        (Color::srgb(1., 0.85, 0.67), 105_000.)
    } else {
        (Color::srgb(1., 0.82, 0.63), 42_000.)
    };
    (
        PointLight {
            color,
            intensity,
            range: if theatre { 8.0 } else { 6.5 },
            radius: 0.15,
            shadow_maps_enabled: ward,
            ..default()
        },
        strip,
    )
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn update(
    mut commands: Commands,
    expedition: Res<crate::Expedition>,
    view: Res<ViewAssets>,
    (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
    mut state: Local<Interior>,
    mut rotated_focal_mask: Local<visibility::RotatedFocalMask>,
    time: Res<Time>,
    mut live: Query<
        (&mut PointLight, Option<&GlobalTransform>, Option<&ChildOf>),
        Without<TransientInteractionLight>,
    >,
    rot_archviz_pieces: Query<&Visibility, With<super::non_grid::RotatedInteriorArchVizPiece>>,
    (mut live_rects, mut live_probes): (
        Query<&mut bevy::light::RectLight>,
        Query<&mut bevy::light::EnvironmentMapLight>,
    ),
    (mut shades, mut exterior_shades): (
        ResMut<Assets<RoomShade>>,
        ResMut<Assets<exterior::ExteriorShade>>,
    ),
    mut images: ResMut<Assets<Image>>,
    server: Res<AssetServer>,
    cameras: Query<(Entity, Option<&Camera>, Option<&Transform>), With<Camera3d>>,
    quality: Option<Res<super::quality::QualityTier>>,
) {
    let world = &expedition.world;
    let origin = expedition.render_origin;
    let flight = stairwell::crossing(&expedition);
    let visible_level = flight.map_or_else(|| world.player_level(), |s| s.upper.level);
    let occupied = world
        .active_building_plan()
        .zip(world.active_interior().and_then(|p| p.floor(visible_level)));
    let rail = |point| {
        use worldgen::regional::LivestockTile::{Fence, Gate};
        matches!(world.worldgen(), WorldSource::Region(region)
            if region.livestock_farm_at(point).is_some_and(|(farm, role)|
                occupied.is_some_and(|(b, f)| farm.id == b.id && f.level == 0)
                    && matches!(role, Fence | Gate)))
    };
    let gallery = occupied.and_then(|(b, _)| {
        if b.kind != BuildingKind::Motel {
            return None;
        }
        let WorldSource::Region(region) = world.worldgen() else {
            return None;
        };
        let motel = region.motel_building_on(b.id, 0)?;
        Some((motel, motel.gallery()?))
    });
    let access = world.active_shop_access();
    let outdoors = |p, level| {
        access.is_some_and(|a| a.is_exterior_stair_cell(p, level))
            || gallery.is_some_and(|(m, g)| match level {
                0 => m.site.space_at(world.seed(), p).is_none(),
                1 => matches!(g.room_at(p), None | Some(RoomKind::Circulation)),
                _ => false,
            })
    };
    let archviz = expedition.is_archviz();
    let address = occupied.map(|(b, f)| Address {
        id: b.id,
        seed: world.seed(),
        version: world.generation_version(),
        origin,
        level: f.level,
        archviz,
    });
    let restored = state.restore_epoch != expedition.view_restore_epoch
        && world.generation_version() >= worldgen::regional::HOUSEPLANT_REGION_GENERATOR_VERSION;
    if state.address != address {
        let had_mask = state.mask.is_some();
        if let Some(e) = state.root.take() {
            commands.entity(e).despawn();
        }
        let preserved_non_grid = std::mem::take(&mut state.non_grid);
        *state = Interior {
            address,
            non_grid: preserved_non_grid,
            ..default()
        };
        if let Some((b, f)) = occupied {
            let is_open_venue = matches!(
                world.worldgen(),
                WorldSource::Region(r)
                    if r.building_r2_venue(b.id).is_some()
                        || r.building_civic_archetype(b.id)
                            == Some(worldgen::config::CivicArchetypeKind::Supermarket)
                        || r.nts_micro_at_building(b.id).is_some()
                        || r.third_place_at_building(b.id).is_some()
                        || r.modular_variant_at_building(b.id).is_some()
            );
            state.grocery_sales = if is_open_venue {
                Some(
                    f.cells
                        .iter()
                        .filter(|c| matches!(c.kind, FloorCellKind::Room(_) | FloorCellKind::Door))
                        .map(|c| c.point)
                        .collect(),
                )
            } else {
                super::grocery_section::public_sales(world, b, f)
            };
            let root = commands
                .spawn((Transform::default(), Visibility::Inherited))
                .id();
            state.root = Some(root);
            let base = FLOOR + super::cellar::parcel_pad_y(world, b.id);
            let elevation = |level| base + storey_elevation(b.kind, level);
            let clearance = |level| {
                (storey_elevation(b.kind, level + 1) - storey_elevation(b.kind, level))
                    .clamp(2.36, 3.85)
            };
            let y = elevation(f.level);
            let height = clearance(f.level);
            // Hall hotels have a saved distinction between a never-seen room and a
            // remembered room behind a shut door. Their own renderer grades that floor.
            let hall = b.kind == BuildingKind::Hotel
                && matches!(world.worldgen(),WorldSource::Region(r) if r.hall_hotel_building_on(b.id,0).is_some());
            if !hall && !archviz {
                let mask_height = if f.level == 0
                    && world
                        .civic_site_at(b.id)
                        .is_some_and(|site| site.id == b.id && site.recreation().is_some())
                {
                    height + super::civic::RECREATION_HIGH_BAY
                } else {
                    height
                };
                state.mask = Mask::spawn(
                    f,
                    origin,
                    y,
                    mask_height,
                    root,
                    &mut commands,
                    &mut meshes,
                    &mut images,
                    &mut shades,
                );
            }
            if !archviz && clinical_sight::applies(world.generation_version(), Some(b.kind)) {
                state.exterior = exterior::Exterior::spawn(
                    f,
                    world.generation_version(),
                    origin,
                    y,
                    root,
                    &mut commands,
                    &mut meshes,
                    &mut images,
                    &mut exterior_shades,
                );
            }
            let center = |p: Point| Vec3::new((p.x - origin.x) as f32, y, (p.y - origin.y) as f32);
            let exterior = |p| outdoors(p, f.level);
            let screens_at = |f: &FloorPlan| match world.worldgen() {
                WorldSource::Region(region) if b.kind == BuildingKind::Hospital => {
                    region.medical_exam_privacy_edges(b.id, f.level).collect()
                }
                WorldSource::Region(region) if b.kind == BuildingKind::Workshop => region
                    .works_tenant_at(b.id)
                    .filter(|site| site.tenant.door == b.id)
                    .and_then(|site| site.warehouse_layout())
                    .map(|fit| fit.partition.iter().copied().collect())
                    .unwrap_or_default(),
                _ => BTreeSet::new(),
            };
            let mut active_deck = None;
            let mut lower_deck = None;
            let screens = screens_at(f);
            if archviz {
                for deck in stairwell::decks(world, f, outdoors) {
                    if deck.floor.level == f.level {
                        active_deck = Some(deck);
                    }
                    if deck.below_view {
                        lower_deck = Some(deck);
                    }
                    let other_screens;
                    let screens = if deck.floor.level == f.level {
                        &screens
                    } else {
                        other_screens = screens_at(deck.floor);
                        &other_screens
                    };
                    let f = deck.floor;
                    let market_till = if f.level == 0 && b.kind == BuildingKind::Shop {
                        super::compound_grocery::fit(world, b)
                            .map(|fit| fit.checkout.point)
                            .or_else(|| {
                                (world.shop_goods_at(b.id)
                                    == worldgen::regional::ShopGoods::Groceries)
                                    .then_some(b.door)
                            })
                    } else {
                        None
                    };
                    let mut archviz_batch = envelope::build_archviz_shell(
                        b,
                        deck,
                        world.seed(),
                        clearance(f.level),
                        |p| center(p).with_y(elevation(f.level)),
                        (|p| outdoors(p, f.level), rail),
                        screens,
                        market_till,
                    );
                    let archviz_surfaces = archviz_batch.extract_surfaces();
                    archviz_surfaces.spawn(
                        &mut commands,
                        &mut meshes,
                        &view,
                        root,
                        origin,
                        |cmd, e, _| {
                            cmd.entity(e).insert(light_layers());
                        },
                    );
                    if let Some(e) = archviz_batch.spawn(&mut commands, &mut meshes, &view, root) {
                        commands.entity(e).insert(light_layers());
                    }
                }
            }
            let envelope = envelope::build(
                b,
                f,
                world.seed(),
                height,
                center,
                (exterior, rail),
                &screens,
            );
            let mut shadow_mesh = |batch: Batch| {
                let e = batch.spawn(&mut commands, &mut meshes, &view, root)?;
                commands
                    .entity(e)
                    .insert(RenderLayers::layer(ENVELOPE_LAYER));
                Some(e)
            };
            if !archviz {
                shadow_mesh(envelope.shell);
            }
            for (p, door) in envelope.doors {
                if let Some(e) = shadow_mesh(door) {
                    state.doors.push((p, e, false));
                }
            }
            let cinema = b.civic_venue() == Some(CivicVenue::Cinema) && !is_open_venue;
            let fitted_office =
                super::work_block::address(world, b.id).is_some_and(|a| a.tenant.fitted_office);
            let bank = super::dressing::bank_branch(world, b);
            let pottery = super::pottery::shop(world, b);
            let generic_fittings = !fitted_office
                && bank.is_none()
                && pottery.is_none()
                && super::vocational::at(world, b.id).is_none();
            let grounded = world.generation_version()
                >= worldgen::regional::SUPPORTED_LIGHT_REGION_GENERATOR_VERSION;
            let marks = if grounded && generic_fittings {
                super::dressing::Binding::new(&view, world, b).map(|mut binding| {
                    binding.level = f.level;
                    binding.marks()
                })
            } else {
                None
            };
            if let Some(deck) = lower_deck {
                for (at, source, lamp) in landings::through(world, deck, outdoors, cinema) {
                    let y = elevation(source.level) + clearance(source.level) - 0.29;
                    state.add_lamp(
                        &mut commands,
                        root,
                        landings::Location {
                            at,
                            below: Some(source),
                        },
                        center(source.point).with_y(y),
                        lamp,
                        None,
                    );
                }
            }
            let fitted_hotel = super::hotel::fitted_lights(world, b, f.level);
            let landing_sconce = match world.worldgen() {
                WorldSource::Region(region) if view.live.is_some() => {
                    region.domestic_landing_display(b, f).and_then(|display| {
                        super::dressing::landing::emitter(&display, f, center(display.inside))
                            .map(|emitter| (display.inside, emitter))
                    })
                }
                _ => None,
            };
            let commons = view
                .live
                .is_some()
                .then(|| super::apartment_commons::Commons::new(world, b, f.level))
                .flatten();
            let common_lamps = commons
                .as_ref()
                .map_or_else(Vec::new, |fit| fit.lamps(f, center));
            for &(point, emitter, lamp) in &common_lamps {
                state.add_lamp(&mut commands, root, point, emitter, lamp, None);
            }
            let strip = (!grounded).then(|| {
                materials.add(StandardMaterial {
                    base_color: Color::srgb(0.84, 0.85, 0.78),
                    emissive: LinearRgba::rgb(1.8, 1.65, 1.41),
                    ..default()
                })
            });
            for (kind, points) in components(f, exterior) {
                let (mut lamp, has_strip) = room_lamp(b.kind, kind, cinema);
                if let Some(shop) = pottery {
                    if f.level == shop.level && points.contains(&shop.wheels[0][0].point) {
                        lamp.color = Color::srgb(1.0, 0.96, 0.91);
                        lamp.intensity = 365_000.;
                        lamp.range = 8.5;
                        lamp.radius = 0.62;
                    } else if kind == RoomKind::Retail && f.level == 0 {
                        lamp.color = Color::srgb(1.0, 0.93, 0.83);
                        lamp.intensity = 275_000.;
                        lamp.range = 8.;
                        lamp.radius = 0.53;
                    }
                }
                if let Some(branch) = bank {
                    if kind == RoomKind::Staff && branch.office.is_some() {
                        lamp.color = Color::srgb(1., 0.95, 0.88);
                        lamp.intensity = 285_000.;
                        lamp.range = 8.;
                        lamp.radius = 0.53;
                    } else if kind == RoomKind::Service {
                        lamp.color = Color::srgb(1., 0.97, 0.92);
                        lamp.intensity = 205_000.;
                        lamp.range = 7.6;
                        lamp.radius = 0.50;
                    }
                }
                if super::clinical::alcoves(world, b).iter().any(|room| {
                    room.level == f.level
                        && (points.contains(&room.work_cart.point)
                            || points.contains(&room.store_cart.point))
                }) {
                    lamp.color = Color::srgb(1., 0.97, 0.91);
                    lamp.radius = 0.46;
                    lamp.range = 7.;
                    lamp.intensity = 300_000.;
                }
                if f.level == 0 && kind == RoomKind::Meeting && gallery.is_some() {
                    // A working check-in counter and its shelving need even light on the staff side.
                    lamp.color = Color::srgb(1., 0.94, 0.84);
                    lamp.intensity = 260_000.;
                    lamp.radius = 0.42;
                    lamp.range = 8.;
                }
                let guest_rooms = worldgen::furnishing::lodging::guest_rooms(b, f.level);
                if matches!(kind, RoomKind::Rest | RoomKind::Bath)
                    && guest_rooms.iter().any(|room| {
                        room.beds
                            .first()
                            .is_some_and(|bed| points.contains(&bed.head))
                            || room
                                .bath
                                .first()
                                .is_some_and(|fixture| points.contains(&fixture.slot.point))
                    })
                {
                    lamp.color = if kind == RoomKind::Bath {
                        Color::srgb(0.96, 0.98, 1.)
                    } else {
                        Color::srgb(1., 0.93, 0.84)
                    };
                    lamp.intensity = if kind == RoomKind::Bath {
                        122_000.
                    } else {
                        285_000.
                    };
                    lamp.radius = 0.44;
                    lamp.range = 8.;
                }
                landings::domestic(b, f.level, kind, &points, &mut lamp);
                if let Some(halls) = world.cinema_auditoriums() {
                    if kind == RoomKind::Meeting && f.level == 0 {
                        lamp.color = Color::srgb(1., 0.94, 0.88);
                    } else if halls.iter().any(|h| {
                        h.projector.level == f.level && points.contains(&h.projector.point)
                    }) {
                        // The upper workbench and stock can be inspected under a broad warm work light.
                        lamp.color = Color::srgb(1., 0.91, 0.72);
                        lamp.intensity = 705_000.;
                        lamp.radius = 0.64;
                        lamp.range = 11.;
                    }
                }
                let mut lights = landings::ceilings(&points, has_strip, active_deck);
                if commons
                    .as_ref()
                    .is_some_and(|fit| points.iter().any(|&point| fit.contains(point)))
                {
                    // Keep overhead light along the gaps between the fitted wall lamps.
                    lamp.intensity = lamp.intensity.max(96_000.);
                    lamp.color = Color::srgb(1.0, 0.94, 0.83);
                    lamp.range = 6.2;
                    lights.retain(|p| {
                        common_lamps.iter().all(|(anchor, _, _)| {
                            !points.contains(anchor)
                                || p.x.abs_diff(anchor.x) + p.y.abs_diff(anchor.y) > 2
                        })
                    });
                }
                for fixture in &fitted_hotel {
                    if points.contains(&fixture.tile) {
                        lights.retain(|p| {
                            p.x.abs_diff(fixture.tile.x) + p.y.abs_diff(fixture.tile.y) > 3
                        });
                    }
                }
                let reading = super::clinical::alcoves(world, b)
                    .iter()
                    .filter(|a| a.level == f.level && kind == RoomKind::Circulation)
                    .filter_map(|a| a.waiting.as_ref())
                    .find(|w| points.contains(&w.sofa[0].point))
                    .map(|w| {
                        let seat = w.sofa[0];
                        let (dx, dz) = SIDES[usize::from(seat.facing)];
                        w.low_table
                            .map_or(Point::new(seat.point.x + dx, seat.point.y + dz), |s| {
                                s.point
                            })
                    });
                if let Some(reading) = reading
                    && let Some(nearest) = lights
                        .iter_mut()
                        .min_by_key(|p| p.x.abs_diff(reading.x) + p.y.abs_diff(reading.y))
                {
                    // Centre the nearest existing ceiling fixture on the reading surface.
                    *nearest = reading;
                }
                let mount = if grounded && generic_fittings && view.live.is_some() {
                    lights.first().and_then(|&focal| {
                        fittings::Mount::fit(
                            f,
                            (b.kind, kind),
                            focal,
                            marks.as_deref().unwrap_or_default(),
                            center,
                        )
                    })
                } else {
                    None
                };
                let lamp_near = |target: Point| {
                    lights
                        .iter()
                        .min_by_key(|p| p.x.abs_diff(target.x) + p.y.abs_diff(target.y))
                        .copied()
                        .filter(|&p| Some(p) != reading)
                };
                let supply = mount.as_ref().and_then(|mount| lamp_near(mount.point));
                let sconce_supply = landing_sconce
                    .filter(|(anchor, _)| points.contains(anchor))
                    .and_then(|(anchor, emitter)| {
                        lamp_near(anchor).map(|ceiling| (ceiling, anchor, emitter))
                    });
                for p in lights {
                    let mut lamp = lamp;
                    if Some(p) == reading {
                        lamp.color = Color::srgb(1., 0.94, 0.86);
                        lamp.intensity = 260_000.;
                        lamp.radius = 0.56;
                        lamp.range = 7.;
                    }
                    if let Some(mount) = mount.as_ref().filter(|_| supply == Some(p)) {
                        let task_lumens = (lamp.intensity * 0.16).min(24_000.);
                        lamp.intensity -= task_lumens;
                        let task = state.add_lamp(
                            &mut commands,
                            root,
                            mount.point,
                            mount.emitter(),
                            mount.lamp(task_lumens),
                            None,
                        );
                        mount.spawn(task, &mut commands, &mut meshes, &view, &server);
                    }
                    if let Some((_, anchor, emitter)) =
                        sconce_supply.filter(|(ceiling, _, _)| *ceiling == p)
                    {
                        // Shift part of this hall's ceiling output to the
                        // display. The stair and hall keep their general light.
                        let lumens = (lamp.intensity * 0.22).min(20_000.);
                        lamp.intensity -= lumens;
                        state.add_lamp(
                            &mut commands,
                            root,
                            anchor,
                            emitter,
                            PointLight {
                                color: Color::srgb(1.0, 0.91, 0.77),
                                intensity: lumens,
                                range: 3.4,
                                radius: 0.16,
                                ..default()
                            },
                            None,
                        );
                    }
                    let pos = center(p) + Vec3::Y * (height - 0.29);
                    let rect_strip = (has_strip
                        || (b.kind == BuildingKind::Hospital && kind == RoomKind::Ward)
                        || matches!(
                            kind,
                            RoomKind::Retail | RoomKind::Service | RoomKind::Workshop
                        ))
                    .then_some((0.86, 0.18));
                    let entity = state.add_lamp(&mut commands, root, p, pos, lamp, rect_strip);
                    // Keep the earlier projection for archived worlds.
                    if has_strip
                        && generic_fittings
                        && let Some(strip) = &strip
                    {
                        let dims = Vec3::new(0.76, 0.042, 0.11);
                        commands.spawn((
                            Mesh3d(meshes.add(Cuboid::from_size(dims))),
                            MeshMaterial3d(strip.clone()),
                            Transform::from_translation(Vec3::Y * 0.11),
                            bevy::light::NotShadowCaster,
                            ChildOf(entity),
                        ));
                    }
                }
            }
            for light in fitted_hotel {
                use super::hotel::lighting;
                state.add_lamp(
                    &mut commands,
                    root,
                    light.tile,
                    lighting::emitter(center(light.tile), light.facing, light.kind),
                    lighting::lamp(light.kind),
                    None,
                );
            }
            // Bound the indirect light of each visible storey separately.
            // Reuse the same map while preserving each deck's elevation.
            let probe_map = bevy::light::EnvironmentMapLight::hemispherical_gradient(
                &mut images,
                Color::srgb(0.86, 0.84, 0.79),
                Color::srgb(0.62, 0.59, 0.53),
                Color::srgb(0.32, 0.29, 0.25),
            );
            for f in std::iter::once(f).chain(lower_deck.map(|deck| deck.floor)) {
                let Some(first) = f.cells.first() else {
                    continue;
                };
                let y = elevation(f.level);
                let height = clearance(f.level);
                let (min_p, max_p) =
                    f.cells
                        .iter()
                        .fold((first.point, first.point), |(lo, hi), cell| {
                            (
                                Point::new(lo.x.min(cell.point.x), lo.y.min(cell.point.y)),
                                Point::new(hi.x.max(cell.point.x), hi.y.max(cell.point.y)),
                            )
                        });
                let cx = ((min_p.x + max_p.x) as f32 * 0.5) - origin.x as f32;
                let cz = ((min_p.y + max_p.y) as f32 * 0.5) - origin.y as f32;
                let sx = ((max_p.x - min_p.x + 1) as f32).max(4.0);
                let sz = ((max_p.y - min_p.y + 1) as f32).max(4.0);
                let probe_entity = commands
                    .spawn((
                        bevy::light::LightProbe::default(),
                        bevy::camera::primitives::Aabb {
                            center: bevy::math::Vec3A::ZERO,
                            half_extents: bevy::math::Vec3A::splat(0.5),
                        },
                        bevy::light::ParallaxCorrection::Auto,
                        bevy::light::EnvironmentMapLight {
                            intensity: 0.,
                            ..probe_map.clone()
                        },
                        Transform::from_xyz(cx, y + height * 0.5, cz)
                            .with_scale(Vec3::new(sx, height, sz)),
                        ChildOf(root),
                    ))
                    .id();
                state.probes.push((f.level, probe_entity));
            }
        }
        if had_mask != state.mask.is_some() && state.mask.is_some() {
            for (camera_entity, cam, _) in &cameras {
                if cam.is_none_or(|c| c.is_active) {
                    commands
                        .entity(camera_entity)
                        .insert(bevy::core_pipeline::prepass::DepthPrepass);
                }
            }
        }
    }
    // An outdoor restore consumes the epoch too, so a later doorway still fades normally.
    state.restore_epoch = expedition.view_restore_epoch;
    let tier = quality.as_deref().copied().unwrap_or_default();
    sync_non_grid_lights(
        &mut commands,
        &expedition,
        &mut state.non_grid,
        &time,
        &mut live,
        &mut live_rects,
        &mut live_probes,
        &mut images,
        occupied.is_some(),
        tier,
    );
    rotated_focal_mask.sync_active_cameras(
        &expedition,
        occupied.is_some(),
        &mut commands,
        &mut meshes,
        &mut images,
        &mut shades,
        cameras
            .iter()
            .filter_map(|(e, cam, _)| cam.is_none_or(|c| c.is_active).then_some(e)),
    );
    // Upgrade visible ArchViz rotated-interior hero pendant lights (`OakAndBrassTavern` & peers)
    // to crisp shadow-casting ~2700K warm amber pools ranked around the active ArchViz lens so
    // tables, chairs, diners, and wall wainscoting cast rich grounded shadows.
    if archviz && !rot_archviz_pieces.is_empty() {
        let viewer_rel = cameras
            .iter()
            .find_map(|(_, cam, tf)| {
                cam.is_none_or(|c| c.is_active)
                    .then(|| tf.map(|t| t.translation))
                    .flatten()
            })
            .unwrap_or_else(|| super::ground_rel(world.player(), origin));
        let power_on = world.district_utilities_at(world.player()).power_on;
        let rot_budget = tier.max_shadowed_interior_lamps().min(3);
        let mut ranked_rot: Vec<(f32, usize)> = Vec::new();
        for (idx, (_, gtf, child_of)) in live.iter().enumerate() {
            let Some(parent) = child_of.map(ChildOf::parent) else {
                continue;
            };
            let Ok(parent_vis) = rot_archviz_pieces.get(parent) else {
                continue;
            };
            if *parent_vis == Visibility::Hidden {
                continue;
            }
            let pos = gtf.map_or(Vec3::ZERO, GlobalTransform::translation);
            let dist_sq = pos.distance_squared(viewer_rel);
            ranked_rot.push((dist_sq, idx));
        }
        ranked_rot.sort_by(|a, b| a.0.total_cmp(&b.0));
        let shadow_cutoff = ranked_rot
            .get(rot_budget.saturating_sub(1))
            .map_or(-1.0, |&(d, _)| d);
        let mut shadowed_used = 0usize;
        for (mut light, gtf, child_of) in &mut live {
            let Some(parent) = child_of.map(ChildOf::parent) else {
                continue;
            };
            let Ok(parent_vis) = rot_archviz_pieces.get(parent) else {
                continue;
            };
            if *parent_vis == Visibility::Hidden {
                if light.shadow_maps_enabled {
                    light.shadow_maps_enabled = false;
                }
                continue;
            }
            let pos = gtf.map_or(Vec3::ZERO, GlobalTransform::translation);
            let dist_sq = pos.distance_squared(viewer_rel);
            let near_hero = power_on
                && shadowed_used < rot_budget
                && dist_sq <= shadow_cutoff + 1e-3
                && dist_sq <= 28.0 * 28.0;
            if near_hero {
                shadowed_used += 1;
            }
            light.color = Color::srgb(1.0, 0.72, 0.36);
            light.intensity = if power_on {
                58_000.0_f32.min(MAX_CEILING_LAMP_LUMENS)
            } else {
                0.0
            };
            light.range = 11.5;
            light.radius = 0.10;
            light.shadow_maps_enabled = near_hero;
            light.contact_shadows_enabled = power_on && dist_sq <= 28.0 * 28.0;
            light.soft_shadows_enabled = near_hero && tier.uses_pcss();
            light.shadow_depth_bias = INTERIOR_SHADOW_DEPTH_BIAS;
            light.shadow_normal_bias = INTERIOR_SHADOW_NORMAL_BIAS;
            light.shadow_map_near_z = INTERIOR_SHADOW_NEAR_Z;
        }
    }
    let Some((building, floor)) = occupied else {
        return;
    };
    // Simulation changes storey at departure. Resolve visibility on
    // the deck actually on screen in both directions of travel.
    let eye = flight.map_or_else(|| world.player(), |s| s.upper.point);
    let open = |p| {
        world.door_open_at(StoreyPosition {
            level: floor.level,
            point: p,
        })
    };
    let sleeping = occupancy::viewer_asleep(world);
    let power_on = world.district_utilities_at(building.id).power_on;
    let minute = world.world_clock().minute_of_day % 1440;
    let venue_open = !is_commercial_or_civic_venue(building.kind)
        || world.is_venue_open_and_staffed(building.id, minute);
    let occupied_beds = occupancy::grid_beds(world, building.id, floor.level);
    let lower = state
        .lamps
        .iter()
        .find_map(|lamp| lamp.below)
        .and_then(|s| world.active_storeys()?.floor(s.level));
    let lower_beds = lower.map_or_else(Vec::new, |f| {
        occupancy::grid_beds(world, building.id, f.level)
    });
    let mut changed = restored
        || state.lower_beds != lower_beds
        || state.occupied_beds != occupied_beds
        || state.eye != Some(eye)
        || state.sleeping != sleeping
        || state.venue_power_on != power_on
        || state.venue_open != venue_open;
    for (p, e, was) in &mut state.doors {
        let now = open(*p);
        if now != *was {
            changed = true;
            commands.entity(*e).insert(if now {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            });
        }
        *was = now;
    }
    if changed {
        let quiet = occupancy::grid_rooms(floor, &occupied_beds);
        state.occupied_beds = occupied_beds;
        let quiet_below =
            lower.map_or_else(BTreeSet::new, |f| occupancy::grid_rooms(f, &lower_beds));
        state.lower_beds = lower_beds;
        state.eye = Some(eye);
        state.sleeping = sleeping;
        state.venue_power_on = power_on;
        state.venue_open = venue_open;
        let mut seen = lit_cells_through(floor, eye, open, rail);
        if let Some(exterior) = &state.exterior {
            exterior.update(
                clinical_sight::FloorSight {
                    floor,
                    door: building.door,
                    cadence: worldgen::windows::window_cadence(world.seed(), building.id),
                    wall_height: storey_elevation(building.kind, 1) - 0.10,
                },
                eye,
                origin,
                open,
                &mut images,
                &mut exterior_shades,
            );
        }
        let state = &mut *state;
        for lamp in &mut state.lamps {
            let in_range = lamp.point.x.abs_diff(eye.x) + lamp.point.y.abs_diff(eye.y) <= 24;
            let grocery_fill = lamp.below.is_none()
                && state
                    .grocery_sales
                    .as_ref()
                    .is_some_and(|sales| sales.contains(&lamp.point));
            let base_gain = if in_range {
                super::grocery_section::lamp_gain(seen.contains(&lamp.point), grocery_fill)
            } else {
                0.
            };
            let source = lamp.below.unwrap_or(StoreyPosition {
                point: lamp.point,
                level: floor.level,
            });
            let rooms = if lamp.below.is_some() {
                &quiet_below
            } else {
                &quiet
            };
            let kind = if occupancy::in_dwelling(building, source.level, source.point) {
                BuildingKind::Apartment
            } else {
                building.kind
            };
            lamp.gain = base_gain
                * venue_lamp_intensity_scale(
                    kind,
                    power_on,
                    venue_open,
                    rooms.contains(&source.point),
                );
            commands.entity(lamp.entity).insert(if lamp.gain > 0. {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
        // Enable shadow maps on the top N closest active primary interior lamps so interior
        // illumination stops bleeding through partition walls.
        let tier = quality.as_deref().copied().unwrap_or_default();
        let shadow_budget = tier.max_shadowed_interior_lamps();
        let mut ranked: Vec<(bool, u32, usize)> = state
            .lamps
            .iter()
            .enumerate()
            .filter(|(_, lamp)| lamp.gain > 0.)
            .map(|(idx, lamp)| {
                let dist = lamp.point.x.abs_diff(eye.x) + lamp.point.y.abs_diff(eye.y);
                (!lamp.base_shadow, dist, idx)
            })
            .collect();
        ranked.sort_unstable();
        let mut shadowed = vec![false; state.lamps.len()];
        for &(_, _, idx) in ranked.iter().take(shadow_budget) {
            shadowed[idx] = true;
        }
        for (idx, lamp) in state.lamps.iter().enumerate() {
            let cast = shadowed[idx] || lamp.base_shadow;
            let pcss = tier.uses_pcss();
            let gain = lamp.gain;
            let configure = move |light: &mut PointLight| {
                light.shadow_maps_enabled = cast;
                light.contact_shadows_enabled = gain > 0.;
                light.soft_shadows_enabled = cast && pcss;
                light.shadow_depth_bias = INTERIOR_SHADOW_DEPTH_BIAS;
                light.shadow_normal_bias = INTERIOR_SHADOW_NORMAL_BIAS;
                light.shadow_map_near_z = INTERIOR_SHADOW_NEAR_Z;
            };
            if let Ok((mut light, _, _)) = live.get_mut(lamp.entity) {
                configure(&mut light);
            } else {
                // A newly spawned storey is still in the command buffer.
                // Start at its actual gain so walking across the floor
                // boundary doesn't look like turning the power back on.
                let (entity, lumens) = (lamp.entity, lamp.lumens);
                let (strip, rect_lumens) = (lamp.rect_entity, lamp.rect_lumens);
                commands.queue(move |world: &mut bevy::prelude::World| {
                    if let Some(mut light) = world.get_mut::<PointLight>(entity) {
                        configure(&mut light);
                        light.intensity = lumens * gain;
                    }
                    if let Some(id) = strip
                        && let Some(mut rect) = world.get_mut::<bevy::light::RectLight>(id)
                    {
                        rect.intensity = rect_lumens * gain;
                    }
                });
            }
            if cast {
                commands.entity(lamp.entity).insert(light_layers());
            } else {
                commands.entity(lamp.entity).remove::<RenderLayers>();
            }
        }
        if let Some(mask) = state.mask.as_mut() {
            seen.extend(state.grocery_sales.iter().flatten().copied());
            mask.update(
                floor,
                &seen,
                |p| outdoors(p, floor.level),
                restored,
                &mut images,
                &mut shades,
            );
        }
    }
    if let Some(mask) = state.mask.as_mut() {
        mask.fade(time.delta_secs(), &mut shades);
    }
    let fade = RoomDimmer::new(time.delta_secs(), power_on);
    for lamp in &state.lamps {
        if let Ok((mut light, _, _)) = live.get_mut(lamp.entity)
            && let Some(next) = fade.next(light.intensity, lamp.lumens * lamp.gain)
        {
            light.intensity = next;
        }
        if let Some(rect_entity) = lamp.rect_entity
            && let Ok(mut rect) = live_rects.get_mut(rect_entity)
            && let Some(next) = fade.next(rect.intensity, lamp.rect_lumens * lamp.gain)
        {
            rect.intensity = next;
        }
    }
    for &(level, probe_entity) in &state.probes {
        let domestic_rest = matches!(
            building.kind,
            BuildingKind::House
                | BuildingKind::Apartment
                | BuildingKind::Hotel
                | BuildingKind::Motel
        );
        let target_probe = if !state.venue_power_on {
            45.0
        } else if state.sleeping && level == world.player_level() && domestic_rest {
            65.0
        } else if is_commercial_or_civic_venue(building.kind) && !state.venue_open {
            115.0
        } else {
            340.0
        };
        if let Ok(mut probe) = live_probes.get_mut(probe_entity) {
            if let Some(next) = fade.next(probe.intensity, target_probe) {
                probe.intensity = next;
            }
        } else {
            commands.queue(move |world: &mut bevy::prelude::World| {
                if let Some(mut probe) =
                    world.get_mut::<bevy::light::EnvironmentMapLight>(probe_entity)
                {
                    probe.intensity = target_probe;
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::storeys::{FloorCell, FloorEdge};

    #[test]
    fn occupied_lights_spend_only_elapsed_time_and_power_loss_is_immediate() {
        let pause = RoomDimmer::new(0., true);
        for (full, night) in [(48_000., 0.04), (5_760., 0.02), (340., 65. / 340.)] {
            for (from, to) in [(full, full * night), (full * night, full)] {
                for fps in [15, 30, 60, 120] {
                    let fade = RoomDimmer::new(1. / fps as f32, true);
                    let mut now = from;
                    for i in 1..=fps {
                        assert!(pause.next(now, to).is_none());
                        now = fade.next(now, to).unwrap_or(now);
                        let stops = (to / from).log2();
                        let budget = 6. * i as f32 / fps as f32;
                        let expected = stops.clamp(-budget, budget);
                        assert!(((now / from).log2() - expected).abs() < 1e-4);
                    }
                    assert_eq!(now, to);
                    assert!(fade.next(now, to).is_none());
                }
            }
        }
        assert_eq!(pause.next(120., 0.), Some(0.));
        assert_eq!(RoomDimmer::new(0., false).next(340., 45.), Some(45.));
    }

    #[test]
    fn only_hospital_patient_rooms_get_the_shadowed_bedside_lamps() {
        for (building, kind, cinema, lumens, strip, shadow) in [
            (
                BuildingKind::Hospital,
                RoomKind::Ward,
                false,
                390_000.,
                false,
                true,
            ),
            (
                BuildingKind::Hospital,
                RoomKind::Examination,
                false,
                105_000.,
                true,
                false,
            ),
            (
                BuildingKind::Hospital,
                RoomKind::Nursing,
                false,
                105_000.,
                true,
                false,
            ),
            (
                BuildingKind::Hospital,
                RoomKind::Circulation,
                false,
                42_000.,
                false,
                false,
            ),
            (
                BuildingKind::Civic,
                RoomKind::Meeting,
                true,
                175_000.,
                false,
                false,
            ),
            (
                BuildingKind::Civic,
                RoomKind::Reception,
                false,
                105_000.,
                true,
                false,
            ),
            (
                BuildingKind::House,
                RoomKind::Ward,
                false,
                42_000.,
                false,
                false,
            ),
        ] {
            let (lamp, has_strip) = room_lamp(building, kind, cinema);
            assert_eq!(
                (lamp.intensity, has_strip, lamp.shadow_maps_enabled),
                (lumens, strip, shadow)
            );
        }
    }

    fn hallway(cells: &[FloorCellKind], edges: &[(i32, FloorEdgeKind)]) -> FloorPlan {
        FloorPlan {
            level: 0,
            cells: cells
                .iter()
                .enumerate()
                .map(|(x, &kind)| FloorCell {
                    point: Point::new(x as i32, 0),
                    kind,
                })
                .collect(),
            edges: edges
                .iter()
                .map(|&(x, kind)| FloorEdge {
                    a: Point::new(x, 0),
                    b: Point::new(x + 1, 0),
                    kind,
                })
                .collect(),
            props: vec![],
        }
    }

    #[test]
    fn windows_and_both_door_representations_obey_the_floor() {
        let room = FloorCellKind::Room(RoomKind::Living);
        let anchor = Point::new(3, 0);
        let floor = hallway(
            &[room, FloorCellKind::Door, room, room, room, room],
            &[
                (2, FloorEdgeKind::Window),
                (3, FloorEdgeKind::Door { anchor }),
                (4, FloorEdgeKind::Wall),
            ],
        );
        let eye = Point::new(0, 0);
        let reach = |cell, edge| {
            lit_cells(&floor, eye, |p| match p.x {
                1 => cell,
                3 => edge,
                _ => false,
            })
        };
        assert_eq!(reach(false, true), BTreeSet::from([eye]));
        assert_eq!(
            reach(true, false),
            (0..4).map(|x| Point::new(x, 0)).collect()
        );
        assert_eq!(
            reach(true, true),
            (0..5).map(|x| Point::new(x, 0)).collect()
        );
        // A reclosed threshold shades the room again.
        assert_eq!(reach(false, false), BTreeSet::from([eye]));
    }

    #[test]
    fn fixture_spacing_covers_a_long_room_and_excludes_the_gallery() {
        let room = FloorCellKind::Room(RoomKind::Retail);
        let floor = hallway(&[room; 17], &[(12, FloorEdgeKind::Wall)]);
        let regions = components(&floor, |p| p.x == 14);
        assert_eq!(
            regions.iter().map(|(_, p)| p.len()).collect::<Vec<_>>(),
            [13, 1, 2]
        );
        let cells = &regions[0].1;
        let fixtures = lamp_positions(cells, 5);
        assert!(fixtures.len() > 1);
        assert!(fixtures.iter().all(|&p| cells.contains(&p)));
        assert!(
            cells
                .iter()
                .all(|p| fixtures.iter().any(|q| p.x.abs_diff(q.x) < 5))
        );
    }

    #[test]
    fn wave5_venue_lamps_respond_to_open_closed_state_and_utility_power_outage() {
        // Open powered shop runs at full illumination.
        assert!(
            (venue_lamp_intensity_scale(BuildingKind::Shop, true, true, false) - 1.0).abs() < 1e-6
        );
        // Closed staffed-off venue dims down to subtle security glow (0.14).
        let closed_scale = venue_lamp_intensity_scale(BuildingKind::Shop, true, false, false);
        assert!(closed_scale > 0.05 && closed_scale < 0.25);
        // District power blackout cuts electric lamps completely to 0.0 regardless of open state.
        assert_eq!(
            venue_lamp_intensity_scale(BuildingKind::Shop, false, true, false),
            0.0
        );
        assert_eq!(
            venue_lamp_intensity_scale(BuildingKind::House, false, true, false),
            0.0
        );
        // Domestic sleep retains cozy 0.02 nightlight when powered.
        assert!(
            (venue_lamp_intensity_scale(BuildingKind::House, true, true, true) - 0.02).abs() < 1e-6
        );
    }

    #[test]
    fn non_grid_interior_lights_spawn_respect_power_and_despawn_cleanly() {
        use worldgen::regional::NonGridBuildingRole as R;
        use worldgen::storeys::StoreyPosition;

        assert!(
            (non_grid_lamp_intensity_scale(R::GroceryShop, true, true, false) - 1.0).abs() < 1e-6
        );
        assert!(non_grid_lamp_intensity_scale(R::GroceryShop, true, false, false) < 0.25);
        assert_eq!(
            non_grid_lamp_intensity_scale(R::GroceryShop, false, true, false),
            0.0
        );
        assert_eq!(
            non_grid_lamp_intensity_scale(R::ResidentialHouse, false, true, false),
            0.0
        );
        assert!(
            (non_grid_lamp_intensity_scale(R::ResidentialHouse, true, true, true) - 0.04).abs()
                < 1e-6
        );

        let (bldg, fixtures) = crate::assembly_view::town_survey::entrances()
            .next()
            .expect("outdoor approach with an entrance");
        let world = crate::assembly_view::town_survey::at(bldg.approach_world);
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<Assets<Image>>()
            .insert_resource(crate::Expedition::test_instance(world))
            .add_systems(
                Update,
                |mut commands: Commands,
                 expedition: Res<crate::Expedition>,
                 mut ng_state: Local<NonGridLightState>,
                 time: Res<Time>,
                 mut live: Query<
                    (&mut PointLight, Option<&GlobalTransform>, Option<&ChildOf>),
                    Without<TransientInteractionLight>,
                >,
                 mut live_rects: Query<&mut bevy::light::RectLight>,
                 mut live_probes: Query<&mut bevy::light::EnvironmentMapLight>,
                 mut images: ResMut<Assets<Image>>| {
                    sync_non_grid_lights(
                        &mut commands,
                        &expedition,
                        &mut ng_state,
                        &time,
                        &mut live,
                        &mut live_rects,
                        &mut live_probes,
                        &mut images,
                        false,
                        super::quality::QualityTier::Balanced,
                    );
                },
            );

        // Outdoors -> 0 non-grid interior lights.
        app.update();
        assert_eq!(
            app.world_mut()
                .query::<&NonGridInteriorLight>()
                .iter(app.world())
                .count(),
            0
        );

        // Enter non-grid building in ArchViz -> spawns lit PointLight(s) + RectLight(s) + LightProbe.
        {
            let mut exp = app.world_mut().resource_mut::<crate::Expedition>();
            exp.camera_mode = crate::CameraMode::ArchVizPerspective;
            assert!(exp.world.teleport_to_storey(StoreyPosition {
                point: fixtures.entry,
                level: 0,
            }));
        }
        app.update();
        assert_eq!(
            app.world_mut()
                .query::<&NonGridInteriorLight>()
                .iter(app.world())
                .count(),
            1
        );
        let lit_lights: Vec<(f32, bool, f32, f32)> = app
            .world_mut()
            .query::<&PointLight>()
            .iter(app.world())
            .map(|l| {
                (
                    l.intensity,
                    l.shadow_maps_enabled,
                    l.shadow_depth_bias,
                    l.shadow_normal_bias,
                )
            })
            .collect();
        assert!(!lit_lights.is_empty());
        assert!(
            lit_lights
                .iter()
                .all(|&(i, _, _, _)| i > 1_000.0 && i <= MAX_CEILING_LAMP_LUMENS)
        );
        assert!(
            lit_lights
                .iter()
                .any(|&(_, sh, db, nb)| sh && db <= 0.03 && nb <= 0.20),
            "primary non-grid interior ceiling light must enable clean shadow maps, got {lit_lights:?}"
        );

        // District power outage cuts non-grid interior PointLight intensity to 0.0.
        app.world_mut()
            .resource_mut::<crate::Expedition>()
            .world
            .set_district_power(Some(bldg.door_world), false);
        app.update();
        let blackout_intensities: Vec<f32> = app
            .world_mut()
            .query::<&PointLight>()
            .iter(app.world())
            .map(|l| l.intensity)
            .collect();
        assert!(blackout_intensities.iter().all(|&i| i <= 1.0));

        // Exiting outdoors despawns all non-grid light roots cleanly.
        assert!(
            app.world_mut()
                .resource_mut::<crate::Expedition>()
                .world
                .teleport_to_storey(StoreyPosition {
                    point: bldg.approach_world,
                    level: 0,
                })
        );
        app.update();
        assert_eq!(
            app.world_mut()
                .query::<&NonGridInteriorLight>()
                .iter(app.world())
                .count(),
            0
        );
        assert_eq!(
            app.world_mut()
                .query::<&PointLight>()
                .iter(app.world())
                .count(),
            0
        );
    }

    #[test]
    fn is_viewer_indoors_detects_oak_and_brass_tavern_and_respects_force_exterior() {
        let (tavern, _) = tavern_with_patio(crate::assembly_view::town_survey::region());
        let center_xz = tavern.frame.obb.center;

        // Exact Plate E (`SeatedDining`) setup: player spawns on an outdoor apron tile outside
        // `OakAndBrassTavern` while the ArchViz camera frames inside the dining room.
        let apron = tavern
            .frame
            .local_to_world([0.0, -(tavern.frame.obb.half_extents[1] + 2.0)]);
        let apron_pt = Point::new(apron[0].round() as i32, apron[1].round() as i32);
        let mut apron_world =
            Sandbox::from_source(crate::assembly_view::town_survey::source().clone());
        assert!(
            apron_world.move_near_outdoor(apron_pt, 10),
            "outdoor apron near tavern"
        );
        assert!(
            !is_viewer_indoors(&apron_world, false),
            "player standing on outdoor apron ({:?}) should not self-report indoors",
            apron_world.player()
        );
        assert!(
            is_viewer_or_camera_indoors(&apron_world, Some(center_xz), false),
            "ArchViz camera inside OakAndBrassTavern must be detected as indoors even when player is on apron"
        );
        assert!(
            !is_viewer_or_camera_indoors(&apron_world, Some(center_xz), true),
            "force_exterior must override camera indoor detection"
        );
        assert!(
            is_world_xz_indoors(&apron_world, center_xz[0], center_xz[1], false, 0.10),
            "OakAndBrassTavern center must register as enclosed interior"
        );
        assert!(
            !is_world_xz_indoors(&apron_world, center_xz[0], center_xz[1], true, 0.10),
            "force_exterior must override world_xz indoor detection"
        );
        assert!((INTERIOR_SHADOW_DEPTH_BIAS - 0.018).abs() < 1e-5);
        assert!((INTERIOR_SHADOW_NORMAL_BIAS - 0.08).abs() < 1e-5);
    }
}
