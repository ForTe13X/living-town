use bevy::prelude::*;
use serde_json::{Value, json};
use std::{
    cmp::Reverse,
    collections::{BTreeSet, VecDeque},
    fs,
    time::SystemTime,
};
use worldgen::{
    BuildingKind, BuildingPlan, ChunkCoord, DetachedHouseFamily, Feature, Point, RoomKind, Terrain,
    region::{LandUse, Settlement, SettlementKind},
    regional::{RegionalWorld, ShopAccessKind, SurveyRoute},
    storeys::{FloorCellKind, FloorPlan, StairFlight, StoreyPosition},
};

#[path = "housing_demo/detached.rs"]
mod detached;
#[path = "housing_demo/retail_stack.rs"]
mod retail_stack;
#[path = "housing_demo/setback.rs"]
mod setback;
#[path = "housing_demo/shop_access.rs"]
mod shop_access;
#[path = "housing_demo/studio.rs"]
mod studio;
pub(super) use studio::StudioLayout;
#[path = "housing_demo/walkup.rs"]
mod walkup;

use super::{
    ActionResult, Expedition, Sandbox, begin_stair, capture_frame, explorer_elevation,
    finished_demo_capture, ground, interact, manhattan, restore, route, route_between,
    save_expedition, set_route,
};

const APARTMENT_CAPTURES: [&str; 4] = [
    "01-street-entrance.png",
    "02-shared-landing.png",
    "03-restored-dwelling.png",
    "04-back-on-street.png",
];
const SHOP_CAPTURES: [&str; 4] = [
    "01-shopfront.png",
    "02-retail-stockroom.png",
    "03-private-stair.png",
    "04-restored-dwelling.png",
];
const INFILL_GENERATOR_VERSION: u32 = 7;
const INFILL_SEARCH_CHUNKS: i32 = 4;
const INFILL_CONTEXT_SIDE_METRES: i32 = 120;

#[derive(Clone, Copy, Debug)]
pub(super) enum HousingScene {
    Apartment,
    Studio(StudioLayout),
    Shop,
    ShopAccess(ShopAccessKind),
    Infill,
    RetailStack,
    Setback,
    Tower,
    WalkupHall,
    WalkupVestibule,
    Detached(DetachedHouseFamily),
}

impl HousingScene {
    fn kind(self) -> BuildingKind {
        match self {
            Self::Apartment
            | Self::Studio(_)
            | Self::Infill
            | Self::RetailStack
            | Self::Setback
            | Self::Tower
            | Self::WalkupHall
            | Self::WalkupVestibule => BuildingKind::Apartment,
            Self::Shop | Self::ShopAccess(_) => BuildingKind::Shop,
            Self::Detached(_) => BuildingKind::House,
        }
    }

    fn captures(self) -> &'static [&'static str] {
        match self {
            Self::Apartment | Self::Infill => &APARTMENT_CAPTURES,
            Self::Studio(layout) => layout.captures(),
            Self::Shop => &SHOP_CAPTURES,
            Self::ShopAccess(_) => &shop_access::CAPTURES,
            Self::RetailStack => &retail_stack::CAPTURES,
            Self::Setback => &setback::CAPTURES,
            Self::Tower => &setback::TOWER_CAPTURES,
            Self::WalkupHall | Self::WalkupVestibule => &walkup::CAPTURES,
            Self::Detached(_) => &detached::CAPTURES,
        }
    }
}

#[derive(Debug)]
enum Stage {
    Frame {
        zoom: f32,
        street: bool,
        status: &'static str,
    },
    TowerSkyline {
        height: f32,
    },
    ShopFrame(shop_access::View),
    Walk {
        to: StoreyPosition,
        adjacent: bool,
    },
    Open(StoreyPosition),
    CheckRetail,
    CheckStackedStockDoor,
    CheckStackedLobby,
    Stair(bool),
    SetbackFlight(StairFlight, bool),
    CheckSetbackEdge,
    Studio(studio::Action),
    CheckPrivacy,
    CheckSharedDoor,
    ObserveVestibule,
    ObserveRoom {
        at: StoreyPosition,
        kind: RoomKind,
    },
    SaveReload,
    Shot(&'static str),
    Foreground(detached::ForegroundStage),
}

struct Visit {
    id: Point,
    center: Vec3,
    start: Point,
    entry: Point,
    exit: Point,
    stairs: StairFlight,
    unit: StoreyPosition,
    furnished_room: Point,
    neighbors: Vec<StoreyPosition>,
    footprint_chunks: usize,
    floor_count: usize,
    dwellings: usize,
    private_cells: usize,
    retail: Option<RetailVisit>,
    infill: Option<Value>,
    detached: Option<detached::DetachedVisit>,
}

struct RetailVisit {
    entrance: Point,
    stockroom: Point,
    stock_doors: Vec<Point>,
    interior: BTreeSet<Point>,
    stacked: Option<retail_stack::StackVisit>,
}

#[derive(Resource)]
pub(super) struct HousingDemo {
    scene: HousingScene,
    studio: Option<studio::StudioVisit>,
    visit: Visit,
    setback: Option<setback::SetbackVisit>,
    walkup: Option<walkup::WalkupVisit>,
    shop: Option<shop_access::ShopVisit>,
    stages: VecDeque<Stage>,
    delay: f32,
    started: SystemTime,
    arrival: Option<(StoreyPosition, bool)>,
    saved: Option<StoreyPosition>,
    opened: Vec<StoreyPosition>,
    walking_steps: usize,
    upstairs_steps: usize,
    checked_privacy: bool,
    checked_retail: bool,
    checked_stacked_stock: bool,
    checked_stacked_lobby: bool,
    views: Vec<Value>,
    visited_rooms: Vec<Value>,
    foreground: detached::ForegroundEvidence,
    waiting_for_captures: bool,
}

impl HousingDemo {
    fn closed_neighbors(&self, world: &Sandbox) -> bool {
        self.studio.as_ref().map_or_else(
            || neighbors_are_closed(world, &self.visit.neighbors),
            |s| s.neighbors_closed(world),
        )
    }

