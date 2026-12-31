//! Airport pavement, glazed terminal sections and baggage under signed passenger custody.
use super::*;
use super::{
    VehicleCutawayLight, VehicleCutawayRoof, airport_passenger_hall as hall_view,
    compound_grocery::grocery_clerk, surfaces::SurfaceBatches, terrain_y,
};
use crate::{
    CAMERA_OFFSET, Expedition,
    character_cast::{Cc0PoseHint, CharacterAssetRegistry, SimCastActor},
    footfall_audio::Cue,
    sound,
};
use bevy::gltf::GltfAssetLabel;
use sandbox_world::{
    AirportAction, AirportContactKind, AirportTripPhase, VehicleCutawayKind, WORLD_TICK,
    inhabitants::Temperament,
    resident_dna::ResidentDNA,
    site_cast_sim::{ActorHeldProp, ActorPosture},
};
use worldgen::{
    furnishing::InteriorUse,
    regional::{
        AirportFixtureKind, AirportPassengerHall, AirportSurface, AirportTerminal, AirportTier,
        RegionalWorld,
    },
};

const CHECK_IN: &str = "kits/models/airport175-checkin.glb";
const CAROUSEL: &str = "kits/models/airport175-carousel.glb";
const GATE: &str = "kits/models/airport175-gate.glb";
const BENCH: &str = "kits/models/airport175-bench.glb";
const PLANE_INTERIOR: &str = "kits/models/airport175-commuter-aircraft-interior.glb";
const PLANE_ROOF: &str = "kits/models/airport175-commuter-aircraft-roof.glb";
const E175_INTERIOR: &str = "kits/models/airport175-regional-e175-interior.glb";
const E175_ROOF: &str = "kits/models/airport175-regional-e175-roof.glb";
const WORDMARK: &str = "kits/models/airport175-wordmark.glb";
const CHECK_IN_SIGN: &str = "kits/models/airport175-checkin-sign.glb";
const CLAIM_SIGN: &str = "kits/models/airport175-claim-sign.glb";
const GATES_SIGN: &str = "kits/models/airport175-gates-sign.glb";

const CANOPY: f32 = 4.65;
const METAL: [f32; 3] = [0.20, 0.29, 0.32];
const STONE: [f32; 3] = [0.70, 0.64, 0.53];
const TIMBER: [f32; 3] = [0.53, 0.36, 0.23];
const BLUE: [f32; 3] = [0.22, 0.39, 0.48];
const YELLOW: [f32; 3] = [0.92, 0.69, 0.26];

fn region(world: &Sandbox) -> Option<&RegionalWorld> {
    match world.worldgen() {
        WorldSource::Region(region) => Some(region),
        WorldSource::Expedition(_) => None,
    }
}

pub(crate) fn active(world: &Sandbox) -> Option<&AirportTerminal> {
    let region = region(world)?;
    let point = world.player();
    let (site, role) = region.airport_at(point)?;
    matches!(role, AirportSurface::Terminal(_)).then_some(site)
}

fn named(site: &AirportTerminal) -> &'static str {
    match site.tier {
        AirportTier::Municipal => "Municipal airfield",
        AirportTier::Regional => "Regional airport",
    }
}

fn heading(site: &AirportTerminal) -> Quat {
    Quat::from_rotation_y((site.inward[0] as f32).atan2(site.inward[1] as f32))
}

pub(super) fn draw_apron(world: &Sandbox, coord: ChunkCoord, lod: Lod, _geom: &mut ChunkGeometry) {
    let Some(region) = region(world) else { return };
    if lod == Lod::Far {
        return;
    }
    // Apron stands are spawned dynamically in `airport::sync` so their upper fuselage
    // (`PLANE_ROOF`) can be hidden cleanly by `VehicleCutawayRoof(Airplane)`.
    let _ = (region, coord);
}

fn airborne_aircraft_pose(world: &Sandbox, origin: Point) -> Option<(Transform, [f32; 2])> {
    let region = region(world)?;
    if let Some(trip) = world.airport_trip()
        && let (Some(orig), Some(dest)) = (
            region.airport(trip.origin),
            region.airport(trip.destination),
        )
    {
        let a = orig.stands.first().copied().unwrap_or(orig.id);
        let b = dest.stands.first().copied().unwrap_or(dest.id);
        let dx = (b.x - a.x) as f32;
        let dz = (b.y - a.y) as f32;
        let forward = if dx.abs() + dz.abs() > 0.1 {
            let len = dx.hypot(dz);
            [dx / len, dz / len]
        } else {
            [0.0, -1.0]
        };
        let p = world.player();
        let px = (p.x - origin.x) as f32;
        let pz = (p.y - origin.y) as f32;
        let cruise_y = terrain_y(world, origin, px, pz) + 18.0;
        let rot = Quat::from_rotation_y((-forward[0]).atan2(-forward[1]));
        return Some((
            Transform::from_xyz(px, cruise_y, pz).with_rotation(rot),
            forward,
        ));
    }
    let stand = region
        .airports()
        .first()
        .map(|ap| {
            if ap.stands.len() == 2
                && ap.stands[0].x.abs_diff(ap.stands[1].x) + ap.stands[0].y.abs_diff(ap.stands[1].y)
                    < 42
            {
                // Center single 35.79 m-span Boeing 737-800 on legacy v215 76 m apron and push 5 m aft of terminal eave.
                Point::new(
                    (ap.stands[0].x + ap.stands[1].x) / 2 + ap.inward[0] * 5,
                    (ap.stands[0].y + ap.stands[1].y) / 2 + ap.inward[1] * 5,
                )
            } else {
                ap.stands.first().copied().unwrap_or(ap.id)
            }
        })
        .unwrap_or(world.player());
    let site = region.airports().first();
    let fwd = site.map_or([0.0, -1.0], |s| {
        [-(s.inward[0] as f32), -(s.inward[1] as f32)]
    });
    let px = (stand.x - origin.x) as f32;
    let pz = (stand.y - origin.y) as f32;
    let cruise_y = terrain_y(world, origin, px, pz)
        + if world.flying() && world.airport_trip().is_some() {
            14.0
        } else {
            PAVEMENT_HEIGHT
        };
    let rot = site.map_or_else(|| Quat::from_rotation_y((-fwd[0]).atan2(-fwd[1])), heading);
    Some((
        Transform::from_xyz(px, cruise_y, pz).with_rotation(rot),
        fwd,
    ))
}

pub(crate) fn airplane_rider_position(world: &Sandbox, origin: Point) -> Option<Vec3> {
    if !world.flying() && world.inspect_vehicle_cutaway() != Some(VehicleCutawayKind::Airplane) {
        return None;
    }
    let (pose, _) = airborne_aircraft_pose(world, origin)?;
    Some(pose.translation + pose.rotation * Vec3::new(-1.42, 2.71, -6.52))
}

pub(crate) fn airplane_rider_forward(world: &Sandbox) -> Option<[f32; 2]> {
    if !world.flying() && world.inspect_vehicle_cutaway() != Some(VehicleCutawayKind::Airplane) {
        return None;
    }
    Some(airborne_aircraft_pose(world, Point::new(0, 0))?.1)
}

