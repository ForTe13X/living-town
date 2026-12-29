//! R2 venue, kitchen, household, and parked-bicycle prop placements using MikkTSpace GLBs.

use super::{
    Batch, FLOOR, FRAC_PI_2, ImportedFixture, Lod, Surface, color, facade::BuildingGeometry, ground,
};
use bevy::prelude::*;
use sandbox_world::{Sandbox, WorldSource};
use worldgen::{
    BuildingKind, BuildingPlan, ChunkCoord, Point, PropRole, RoomKind,
    config::{FixtureKind, R2VenueKind},
    storeys::{FloorCellKind, FloorPlan},
};

pub(super) const COFFEE_MACHINE: &str = "kits/models/coffee_machine.glb";
pub(super) const MOKA_POT: &str = "kits/models/moka_pot.glb";
pub(super) const BREAKFAST_PLATE: &str = "kits/models/breakfast_plate.glb";
pub(super) const RADIO_FIXTURE: &str = "kits/models/radio_fixture.glb";
pub(super) const HEADPHONES_PLAYER: &str = "kits/models/headphones_player.glb";
pub(super) const GAMING_HANDHELD: &str = "kits/models/gaming_handheld.glb";
pub(super) const BICYCLE_PARKED: &str = "kits/models/bicycle_parked.glb";
pub(super) const GYM_EQUIPMENT: &str = "kits/models/gym_equipment.glb";
pub(super) const KARAOKE_BOOTH: &str = "kits/models/karaoke_booth.glb";
pub(super) const RESTAURANT_TABLE: &str = "kits/models/restaurant_table.glb";
pub(super) const VIGNETTE_LIVING_GREENERY: &str = "kits/models/living128-top-greenery.glb";
pub(super) const VIGNETTE_LIVING_READING: &str = "kits/models/living128-top-reading.glb";
pub(super) const VIGNETTE_LIVING_STONEWARE: &str = "kits/models/living128-top-stoneware.glb";
pub(super) const VIGNETTE_BEDROOM_CERAMIC: &str = "kits/models/bedroom132-top-ceramic.glb";
pub(super) const VIGNETTE_BEDROOM_READING: &str = "kits/models/bedroom132-top-reading.glb";
pub(super) const VIGNETTE_PLACE_SETTING: &str = "kits/models/home-activity-place-setting.glb";
pub(super) const VIGNETTE_SERVICE_CARAFE: &str = "kits/models/service-carafe.glb";
pub(super) const VIGNETTE_GUEST_WATER: &str = "kits/models/guest-water-set.glb";
pub(super) const VIGNETTE_PRESERVES_TRAY: &str = "kits/models/preserves196-tray.glb";
pub(super) const VIGNETTE_PRESERVES_JAR: &str = "kits/models/preserves196-jar.glb";
pub(super) const VIGNETTE_WORKROOM_CERAMICS: &str = "kits/models/workroom-table-ceramics.glb";
pub(super) const VIGNETTE_READING_LAMP: &str = "kits/models/parlor-reading-lamp.glb";
pub(super) const VIGNETTE_DESK_LAMP: &str = "kits/models/home-activity-desk-lamp.glb";
pub(super) const VIGNETTE_TRESTLE_TABLE: &str = "kits/models/home-activity-trestle-table.glb";
pub(super) const VIGNETTE_WALNUT_TABLE: &str = "kits/models/focal-walnut-table.glb";
pub(super) const VIGNETTE_OAK_SIDE_TABLE: &str = "kits/models/oak-side-table.glb";
pub(super) const VIGNETTE_GALLERY_FICUS: &str = "kits/models/gallery-ficus.glb";