    pub(super) fn initial_studio_camera(&self) -> Option<(Vec3, Vec3, f32)> {
        let study = self.studio.as_ref()?;
        let Stage::Studio(studio::Action::Frame { focus, zoom, .. }) = self.stages.front()? else {
            return None;
        };
        Some((study.street_view(), *focus, *zoom))
    }

    pub(super) fn build(seed: u64, scene: HousingScene) -> Option<(Sandbox, Self)> {
        let mut studio = None;
        let (world, visit, setback, walkup, shop) = if let HousingScene::Studio(layout) = scene {
            let region = RegionalWorld::with_version(seed, layout.version())?;
            let (visit, study) = studio::choose(&region, layout)?;
            let world = Sandbox::from_region_at(region, visit.start)?;
            studio = Some(study);
            (world, visit, None, None, None)
        } else if let HousingScene::ShopAccess(kind) = scene {
            let mut selected = None;
            let world = Sandbox::new_region_at(seed, |region| {
                let (visit, proof) = shop_access::choose(region, kind)?;
                let start = visit.start;
                selected = Some((visit, proof));
                Some(start)
            })?;
            let (visit, proof) = selected?;
            (world, visit, None, None, Some(proof))
        } else if matches!(
            scene,
            HousingScene::WalkupHall | HousingScene::WalkupVestibule
        ) {
            let (world, visit, proof) = walkup::build(seed, scene)?;
            (world, visit, None, Some(proof), None)
        } else {
            let mut selected = None;
            let world = Sandbox::new_region_at(seed, |region| {
                let (visit, proof) = if matches!(scene, HousingScene::Setback | HousingScene::Tower)
                {
                    let (visit, proof) = setback::choose(region, scene)?;
                    (visit, Some(proof))
                } else {
                    (choose_visit(region, scene)?, None)
                };
                let start = visit.start;
                selected = Some((visit, proof));
                Some(start)
            })?;
            let (visit, setback) = selected?;
            (world, visit, setback, None, None)
        };
        let stages = if let Some(study) = &studio {
            study.script(&visit)
        } else if let Some(proof) = &shop {
            proof.script(&visit)
        } else if let Some(proof) = &walkup {
            walkup::script(&visit, proof)
        } else if let Some(proof) = &setback {
            setback::script(&visit, proof, scene)
        } else {
            script(&visit, scene, seed)
        };
        Some((
            world,
            Self {
                scene,
                studio,
                visit,
                setback,
                walkup,
                shop,
                stages,
                delay: 0.8,
                started: SystemTime::now(),
                arrival: None,
                saved: None,
                opened: Vec::new(),
                walking_steps: 0,
                upstairs_steps: 0,
                checked_privacy: false,
                checked_retail: false,
                checked_stacked_stock: false,
                checked_stacked_lobby: false,
                views: Vec::new(),
                visited_rooms: Vec::new(),
                foreground: detached::ForegroundEvidence::default(),
                waiting_for_captures: false,
            },
        ))
    }
}

pub(super) fn advance(
    mut commands: Commands,
    time: Res<Time>,
    demo: Option<ResMut<HousingDemo>>,
    mut expedition: ResMut<Expedition>,
    foreground: detached::ForegroundView,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(mut demo) = demo else { return };
    if !expedition.path.is_empty() || expedition.stair_motion.is_some() {
        return;
    }
    demo.delay -= time.delta_secs();
    if demo.waiting_for_captures {
        if demo
            .scene
            .captures()
            .iter()
            .chain(&demo.foreground.images)
            .all(|name| finished_demo_capture(&expedition.capture_dir.join(name), demo.started))
        {
            exit.write(AppExit::Success);
        } else if demo.delay <= 0.0 {
            eprintln!("The housing captures did not finish");
            exit.write(AppExit::error());
        }
        return;
    }
    if demo.delay > 0.0 {
        return;
    }
    if let Some((to, adjacent)) = demo.arrival.take() {
        let current = position(&expedition);
        let distance = manhattan(current.point, to.point);
        if current.level != to.level || distance > u32::from(adjacent) {
            eprintln!("Housing visit did not reach {to:?} from {current:?}");
            exit.write(AppExit::error());
            return;
        }
    }
    if let Some(stage) = demo.stages.pop_front() {
        if let Err(error) = take_stage(
            &mut commands,
            &mut expedition,
            &mut demo,
            &stage,
            &foreground,
        ) {
            eprintln!("Housing visit failed at {stage:?}: {error}");
            exit.write(AppExit::error());
        }
    } else if let Err(error) = finish(&expedition, &mut demo, &foreground) {
        eprintln!("Housing visit verification failed: {error}");
        exit.write(AppExit::error());
    }
}

fn take_stage(
    commands: &mut Commands,
    expedition: &mut Expedition,
    demo: &mut HousingDemo,
    stage: &Stage,
    foreground: &detached::ForegroundView,
) -> Result<(), &'static str> {
    let current = position(expedition);
    demo.delay = match *stage {
        Stage::Frame {
            zoom,
            street,
            status,
        } => {
            let focus = if street {
                demo.visit.center.lerp(ground(current.point), 0.40)
            } else {
                demo.visit.center
            };
            expedition.zoom = zoom;
            expedition.camera_focus = Some(focus + Vec3::Y * explorer_elevation(&expedition.world));
            expedition.status = status.into();
            0.85
        }
        Stage::TowerSkyline { height } => {
            expedition.zoom = 2.5;
            expedition.camera_focus = Some(demo.visit.center + Vec3::Y * (height * 0.5));
            expedition.status =
                "The residential tower rises above its broad base and neighboring roofs.".into();
            0.85
        }
        Stage::ShopFrame(view) => {
            let shop = demo.shop.as_ref().ok_or("missing fitted shop visit")?;
            shop.frame(expedition, &demo.visit, view);
            0.85
        }
        Stage::Walk { to, adjacent } => {
            if current.level != to.level || !set_route(expedition, to.point, adjacent) {
                return Err("the generated route is unreachable");
            }
            if let Some(studio) = &mut demo.studio {
                studio.record_walk(current, &expedition.path);
                expedition.camera_focus = None;
                expedition.zoom = 0.92;
            }
            demo.arrival = Some((to, adjacent));
            demo.walking_steps += expedition.path.len();
            if current.level > 0 {
                demo.upstairs_steps += expedition.path.len();
            }
            if let Some(proof) = &mut demo.setback {
                proof.record_walk(current, &expedition.path);
            }
            if let Some(proof) = &mut demo.walkup {
                proof.record_walk(current, &expedition.path);
            }
            if let Some(proof) = &mut demo.shop {
                proof.record_walk(current, &expedition.path);
            }
            0.15
        }
        Stage::Open(door) => {
            if current.level != door.level
                || expedition.world.interaction_feature(door.point) != Some(Feature::Door)
                || interact(expedition, door.point) != ActionResult::DoorOpened
            {
                return Err("could not open the planned door from an adjacent tile");
            }
            expedition.status = if demo.visit.detached.is_some() {
                "Opened the door from the adjoining tile."
            } else if demo
                .walkup
                .as_ref()
                .is_some_and(|walkup| walkup.shared_door() == Some(door))
            {
                "Opened the shared vestibule. Both dwelling entrances remain closed."
            } else if door.level > 0 {
                "Opened the selected dwelling. Other entrances retain their own door state."
            } else {
                "Opened the selected ground-floor entrance."
            }
            .into();
            demo.opened.push(door);
            0.18
        }
        Stage::CheckRetail => {
            let retail = demo.visit.retail.as_ref().ok_or("missing retail visit")?;
            if current != at_ground(retail.stockroom)
                || expedition.world.door_open(demo.visit.entry)
                || route_between(
                    current.point,
                    demo.visit.stairs.lower.point,
                    false,
                    |point| retail.interior.contains(&point) && expedition.world.is_walkable(point),
                )
                .is_some()
            {
                return Err("the shop and private stairs were reachable from the same interior");
            }
            demo.checked_retail = true;
            0.18
        }
        Stage::CheckStackedStockDoor => {
            let retail = demo
                .visit
                .retail
                .as_ref()
                .ok_or("missing stacked retail visit")?;
            let &[door] = retail.stock_doors.as_slice() else {
                return Err("expected one independently gated stockroom");
            };
            if current.level != 0
                || manhattan(current.point, door) != 1
                || !expedition.world.door_open(retail.entrance)
                || expedition.world.door_open(door)
                || expedition.world.interaction_feature(door) != Some(Feature::Door)
                || expedition.world.is_walkable(door)
                || route_between(current.point, retail.stockroom, false, |point| {
                    retail.interior.contains(&point) && expedition.world.is_walkable(point)
                })
                .is_some()
            {
                return Err("opening the shop did not leave the stockroom closed");
            }
            demo.checked_stacked_stock = true;
            0.18
        }
        Stage::CheckStackedLobby => {
            let retail = demo
                .visit
                .retail
                .as_ref()
                .ok_or("missing stacked retail visit")?;
            if current != demo.visit.stairs.lower
                || !expedition.world.door_open(demo.visit.entry)
                || !expedition.world.door_open(retail.entrance)
                || !retail
                    .stock_doors
                    .iter()
                    .all(|&door| expedition.world.door_open(door))
                || route_between(current.point, retail.stockroom, false, |point| {
                    retail.interior.contains(&point) && expedition.world.is_walkable(point)
                })
                .is_some()
            {
                return Err(
                    "the opened entrances connected the shop and lobby through the interior",
                );
            }
            demo.checked_stacked_lobby = true;
            0.18
        }
        Stage::Stair(ascending) => {
            traverse_flight(expedition, current, demo.visit.stairs, ascending)?;
            if let Some(proof) = &mut demo.walkup {
                proof.record_stair(current, position(expedition));
            }
            0.15
        }
        Stage::SetbackFlight(flight, ascending) => {
            traverse_flight(expedition, current, flight, ascending)?;
            demo.setback
                .as_mut()
                .ok_or("missing setback visit")?
                .record_flight(current, position(expedition));
            0.15
        }
        Stage::Studio(ref action) => {
            if matches!(action, studio::Action::Private { .. }) {
                demo.checked_privacy = true;
            }
            let delay = demo
                .studio
                .as_mut()
                .ok_or("missing studio visit")?
                .act(expedition, current, action)?;
            if let studio::Action::OpenStairDoor(gate) = action {
                demo.opened.push(gate.anchor);
            }
            delay
        }
        Stage::CheckSetbackEdge => {
            demo.setback
                .as_mut()
                .ok_or("missing setback visit")?
                .check_edge(&mut expedition.world, current)?;
            0.12
        }
        Stage::CheckPrivacy => {
            if current.level != demo.visit.unit.level
                || expedition.world.door_open_at(demo.visit.unit)
                || expedition.world.is_walkable(demo.visit.unit.point)
                || route(&expedition.world, demo.visit.furnished_room, false).is_some()
                || !demo.closed_neighbors(&expedition.world)
            {
                return Err("a private dwelling was accessible through a closed portal");
            }
            if let Some(proof) = &mut demo.walkup {
                proof.check_privacy(&mut expedition.world, current, &demo.visit)?;
            }
            demo.checked_privacy = true;
            0.10
        }
        Stage::CheckSharedDoor => {
            demo.walkup
                .as_mut()
                .ok_or("missing walk-up visit")?
                .check_shared(&mut expedition.world, current, &demo.visit)?;
            0.15
        }
        Stage::ObserveVestibule => {
            demo.walkup
                .as_mut()
                .ok_or("missing walk-up visit")?
                .observe_vestibule(&expedition.world, current, &demo.visit)?;
            0.15
        }
        Stage::ObserveRoom { at, kind } => {
            if current != at
                || expedition.world.active_storeys().and_then(|plan| {
                    (plan.id == demo.visit.id).then_some(())?;
                    plan.floor(at.level)?.cell(at.point)
                }) != Some(FloorCellKind::Room(kind))
            {
                return Err("the visit did not reach the planned room on its own level");
            }
            demo.visited_rooms
                .push(json!({"room": format!("{kind:?}"), "position": at}));
            0.10
        }
        Stage::SaveReload => {
            let before = (demo.walkup.is_some() || demo.shop.is_some() || demo.studio.is_some())
                .then(|| expedition.world.to_json());
            if current
                != (StoreyPosition {
                    point: demo.visit.furnished_room,
                    level: demo.visit.unit.level,
                })
                || !demo.checked_privacy
                || !save_expedition(expedition)
                || !restore(commands, expedition)
                || position(expedition) != current
                || expedition.world.active_storeys().map(|plan| plan.id) != Some(demo.visit.id)
                || !demo
                    .opened
                    .iter()
                    .all(|&door| expedition.world.door_open_at(door))
                || !expedition.world.door_open_at(demo.visit.unit)
                || !demo.closed_neighbors(&expedition.world)
            {
                return Err("the save did not restore the dwelling position and door states");
            }
            if let Some(proof) = &demo.setback {
                proof.verify_reload(&expedition.world)?;
            }
            if let Some(studio) = &mut demo.studio {
                let before = before
                    .and_then(Result::ok)
                    .ok_or("could not serialize studio checkpoint")?;
                if expedition.world.to_json().ok().as_ref() != Some(&before) {
                    return Err("studio checkpoint bytes changed across reload");
                }
                studio.saved_bytes = Some(before.len());
            } else if let Some(proof) = &mut demo.walkup {
                let before = before
                    .and_then(Result::ok)
                    .ok_or("could not serialize the walk-up checkpoint")?;
                proof.verify_reload(&expedition.world, &before)?;
            } else if let Some(proof) = &mut demo.shop {
                let before = before
                    .and_then(Result::ok)
                    .ok_or("could not serialize the shop checkpoint")?;
                proof.verify_reload(&expedition.world, &before)?;
            }
            demo.saved = Some(current);
            0.3
        }
        Stage::Shot(image) => {
            capture_frame(commands, expedition, image);
            demo.views
                .push(json!({"image": image, "position": current}));
            0.30
        }
        Stage::Foreground(stage) => {
            detached::compare_foreground(commands, expedition, demo, foreground, stage)?
        }
    };
    Ok(())
}