pub(super) fn draw_tile(
    geom: &mut ChunkGeometry,
    site: &AirportTerminal,
    role: AirportSurface,
    point: Point,
    origin: Point,
) {
    use AirportSurface::*;
    let local = site.local(point);
    let road = matches!(role, Drive | Curb | Runway);
    let at = ground(point) - ground(origin) + Vec3::Y * if road { 0.026 } else { PAVEMENT_HEIGHT };
    let (finish, tint) = match role {
        Terminal(_) | Walk => (Surface::FrontageBroomConcrete, [0.70, 0.70, 0.66]),
        Drive | Curb => (Surface::Asphalt, [0.38, 0.41, 0.41]),
        Apron | Taxiway => (Surface::ShopConcrete, [0.64, 0.65, 0.63]),
        Runway => (Surface::Asphalt, [0.39, 0.40, 0.39]),
    };
    let variation = 0.95 + unit(visual_sample(0x175, point)) * 0.10;
    let batch = if geom.habitat_trees {
        geom.ground_surfaces.with(finish)
    } else {
        &mut geom.ground
    };
    batch.horizontal(at, Vec2::ONE, color(tint, variation));
    let [x, z] = [local.x, local.y];
    let runway = site.local(site.runway.start);
    let [mark_x, mark_z, paint] = match role {
        Runway if z == runway.y && (x - runway.x).rem_euclid(30) < 12 => [1., 0.28, 1.],
        Runway
            if (z - runway.y).abs() < site.runway.width_metres / 2 - 1
                && (x.abs_diff(runway.x) < 4 || x.abs_diff(site.local(site.runway.end).x) < 4)
                && (z - runway.y).abs().rem_euclid(3) < 2 =>
        {
            [1., 0.72, 1.]
        }
        Taxiway if x == 0 => [0.16, 1., 0.],
        Apron
            if site.stands.iter().any(|&stand| {
                let s = site.local(stand);
                x == s.x && (s.y - 8..=s.y + 8).contains(&z)
            }) =>
        {
            [0.12, 1., 0.]
        }
        Walk if x.abs() <= 1 && (-8..=-4).contains(&z) => [0.54, 0.78, 1.],
        Curb if z == -4 => [1., 0.11, 0.],
        _ => return,
    };
    let tone = if paint > 0. {
        [0.87, 0.87, 0.77]
    } else {
        YELLOW
    };
    geom.decor.surface_oriented_box(
        at + Vec3::Y * 0.012,
        Vec3::new(mark_x, 0.004, mark_z),
        heading(site),
        color(tone, 1.),
        Surface::Concrete,
    );
}

pub(crate) fn interact(expedition: &mut Expedition) -> Option<AirportAction> {
    let world = &mut expedition.world;
    let action = if world.flying() {
        world.arrive_airport_flight()
    } else {
        match world.airport_contact()?.1 {
            AirportContactKind::CheckIn => world.airport_check_in(),
            AirportContactKind::Gate => world.board_airport_flight(),
            AirportContactKind::Claim => world.claim_airport_bag(),
        }
    };
    expedition.status = match action {
        AirportAction::CheckedIn => "Checked in. Follow the departures aisle to the gate.",
        AirportAction::Boarded => "Boarded. Your checked bag is travelling on the same flight.",
        AirportAction::Arrived => "Arrived. Follow the return corridor to baggage claim.",
        AirportAction::Claimed => "Collected the checked bag.",
        AirportAction::NotAtContact => "Stand in front of the staffed terminal contact.",
        AirportAction::NoDestination => "This airfield has no connecting flight.",
        AirportAction::AlreadyBooked => "Your current booking still has an open trip.",
        AirportAction::NoBooking => "Check in for a flight first.",
        AirportAction::WrongTerminal => "This contact belongs to another terminal.",
        AirportAction::InFlight | AirportAction::WaitingForArrival => "Flight in progress.",
        AirportAction::ArrivalOccupied => "Wait for the arrival passage to clear.",
    }
    .into();
    match action {
        AirportAction::CheckedIn => sound(expedition, Cue::BankPaper),
        AirportAction::Claimed => sound(expedition, Cue::BagRustle),
        AirportAction::Boarded | AirportAction::Arrived => {
            expedition.path.clear();
            expedition.camera_focus = None;
            expedition.camera_snap = true;
            sound(
                expedition,
                crate::footfall_audio::Surface::Metal.step(false),
            );
        }
        _ => {}
    }
    Some(action)
}

pub(crate) fn hint(world: &Sandbox) -> Option<String> {
    if world.flying() {
        let ticks = world.airport_ticks_to_arrival()?;
        let trip = world.airport_trip()?;
        let next = region(world)?.airport(trip.destination)?;
        return Some(if ticks == 0 {
            "Flight arrived   /   E disembarks".into()
        } else {
            let seconds = (ticks as f32 * WORLD_TICK.as_secs_f32()).ceil() as u64;
            format!(
                "In flight to {}   /   {seconds} s",
                named(next).to_lowercase()
            )
        });
    }
    let site = active(world)?;
    let trip = world.airport_trip();
    if let Some((_, contact)) = world.airport_contact() {
        let booked = trip.is_some_and(|trip| {
            trip.origin == site.id && trip.phase == AirportTripPhase::CheckedIn
        });
        return Some(match contact {
            AirportContactKind::CheckIn if booked => {
                "Bag checked   /   Follow departures to the gate".into()
            }
            AirportContactKind::CheckIn => "E checks in and hands over a bag".into(),
            AirportContactKind::Gate if booked => "E boards the connecting flight".into(),
            AirportContactKind::Gate => "Check in at the departures counter before boarding".into(),
            AirportContactKind::Claim => {
                if trip.is_some_and(|t| {
                    t.destination == site.id && matches!(t.phase, AirportTripPhase::Arrived { .. })
                }) {
                    "E collects your checked bag".into()
                } else if trip.is_some_and(|t| matches!(t.phase, AirportTripPhase::Claimed { .. }))
                {
                    "Bag collected   /   Follow ground transport".into()
                } else {
                    "Baggage claim".into()
                }
            }
        });
    }
    Some(
        trip.map_or("Check in at the departures counter", |t| match t.phase {
            AirportTripPhase::CheckedIn => "Bag checked   /   Follow departures to the gate",
            AirportTripPhase::Arrived { .. } => "Arrivals   /   Follow the signs to baggage claim",
            AirportTripPhase::Claimed { .. } => "Bag collected   /   Follow ground transport",
            AirportTripPhase::Flying { .. } => "Flight in progress",
        })
        .into(),
    )
}

pub(crate) fn title(world: &Sandbox) -> Option<&'static str> {
    if world.flying() {
        return Some("Connecting flight");
    }
    active(world).map(named)
}

pub(crate) fn details(world: &Sandbox) -> Option<String> {
    if world.flying() {
        return Some(format!(
            "Checked baggage aboard   /   Seed {}",
            world.seed()
        ));
    }
    let site = active(world)?;
    let real_scale = worldgen::regional::WorldFeatures::for_version(world.generation_version())
        .real_scale_transit;
    let (length, width) = site.tier.runway_for(real_scale);
    Some(format!(
        "Runway {length} m by {width} m   /   Seed {}",
        world.seed()
    ))
}

type SceneKey = (u64, Point, bool, [i32; 2], [bool; 6], bool, bool);

#[derive(Default)]
pub(crate) struct Scene {
    key: Option<SceneKey>,
    terminal: Option<Entity>,
    bag: Option<Entity>,
    glass: Option<Handle<StandardMaterial>>,
    aircraft: Vec<AircraftView>,
}