fn hash_point(seed: u64, pt: Point) -> u64 {
    let mut x = seed ^ ((pt.x as i64 as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    x ^= (pt.y as i64 as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 30;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Returns `true` strictly when `populate_building` replaces `prop` with a bespoke GLB mesh at
/// `point`, so `facade.rs` never drops a supporting table/machine that leaves dressing floating.
pub(super) fn replaces_prop(
    world: &Sandbox,
    plan: &BuildingPlan,
    point: Point,
    role: PropRole,
) -> bool {
    let WorldSource::Region(region) = world.worldgen() else {
        return false;
    };
    let Some(venue) = region.building_r2_venue(plan.id) else {
        return false;
    };
    let fixtures = region.building_fixtures(plan);
    match role {
        PropRole::Table => {
            matches!(
                venue,
                R2VenueKind::Restaurant | R2VenueKind::PartyHall | R2VenueKind::KaraokeLounge
            ) && fixtures
                .iter()
                .any(|f| f.point == point && f.kind == FixtureKind::DiningTable)
        }
        PropRole::MachineFrame => fixtures
            .iter()
            .any(|f| f.point == point && f.kind == FixtureKind::GymEquipment),
        _ => false,
    }
}

pub(super) fn populate_building(
    world: &Sandbox,
    plan: &BuildingPlan,
    coord: ChunkCoord,
    origin: Vec3,
    lod: Lod,
    surface_tops: (f32, f32),
    output: &mut BuildingGeometry,
) {
    let (kit_table_top, kit_counter_top) = surface_tops;
    if lod == Lod::Far {
        return;
    }
    let WorldSource::Region(region) = world.worldgen() else {
        return;
    };
    let r2_venue = region.building_r2_venue(plan.id);
    let equipment = region.floor_fixtures(plan, 0);
    let fixtures = &equipment.slots;
    let mounted = |point| {
        world.generation_version() >= worldgen::regional::ROOM_DRESSING_REGION_GENERATOR_VERSION
            && equipment.working_side(point).is_some()
    };
    let seed = world.seed();

    if let Some(kind) = r2_venue
        && let Some(floor) = plan.resolved_storeys.as_deref().and_then(|s| s.floor(0))
    {
        draw_r2_venue_cutaway_walls(
            &mut output.cutaway,
            floor,
            origin,
            FLOOR,
            kind,
            false,
            plan.door,
            Some(coord),
        );
    }

    for slot in fixtures {
        if slot.point.chunk() != coord || mounted(slot.point) {
            continue;
        }
        let rot = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing));
        let base = ground(slot.point) - origin + Vec3::Y * FLOOR;

        // Ground all countertop appliances & breakfast plates via `grounded_prop_y` onto the
        // measured `kit_counter_top` height so nothing hovers above domestic kitchen counters.
        let counter_top = kit_counter_top;
        let stove_top = kit_counter_top;
        match slot.kind {
            FixtureKind::CoffeeMachine => {
                let coffee_y =
                    crate::scene_kit::fixture_catalog::grounded_prop_y(counter_top, COFFEE_MACHINE);
                let moka_y =
                    crate::scene_kit::fixture_catalog::grounded_prop_y(counter_top, MOKA_POT);
                output.interior_imports.push(ImportedFixture {
                    path: COFFEE_MACHINE,
                    pose: Transform::from_translation(base + rot * Vec3::new(-0.18, coffee_y, 0.0))
                        .with_rotation(rot),
                });
                output.interior_imports.push(ImportedFixture {
                    path: MOKA_POT,
                    pose: Transform::from_translation(base + rot * Vec3::new(0.22, moka_y, 0.06))
                        .with_rotation(rot),
                });
            }
            FixtureKind::Stove => {
                let moka_y =
                    crate::scene_kit::fixture_catalog::grounded_prop_y(stove_top, MOKA_POT);
                output.interior_imports.push(ImportedFixture {
                    path: MOKA_POT,
                    pose: Transform::from_translation(base + rot * Vec3::new(0.14, moka_y, -0.05))
                        .with_rotation(rot),
                });
            }
            FixtureKind::Toaster => {
                let plate_y = crate::scene_kit::fixture_catalog::grounded_prop_y(
                    counter_top,
                    BREAKFAST_PLATE,
                );
                output.interior_imports.push(ImportedFixture {
                    path: BREAKFAST_PLATE,
                    pose: Transform::from_translation(base + rot * Vec3::new(-0.12, plate_y, 0.04))
                        .with_rotation(rot),
                });
            }
            FixtureKind::Radio => {
                output.cutaway.surface_oriented_box(
                    base + Vec3::Y * 0.39,
                    Vec3::new(0.56, 0.78, 0.44),
                    rot,
                    color([0.46, 0.33, 0.22], 1.0),
                    Surface::Oak,
                );
                let radio_y =
                    crate::scene_kit::fixture_catalog::grounded_prop_y(0.78, RADIO_FIXTURE);
                output.interior_imports.push(ImportedFixture {
                    path: RADIO_FIXTURE,
                    pose: Transform::from_translation(base + rot * Vec3::new(0.0, radio_y, 0.0))
                        .with_rotation(rot),
                });
            }
            FixtureKind::DiningTable => {
                let has_r2_table = matches!(
                    r2_venue,
                    Some(
                        R2VenueKind::Restaurant
                            | R2VenueKind::PartyHall
                            | R2VenueKind::KaraokeLounge
                    )
                );
                if has_r2_table {
                    output.interior_imports.push(ImportedFixture {
                        path: RESTAURANT_TABLE,
                        pose: Transform::from_translation(base).with_rotation(rot),
                    });
                    for side in [-1.0_f32, 1.0_f32] {
                        let chair_rot = rot
                            * Quat::from_rotation_y(if side < 0.0 {
                                std::f32::consts::FRAC_PI_2
                            } else {
                                -std::f32::consts::FRAC_PI_2
                            });
                        output.interior_imports.push(ImportedFixture {
                            path: "kits/models/home-activity-dining-chair.glb",
                            pose: Transform::from_translation(
                                base + rot * Vec3::new(side * 0.72, 0.0, 0.0),
                            )
                            .with_rotation(chair_rot),
                        });
                    }
                }
                let plate_y = if has_r2_table { 0.76 } else { kit_table_top };
                if has_r2_table {
                    // `v37` Curated Brasserie Table Setting: woven ivory table runner, paired
                    // facing ceramic place settings, stoneware mug & bottle/carafe/lamp centerpiece!
                    output.cutaway.surface_oriented_box(
                        base + Vec3::Y * (plate_y + 0.004),
                        Vec3::new(0.84, 0.008, 0.36),
                        rot,
                        color([0.93, 0.89, 0.82], 1.0),
                        Surface::CinemaCloth,
                    );
                    for side in [-0.26_f32, 0.26] {
                        output.interior_imports.push(ImportedFixture {
                            path: BREAKFAST_PLATE,
                            pose: Transform::from_translation(
                                base + rot * Vec3::new(side, plate_y + 0.008, 0.0),
                            )
                            .with_rotation(rot)
                            .with_scale(Vec3::splat(0.68)),
                        });
                    }
                    let h = hash_point(seed ^ 0x7a1b, slot.point);
                    let mug = if h.is_multiple_of(2) {
                        "kits/models/pottery-mug-celadon.glb"
                    } else {
                        "kits/models/pottery-mug-ochre.glb"
                    };
                    output.interior_imports.push(ImportedFixture {
                        path: mug,
                        pose: Transform::from_translation(
                            base + rot * Vec3::new(-0.18, plate_y + 0.008, 0.16),
                        )
                        .with_rotation(rot * Quat::from_rotation_y(0.4))
                        .with_scale(Vec3::splat(0.60)),
                    });
                    let accent = match h % 4 {
                        0 => VIGNETTE_SERVICE_CARAFE,
                        1 => "kits/models/sku_archetypes/wine_bottle.glb",
                        2 => "kits/models/survey-lamp.glb",
                        _ => VIGNETTE_LIVING_GREENERY,
                    };
                    let gy =
                        crate::scene_kit::fixture_catalog::grounded_prop_y(plate_y + 0.008, accent);
                    let accent_scale = if accent.contains("survey-lamp") {
                        0.44
                    } else if accent.contains("wine_bottle") {
                        0.92
                    } else {
                        0.84
                    };
                    output.interior_imports.push(ImportedFixture {
                        path: accent,
                        pose: Transform::from_translation(base + rot * Vec3::new(0.06, gy, -0.10))
                            .with_rotation(rot * Quat::from_rotation_y((h as f32) * 0.45))
                            .with_scale(Vec3::splat(accent_scale)),
                    });
                    // Anchor warm woven wool hearth rug beneath alternating restaurant dining islands
                    if h.is_multiple_of(3) {
                        output.interior_imports.push(ImportedFixture {
                            path: "kits/models/parlor-hearth-rug.glb",
                            pose: Transform::from_translation(base + Vec3::Y * 0.004)
                                .with_rotation(rot)
                                .with_scale(Vec3::splat(2.15)),
                        });
                    }
                } else {
                    output.interior_imports.push(ImportedFixture {
                        path: BREAKFAST_PLATE,
                        pose: Transform::from_translation(base + Vec3::Y * plate_y)
                            .with_rotation(rot),
                    });
                }
            }
            FixtureKind::GymEquipment => {
                let row_flip = if (slot.point.x + slot.point.y).rem_euclid(2) == 0 {
                    Quat::IDENTITY
                } else {
                    Quat::from_rotation_y(std::f32::consts::PI)
                };
                output.cutaway.surface_oriented_box(
                    base + Vec3::Y * 0.012,
                    Vec3::new(2.2, 0.024, 1.8),
                    rot,
                    color([0.16, 0.18, 0.21], 1.0),
                    Surface::Oak,
                );
                output.interior_imports.push(ImportedFixture {
                    path: GYM_EQUIPMENT,
                    pose: Transform::from_translation(base).with_rotation(rot * row_flip),
                });
            }
            FixtureKind::KaraokeStage => {
                // Seat karaoke booth squarely atop the 0.16 m dais (was sinking 0.16 m at floor Y).
                output.interior_imports.push(ImportedFixture {
                    path: KARAOKE_BOOTH,
                    pose: Transform::from_translation(base + Vec3::Y * 0.16).with_rotation(rot),
                });
                output.cutaway.surface_oriented_box(
                    base + rot * Vec3::new(0.0, 0.08, 0.0),
                    Vec3::new(2.5, 0.16, 1.7),
                    rot,
                    color([0.32, 0.19, 0.25], 1.0),
                    Surface::Oak,
                );
                // Front brass-trimmed access step & side wedge monitor speakers + mic stand.
                output.cutaway.surface_oriented_box(
                    base + rot * Vec3::new(0.0, 0.04, 0.96),
                    Vec3::new(1.4, 0.08, 0.26),
                    rot,
                    color([0.52, 0.40, 0.26], 1.0),
                    Surface::Oak,
                );
                for sx in [-0.95_f32, 0.95_f32] {
                    output.cutaway.surface_oriented_box(
                        base + rot * Vec3::new(sx, 0.30, 0.56),
                        Vec3::new(0.36, 0.28, 0.28),
                        rot,
                        color([0.14, 0.15, 0.18], 1.0),
                        Surface::Oak,
                    );
                }
                output.cutaway.surface_oriented_box(
                    base + rot * Vec3::new(0.0, 0.80, 0.42),
                    Vec3::new(0.03, 1.28, 0.03),
                    rot,
                    color([0.78, 0.80, 0.84], 1.0),
                    Surface::Oak,
                );
                output.cutaway.surface_oriented_box(
                    base + rot * Vec3::new(0.0, 0.96, -0.58),
                    Vec3::new(2.15, 1.62, 0.10),
                    rot,
                    color([0.38, 0.21, 0.32], 1.0),
                    Surface::Oak,
                );
                output.cutaway.surface_oriented_box(
                    base + rot * Vec3::new(0.0, 1.18, -0.52),
                    Vec3::new(1.28, 0.74, 0.04),
                    rot,
                    color([0.12, 0.13, 0.17], 1.0),
                    Surface::Oak,
                );
                output.cutaway.surface_oriented_box(
                    base + rot * Vec3::new(0.0, 1.18, -0.49),
                    Vec3::new(1.18, 0.64, 0.03),
                    rot,
                    color([0.36, 0.78, 0.86], 1.0),
                    Surface::Oak,
                );
            }
            FixtureKind::BarCounter
                if r2_venue.is_some()
                    || region.building_civic_archetype(plan.id)
                        == Some(worldgen::config::CivicArchetypeKind::Supermarket) =>
            {
                output.interior_imports.push(ImportedFixture {
                    path: COFFEE_MACHINE,
                    pose: Transform::from_translation(
                        base + rot * Vec3::new(-0.20, kit_counter_top, 0.0),
                    )
                    .with_rotation(rot),
                });
                let h = hash_point(seed ^ 0x5c3d, slot.point);
                let companion = if h.is_multiple_of(2) {
                    VIGNETTE_SERVICE_CARAFE
                } else {
                    VIGNETTE_PRESERVES_JAR
                };
                let cy =
                    crate::scene_kit::fixture_catalog::grounded_prop_y(kit_counter_top, companion);
                output.interior_imports.push(ImportedFixture {
                    path: companion,
                    pose: Transform::from_translation(base + rot * Vec3::new(0.24, cy, 0.04))
                        .with_rotation(rot),
                });
            }
            _ => {}
        }
    }

    // Domestic leisure props & SurfaceSocket-grounded editorial micro-vignettes (Report 15 §5).
    if matches!(
        plan.kind,
        BuildingKind::House | BuildingKind::Apartment | BuildingKind::Motel
    ) {
        for prop in plan.props.iter().filter(|p| {
            p.point.chunk() == coord
                && !mounted(p.point)
                && matches!(p.role, PropRole::Table | PropRole::Counter)
        }) {
            let room = plan
                .room_tiles
                .iter()
                .find(|&&(pt, _)| pt == prop.point)
                .map(|&(_, r)| r);
            let h = hash_point(seed, prop.point);
            let rot = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(prop.facing));
            let top_y = if prop.role == PropRole::Counter {
                kit_counter_top
            } else {
                kit_table_top
            };
            let floor_base = ground(prop.point) - origin + Vec3::Y * FLOOR;
            if matches!(
                room,
                Some(RoomKind::Living | RoomKind::Rest | RoomKind::Reading)
            ) {
                let path = if h & 1 == 0 {
                    HEADPHONES_PLAYER
                } else {
                    GAMING_HANDHELD
                };
                output.interior_imports.push(ImportedFixture {
                    path,
                    pose: Transform::from_translation(
                        floor_base + rot * Vec3::new(0.18, top_y, -0.06),
                    )
                    .with_rotation(rot),
                });
            }
            let vignette = match room {
                Some(RoomKind::Living | RoomKind::Reading) => Some(match (h >> 2) % 4 {
                    0 => VIGNETTE_LIVING_READING,
                    1 => VIGNETTE_LIVING_STONEWARE,
                    2 => VIGNETTE_LIVING_GREENERY,
                    _ => VIGNETTE_READING_LAMP,
                }),
                Some(RoomKind::Rest) => Some(match (h >> 2) % 3 {
                    0 => VIGNETTE_BEDROOM_CERAMIC,
                    1 => VIGNETTE_BEDROOM_READING,
                    _ => VIGNETTE_GUEST_WATER,
                }),
                Some(RoomKind::Kitchen) => Some(match (h >> 2) % 4 {
                    0 => VIGNETTE_SERVICE_CARAFE,
                    1 => VIGNETTE_PRESERVES_TRAY,
                    2 => VIGNETTE_PLACE_SETTING,
                    _ => VIGNETTE_WORKROOM_CERAMICS,
                }),
                _ => None,
            };
            if let Some(vpath) = vignette {
                let vy = crate::scene_kit::fixture_catalog::grounded_prop_y(top_y, vpath);
                let yaw = ((h >> 5) & 7) as f32 * 0.32;
                output.interior_imports.push(ImportedFixture {
                    path: vpath,
                    pose: Transform::from_translation(
                        floor_base + rot * Vec3::new(-0.18, vy, 0.05),
                    )
                    .with_rotation(rot * Quat::from_rotation_y(yaw)),
                });
            }
        }
    }

    // `v37` Living-World Non-R2 Civic Building ArchViz Dressing: stacked monographs, tabletop
    // ceramic sculptures, scaled parlor lamps, stoneware mugs & potted ficus/citrus greenery!
    // Guarded strictly with `r2_venue.is_none()` so R2 hospitality tables (e.g. Restaurant hosted
    // in a Civic shell) never receive duplicate tabletop clutter or oversized furniture.
    if plan.kind == BuildingKind::Civic && r2_venue.is_none() {
        for prop in plan.props.iter().filter(|p| {
            p.point.chunk() == coord
                && !mounted(p.point)
                && matches!(p.role, PropRole::Table | PropRole::Counter)
        }) {
            let h = hash_point(seed ^ 0xc17c, prop.point);
            let rot = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(prop.facing));
            let top_y = if prop.role == PropRole::Counter {
                kit_counter_top
            } else {
                kit_table_top
            };
            let floor_base = ground(prop.point) - origin + Vec3::Y * FLOOR;
            let (accent, accent_scale) = match h % 3 {
                0 => (VIGNETTE_LIVING_READING, 1.0_f32),
                1 => ("kits/models/pottery-display64-book-form.glb", 0.72),
                _ => (VIGNETTE_READING_LAMP, 0.56),
            };
            let ay = crate::scene_kit::fixture_catalog::grounded_prop_y(top_y, accent);
            output.interior_imports.push(ImportedFixture {
                path: accent,
                pose: Transform::from_translation(floor_base + rot * Vec3::new(-0.18, ay, 0.04))
                    .with_rotation(rot * Quat::from_rotation_y(0.28))
                    .with_scale(Vec3::splat(accent_scale)),
            });
            if h.is_multiple_of(2) {
                output.interior_imports.push(ImportedFixture {
                    path: "kits/models/pottery-mug-indigo.glb",
                    pose: Transform::from_translation(
                        floor_base + rot * Vec3::new(0.22, top_y, -0.08),
                    )
                    .with_rotation(rot)
                    .with_scale(Vec3::splat(0.60)),
                });
            }
        }
        if let Some(floor) = plan.resolved_storeys.as_deref().and_then(|s| s.floor(0)) {
            let open_cells: Vec<_> = floor
                .cells
                .iter()
                .filter(|c| {
                    c.point.chunk() == coord
                        && matches!(c.kind, FloorCellKind::Room(_))
                        && c.point != plan.door
                        && !fixtures.iter().any(|f| f.point == c.point)
                        && !plan.props.iter().any(|p| p.point == c.point)
                })
                .collect();
            if let Some(c_min) = open_cells
                .iter()
                .min_by_key(|c| (c.point.x + c.point.y, c.point.x))
            {
                let cbase = ground(c_min.point) - origin + Vec3::Y * FLOOR;
                output.interior_imports.push(ImportedFixture {
                    path: "kits/models/houseplant-ficus.glb",
                    pose: Transform::from_translation(cbase + Vec3::new(-0.14, 0.0, -0.14))
                        .with_scale(Vec3::splat(0.95)),
                });
            }
            if let Some(c_max) = open_cells
                .iter()
                .max_by_key(|c| (c.point.x + c.point.y, c.point.x))
            {
                let cbase = ground(c_max.point) - origin + Vec3::Y * FLOOR;
                output.interior_imports.push(ImportedFixture {
                    path: "kits/models/houseplant-orange.glb",
                    pose: Transform::from_translation(cbase + Vec3::new(0.14, 0.0, 0.14))
                        .with_scale(Vec3::splat(1.75)),
                });
            }
        }
    }

    // Accent gallery ficus + second diagonal potted ficus tucked cleanly into R2 hospitality corners!
    if matches!(
        r2_venue,
        Some(R2VenueKind::Restaurant | R2VenueKind::PartyHall | R2VenueKind::KaraokeLounge)
    ) && let Some(floor) = plan.resolved_storeys.as_deref().and_then(|s| s.floor(0))
    {
        let open_cells: Vec<_> = floor
            .cells
            .iter()
            .filter(|c| {
                c.point.chunk() == coord
                    && matches!(c.kind, FloorCellKind::Room(_))
                    && c.point != plan.door
                    && !fixtures.iter().any(|f| f.point == c.point)
                    && !plan.props.iter().any(|p| p.point == c.point)
            })
            .collect();
        if let Some(corner) = open_cells
            .iter()
            .min_by_key(|c| (c.point.x + c.point.y, c.point.x, c.point.y))
        {
            let cbase = ground(corner.point) - origin + Vec3::Y * FLOOR;
            output.interior_imports.push(ImportedFixture {
                path: VIGNETTE_GALLERY_FICUS,
                pose: Transform::from_translation(cbase + Vec3::new(-0.16, 0.0, -0.16)),
            });
        }
        if let Some(far_corner) = open_cells
            .iter()
            .max_by_key(|c| (c.point.x + c.point.y, c.point.x, c.point.y))
        {
            let cbase = ground(far_corner.point) - origin + Vec3::Y * FLOOR;
            output.interior_imports.push(ImportedFixture {
                path: "kits/models/houseplant-orange.glb",
                pose: Transform::from_translation(cbase + Vec3::new(0.16, 0.0, 0.16))
                    .with_scale(Vec3::splat(1.22)),
            });
        }
    }

    // Parked bicycle outside deterministic subset of residences, shops, and R2 venues.
    if lod == Lod::Near
        && plan.door.chunk() == coord
        && (r2_venue.is_some()
            || (matches!(
                plan.kind,
                BuildingKind::House | BuildingKind::Apartment | BuildingKind::Shop
            ) && hash_point(seed, plan.id).is_multiple_of(3)))
    {
        let side = ((hash_point(seed ^ 0x55, plan.door) & 1) as f32) * 2.0 - 1.0;
        let rot = Quat::from_rotation_y(FRAC_PI_2 * side);
        let door_pos = ground(plan.door) - origin + Vec3::Y * FLOOR;
        output.exterior_imports.push(ImportedFixture {
            path: BICYCLE_PARKED,
            pose: Transform::from_translation(door_pos + Vec3::new(side * 1.4, 0.0, 0.85))
                .with_rotation(rot),
        });
    }
}