fn traverse_flight(
    expedition: &mut Expedition,
    current: StoreyPosition,
    flight: StairFlight,
    ascending: bool,
) -> Result<(), &'static str> {
    let (from, to) = if ascending {
        (flight.lower, flight.upper)
    } else {
        (flight.upper, flight.lower)
    };
    if from != current || !begin_stair(expedition, ascending) || position(expedition) != to {
        return Err("missing expected stair transition");
    }
    Ok(())
}

fn neighbors_are_closed(world: &Sandbox, neighbors: &[StoreyPosition]) -> bool {
    neighbors.iter().all(|&door| {
        !world.door_open_at(door)
            && (world.player_level() != door.level || !world.is_walkable(door.point))
    })
}

fn finish(
    expedition: &Expedition,
    demo: &mut HousingDemo,
    foreground: &detached::ForegroundView,
) -> Result<(), &'static str> {
    let current = position(expedition);
    let stacked = demo
        .visit
        .retail
        .as_ref()
        .and_then(|retail| retail.stacked.as_ref());
    if current != at_ground(demo.visit.exit)
        || expedition.world.tile(current.point).terrain == Terrain::Floor
        || demo.saved.is_none()
        || demo.upstairs_steps < 4
        || demo.visit.retail.is_some() != demo.checked_retail
        || (demo.visit.detached.is_some() && demo.visited_rooms.len() != 3)
        || (stacked.is_some()
            && (!demo.checked_stacked_stock
                || !demo.checked_stacked_lobby
                || demo.visited_rooms.len() != 2
                || expedition.world.tile(current.point).terrain != Terrain::Pavement))
        || !demo.closed_neighbors(&expedition.world)
        || demo.views.len() != demo.scene.captures().len()
    {
        return Err("the scripted visit did not complete the round trip");
    }
    let mut report = json!({
        "seed": expedition.world.seed(),
        "version": expedition.world.generation_version(),
        "program": match demo.scene {
            HousingScene::Apartment => "apartment",
            HousingScene::Studio(StudioLayout::Straight) => "studio building",
            HousingScene::Studio(_) => "branched-gallery studio building",
            HousingScene::Shop => "mixed-use shop",
            HousingScene::ShopAccess(ShopAccessKind::FrontLobby) => "mixed-use shop with front resident entry",
            HousingScene::ShopAccess(ShopAccessKind::SidePassage) => "mixed-use shop with side resident entry",
            HousingScene::ShopAccess(ShopAccessKind::ExteriorStair) => "shop with exterior residential stair",
            HousingScene::ShopAccess(ShopAccessKind::ThroughSales) => "shop with residential access through sales",
            HousingScene::Infill => "suburban infill apartment",
            HousingScene::RetailStack => "stacked retail apartment",
            HousingScene::Setback => "upper-setback apartment",
            HousingScene::Tower => "downtown residential tower",
            HousingScene::WalkupHall => "suburban walk-up with a common hall",
            HousingScene::WalkupVestibule => "suburban walk-up with paired vestibules",
            HousingScene::Detached(_) => "detached house",
        },
        "building": demo.visit.id,
        "start": demo.visit.start,
        "stairEntrance": demo.visit.entry,
        "lowerLanding": demo.visit.stairs.lower,
        "upperLanding": demo.visit.stairs.upper,
        "plannedFloors": demo.visit.floor_count,
        "dwellings": demo.visit.dwellings,
        "footprintChunks": demo.visit.footprint_chunks,
        "dwellingDoor": demo.visit.unit,
        "privateTiles": demo.visit.private_cells,
        "privateDoorBlockedRouteBeforeOpening": demo.checked_privacy,
        "neighborDoorsStillClosed": demo.visit.neighbors,
        "openedDoorsRestored": demo.opened,
        "savedAndRestoredPosition": demo.saved,
        "stockroom": demo.visit.retail.as_ref().map(|visit| visit.stockroom),
        "groundUsesVerifiedSeparate": demo.checked_retail,
        "finalPosition": current,
        "walkingSteps": demo.walking_steps,
        "upstairsSteps": demo.upstairs_steps,
        "views": demo.views,
    });
    if let Some(study) = &demo.studio {
        report["studio"] = study.report(&demo.visited_rooms)?;
    }
    if let Some(context) = &demo.visit.infill {
        report["infill"] = context.clone();
    }
    if let Some(proof) = &demo.setback {
        let key = if matches!(demo.scene, HousingScene::Tower) {
            "apartmentTower"
        } else {
            "apartmentSetback"
        };
        report[key] = proof.report(&expedition.world, demo.saved)?;
    }
    if let Some(proof) = &demo.walkup {
        report["walkup"] = proof.report(&expedition.world)?;
    }
    if let Some(stacked) = stacked {
        let mut details = stacked.context.clone();
        details["stockroomDoorBlockedBeforeOpening"] = json!(demo.checked_stacked_stock);
        details["groundUsesSeparateWithBothStreetDoorsOpen"] = json!(demo.checked_stacked_lobby);
        details["roomsVisited"] = json!(demo.visited_rooms);
        report["retailStack"] = details;
    }
    if let Some(shop) = &demo.shop {
        report["shopAccess"] = shop.report(expedition, demo)?;
    }
    if let Some(evidence) = demo
        .foreground
        .finish(foreground, expedition, demo.visit.id)?
    {
        report["foregroundCutaway"] = evidence;
    }
    if let Some(house) = &demo.visit.detached {
        let mut details = house.geometry.clone();
        details["bedroomDoor"] = json!(demo.visit.unit);
        details["bedroomDoorBlockedRouteBeforeOpening"] = json!(demo.checked_privacy);
        details["roomsVisited"] = json!(demo.visited_rooms);
        report["detached"] = details;
    }
    fs::write(
        expedition.capture_dir.join(if demo.studio.is_some() {
            "studio-survey.json"
        } else {
            "housing-survey.json"
        }),
        report.to_string(),
    )
    .map_err(|_| "could not write the housing survey")?;
    demo.waiting_for_captures = true;
    demo.delay = 10.0;
    Ok(())
}

