//! Cinema upholstery and projected reel, teller windows and safe-deposit drawers.
use super::*;
#[path = "public_venue/enclosure.rs"]
mod enclosure;
#[path = "public_venue/foyer.rs"]
pub(super) mod foyer;
#[path = "public_venue/twin.rs"]
mod twin;
#[path = "public_venue/twin_enclosure.rs"]
mod twin_enclosure;
#[path = "public_venue/twin_projection.rs"]
mod twin_projection;
#[path = "public_venue/twin_sight.rs"]
mod twin_sight;
pub(crate) fn install(app: &mut App) {
    app.add_plugins(MaterialPlugin::<twin_sight::CinemaShade>::default());
}
pub(in crate::assembly_view) use twin::occupant_offset;
pub(crate) use twin_enclosure::update as enclose_twin;
pub(crate) use twin_projection::project as project_twin;

#[derive(Clone, Copy, PartialEq)]
pub(in crate::assembly_view) enum Venue {
    Bank,
    CompactCinema,
    TwinCinema,
    ProjectionBooth,
    NeighborhoodCinema,
    NeighborhoodBooth,
}

impl Venue {
    pub(in crate::assembly_view) fn for_building(building: &BuildingPlan) -> Option<Self> {
        Some(match building.civic_venue()? {
            CivicVenue::Bank => Self::Bank,
            CivicVenue::Cinema if worldgen::regional::venue::twin::is_twin(building) => {
                Self::TwinCinema
            }
            CivicVenue::Cinema
                if worldgen::regional::venue::neighborhood::is_neighborhood(building) =>
            {
                Self::NeighborhoodCinema
            }
            CivicVenue::Cinema => Self::CompactCinema,
        })
    }

    pub(in crate::assembly_view) fn at_floor(self, level: i8) -> Self {
        match self {
            Self::TwinCinema | Self::ProjectionBooth if level == 1 => Self::ProjectionBooth,
            Self::TwinCinema | Self::ProjectionBooth => Self::TwinCinema,
            Self::NeighborhoodCinema | Self::NeighborhoodBooth if level == 1 => {
                Self::NeighborhoodBooth
            }
            Self::NeighborhoodCinema | Self::NeighborhoodBooth => Self::NeighborhoodCinema,
            venue => venue,
        }
    }
}
use bevy::math::Affine2;
pub(crate) use enclosure::update as enclosure;
use worldgen::regional::CivicVenue;

pub(super) fn bank_window_bay(axis: i32) -> bool {
    axis.rem_euclid(5) < 3
}