/// Emit full-height far (north/west) plastered interior cutaway walls, low foreground (south/east)
/// knee curbs, themed floor zone mats, and (on upper floors) an opaque sub-floor stairwell well so
/// thin-edge `venues_v2` interiors enclose paintings, stairs, and multi-row furnishings cleanly.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_r2_venue_cutaway_walls(
    batch: &mut Batch,
    floor: &FloorPlan,
    origin: Vec3,
    base_y: f32,
    kind: R2VenueKind,
    is_upper_floor: bool,
    door: Point,
    only_chunk: Option<ChunkCoord>,
) {
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
    for cell in &floor.cells {
        min_x = min_x.min(cell.point.x);
        max_x = max_x.max(cell.point.x);
        min_y = min_y.min(cell.point.y);
        max_y = max_y.max(cell.point.y);
    }
    if min_x > max_x || min_y > max_y {
        return;
    }
    let (wall_rgb, wainscot_rgb, cap_rgb, mat_rgb) = match kind {
        R2VenueKind::Restaurant => (
            [0.83, 0.76, 0.66],
            [0.44, 0.30, 0.21],
            [0.26, 0.22, 0.19],
            [0.54, 0.25, 0.22],
        ),
        R2VenueKind::Gym => (
            [0.77, 0.80, 0.83],
            [0.34, 0.40, 0.46],
            [0.22, 0.25, 0.29],
            [0.26, 0.34, 0.40],
        ),
        R2VenueKind::KaraokeLounge => (
            [0.38, 0.32, 0.44],
            [0.56, 0.42, 0.26],
            [0.20, 0.17, 0.24],
            [0.32, 0.20, 0.34],
        ),
        R2VenueKind::PartyHall => (
            [0.85, 0.81, 0.73],
            [0.48, 0.35, 0.24],
            [0.25, 0.22, 0.19],
            [0.46, 0.31, 0.24],
        ),
        R2VenueKind::SportsCourt => (
            [0.78, 0.81, 0.77],
            [0.35, 0.44, 0.36],
            [0.22, 0.26, 0.23],
            [0.64, 0.48, 0.30],
        ),
    };
    let h = 3.24_f32;
    let curb_h = 0.42_f32;
    let t = 0.18_f32;
    let frame_col = color([0.28, 0.23, 0.18], 1.0);
    let glass_col = color([0.36, 0.48, 0.56], 1.0);
    let well_floor_col = color([0.46, 0.43, 0.39], 1.0);
    let well_wall_col = color([0.52, 0.49, 0.44], 1.0);

    for cell in &floor.cells {
        let p = cell.point;
        if only_chunk.is_some_and(|c| p.chunk() != c) {
            continue;
        }
        let tile_base = ground(p) - origin + Vec3::Y * base_y;
        // Subtle recessed floor mat accent spanning the interior hall (leaving a 2-tile border).
        if cell.kind != FloorCellKind::Opening
            && p.x >= min_x + 2
            && p.x <= max_x - 2
            && p.y >= min_y + 3
            && p.y <= max_y - 2
        {
            batch.surface_box(
                tile_base + Vec3::Y * 0.012,
                Vec3::new(0.99, 0.014, 0.99),
                color(mat_rgb, 1.0),
                Surface::Oak,
            );
        }
        // North far perimeter wall (full height with door opening and periodic framed windows).
        if p.y == min_y {
            let z = tile_base.z - 0.5 + t * 0.5;
            let is_door = !is_upper_floor && p == door;
            let has_window =
                !is_door && p.x > min_x + 1 && p.x < max_x - 1 && (p.x - min_x).rem_euclid(4) == 2;
            if is_door {
                batch.surface_box(
                    Vec3::new(tile_base.x, base_y + 2.74, z),
                    Vec3::new(1.02, 1.00, t),
                    color(wall_rgb, 1.0),
                    Surface::UpperLimewash,
                );
                for sx in [-0.46_f32, 0.46] {
                    batch.surface_box(
                        Vec3::new(tile_base.x + sx, base_y + 1.12, z),
                        Vec3::new(0.10, 2.24, t + 0.04),
                        frame_col,
                        Surface::Sheet,
                    );
                }
            } else if has_window {
                batch.surface_box(
                    Vec3::new(tile_base.x, base_y + 0.52, z),
                    Vec3::new(1.02, 1.04, t),
                    color(wainscot_rgb, 1.0),
                    Surface::Oak,
                );
                batch.surface_box(
                    Vec3::new(tile_base.x, base_y + 1.76, z),
                    Vec3::new(0.92, 1.38, t * 0.45),
                    glass_col,
                    Surface::FacadeGlass,
                );
                batch.surface_box(
                    Vec3::new(tile_base.x, base_y + 1.06, z),
                    Vec3::new(1.04, 0.09, t + 0.06),
                    frame_col,
                    Surface::Sheet,
                );
                batch.surface_box(
                    Vec3::new(tile_base.x, base_y + 2.46, z),
                    Vec3::new(1.04, 0.09, t + 0.06),
                    frame_col,
                    Surface::Sheet,
                );
                batch.surface_box(
                    Vec3::new(tile_base.x, base_y + 2.86, z),
                    Vec3::new(1.02, 0.76, t),
                    color(wall_rgb, 1.0),
                    Surface::UpperLimewash,
                );
            } else {
                batch.surface_box(
                    Vec3::new(tile_base.x, base_y + 0.48, z),
                    Vec3::new(1.02, 0.96, t),
                    color(wainscot_rgb, 1.0),
                    Surface::Oak,
                );
                batch.surface_box(
                    Vec3::new(tile_base.x, base_y + 2.10, z),
                    Vec3::new(1.02, 2.28, t),
                    color(wall_rgb, 1.0),
                    Surface::UpperLimewash,
                );
            }
            batch.surface_box(
                Vec3::new(tile_base.x, base_y + h + 0.04, z),
                Vec3::new(1.04, 0.08, t + 0.04),
                color(cap_rgb, 1.0),
                Surface::Oak,
            );
            // On upper storeys, extend an opaque interior wall face downward behind the north edge
            // so sightlines down through a stairwell opening never look straight onto outdoor grass.
            if is_upper_floor && p.x <= min_x + 8 {
                batch.surface_box(
                    Vec3::new(tile_base.x, base_y - h * 0.5, z),
                    Vec3::new(1.04, h, t),
                    well_wall_col,
                    Surface::UpperLimewash,
                );
            }
        }
        // West far perimeter wall (full height with periodic framed windows).
        if p.x == min_x {
            let x = tile_base.x - 0.5 + t * 0.5;
            let has_window = p.y > min_y + 1 && p.y < max_y - 1 && (p.y - min_y).rem_euclid(4) == 2;
            if has_window {
                batch.surface_box(
                    Vec3::new(x, base_y + 0.52, tile_base.z),
                    Vec3::new(t, 1.04, 1.02),
                    color(wainscot_rgb, 1.0),
                    Surface::Oak,
                );
                batch.surface_box(
                    Vec3::new(x, base_y + 1.76, tile_base.z),
                    Vec3::new(t * 0.45, 1.38, 0.92),
                    glass_col,
                    Surface::FacadeGlass,
                );
                batch.surface_box(
                    Vec3::new(x, base_y + 1.06, tile_base.z),
                    Vec3::new(t + 0.06, 0.09, 1.04),
                    frame_col,
                    Surface::Sheet,
                );
                batch.surface_box(
                    Vec3::new(x, base_y + 2.46, tile_base.z),
                    Vec3::new(t + 0.06, 0.09, 1.04),
                    frame_col,
                    Surface::Sheet,
                );
                batch.surface_box(
                    Vec3::new(x, base_y + 2.86, tile_base.z),
                    Vec3::new(t, 0.76, 1.02),
                    color(wall_rgb, 1.0),
                    Surface::UpperLimewash,
                );
            } else {
                batch.surface_box(
                    Vec3::new(x, base_y + 0.48, tile_base.z),
                    Vec3::new(t, 0.96, 1.02),
                    color(wainscot_rgb, 1.0),
                    Surface::Oak,
                );
                batch.surface_box(
                    Vec3::new(x, base_y + 2.10, tile_base.z),
                    Vec3::new(t, 2.28, 1.02),
                    color(wall_rgb, 1.0),
                    Surface::UpperLimewash,
                );
            }
            batch.surface_box(
                Vec3::new(x, base_y + h + 0.04, tile_base.z),
                Vec3::new(t + 0.04, 0.08, 1.04),
                color(cap_rgb, 1.0),
                Surface::Oak,
            );
            if is_upper_floor && p.y <= min_y + 5 {
                batch.surface_box(
                    Vec3::new(x, base_y - h * 0.5, tile_base.z),
                    Vec3::new(t, h, 1.04),
                    well_wall_col,
                    Surface::UpperLimewash,
                );
            }
        }
        // Low cutaway foreground rims along south and east sides.
        if p.y == max_y {
            let z = tile_base.z + 0.5 - t * 0.5;
            batch.surface_box(
                Vec3::new(tile_base.x, base_y + curb_h * 0.5, z),
                Vec3::new(1.02, curb_h, t),
                color(cap_rgb, 1.0),
                Surface::Oak,
            );
        }
        if p.x == max_x {
            let x = tile_base.x + 0.5 - t * 0.5;
            batch.surface_box(
                Vec3::new(x, base_y + curb_h * 0.5, tile_base.z),
                Vec3::new(t, curb_h, 1.02),
                color(cap_rgb, 1.0),
                Surface::Oak,
            );
        }
        // Opaque sub-floor lobby slab beneath upper-storey stairwell openings.
        if is_upper_floor && cell.kind == FloorCellKind::Opening {
            batch.surface_box(
                Vec3::new(tile_base.x, base_y - h + 0.06, tile_base.z),
                Vec3::new(3.2, 0.14, 3.2),
                well_floor_col,
                Surface::Oak,
            );
        }
    }
}