fn script(visit: &Visit, scene: HousingScene, seed: u64) -> VecDeque<Stage> {
    use Stage::{
        CheckPrivacy, CheckRetail, CheckStackedLobby, CheckStackedStockDoor, Frame, ObserveRoom,
        Open, SaveReload, Shot, Stair,
    };

    if let Some(house) = &visit.detached {
        let evidence = seed == 731
            && matches!(
                scene,
                HousingScene::Detached(DetachedHouseFamily::CenterHall)
            );
        return detached::script(visit, house, evidence);
    }
    let captures = scene.captures();
    let mut stages = VecDeque::from([
        Frame {
            zoom: 1.35,
            street: true,
            status: match scene {
                HousingScene::Apartment => {
                    "The street entrance leads to the shared apartment lobby."
                }
                HousingScene::Shop => "The shop and dwelling have distinct street entrances.",
                HousingScene::RetailStack => {
                    "The shopfront and shared residential lobby have their own sidewalk entrances."
                }
                HousingScene::Infill => {
                    "This suburban apartment opens onto a street outside the metro core."
                }
                HousingScene::ShopAccess(_)
                | HousingScene::Studio(_)
                | HousingScene::Setback
                | HousingScene::Tower
                | HousingScene::WalkupHall
                | HousingScene::WalkupVestibule => {
                    unreachable!("specialized housing visits have their own stages")
                }
                HousingScene::Detached(_) => unreachable!("detached visits have their own stages"),
            },
        },
        Shot(captures[0]),
    ]);
    let stacked = visit
        .retail
        .as_ref()
        .and_then(|retail| retail.stacked.as_ref());
    if let Some(retail) = &visit.retail {
        stages.extend([
            walk(at_ground(retail.entrance), true),
            Open(at_ground(retail.entrance)),
        ]);
        if let Some(stacked) = stacked {
            let sale = at_ground(stacked.sales_floor);
            stages.extend([
                walk(sale, false),
                ObserveRoom {
                    at: sale,
                    kind: RoomKind::Retail,
                },
            ]);
        }
        for &door in &retail.stock_doors {
            stages.push_back(walk(at_ground(door), true));
            if stacked.is_some_and(|stacked| stacked.stock_door == door) {
                stages.push_back(CheckStackedStockDoor);
            }
            stages.push_back(Open(at_ground(door)));
        }
        let stockroom = at_ground(retail.stockroom);
        stages.push_back(walk(stockroom, false));
        if stacked.is_some() {
            stages.push_back(ObserveRoom {
                at: stockroom,
                kind: RoomKind::Storage,
            });
        }
        stages.extend([
            CheckRetail,
            Frame { zoom: 1.13, street: false, status: "The retail floor opens to its stockroom. The residential stairs have their own entrance." },
            Shot(captures[1]),
            walk(at_ground(visit.start), false),
        ]);
        if let Some(stacked) = stacked {
            stages.push_back(walk(at_ground(stacked.lobby_sidewalk), false));
        }
    }
    stages.extend([
        walk(at_ground(visit.entry), true),
        Open(at_ground(visit.entry)),
        walk(visit.stairs.lower, false),
    ]);
    if visit.retail.is_some() {
        if stacked.is_some() {
            stages.push_back(CheckStackedLobby);
        }
        stages.extend([
            Frame {
                zoom: 1.10,
                street: false,
                status: "The street-side door opens to the dwelling stair.",
            },
            Shot(captures[2]),
        ]);
    }
    stages.extend([Stair(true), walk(visit.unit, true), CheckPrivacy]);
    if visit.retail.is_none() {
        stages.extend([
            Frame {
                zoom: 1.06,
                street: false,
                status: "The shared landing ends at closed private entrances.",
            },
            Shot(captures[1]),
        ]);
    }
    stages.extend([
        Open(visit.unit),
        walk(
            StoreyPosition {
                point: visit.furnished_room,
                level: visit.unit.level,
            },
            false,
        ),
        SaveReload,
        Frame {
            zoom: 1.00,
            street: false,
            status: "Reloaded the furnished dwelling, including its open entrance.",
        },
        Shot(if visit.retail.is_some() {
            captures[3]
        } else {
            captures[2]
        }),
        walk(visit.stairs.upper, false),
        Stair(false),
        walk(at_ground(visit.exit), false),
    ]);
    if visit.retail.is_none() || stacked.is_some() {
        stages.extend([
            Frame {
                zoom: 1.35,
                street: true,
                status: "Returned to the street through the shared lobby.",
            },
            Shot(if stacked.is_some() {
                captures[4]
            } else {
                captures[3]
            }),
        ]);
    }
    stages
}