pub(super) fn fixture(
    venue: Option<Venue>,
    mesh: &mut Batch,
    room: RoomKind,
    slot: &worldgen::PropSlot,
    origin: Vec3,
) -> bool {
    let Some(venue) = venue else { return false };
    if matches!(
        venue,
        Venue::TwinCinema
            | Venue::ProjectionBooth
            | Venue::NeighborhoodCinema
            | Venue::NeighborhoodBooth
    ) {
        return twin::fixture(
            mesh,
            room,
            slot,
            origin,
            matches!(venue, Venue::ProjectionBooth | Venue::NeighborhoodBooth),
            matches!(venue, Venue::NeighborhoodCinema | Venue::NeighborhoodBooth),
        );
    }
    let rot = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing));
    let mut block = |p: [f32; 3], dims: [f32; 3], rgb: [u8; 3]| {
        mesh.surface_oriented_box(
            origin + rot * Vec3::from_array(p),
            Vec3::from_array(dims),
            rot,
            Color::srgb_u8(rgb[0], rgb[1], rgb[2])
                .to_linear()
                .to_f32_array(),
            Surface::Concrete,
        )
    };
    let walnut = [92, 63, 43];
    let brass = [182, 151, 93];
    let black = [40, 42, 40];
    let red = [132, 44, 46];
    match (venue, room, slot.role) {
        (Venue::Bank, _, PropRole::DepositBox) => {
            block([0., 0.79, 0.], [0.96, 1.58, 0.58], black);
            for row in 0..6 {
                for col in [-1., 1.] {
                    let x = col * 0.227;
                    let y = 0.19 + row as f32 * 0.237;
                    block([x, y, -0.304], [0.44, 0.218, 0.033], [126, 132, 127]);
                    block([x - 0.09, y, -0.33], [0.085, 0.043, 0.029], brass);
                    block([x + 0.10, y, -0.33], [0.071, 0.052, 0.014], [224, 215, 182]);
                }
            }
        }
        (Venue::Bank, RoomKind::Service, PropRole::Counter) => {
            block([0., 0.49, 0.], [0.99, 0.98, 0.65], walnut);
            block([0., 1.02, -0.01], [1., 0.085, 0.77], [179, 167, 140]);
            for x in [-0.43, 0.43] {
                block([x, 1.41, 0.19], [0.036, 0.75, 0.037], brass);
            }
            for y in [1.25, 1.77] {
                block([0., y, 0.19], [0.90, 0.033, 0.035], brass);
            }
            for x in [-0.26, -0.09, 0.09, 0.26] {
                block([x, 1.51, 0.19], [0.018, 0.51, 0.021], brass);
            }
        }
        (Venue::CompactCinema, RoomKind::Meeting, PropRole::Table) => {
            // Compact projection console. Its working side faces the public aisle.
            block([0., 0.50, 0.], [0.69, 1.0, 0.71], [71, 77, 73]);
            block([0., 1.19, 0.08], [0.36, 0.37, 0.44], black);
            block([0., 1.22, -0.193], [0.18, 0.18, 0.14], [122, 136, 128]);
            block([0., 1.22, -0.269], [0.125, 0.125, 0.022], [196, 212, 215]);
            for x in [-0.089, 0.089] {
                block([x, 1.023, -0.27], [0.083, 0.032, 0.055], brass);
            }
        }
        (Venue::CompactCinema, RoomKind::Meeting, PropRole::Chair) => {
            block([0., 0.21, 0.], [0.20, 0.42, 0.30], black);
            let velvet = [50, 69, 99];
            block([0., 0.48, 0.], [0.65, 0.13, 0.55], velvet);
            block([0., 0.83, 0.28], [0.65, 0.65, 0.12], velvet);
            block([0., 1.065, 0.198], [0.55, 0.105, 0.075], [61, 80, 109]);
            for x in [-0.35, 0.35] {
                block([x, 0.49, 0.], [0.064, 0.48, 0.41], black);
                block([x, 0.74, 0.], [0.091, 0.072, 0.52], walnut);
            }
        }
        (Venue::CompactCinema, _, PropRole::CinemaScreen) => {
            block([0., 1.70, 0.24], [4.84, 2.75, 0.12], black);
            block([0., 1.70, 0.16], [4.59, 2.53, 0.06], [181, 178, 162]);
            for x in [-2.61, 2.61] {
                for i in 0..4 {
                    block(
                        [x + i as f32 * 0.08 - 0.12, 1.56, 0.18],
                        [0.11, 3.02, 0.20 + (i % 2) as f32 * 0.08],
                        red,
                    );
                }
            }
        }
        _ => return false,
    }
    true
}

#[derive(Default)]
pub(crate) struct Projection {
    anchor: Option<(Point, Point)>,
    screen: Option<Entity>,
    material: Option<Handle<StandardMaterial>>,
    mesh: Option<Handle<Mesh>>,
    frame: Option<u32>,
}