fn aircraft_seat_offsets(regional_jet: bool) -> [Vec3; 5] {
    if regional_jet {
        [
            Vec3::new(1.04, 2.36, -3.72),
            Vec3::new(-1.04, 2.36, -0.96),
            Vec3::new(0.56, 2.36, 1.80),
            Vec3::new(-0.42, 2.34, -11.60),
            Vec3::new(0.42, 2.34, -11.60),
        ]
    } else {
        [
            Vec3::new(1.42, 2.71, -6.52),
            Vec3::new(-0.50, 2.71, -3.76),
            Vec3::new(0.96, 2.71, -1.92),
            // Captain and first officer seated in the forward Boeing 737-800 flight deck.
            Vec3::new(-0.48, 2.69, -14.85),
            Vec3::new(0.48, 2.69, -14.85),
        ]
    }
}

/// Canonical `(posture, pose_hint)` for aircraft seats (`0..3` = cabin riders, `3..5` = flight-deck pilots).
#[inline]
pub(crate) fn aircraft_occupant_pose(slot: usize) -> (ActorPosture, Cc0PoseHint) {
    if slot >= 3 {
        (ActorPosture::SitTable, Cc0PoseHint::DriveVehicle)
    } else {
        (ActorPosture::SitTable, Cc0PoseHint::None)
    }
}

struct AircraftView {
    id: Point,
    regional_jet: bool,
    root: Entity,
    roof: Entity,
    occupants: [Option<Entity>; 5],
    occupant_visible: [bool; 5],
}

impl AircraftView {
    fn spawn_occupants(
        commands: &mut Commands,
        registry: Option<&CharacterAssetRegistry>,
        id: Point,
        pose: Transform,
        regional_jet: bool,
    ) -> [Option<Entity>; 5] {
        let Some(reg) = registry else {
            return [None; 5];
        };
        let seat_offsets = aircraft_seat_offsets(regional_jet);
        let yaw = grocery_clerk::neg_z_vehicle_forward_yaw_rad(pose);
        std::array::from_fn(|idx| {
            let seed_id = ((id.x as i64 as u64) << 32)
                ^ (id.y as i64 as u64)
                ^ (0x4149_5200 + (idx as u64) * 37);
            let is_pilot = idx >= 3;
            let dna = if is_pilot {
                grocery_clerk::role_dna(seed_id, "Aircraft Pilot", InteriorUse::Service)
            } else {
                let age = (22 + ((seed_id.wrapping_mul(37)) % 44)) as u8;
                ResidentDNA::from_stable_id(seed_id, age, Temperament::Steady)
            };
            let (posture, pose_hint) = aircraft_occupant_pose(idx);
            let world_pos = pose.transform_point(seat_offsets[idx]);
            let visibility = if is_pilot {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            Some(grocery_clerk::spawn_transit_cc0_actor(
                commands,
                reg,
                format!("AircraftOccupantCC0_{idx}_{seed_id}"),
                format!("aircraft_occupant_{idx}_{seed_id}"),
                seed_id,
                dna,
                world_pos,
                yaw,
                posture,
                pose_hint,
                ActorHeldProp::None,
                is_pilot,
                idx as f32 * 0.29,
                0.0,
                visibility,
            ))
        })
    }

    fn spawn(
        commands: &mut Commands,
        server: &AssetServer,
        registry: Option<&CharacterAssetRegistry>,
        id: Point,
        pose: Transform,
        regional_jet: bool,
    ) -> Self {
        let (body_asset, roof_asset) = if regional_jet {
            (E175_INTERIOR, E175_ROOF)
        } else {
            (PLANE_INTERIOR, PLANE_ROOF)
        };
        let root = commands
            .spawn((
                WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(body_asset))),
                pose,
                Visibility::Inherited,
            ))
            .id();
        let roof = commands
            .spawn((
                WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(roof_asset))),
                VehicleCutawayRoof(VehicleCutawayKind::Airplane),
                Transform::IDENTITY,
                Visibility::Inherited,
                ChildOf(root),
            ))
            .id();
        let light_y = if regional_jet { 3.75 } else { 4.35 };
        for z in [-8.5_f32, -2.5, 3.5] {
            commands.spawn((
                VehicleCutawayLight(VehicleCutawayKind::Airplane),
                PointLight {
                    color: Color::srgb(1.0, 0.96, 0.88),
                    intensity: 0.0,
                    range: 13.0,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_xyz(0.0, light_y, z),
                ChildOf(root),
            ));
        }
        let occupants = Self::spawn_occupants(commands, registry, id, pose, regional_jet);
        Self {
            id,
            regional_jet,
            root,
            roof,
            occupants,
            occupant_visible: [false, false, false, true, true],
        }
    }

    fn despawn(self, commands: &mut Commands) {
        commands.entity(self.root).despawn();
        for ent in self.occupants.into_iter().flatten() {
            commands.entity(ent).despawn();
        }
    }
}

struct TerminalView<'a> {
    site: &'a AirportTerminal,
    hall: Option<&'a AirportPassengerHall>,
    turn: Quat,
    cutaway: bool,
    eye: [i32; 2],
    doors: [bool; 6],
}