fn walk(to: StoreyPosition, adjacent: bool) -> Stage {
    Stage::Walk { to, adjacent }
}

fn choose_visit(world: &RegionalWorld, scene: HousingScene) -> Option<Visit> {
    if let HousingScene::Detached(family) = scene {
        return detached::choose(world, family);
    }
    if matches!(scene, HousingScene::Infill) {
        return choose_infill_visit(world);
    }
    if matches!(scene, HousingScene::RetailStack) {
        return retail_stack::choose(world);
    }
    let center = world.spawn().chunk();
    let mut seen = BTreeSet::new();
    (-13..=13)
        .flat_map(|y| (-13..=13).map(move |x| ChunkCoord::new(center.x + x, center.y + y)))
        .flat_map(|chunk| world.buildings_in_chunk(chunk))
        .filter(|plan| plan.kind == scene.kind() && seen.insert(plan.id))
        .filter_map(|plan| select_visit(world, &plan, scene))
        .min_by_key(|visit| {
            let needs_neighbor =
                matches!(scene, HousingScene::Apartment) && visit.neighbors.is_empty();
            (
                needs_neighbor,
                visit.footprint_chunks < 2,
                manhattan(world.spawn(), visit.start),
                visit.id,
            )
        })
}

fn choose_infill_visit(world: &RegionalWorld) -> Option<Visit> {
    if world.version() < INFILL_GENERATOR_VERSION {
        return None;
    }
    let metro = *world
        .atlas()
        .settlements()
        .iter()
        .find(|site| site.kind == SettlementKind::Metro)?;
    // Allow for the distance between the generating block's center and the
    // entrance, so apartments on the core boundary do not count as infill.
    let min_radius_squared = i64::from(metro.radius / 3 + 100).pow(2);
    let route = world.metro_survey_route();
    let route_probes = route.iter().flat_map(|route| {
        route
            .points
            .iter()
            .rev()
            .copied()
            .take_while(|&point| point != route.edge)
            .step_by(144)
            .take(8)
            .map(|point| (point, "metro survey arterial"))
    });
    let other_probes = infill_belt_probes(world, metro)
        .into_iter()
        .map(|point| (point, "metro arterial belt"));
    let mut visited_chunks = BTreeSet::new();
    let mut seen_plans = BTreeSet::new();
    let (mut visit, probe, source) =
        route_probes
            .chain(other_probes)
            .find_map(|(probe, source)| {
                let center = probe.chunk();
                (-INFILL_SEARCH_CHUNKS..=INFILL_SEARCH_CHUNKS)
                    .flat_map(|y| {
                        (-INFILL_SEARCH_CHUNKS..=INFILL_SEARCH_CHUNKS)
                            .map(move |x| ChunkCoord::new(center.x + x, center.y + y))
                    })
                    .filter(|&chunk| visited_chunks.insert(chunk))
                    .flat_map(|chunk| world.buildings_in_chunk(chunk))
                    .filter(|plan| {
                        plan.kind == BuildingKind::Apartment && seen_plans.insert(plan.id)
                    })
                    .filter(|plan| {
                        let dx = i64::from(plan.door.x - metro.center.x);
                        let dy = i64::from(plan.door.y - metro.center.y);
                        dx * dx + dy * dy > min_radius_squared
                            && world.atlas().sample(plan.door).is_some_and(|sample| {
                                sample.land_use == LandUse::Suburban
                                    && sample.settlement == Some(metro)
                            })
                    })
                    .filter_map(|plan| select_visit(world, &plan, HousingScene::Infill))
                    .filter(|visit| visit.footprint_chunks >= 2)
                    .min_by_key(|visit| {
                        (
                            !(4..=5).contains(&visit.floor_count),
                            visit.dwellings < 6,
                            manhattan(probe, visit.start),
                            visit.id,
                        )
                    })
                    .map(|visit| (visit, probe, source))
            })?;
    visit.infill = Some(infill_context(
        world,
        &visit,
        metro,
        route.as_ref(),
        probe,
        source,
    ));
    Some(visit)
}