/// A screen is present only while the occupied auditorium is visible. The
/// projector uses an original native wetland walk sampled at eight frames/s.
pub(crate) fn project(
    mut commands: Commands,
    expedition: Res<crate::Expedition>,
    time: Res<Time>,
    images: Res<AssetServer>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut current: Local<Projection>,
) {
    let world = &expedition.world;
    let screen = world
        .active_building_plan()
        .filter(|b| {
            world.player_level() == 0 && Venue::for_building(b) == Some(Venue::CompactCinema)
        })
        .and_then(|b| b.props.iter().find(|p| p.role == PropRole::CinemaScreen));
    let origin = expedition.render_origin;
    let anchor = screen.map(|s| (s.point, origin));
    if current.anchor != anchor {
        if let Some(e) = current.screen.take() {
            commands.entity(e).despawn();
        }
        current.anchor = anchor;
        if let Some(s) = screen {
            let rot = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(s.facing));
            let at = Vec3::new(
                (s.point.x - origin.x) as f32,
                FLOOR,
                (s.point.y - origin.y) as f32,
            ) + rot * Vec3::new(0., 1.70, 0.12);
            let material = current
                .material
                .get_or_insert_with(|| {
                    materials.add(StandardMaterial {
                        unlit: true,
                        base_color_texture: Some(images.load("kits/models/wetland-reel.jpg")),
                        ..default()
                    })
                })
                .clone();
            let plane = current
                .mesh
                .get_or_insert_with(|| meshes.add(Rectangle::new(4.52, 2.54)))
                .clone();
            current.screen = Some(
                commands
                    .spawn((
                        Mesh3d(plane),
                        MeshMaterial3d(material),
                        Transform::from_translation(at)
                            .with_rotation(rot * Quat::from_rotation_y(std::f32::consts::PI)),
                    ))
                    .id(),
            );
        }
    }
    if current.screen.is_none() {
        return;
    }
    let frame = (time.elapsed_secs_f64() * 8.) as u64 % 128;
    if current.frame != Some(frame as u32) {
        let scale = Vec2::new(1. / 16., 1. / 8.);
        let offset = Vec2::new((frame % 16) as f32, (frame / 16) as f32) * scale;
        if let Some(mut mat) = current.material.as_ref().and_then(|h| materials.get_mut(h)) {
            mat.uv_transform = Affine2::from_scale_angle_translation(scale, 0., offset);
        }
        current.frame = Some(frame as u32);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::regional::{
        RegionalWorld, TWIN_CINEMA_REGION_GENERATOR_VERSION, venue::twin as layout,
    };

    #[test]
    fn twin_cinema_projects_only_the_entered_hall_and_its_own_booth() {
        for seed in [42, 97] {
            let region =
                RegionalWorld::with_version(seed, TWIN_CINEMA_REGION_GENERATOR_VERSION).unwrap();
            let plan = region.twin_cinemas().next().unwrap();
            let halls = layout::screens(plan).unwrap();
            let floors = plan.resolved_storeys.as_ref().unwrap();
            for h in &halls {
                for anchor in [h.screen, h.projector] {
                    let floor = floors.floor(anchor.level).unwrap();
                    let room = floor.room_region(anchor.point, |_| true);
                    let (point, facing) =
                        twin_projection::operator_screen(&halls, &room, anchor.level).unwrap();
                    assert_eq!(point, h.screen.point);
                    assert_eq!(SIDES[usize::from(facing)], (-h.facing[0], -h.facing[1]));
                }
            }
            let public = floors.floor(0).unwrap().room_region(plan.door, |_| true);
            assert!(twin_projection::operator_screen(&halls, &public, 0).is_none());
        }
        let archived =
            RegionalWorld::with_version(97, TWIN_CINEMA_REGION_GENERATOR_VERSION - 1).unwrap();
        assert!(archived.twin_cinemas().next().is_none());
    }

    #[test]
    fn twin_cinema_pairs_have_two_cushions_inside_one_logical_tile() {
        let at = Vec3::new(3., 4., 5.);
        for facing in 0..4 {
            let slot = worldgen::PropSlot {
                point: Point::new(3, 5),
                facing,
                role: PropRole::Chair,
            };
            let rot = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing));
            let mut seats = Batch::default();
            assert!(twin::fixture(
                &mut seats,
                RoomKind::Meeting,
                &slot,
                at,
                false,
                false,
            ));
            assert!(seats.positions.is_empty());
            twin::seats(&mut seats, at, facing, slot.point, false);
            assert!(!seats.surface_quads.is_empty());
            let local: Vec<_> = seats
                .positions
                .iter()
                .map(|p| rot.inverse() * (Vec3::from_array(*p) - at))
                .collect();
            assert!(
                local
                    .iter()
                    .all(|v| v.x.abs() < 0.50 && v.z.abs() < 0.5 && v.y > 0. && v.y < 1.05)
            );
            let offsets: Vec<_> = [12, 13]
                .map(|id| rot.inverse() * twin::occupant_offset(facing, id))
                .into_iter()
                .collect();
            assert!((offsets[0].x + offsets[1].x).abs() < 1e-5);
            for center in offsets {
                for side in [-1., 1.] {
                    assert!(local.iter().any(|v| v.y > 0.90
                        && (v.x - center.x) * side > 0.15
                        && (v.x - center.x) * side < 0.21));
                }
            }
        }
    }

    #[test]
    fn neighborhood_seat_and_stage_fit_their_signed_frontage() {
        let at = Vec3::new(3., 4., 5.);
        for facing in 0..4 {
            let slot = worldgen::PropSlot {
                point: Point::new(3, 5),
                facing,
                role: PropRole::CinemaScreen,
            };
            let rot = Quat::from_rotation_y(-FRAC_PI_2 * f32::from(facing));
            let local = |p| rot.inverse() * (Vec3::from_array(p) - at);
            let mut seat = Batch::default();
            twin::seats(&mut seat, at, facing, slot.point, true);
            assert!(!seat.surface_quads.is_empty());
            let seats: Vec<_> = seat.positions.iter().copied().map(local).collect();
            assert!(
                seats
                    .iter()
                    .all(|p| { p.x.abs() < 0.4 && p.z.abs() < 0.5 && p.y >= -0.001 && p.y < 1.05 })
            );
            assert!(seats.iter().any(|p| p.y.abs() < 0.001));

            let mut stage = Batch::default();
            assert!(twin::fixture(
                &mut stage,
                RoomKind::Meeting,
                &slot,
                at,
                false,
                true,
            ));
            assert!(!stage.positions.is_empty());
            assert!(
                stage.positions.iter().copied().map(local).all(|p| {
                    p.x.abs() < 3.68 && p.z.abs() < 0.46 && p.y >= -0.001 && p.y < 0.27
                })
            );
        }
    }
}