impl TerminalView<'_> {
    fn eave(&self) -> f32 {
        // Double-height concourse elevations proportional to Embraer E175 (9.84 m tail)
        // and Boeing 737-800 (12.54 m tail), keeping frozen v215 tile footprints untouched.
        match self.site.tier {
            worldgen::regional::AirportTier::Municipal => 6.6,
            worldgen::regional::AirportTier::Regional => 8.4,
        }
    }

    fn at(&self, x: f32, height: f32, z: f32) -> Vec3 {
        self.turn * Vec3::new(x, height, z)
    }

    fn box_part(&self, batch: &mut Batch, position: Vec3, size: Vec3, tint: [f32; 3]) {
        batch.surface_oriented_box(
            self.turn * position,
            size,
            self.turn,
            color(tint, 1.),
            Surface::Concrete,
        );
    }

    fn exterior(
        &self,
        (frame, stone, glazing): (&mut Batch, &mut SurfaceBatches, &mut Batch),
        point: Point,
        local: Point,
        door: Option<usize>,
    ) {
        let half = self.site.half_width();
        let depth = self.site.depth();
        let eave = self.eave();
        let side = if local.y == 0 {
            Vec3::NEG_Z
        } else if local.y == depth {
            Vec3::Z
        } else {
            Vec3::X * local.x.signum() as f32
        };
        let outward = self.turn * side;
        let projection = outward.x * self.eye[0] as f32 + outward.z * self.eye[1] as f32;
        let near = self.cutaway && projection > 0.;
        let long_wall = side.z != 0.;
        let mut at = ground(point) - ground(self.site.id);
        at += outward * 0.38 + Vec3::Y * FLOOR;
        let turn = self.turn
            * if long_wall {
                Quat::IDENTITY
            } else {
                Quat::from_rotation_y(FRAC_PI_2)
            };
        let part = |batch: &mut Batch, x, y, z, size, tint| {
            batch.surface_oriented_box(
                at + turn * Vec3::new(x, y, z),
                size,
                turn,
                color(tint, 1.),
                Surface::Concrete,
            );
        };
        if let Some(index) = door {
            if !near {
                for side in [-0.46, 0.46] {
                    part(frame, side, 1.26, 0., Vec3::new(0.08, 2.52, 0.17), METAL);
                }
                part(frame, 0., 2.48, 0., Vec3::new(1., 0.11, 0.21), METAL);
                if !self.doors[index] {
                    part(
                        glazing,
                        0.,
                        1.23,
                        0.,
                        Vec3::new(0.92, 2.40, 0.034),
                        [0.73, 0.85, 0.86],
                    );
                    part(frame, 0., 1.09, 0.022, Vec3::new(0.87, 0.052, 0.05), METAL);
                }
                // Fill full double-height transom glazing and upper fascia cleanly above the entry portal.
                let fascia_h = 0.56;
                let transom_lo = 2.52;
                let transom_hi = eave - fascia_h;
                let transom_h = (transom_hi - transom_lo).max(0.2);
                part(
                    glazing,
                    0.,
                    transom_lo + transom_h * 0.5,
                    0.03,
                    Vec3::new(1.01, transom_h, 0.018),
                    [0.58, 0.77, 0.82],
                );
                for side in [-0.46, 0.46] {
                    part(
                        frame,
                        side,
                        transom_lo + transom_h * 0.5,
                        0.,
                        Vec3::new(0.09, transom_h, 0.18),
                        METAL,
                    );
                }
                for ty in [4.75_f32, 6.55] {
                    if ty < transom_hi - 0.35 {
                        part(frame, 0., ty, 0.018, Vec3::new(1.01, 0.08, 0.14), METAL);
                    }
                }
                part(
                    stone.with(Surface::Sheet),
                    0.,
                    eave - fascia_h * 0.5,
                    0.,
                    Vec3::new(1.01, fascia_h, 0.22),
                    BLUE,
                );
            }
            return;
        }
        let glazed = long_wall && local.x.abs() < half - 2;
        let sill = if near {
            0.34
        } else if glazed {
            0.62
        } else {
            eave
        };
        part(
            stone.with(Surface::BankAggregate),
            0.,
            sill * 0.5,
            0.,
            Vec3::new(1.01, sill, 0.19),
            STONE,
        );
        part(frame, 0., sill, -0.03, Vec3::new(1.01, 0.052, 0.24), BLUE);
        if near {
            return;
        }
        if glazed {
            let fascia_h = 0.56;
            let glass_h = eave - sill - fascia_h;
            let glass_mid = sill + glass_h * 0.5;
            part(
                glazing,
                0.,
                glass_mid,
                0.03,
                Vec3::new(1.01, glass_h, 0.018),
                [0.58, 0.77, 0.82],
            );
            let major_col = local.x.rem_euclid(6) == 0;
            part(
                frame,
                -0.45,
                glass_mid,
                if major_col { -0.04 } else { 0. },
                Vec3::new(
                    if major_col { 0.16 } else { 0.085 },
                    glass_h,
                    if major_col { 0.28 } else { 0.16 },
                ),
                METAL,
            );
            for ty in [2.82_f32, 4.75, 6.55] {
                if ty < eave - fascia_h - 0.35 {
                    part(frame, 0., ty, 0.018, Vec3::new(1.01, 0.08, 0.14), METAL);
                }
            }
            part(
                stone.with(Surface::Sheet),
                0.,
                eave - fascia_h * 0.5,
                0.,
                Vec3::new(1.01, fascia_h, 0.22),
                BLUE,
            );
        }
        if !glazed && (local.x + local.y).rem_euclid(4) == 0 {
            part(
                frame,
                -0.45,
                eave * 0.5,
                -0.075,
                Vec3::new(0.075, eave, 0.09),
                METAL,
            );
        }
        if !glazed {
            part(
                stone.with(Surface::Sheet),
                0.,
                eave - 0.28,
                -0.01,
                Vec3::new(1.01, 0.56, 0.22),
                BLUE,
            );
        }
    }

    fn roof(&self, frame: &mut Batch, surfaces: &mut SurfaceBatches, glazing: &mut Batch) {
        let half_i = self.site.half_width();
        let width = (half_i * 2 + 1) as f32;
        let depth = self.site.depth() as f32;
        let eave = self.eave();
        let panel = surfaces.with(Surface::Sheet);
        // Pull the airside roof edge flush on compact v215/v216 stands (half_width < 30 m) so the
        // overhang clears parked radome tips; keep the full cantilevered overhang on v217+ terminals.
        let tight_airside = self.site.half_width() < 30;
        let roof_d = if tight_airside {
            depth + 0.9
        } else {
            depth + 2.2
        };
        let roof_z = if tight_airside {
            depth * 0.5 - 0.55
        } else {
            depth * 0.5
        };
        // Deep overhanging standing-seam terminal roof deck + crisp perimeter aluminum fascia.
        self.box_part(
            panel,
            Vec3::new(0., eave + 0.12, roof_z),
            Vec3::new(width + 1.4, 0.26, roof_d),
            BLUE,
        );
        self.box_part(
            frame,
            Vec3::new(0., eave + 0.26, roof_z),
            Vec3::new(width + 1.56, 0.12, roof_d + 0.16),
            [0.34, 0.42, 0.46],
        );
        // Elevated central sky-lit clerestory monitor above the departure hall spine.
        let mon_z = depth * 0.42;
        let mon_d = (depth * 0.28).clamp(6.4, 9.2);
        let mon_w = width - 6.8;
        let mon_h = 1.45;
        self.box_part(
            panel,
            Vec3::new(0., eave + mon_h + 0.14, mon_z),
            Vec3::new(mon_w + 0.9, 0.22, mon_d + 0.9),
            [0.48, 0.52, 0.54],
        );
        for side in [-1., 1.] {
            self.box_part(
                frame,
                Vec3::new(side * (mon_w * 0.5), eave + mon_h * 0.5 + 0.08, mon_z),
                Vec3::new(0.14, mon_h, mon_d),
                METAL,
            );
        }
        for z in [mon_z - mon_d * 0.5, mon_z + mon_d * 0.5] {
            self.box_part(
                glazing,
                Vec3::new(0., eave + mon_h * 0.5 + 0.08, z),
                Vec3::new(mon_w, mon_h - 0.16, 0.04),
                [0.62, 0.79, 0.84],
            );
            for x in (-half_i + 4..half_i - 3).step_by(2) {
                self.box_part(
                    frame,
                    Vec3::new(x as f32, eave + mon_h * 0.5 + 0.08, z),
                    Vec3::new(0.09, mon_h - 0.08, 0.11),
                    METAL,
                );
            }
        }
        // Rooftop louvered HVAC penthouse screen near the left service flank.
        self.box_part(
            frame,
            Vec3::new(-(width * 0.30), eave + 0.85, 3.8),
            Vec3::new(6.2, 1.32, 3.6),
            [0.42, 0.45, 0.47],
        );
        for slat in [0.48_f32, 0.82, 1.16] {
            self.box_part(
                frame,
                Vec3::new(-(width * 0.30), eave + slat, 3.8),
                Vec3::new(6.32, 0.07, 3.72),
                METAL,
            );
        }
        for x in (-half_i..=half_i).step_by(2) {
            self.box_part(
                frame,
                Vec3::new(x as f32, eave + 0.27, roof_z),
                Vec3::new(0.028, 0.048, roof_d - 0.1),
                METAL,
            );
        }

        // Integrated non-colliding ATC control tower seated squarely inside the far-right landside corner.
        let tx = width * 0.5 - 3.6;
        let tz = 3.8;
        let shaft_h = if matches!(self.site.tier, worldgen::regional::AirportTier::Regional) {
            12.8
        } else {
            10.2
        };
        let shaft_top = eave + shaft_h;
        self.box_part(
            surfaces.with(Surface::BankAggregate),
            Vec3::new(tx, eave + shaft_h * 0.5, tz),
            Vec3::new(3.7, shaft_h, 3.7),
            STONE,
        );
        for (rx, rz) in [
            (-1.82_f32, -1.82_f32),
            (1.82, -1.82),
            (-1.82, 1.82),
            (1.82, 1.82),
        ] {
            self.box_part(
                frame,
                Vec3::new(tx + rx, eave + shaft_h * 0.5, tz + rz),
                Vec3::new(0.28, shaft_h + 0.1, 0.28),
                METAL,
            );
        }
        // Sub-cab equipment collar & cantilevered exterior catwalk deck with safety rail.
        self.box_part(
            frame,
            Vec3::new(tx, shaft_top + 0.72, tz),
            Vec3::new(4.45, 1.44, 4.45),
            [0.34, 0.40, 0.44],
        );
        let cat_y = shaft_top + 1.54;
        self.box_part(
            frame,
            Vec3::new(tx, cat_y, tz),
            Vec3::new(5.85, 0.22, 5.85),
            METAL,
        );
        for side in [-2.86_f32, 2.86] {
            self.box_part(
                frame,
                Vec3::new(tx + side, cat_y + 0.56, tz),
                Vec3::new(0.07, 0.07, 5.8),
                METAL,
            );
            self.box_part(
                frame,
                Vec3::new(tx, cat_y + 0.56, tz + side),
                Vec3::new(5.8, 0.07, 0.07),
                METAL,
            );
        }
        // 360-degree panoramic glazed ATC cab, dark control console block, roof overhang, radome & beacon.
        let cab_mid = cat_y + 1.48;
        let cab_h = 2.68;
        self.box_part(
            glazing,
            Vec3::new(tx, cab_mid, tz),
            Vec3::new(4.85, cab_h, 4.85),
            [0.46, 0.72, 0.80],
        );
        self.box_part(
            frame,
            Vec3::new(tx, cat_y + 0.62, tz),
            Vec3::new(2.55, 0.96, 2.55),
            [0.22, 0.26, 0.30],
        );
        for (mx, mz) in [
            (-2.40_f32, -2.40_f32),
            (0., -2.40),
            (2.40, -2.40),
            (-2.40, 2.40),
            (0., 2.40),
            (2.40, 2.40),
            (-2.40, 0.),
            (2.40, 0.),
        ] {
            self.box_part(
                frame,
                Vec3::new(tx + mx, cab_mid, tz + mz),
                Vec3::new(0.14, cab_h + 0.08, 0.14),
                METAL,
            );
        }
        let cab_roof = cat_y + cab_h + 0.26;
        self.box_part(
            surfaces.with(Surface::Sheet),
            Vec3::new(tx, cab_roof, tz),
            Vec3::new(6.15, 0.34, 6.15),
            BLUE,
        );
        self.box_part(
            frame,
            Vec3::new(tx, cab_roof + 0.24, tz),
            Vec3::new(6.30, 0.11, 6.30),
            [0.56, 0.60, 0.62],
        );
        self.box_part(
            frame,
            Vec3::new(tx - 0.9, cab_roof + 0.92, tz - 0.6),
            Vec3::new(1.25, 1.15, 1.25),
            [0.88, 0.90, 0.91],
        );
        self.box_part(
            frame,
            Vec3::new(tx + 1.3, cab_roof + 1.55, tz + 0.8),
            Vec3::new(0.08, 2.6, 0.08),
            METAL,
        );
        self.box_part(
            frame,
            Vec3::new(tx + 1.3, cab_roof + 2.95, tz + 0.8),
            Vec3::new(0.24, 0.24, 0.24),
            [0.92, 0.20, 0.18],
        );

        // Twin airside apron floodlight masts mounted cleanly inside the roof parapet corners.
        for side in [-1.0_f32, 1.0] {
            let mx = side * (width * 0.5 - 2.2);
            let mz = depth - 1.1;
            self.box_part(
                frame,
                Vec3::new(mx, eave + 2.7, mz),
                Vec3::new(0.16, 5.1, 0.16),
                METAL,
            );
            self.box_part(
                frame,
                Vec3::new(mx, eave + 5.25, mz + 0.18),
                Vec3::new(1.55, 0.24, 0.34),
                [0.30, 0.34, 0.38],
            );
            self.box_part(
                frame,
                Vec3::new(mx, eave + 5.22, mz + 0.38),
                Vec3::new(1.38, 0.16, 0.06),
                [0.96, 0.93, 0.84],
            );
        }

        // Elevated glass-walled passenger boarding bridges (jetbridges) on v217+ wide Regional concourses.
        if self.site.half_width() >= 50 && self.site.stands.len() == 2 {
            for sx in [-24.0_f32, 24.0] {
                let rot_x = sx - 5.2;
                let rot_z = depth + 1.5;
                let deck_y = 3.35;
                // Terminal-side connector stub and cylindrical rotunda support column.
                self.box_part(
                    frame,
                    Vec3::new(rot_x, deck_y, depth + 0.75),
                    Vec3::new(2.2, 2.55, 1.8),
                    [0.76, 0.78, 0.79],
                );
                self.box_part(
                    frame,
                    Vec3::new(rot_x, FLOOR + (deck_y - 1.25) * 0.5, rot_z),
                    Vec3::new(1.35, deck_y - 1.25, 1.35),
                    [0.46, 0.49, 0.52],
                );
                self.box_part(
                    frame,
                    Vec3::new(rot_x, deck_y, rot_z),
                    Vec3::new(2.85, 2.75, 2.85),
                    [0.72, 0.75, 0.77],
                );
                self.box_part(
                    frame,
                    Vec3::new(rot_x, deck_y + 1.44, rot_z),
                    Vec3::new(3.0, 0.14, 3.0),
                    BLUE,
                );
                // Telescoping glazed bridge tunnel angled toward port forward L1 door clearance.
                let a = Vec3::new(rot_x, deck_y, rot_z);
                let b = Vec3::new(sx - 2.35, deck_y - 0.15, depth + 12.6);
                let delta = b - a;
                let len = delta.length();
                let mid = (a + b) * 0.5;
                let bridge_rot = self.turn * Quat::from_rotation_y(delta.x.atan2(delta.z));
                frame.surface_oriented_box(
                    self.turn * (mid - Vec3::Y * 1.02),
                    Vec3::new(2.08, 0.42, len),
                    bridge_rot,
                    color([0.76, 0.78, 0.79], 1.),
                    Surface::Concrete,
                );
                frame.surface_oriented_box(
                    self.turn * (mid + Vec3::Y * 1.08),
                    Vec3::new(2.14, 0.34, len),
                    bridge_rot,
                    color([0.80, 0.82, 0.83], 1.),
                    Surface::Concrete,
                );
                frame.surface_oriented_box(
                    self.turn * (mid + Vec3::Y * 1.28),
                    Vec3::new(2.18, 0.10, len),
                    bridge_rot,
                    color(BLUE, 1.),
                    Surface::Concrete,
                );
                for side in [-0.98_f32, 0.98] {
                    let off = bridge_rot * Vec3::new(side, 0.04, 0.0);
                    glazing.surface_oriented_box(
                        self.turn * mid + off,
                        Vec3::new(0.05, 1.68, len - 0.4),
                        bridge_rot,
                        color([0.54, 0.75, 0.82], 1.),
                        Surface::Concrete,
                    );
                }
                for frac in [0.22_f32, 0.48, 0.74] {
                    let rib = a.lerp(b, frac);
                    frame.surface_oriented_box(
                        self.turn * rib,
                        Vec3::new(2.22, 2.48, 0.18),
                        bridge_rot,
                        color(METAL, 1.),
                        Surface::Sheet,
                    );
                }
                // Drive column, axle beam, twin rubber tires, and dark bellows cab collar near L1 door.
                let bogie = a.lerp(b, 0.82);
                self.box_part(
                    frame,
                    Vec3::new(bogie.x, FLOOR + (bogie.y - 1.15) * 0.5, bogie.z),
                    Vec3::new(0.46, bogie.y - 1.15, 0.46),
                    METAL,
                );
                self.box_part(
                    frame,
                    Vec3::new(bogie.x, FLOOR + 0.52, bogie.z),
                    Vec3::new(2.2, 0.24, 0.36),
                    METAL,
                );
                for wx in [-0.95_f32, 0.95] {
                    self.box_part(
                        frame,
                        Vec3::new(bogie.x + wx, FLOOR + 0.48, bogie.z),
                        Vec3::new(0.34, 0.92, 0.92),
                        [0.13, 0.14, 0.15],
                    );
                }
                self.box_part(
                    frame,
                    Vec3::new(b.x + 0.35, b.y, b.z),
                    Vec3::new(1.35, 2.38, 1.95),
                    [0.18, 0.20, 0.22],
                );
            }
        }
    }
}