fn infill_belt_probes(world: &RegionalWorld, metro: Settlement) -> Vec<Point> {
    let mut probes = Vec::new();
    // Past the short district handoff, the arterial uses the atlas road's
    // alignment. Probe a few radial depths without rasterizing whole links.
    for link in world
        .atlas()
        .roads()
        .iter()
        .filter(|link| link.from == metro.id || link.to == metro.id)
        .take(8)
    {
        for depth in [650, 1_250, 2_100] {
            let radius = f64::from(metro.radius / 3 + depth);
            let radius_from_center = |point: Point| {
                f64::from(point.x - metro.center.x).hypot(f64::from(point.y - metro.center.y))
            };
            let crosses = |a: Point, b: Point| {
                (radius_from_center(a) < radius && radius_from_center(b) >= radius)
                    .then_some((a, b))
            };
            let crossing = if link.from == metro.id {
                link.points
                    .windows(2)
                    .find_map(|pair| crosses(pair[0], pair[1]))
            } else {
                link.points
                    .windows(2)
                    .rev()
                    .find_map(|pair| crosses(pair[1], pair[0]))
            };
            if let Some((mut a, mut b)) = crossing {
                while manhattan(a, b) > 2 {
                    let middle = Point::new(a.x.midpoint(b.x), a.y.midpoint(b.y));
                    if radius_from_center(middle) < radius {
                        a = middle;
                    } else {
                        b = middle;
                    }
                }
                probes.push(b);
            }
        }
    }
    probes
}

fn infill_context(
    world: &RegionalWorld,
    visit: &Visit,
    metro: Settlement,
    route: Option<&SurveyRoute>,
    probe: Point,
    source: &'static str,
) -> Value {
    let half = INFILL_CONTEXT_SIDE_METRES / 2;
    let min = Point::new(visit.id.x - half, visit.id.y - half);
    let max = Point::new(visit.id.x + half, visit.id.y + half);
    let lower = min.chunk();
    let upper = Point::new(max.x - 1, max.y - 1).chunk();
    let mut seen = BTreeSet::new();
    let mut apartments = 0;
    let mut houses = 0;
    let mut dwellings = 0;
    for y in lower.y..=upper.y {
        for x in lower.x..=upper.x {
            for plan in world.buildings_in_chunk(ChunkCoord::new(x, y)) {
                if !(min.x..max.x).contains(&plan.door.x)
                    || !(min.y..max.y).contains(&plan.door.y)
                    || !seen.insert(plan.id)
                {
                    continue;
                }
                apartments += usize::from(plan.kind == BuildingKind::Apartment);
                houses += usize::from(plan.kind == BuildingKind::House);
                dwellings += plan.dwellings.len();
            }
        }
    }
    let dx = f64::from(visit.id.x - metro.center.x);
    let dy = f64::from(visit.id.y - metro.center.y);
    let distance = dx.hypot(dy).round() as i32;
    json!({
        "settlement": metro.id,
        "settlementKind": "Metro",
        "landUse": "Suburban",
        "coreRadiusMetres": metro.radius / 3,
        "distanceFromMetroCenterMetres": distance,
        "metresBeyondUrbanCore": distance - metro.radius / 3,
        "startTerrain": world.tile(visit.start).terrain,
        "siteProbe": probe,
        "siteProbeSource": source,
        "metroSurveyEnd": route.map(|route| route.end),
        "nearestMetroSurveyTileManhattanMetres": route.and_then(|route| {
            route.points.iter().map(|&point| manhattan(point, visit.start)).min()
        }),
        "entranceWindow": {
            "minInclusive": min,
            "maxExclusive": max,
            "areaSquareMetres": INFILL_CONTEXT_SIDE_METRES.pow(2),
            "buildings": seen.len(),
            "apartments": apartments,
            "houses": houses,
            "dwellings": dwellings,
        },
    })
}

fn select_visit(world: &RegionalWorld, plan: &BuildingPlan, scene: HousingScene) -> Option<Visit> {
    let structure = plan.resolved_storeys.as_deref()?;
    let stairs = *structure
        .stairs
        .iter()
        .find(|flight| flight.lower.level == 0)?;
    let lower = structure.floor(stairs.lower.level)?;
    let upper = structure.floor(stairs.upper.level)?;
    let infill = matches!(scene, HousingScene::Infill);
    let (start, entry, retail) = match scene {
        HousingScene::RetailStack => retail_stack::select(world, plan, lower, stairs)?,
        HousingScene::Apartment | HousingScene::Infill => {
            let start = if infill {
                street_approach(world, plan)?
            } else {
                approach(world, plan, plan.door, 3)?
            };
            route_between(plan.door, stairs.lower.point, false, |point| {
                clear(lower, point, &[])
            })?;
            (start, plan.door, None)
        }
        HousingScene::Shop => {
            let start = approach(world, plan, plan.door, 3)?;
            let (entry, retail) = select_shop(world, plan, lower, stairs)?;
            (start, entry, Some(retail))
        }
        HousingScene::ShopAccess(_)
        | HousingScene::Detached(_)
        | HousingScene::Studio(_)
        | HousingScene::Setback
        | HousingScene::Tower
        | HousingScene::WalkupHall
        | HousingScene::WalkupVestibule => return None,
    };
    let exit = if infill || matches!(scene, HousingScene::RetailStack) {
        start
    } else {
        approach(world, plan, entry, 3)?
    };
    let (dwelling, furnished_room) = plan
        .dwellings
        .iter()
        .filter_map(|unit| {
            (unit.entrance.level == upper.level).then_some(())?;
            if upper.cell(unit.entrance.point) != Some(FloorCellKind::Door) {
                return None;
            }
            route_between(stairs.upper.point, unit.entrance.point, true, |point| {
                clear(upper, point, &[])
            })?;
            let target = choose_room(upper, unit.entrance.point, &unit.cells)?;
            Some((unit, target))
        })
        .max_by_key(|(unit, target)| {
            (manhattan(unit.entrance.point, *target), unit.entrance.point)
        })?;
    let neighbors: Vec<_> = plan
        .dwellings
        .iter()
        .map(|unit| unit.entrance)
        .filter(|&door| door.level == dwelling.entrance.level && door != dwelling.entrance)
        .collect();
    if infill
        && (neighbors.is_empty()
            || !neighbors.iter().all(|door| {
                upper.cell(door.point) == Some(FloorCellKind::Door)
                    && route_between(stairs.upper.point, door.point, true, |point| {
                        clear(upper, point, &[])
                    })
                    .is_some()
            }))
    {
        return None;
    }
    let (center, chunks) = visit_footprint(plan);
    Some(Visit {
        id: plan.id,
        center,
        start,
        entry,
        exit,
        stairs,
        unit: dwelling.entrance,
        furnished_room,
        neighbors,
        footprint_chunks: chunks.len(),
        floor_count: structure.above_ground_floors(),
        dwellings: plan.dwellings.len(),
        private_cells: dwelling.cells.len(),
        retail,
        infill: None,
        detached: None,
    })
}