fn terminal_geometry(
    view: &TerminalView,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    assets: &ViewAssets,
    (root, glass): (Entity, Handle<StandardMaterial>),
) {
    let site = view.site;
    let Some(floor) = site
        .terminal
        .resolved_storeys
        .as_deref()
        .and_then(|s| s.floor(0))
    else {
        return;
    };
    let mut frame = Batch::default();
    let mut glazing = Batch::default();
    let mut surfaces = SurfaceBatches::default();
    let half_i = site.half_width();
    let depth = site.depth();
    for cell in &floor.cells {
        let p = site.local(cell.point);
        let at = ground(cell.point) - ground(site.id) + Vec3::Y * FLOOR;
        let zone = view.hall.and_then(|hall| hall.zone(cell.point));
        let (finish, tint) = zone.map_or_else(
            || match cell.kind {
                FloorCellKind::Room(RoomKind::Rest) => (Surface::BankCarpet, [0.62, 0.73, 0.80]),
                FloorCellKind::Room(RoomKind::Staff) => (Surface::ShopConcrete, [0.80, 0.80, 0.74]),
                FloorCellKind::Room(RoomKind::Bath) => (Surface::KitchenQuarry, [0.81, 0.84, 0.81]),
                FloorCellKind::Room(RoomKind::Reception) => (Surface::Terrazzo, [0.98, 0.88, 0.72]),
                FloorCellKind::Room(RoomKind::Service) => {
                    (Surface::BankAggregate, [0.80, 0.91, 0.93])
                }
                _ => (Surface::Terrazzo, [0.82, 0.85, 0.83]),
            },
            hall_view::finish,
        );
        let grout = 0.96 + 0.055 * unit(visual_sample(0x175af, cell.point));
        surfaces
            .with(finish)
            .horizontal(at, Vec2::ONE, color(tint, grout));
        if view.cutaway
            && let Some((hall, zone)) = view.hall.zip(zone)
        {
            hall_view::edge_trim(hall, cell.point, zone, at, &mut frame);
        }
        if p.y == 0 || p.y == depth || p.x.abs() == half_i {
            view.exterior(
                (&mut frame, &mut surfaces, &mut glazing),
                cell.point,
                p,
                site.doors.iter().position(|&d| d == cell.point),
            );
        } else if cell.kind == FloorCellKind::Wall {
            if !view.cutaway {
                continue;
            }
            let along_x = [-1, 1]
                .into_iter()
                .any(|offset| floor.cell(site.at(p.x + offset, p.y)) == Some(FloorCellKind::Wall));
            let length = if along_x {
                Vec3::new(1., 0.54, 0.15)
            } else {
                Vec3::new(0.15, 0.54, 1.)
            };
            frame.surface_oriented_box(
                at + Vec3::Y * 0.27,
                length,
                view.turn,
                color(TIMBER, 1.),
                Surface::Oak,
            );
            frame.surface_oriented_box(
                at + Vec3::Y * 0.54,
                Vec3::new(length.x, 0.043, length.z),
                view.turn,
                color(METAL, 1.),
                Surface::Sheet,
            );
        } else if view.cutaway && matches!(cell.kind, FloorCellKind::Room(RoomKind::Circulation)) {
            let stripe = if p.x.abs() == 2 {
                Some(BLUE)
            } else if p.x == half_i - 5 {
                Some(YELLOW)
            } else {
                None
            };
            if let Some(tone) = stripe {
                frame.surface_oriented_box(
                    at + Vec3::Y * 0.008,
                    Vec3::new(0.12, 0.009, 1.0),
                    view.turn,
                    color(tone, 0.87),
                    Surface::Concrete,
                );
            }
        }
    }

    let half = half_i as f32;
    let canopy_span = half * 2. - 3.2;
    if !view.cutaway {
        view.roof(&mut frame, &mut surfaces, &mut glazing);
        view.box_part(
            surfaces.with(Surface::Sheet),
            Vec3::new(0., CANOPY + 0.13, -1.66),
            Vec3::new(canopy_span, 0.155, 3.45),
            [0.60, 0.58, 0.48],
        );
        for x in (-half_i + 3..half_i - 2).step_by(4) {
            view.box_part(
                &mut frame,
                Vec3::new(x as f32, CANOPY, -1.49),
                Vec3::new(0.112, 0.25, 3.21),
                METAL,
            );
        }
        view.box_part(
            &mut frame,
            Vec3::new(0., CANOPY - 0.03, -3.30),
            Vec3::new(canopy_span, 0.34, 0.14),
            METAL,
        );
        // Steel curb columns and roof tension rods supporting the raised 4.65 m drop-off canopy.
        for x in (-half_i + 5..half_i - 4).step_by(8) {
            view.box_part(
                &mut frame,
                Vec3::new(x as f32, FLOOR + (CANOPY - FLOOR) * 0.5, -3.12),
                Vec3::new(0.18, CANOPY - FLOOR, 0.18),
                METAL,
            );
            view.box_part(
                &mut frame,
                Vec3::new(x as f32, FLOOR + 0.34, -3.12),
                Vec3::new(0.32, 0.68, 0.32),
                STONE,
            );
        }
        for x in [-1.65, 1.65] {
            view.box_part(
                &mut frame,
                Vec3::new(x, CANOPY + 0.29, -3.28),
                Vec3::new(0.079, 0.56, 0.089),
                METAL,
            );
        }
        attach_imports(
            commands,
            root,
            vec![ImportedFixture {
                path: WORDMARK,
                pose: Transform::from_translation(view.at(0., CANOPY + 0.43, -3.35))
                    .with_rotation(view.turn),
            }],
        );
    } else {
        let mut imports: Vec<_> = site
            .fixtures
            .iter()
            .map(|fixture| ImportedFixture {
                path: match fixture.kind {
                    AirportFixtureKind::CheckIn => CHECK_IN,
                    AirportFixtureKind::Claim => CAROUSEL,
                    AirportFixtureKind::Bench => BENCH,
                    AirportFixtureKind::Gate => GATE,
                },
                pose: Transform::from_translation(
                    ground(fixture.point) - ground(site.id) + Vec3::Y * FLOOR,
                )
                .with_rotation(Quat::from_rotation_y(
                    -FRAC_PI_2 * f32::from(fixture.facing),
                )),
            })
            .collect();
        if let Some(hall) = view.hall {
            imports.extend(hall_view::fixture_imports(hall));
        }
        for (slot, path, depth, mark) in [
            (site.check_in, CHECK_IN_SIGN, 0.37, BLUE),
            (site.claim, CLAIM_SIGN, 1.20, YELLOW),
            (site.gate, GATES_SIGN, 0.37, BLUE),
        ] {
            let base = site.local(slot.point);
            let stand = site.local(slot.stand);
            let sign_height = 2.44;
            let x_pos = base.x as f32;
            let z_pos = base.y as f32 + depth;
            let at = view.at(x_pos, sign_height + FLOOR, z_pos);
            imports.push(ImportedFixture {
                path,
                pose: Transform::from_translation(at).with_rotation(view.turn),
            });
            for x in [-1.04, 1.04] {
                view.box_part(
                    &mut frame,
                    Vec3::new(x_pos + x, sign_height * 0.5 + FLOOR, z_pos + 0.06),
                    Vec3::new(0.057, sign_height, 0.074),
                    METAL,
                );
                view.box_part(
                    &mut frame,
                    Vec3::new(x_pos + x, FLOOR + 0.024, z_pos + 0.06),
                    Vec3::new(0.17, 0.048, 0.18),
                    METAL,
                );
            }
            for x in [-0.41, 0.41] {
                view.box_part(
                    &mut frame,
                    Vec3::new(stand.x as f32 + x, FLOOR + 0.011, stand.y as f32),
                    Vec3::new(0.067, 0.005, 0.76),
                    mark,
                );
            }
        }
        attach_imports(commands, root, imports);
    }
    let mut concourse_idx = 0usize;
    for x in (-half_i + 5..half_i).step_by(9) {
        for z in (5..depth).step_by(8) {
            let p = Vec3::new(x as f32, view.eave() - 0.55, z as f32);
            if !view.cutaway {
                view.box_part(
                    &mut frame,
                    p,
                    Vec3::new(2.1, 0.05, 0.17),
                    [0.95, 0.87, 0.68],
                );
            }
            let light_pos = view.turn * Vec3::new(x as f32, 4.4, z as f32);
            commands.spawn((
                PointLight {
                    color: Color::srgb(1., 0.94, 0.84),
                    intensity: 18_000.,
                    range: 8.5,
                    shadow_maps_enabled: concourse_idx < 4,
                    contact_shadows_enabled: true,
                    ..default()
                },
                Transform::from_translation(light_pos),
                ChildOf(root),
            ));
            commands.spawn((
                bevy::light::RectLight {
                    color: Color::srgb(0.96, 0.97, 1.0),
                    intensity: 58_000.,
                    range: 9.5,
                    width: 1.85,
                    height: 0.22,
                },
                Transform::from_translation(light_pos).looking_at(light_pos + Vec3::NEG_Y, Vec3::Z),
                ChildOf(root),
            ));
            concourse_idx += 1;
        }
    }
    surfaces.spawn_with_fallback(commands, meshes, assets, root, site.id);
    for (batch, material) in [(frame, assets.material.clone()), (glazing, glass)] {
        if !batch.indices.is_empty() {
            commands.spawn((
                Mesh3d(meshes.add(batch.into_mesh())),
                MeshMaterial3d(material),
                ChildOf(root),
            ));
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn sync(
    mut commands: Commands,
    server: Res<AssetServer>,
    assets: Res<ViewAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    registry: Option<Res<CharacterAssetRegistry>>,
    time: Res<Time>,
    mut sim_actors: Query<(&mut SimCastActor, &mut Transform)>,
    mut transforms: Query<&mut Transform, Without<SimCastActor>>,
    expedition: Res<Expedition>,
    mut scene: Local<Scene>,
) {
    let world = &expedition.world;
    let player = world.player();
    let dt = time.delta_secs();
    let elapsed_s = time.elapsed_secs();
    let near = region(world).and_then(|region| {
        region
            .airports()
            .iter()
            .find(|site| player.x.abs_diff(site.id.x) + player.y.abs_diff(site.id.y) <= 280)
    });
    let eye = expedition.view_offset().unwrap_or(CAMERA_OFFSET);
    let view = near.map(|site| TerminalView {
        site,
        hall: region(world).and_then(|region| region.airport_passenger_hall(site.id)),
        turn: heading(site),
        cutaway: active(world).is_some(),
        eye: [eye.x.signum() as i32, eye.z.signum() as i32],
        doors: std::array::from_fn(|i| site.doors.get(i).is_some_and(|&p| world.door_open(p))),
    });
    let key = view.as_ref().map(|v| {
        (
            world.seed(),
            v.site.id,
            v.cutaway,
            v.eye,
            v.doors,
            assets.live.is_some(),
            v.hall.is_some(),
        )
    });
    if scene.key != key {
        if let Some(old) = scene.terminal.take() {
            commands.entity(old).despawn();
        }
        scene.bag = None;
        scene.key = key;
        if let Some(view) = &view {
            let root = commands
                .spawn((Transform::IDENTITY, Visibility::Inherited))
                .id();
            let glass = scene
                .glass
                .get_or_insert_with(|| {
                    materials.add(StandardMaterial {
                        base_color: Color::srgba(0.46, 0.70, 0.80, 0.34),
                        alpha_mode: AlphaMode::Blend,
                        perceptual_roughness: 0.06,
                        reflectance: 0.74,
                        clearcoat: 1.0,
                        clearcoat_perceptual_roughness: 0.04,
                        cull_mode: None,
                        ..default()
                    })
                })
                .clone();
            terminal_geometry(view, &mut commands, &mut meshes, &assets, (root, glass));
            scene.terminal = Some(root);
        }
    }
    if let Some((view, root)) = view.as_ref().zip(scene.terminal) {
        commands.entity(root).insert(Transform::from_translation(
            ground(view.site.id) - ground(expedition.render_origin),
        ));
        sync_bag(
            &mut scene.bag,
            world,
            view,
            (&mut commands, &mut meshes, &assets, root),
        );
    }

    let mut desired_planes: Vec<(Point, Transform, bool)> = Vec::new();
    let cutaway = world.vehicle_cutaway_target() == Some(VehicleCutawayKind::Airplane);
    if (world.flying() || cutaway)
        && let Some((pose, _)) = airborne_aircraft_pose(world, expedition.render_origin)
    {
        desired_planes.push((Point::new(i32::MAX, i32::MAX), pose, false));
    }
    if let Some(region) = region(world) {
        for site in region.airports() {
            let use_e175 = site.tier == worldgen::regional::AirportTier::Municipal;
            let narrow_dual = !use_e175
                && site.stands.len() == 2
                && site.stands[0].x.abs_diff(site.stands[1].x)
                    + site.stands[0].y.abs_diff(site.stands[1].y)
                    < 42;
            let effective_stands: Vec<Point> = if narrow_dual {
                vec![Point::new(
                    (site.stands[0].x + site.stands[1].x) / 2 + site.inward[0] * 5,
                    (site.stands[0].y + site.stands[1].y) / 2 + site.inward[1] * 5,
                )]
            } else {
                site.stands.clone()
            };
            for (si, &stand) in effective_stands.iter().enumerate() {
                if player.x.abs_diff(stand.x) + player.y.abs_diff(stand.y) <= 280 {
                    let is_showcase_stand = cutaway && si == 0 && !desired_planes.is_empty();
                    if is_showcase_stand {
                        continue;
                    }
                    let pose = Transform::from_translation(
                        ground(stand) - ground(expedition.render_origin)
                            + Vec3::Y * PAVEMENT_HEIGHT,
                    )
                    .with_rotation(heading(site));
                    desired_planes.push((stand, pose, use_e175));
                }
            }
        }
    }
    let mut old_aircraft = std::mem::take(&mut scene.aircraft);
    for (id, pose, regional_jet) in desired_planes {
        let mut av = if let Some(idx) = old_aircraft
            .iter()
            .position(|a| a.id == id && a.regional_jet == regional_jet)
        {
            old_aircraft.swap_remove(idx)
        } else {
            AircraftView::spawn(
                &mut commands,
                &server,
                registry.as_deref(),
                id,
                pose,
                regional_jet,
            )
        };
        if av.occupants[0].is_none() && registry.is_some() {
            av.occupants = AircraftView::spawn_occupants(
                &mut commands,
                registry.as_deref(),
                av.id,
                pose,
                av.regional_jet,
            );
            av.occupant_visible = [false, false, false, true, true];
        }
        if let Ok(mut t) = transforms.get_mut(av.root) {
            *t = pose;
        } else {
            commands.entity(av.root).insert(pose);
        }
        let hide_roof =
            cutaway && (id == Point::new(i32::MAX, i32::MAX) || desired_planes_first(&av));
        commands.entity(av.roof).insert(if hide_roof {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
        let seat_offsets = aircraft_seat_offsets(av.regional_jet);
        let yaw = grocery_clerk::neg_z_vehicle_forward_yaw_rad(pose);
        for (idx, seat) in seat_offsets.into_iter().enumerate() {
            let Some(ent) = av.occupants[idx] else {
                continue;
            };
            let visible = idx >= 3 || hide_roof;
            if av.occupant_visible[idx] != visible {
                av.occupant_visible[idx] = visible;
                commands.entity(ent).insert(if visible {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
            if visible && let Ok((mut actor, mut actor_tf)) = sim_actors.get_mut(ent) {
                let world_pos = pose.transform_point(seat);
                let (posture, pose_hint) = aircraft_occupant_pose(idx);
                grocery_clerk::update_transit_cc0_actor(
                    &mut actor,
                    &mut actor_tf,
                    world_pos,
                    yaw,
                    posture,
                    pose_hint,
                    0.0,
                    ActorHeldProp::None,
                    dt,
                    elapsed_s,
                );
            }
        }
        scene.aircraft.push(av);
    }
    for old in old_aircraft {
        old.despawn(&mut commands);
    }
}

#[inline]
fn desired_planes_first(_av: &AircraftView) -> bool {
    true
}

fn sync_bag(
    view_bag: &mut Option<Entity>,
    world: &Sandbox,
    view: &TerminalView,
    (commands, meshes, assets, root): (&mut Commands, &mut Assets<Mesh>, &ViewAssets, Entity),
) {
    let arrived = world.airport_trip().filter(|trip| {
        trip.destination == view.site.id && matches!(trip.phase, AirportTripPhase::Arrived { .. })
    });
    let Some((true, trip)) = Some(view.cutaway).zip(arrived) else {
        if let Some(old) = view_bag.take() {
            commands.entity(old).despawn();
        }
        return;
    };
    let bag = *view_bag.get_or_insert_with(|| {
        let mut mesh = Batch::default();
        let tone = if trip.bag_tag & 1 == 0 {
            [0.65, 0.30, 0.19]
        } else {
            [0.20, 0.48, 0.49]
        };
        mesh.surface_oriented_box(
            Vec3::new(0., 0.12, 0.),
            Vec3::new(0.44, 0.23, 0.26),
            Quat::IDENTITY,
            color(tone, 1.),
            Surface::Concrete,
        );
        mesh.surface_oriented_box(
            Vec3::new(0., 0.13, -0.132),
            Vec3::new(0.39, 0.15, 0.024),
            Quat::IDENTITY,
            color(tone, 0.76),
            Surface::Concrete,
        );
        mesh.surface_oriented_box(
            Vec3::new(0., 0.255, 0.),
            Vec3::new(0.17, 0.046, 0.042),
            Quat::IDENTITY,
            color(METAL, 0.90),
            Surface::Sheet,
        );
        mesh.surface_oriented_box(
            Vec3::new(0.146, 0.238, -0.055),
            Vec3::new(0.082, 0.014, 0.04),
            Quat::IDENTITY,
            color(YELLOW, 1.),
            Surface::Concrete,
        );
        commands
            .spawn((
                Mesh3d(meshes.add(mesh.into_mesh())),
                MeshMaterial3d(assets.material.clone()),
                Transform::IDENTITY,
                Visibility::Inherited,
                ChildOf(root),
            ))
            .id()
    });
    let AirportTripPhase::Arrived { arrived_tick, .. } = trip.phase else {
        return;
    };
    let clock = (world.inhabitant_tick() - arrived_tick) % 22;
    let phase = (clock as f32 + world.tick_fraction()) / 22.;
    let [x, z] = belt_point(phase);
    let base = ground(view.site.claim.point) - ground(view.site.id);
    commands.entity(bag).insert(
        Transform::from_translation(base + view.at(x, FLOOR + 0.72, z)).with_rotation(view.turn),
    );
}

fn belt_point(phase: f32) -> [f32; 2] {
    const HALF: f32 = 1.90;
    const RADIUS: f32 = 0.46;
    const STRAIGHT: f32 = 2. * HALF;
    const SEMICIRCLE: f32 = std::f32::consts::PI * RADIUS;
    let around = phase * (2. * (STRAIGHT + SEMICIRCLE));
    let travelling_back = around >= STRAIGHT + SEMICIRCLE;
    let leg = around % (STRAIGHT + SEMICIRCLE);
    let [x, z] = if leg < STRAIGHT {
        [leg - HALF, -RADIUS]
    } else {
        let angle = (leg - STRAIGHT) / RADIUS;
        [HALF + angle.sin() * RADIUS, -angle.cos() * RADIUS]
    };
    if travelling_back { [-x, -z] } else { [x, z] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aircraft_occupants_separate_pilots_from_passengers_with_canonical_forward_yaw() {
        for slot in 0..3 {
            assert_eq!(
                aircraft_occupant_pose(slot),
                (ActorPosture::SitTable, Cc0PoseHint::None)
            );
        }
        for slot in 3..5 {
            assert_eq!(
                aircraft_occupant_pose(slot),
                (ActorPosture::SitTable, Cc0PoseHint::DriveVehicle)
            );
        }
        for fwd in [[0.0_f32, -1.0], [1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]] {
            let aircraft_tf =
                Transform::from_rotation(Quat::from_rotation_y((-fwd[0]).atan2(-fwd[1])));
            let yaw = grocery_clerk::neg_z_vehicle_forward_yaw_rad(aircraft_tf);
            let got = Quat::from_rotation_y(yaw) * Vec3::Z;
            assert!((got.x - fwd[0]).abs() < 1e-5);
            assert!((got.z - fwd[1]).abs() < 1e-5);
        }
    }
}