fn visit_footprint(plan: &BuildingPlan) -> (Vec3, BTreeSet<ChunkCoord>) {
    let corner = ground(plan.door);
    let (min, max) = plan
        .tiles
        .iter()
        .copied()
        .map(ground)
        .fold((corner, corner), |(min, max), tile| {
            (min.min(tile), max.max(tile))
        });
    (
        min.midpoint(max),
        plan.tiles.iter().map(|point| point.chunk()).collect(),
    )
}

fn select_shop(
    world: &RegionalWorld,
    plan: &BuildingPlan,
    floor: &FloorPlan,
    stairs: StairFlight,
) -> Option<(Point, RetailVisit)> {
    let stockroom = plan.supply;
    if floor.cell(stockroom) != Some(FloorCellKind::Room(RoomKind::Storage)) {
        return None;
    }
    let doors: Vec<_> = floor
        .cells
        .iter()
        .filter_map(|cell| (cell.kind == FloorCellKind::Door).then_some(cell.point))
        .collect();
    if route_between(stockroom, stairs.lower.point, false, |point| {
        clear(floor, point, &doors)
    })
    .is_some()
    {
        return None;
    }
    let path = route_between(plan.door, stockroom, false, |point| {
        clear(floor, point, &doors)
    })?;
    let stock_doors = path
        .into_iter()
        .filter(|&point| doors.contains(&point))
        .collect::<Vec<_>>();
    if stock_doors.is_empty() {
        return None;
    }
    let entry = doors
        .iter()
        .copied()
        .filter(|&door| door != plan.door)
        .find(|&door| {
            approach(world, plan, door, 3).is_some()
                && route_between(door, stairs.lower.point, false, |point| {
                    clear(floor, point, &[])
                })
                .is_some()
        })?;
    Some((
        entry,
        RetailVisit {
            entrance: plan.door,
            stockroom,
            stock_doors,
            interior: floor.cells.iter().map(|cell| cell.point).collect(),
            stacked: None,
        },
    ))
}

fn choose_room(floor: &FloorPlan, entrance: Point, private: &[Point]) -> Option<Point> {
    let mut targets: Vec<_> = private
        .iter()
        .copied()
        .filter(|&point| {
            matches!(
                floor.cell(point),
                Some(FloorCellKind::Room(RoomKind::Living | RoomKind::Rest))
            ) && clear(floor, point, &[])
        })
        .collect();
    targets.sort_unstable_by_key(|&target| {
        let has_near_fixture = floor
            .props
            .iter()
            .any(|prop| manhattan(prop.point, target) <= 2);
        (
            !has_near_fixture,
            Reverse(manhattan(entrance, target)),
            target,
        )
    });
    targets.into_iter().find(|&target| {
        route_between(entrance, target, false, |point| {
            clear(floor, point, &[entrance])
        })
        .is_some_and(|walk| walk.len() >= 4)
    })
}

fn approach(world: &RegionalWorld, plan: &BuildingPlan, door: Point, length: i32) -> Option<Point> {
    [(0, -1), (0, 1), (-1, 0), (1, 0)]
        .into_iter()
        .find_map(|(dx, dy)| {
            (1..=length)
                .all(|step| {
                    let point = Point::new(door.x + dx * step, door.y + dy * step);
                    let tile = world.tile(point);
                    !plan.tiles.contains(&point)
                        && tile.terrain != Terrain::Floor
                        && tile.walkable()
                })
                .then_some(Point::new(door.x + dx * length, door.y + dy * length))
        })
}

fn street_approach(world: &RegionalWorld, plan: &BuildingPlan) -> Option<Point> {
    [(0, -1), (0, 1), (-1, 0), (1, 0)]
        .into_iter()
        .find_map(|(dx, dy)| {
            (1..=12)
                .map(|step| {
                    let point = Point::new(plan.door.x + dx * step, plan.door.y + dy * step);
                    (step, point, world.tile(point))
                })
                .take_while(|(_, point, tile)| {
                    !plan.tiles.contains(point) && tile.terrain != Terrain::Floor && tile.walkable()
                })
                .find(|(step, _, tile)| {
                    *step >= 3 && matches!(tile.terrain, Terrain::Road | Terrain::Pavement)
                })
                .map(|(_, point, _)| point)
        })
}

fn clear(floor: &FloorPlan, point: Point, open: &[Point]) -> bool {
    floor.cell(point).is_some_and(|cell| {
        matches!(cell, FloorCellKind::Room(_))
            || (cell == FloorCellKind::Door && open.contains(&point))
    }) && floor.props.iter().all(|prop| prop.point != point)
}

fn position(expedition: &Expedition) -> StoreyPosition {
    StoreyPosition {
        point: expedition.world.player(),
        level: expedition.world.player_level(),
    }
}

fn at_ground(point: Point) -> StoreyPosition {
    StoreyPosition { point, level: 0 }
}
