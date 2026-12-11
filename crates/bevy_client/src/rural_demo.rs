use bevy::prelude::*;
use serde_json::{Value, json};
use std::{cmp::Reverse, collections::VecDeque, fs, time::SystemTime};
use worldgen::{
    BuildingKind, BuildingPlan, Feature, Point, RoomKind, Terrain,
    region::{LandUse, ShoreSite},
    regional::{FarmsteadSite, RegionalWorld},
};

use super::{
    ActionResult, Expedition, Sandbox, capture_frame, finished_demo_capture, ground, interact,
    manhattan, restore, route, save_expedition,
};

const FARM_CAPTURES: [&str; 3] = [
    "01-county-frontage.png",
    "02-farmyard.png",
    "03-farmhouse-interior.png",
];
const SHORE_CAPTURES: [&str; 2] = ["01-shore-approach.png", "02-lake-shore.png"];

#[derive(Clone, Copy, Debug)]
pub(super) enum RuralScene {
    Farm,
    Shore,
}

#[derive(Clone, Copy)]
enum RuralRoute {
    Farm(FarmsteadSite),
    Shore { start: Point, site: ShoreSite },
}

impl RuralRoute {
    fn start(self) -> Point {
        match self {
            Self::Farm(site) => site.access,
            Self::Shore { start, .. } => start,
        }
    }

    fn captures(self) -> &'static [&'static str] {
        match self {
            Self::Farm(_) => &FARM_CAPTURES,
            Self::Shore { .. } => &SHORE_CAPTURES,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Stage {
    FrameStart,
    CaptureStart,
    WalkFromStart,
    Farmyard,
    Farmhouse,
    Interior,
    RestoreFarmhouse,
    Shore,
    WaitForCaptures,
}

struct FarmInterior {
    plan: BuildingPlan,
    destination: Point,
}

#[derive(Resource)]
pub(super) struct RuralDemo {
    route: RuralRoute,
    stage: Stage,
    delay: f32,
    started: SystemTime,
    interior: Option<FarmInterior>,
    steps: usize,
    views: Vec<Value>,
}

impl RuralDemo {
    pub(super) fn build(seed: u64, scene: RuralScene) -> Option<(Sandbox, Self)> {
        let mut chosen = None;
        let world = Sandbox::new_region_at(seed, |region| {
            let route = match scene {
                RuralScene::Farm => select_farm(region).map(RuralRoute::Farm),
                RuralScene::Shore => select_shore(region),
            }?;
            chosen = Some(route);
            Some(route.start())
        })?;
        Some((
            world,
            Self {
                route: chosen?,
                stage: Stage::FrameStart,
                delay: 1.4,
                started: SystemTime::now(),
                interior: None,
                steps: 0,
                views: Vec::new(),
            },
        ))
    }
}

pub(super) fn advance(
    mut commands: Commands,
    time: Res<Time>,
    demo: Option<ResMut<RuralDemo>>,
    mut expedition: ResMut<Expedition>,
    mut exit: MessageWriter<AppExit>,
) {
    let Some(mut demo) = demo else { return };
    if !expedition.path.is_empty() {
        return;
    }
    demo.delay -= time.delta_secs();
    let awaiting_captures = matches!(demo.stage, Stage::RestoreFarmhouse | Stage::WaitForCaptures);
    if awaiting_captures && !all_captures_ready(&expedition, &demo) {
        if demo.delay <= 0.0 {
            eprintln!("The rural survey captures did not finish");
            exit.write(AppExit::error());
        }
        return;
    }
    if let Stage::WaitForCaptures = demo.stage {
        exit.write(AppExit::Success);
    } else if (awaiting_captures || demo.delay <= 0.0)
        && let Err(error) = take_stage(&mut commands, &mut expedition, &mut demo)
    {
        eprintln!("Rural survey failed at {:?}: {error}", demo.stage);
        exit.write(AppExit::error());
    }
}

fn take_stage(
    commands: &mut Commands,
    expedition: &mut Expedition,
    demo: &mut RuralDemo,
) -> Result<(), &'static str> {
    let player = expedition.world.player();
    let (next, delay) = match (demo.stage, demo.route) {
        (Stage::FrameStart, selected) => {
            if player != selected.start() || expedition.world.player_level() != 0 {
                return Err("the survey did not start at its selected ground point");
            }
            expedition.zoom = 2.35;
            match selected {
                RuralRoute::Farm(site) => {
                    expedition.camera_focus =
                        Some(ground(site.access).lerp(ground(site.yard), 0.64));
                    expedition.status = "A county-road driveway leads into the farmyard.".into();
                }
                RuralRoute::Shore { start, site } => {
                    expedition.camera_focus = Some(ground(start).lerp(ground(site.dry), 0.30));
                    expedition.status = "Walking east from dry ground to the lake bank.".into();
                }
            }
            (Stage::CaptureStart, 0.75)
        }
        (Stage::CaptureStart, selected) => {
            shot(commands, expedition, demo, selected.captures()[0]);
            (Stage::WalkFromStart, 0.33)
        }
        (Stage::WalkFromStart, RuralRoute::Farm(site)) => {
            let path = route(&expedition.world, site.yard, false)
                .filter(|path| {
                    path.len() >= 8
                        && path.iter().all(|&point| {
                            matches!(
                                expedition.world.tile(point).terrain,
                                Terrain::Road | Terrain::Pavement
                            )
                        })
                })
                .ok_or("the county frontage did not connect through the driveway")?;
            expedition.camera_focus = Some(
                ground(site.house)
                    .midpoint(ground(site.shed))
                    .lerp(ground(site.yard), 0.30),
            );
            walk(expedition, demo, path);
            (Stage::Farmyard, 0.52)
        }
        (Stage::Farmyard, RuralRoute::Farm(site)) => {
            if player != site.yard || expedition.world.door_open(site.house) {
                return Err("the driveway did not reach the yard outside the closed farmhouse");
            }
            expedition.status = "The farmhouse and work shed share a paved working yard.".into();
            shot(commands, expedition, demo, FARM_CAPTURES[1]);
            let approach = route(&expedition.world, site.house, true)
                .ok_or("the farmhouse entrance could not be reached from the yard")?;
            walk(expedition, demo, approach);
            (Stage::Farmhouse, 0.25)
        }
        (Stage::Farmhouse, RuralRoute::Farm(site)) => {
            let (interior, path) = enter_farmhouse(expedition, site, player)?;
            let (min, max) = interior.plan.tiles.iter().copied().map(ground).fold(
                (ground(site.house), ground(site.house)),
                |(min, max), point| (min.min(point), max.max(point)),
            );
            demo.interior = Some(interior);
            expedition.camera_focus = Some(min.midpoint(max));
            expedition.zoom = 1.30;
            expedition.status =
                "The farmhouse entrance is open. Entering the furnished rooms.".into();
            walk(expedition, demo, path);
            (Stage::Interior, 0.62)
        }
        (Stage::Interior, RuralRoute::Farm(site)) => {
            verify_farmhouse(&expedition.world, demo, site)?;
            expedition.status =
                "Inside the farmhouse, with a work room and a separate sleeping room.".into();
            shot(commands, expedition, demo, FARM_CAPTURES[2]);
            (Stage::RestoreFarmhouse, 8.0)
        }
        (Stage::RestoreFarmhouse, RuralRoute::Farm(site)) => {
            if !save_expedition(expedition) || !restore(commands, expedition) {
                return Err("the farmhouse save and reload failed");
            }
            let plan = verify_farmhouse(&expedition.world, demo, site)?;
            let shed = expedition
                .world
                .buildings_in_chunk(site.shed.chunk())
                .into_iter()
                .find(|building| {
                    building.id == site.shed && building.kind == BuildingKind::Workshop
                })
                .ok_or("the detached working shed was not regenerated")?;
            write_report(
                expedition,
                demo,
                "farm",
                json!({
                    "farmstead": site.id, "access": site.access, "yard": site.yard,
                    "farmhouse": site.house, "shed": shed.id, "storeys": plan.storeys,
                    "furnishingSlots": plan.props.len(), "shedFurnishingSlots": shed.props.len(),
                    "savedAndRestoredPosition": player, "doorRestoredOpen": true,
                }),
            )?;
            (Stage::WaitForCaptures, 8.0)
        }
        (Stage::WalkFromStart, RuralRoute::Shore { site, .. }) => {
            let path = route(&expedition.world, site.dry, false)
                .filter(|path| path.len() >= 24)
                .ok_or("the lake bank could not be reached on foot from dry land")?;
            expedition.camera_focus = Some(ground(site.dry).lerp(ground(site.water), 0.38));
            walk(expedition, demo, path);
            (Stage::Shore, 0.65)
        }
        (Stage::Shore, RuralRoute::Shore { site, .. }) => {
            let details = verify_shore(&expedition.world, site)?;
            expedition.status = "The dry bank meets continuous lake water to the east.".into();
            shot(commands, expedition, demo, SHORE_CAPTURES[1]);
            write_report(expedition, demo, "shore", details)?;
            (Stage::WaitForCaptures, 8.0)
        }
        _ => return Err("invalid rural survey phase"),
    };
    demo.stage = next;
    demo.delay = delay;
    Ok(())
}

fn select_farm(region: &RegionalWorld) -> Option<FarmsteadSite> {
    let atlas = region.atlas();
    region
        .farmsteads()
        .iter()
        .copied()
        .filter(|site| {
            atlas.county_road(site.access)
                && region.tile(site.access).terrain == Terrain::Road
                && region.tile(site.house).feature == Some(Feature::Door)
                && region.tile(site.yard).walkable()
        })
        .min_by_key(|site| {
            // The camera looks from the southeast. Favor a visible driveway and
            // a compound that leaves open fields in frame around the buildings.
            let front_visible = site.access.x > site.yard.x || site.access.y > site.yard.y;
            let cropland = [(28, 12), (12, -28), (-28, -12), (-12, 28)]
                .into_iter()
                .filter(|&(x, y)| {
                    atlas
                        .sample(Point::new(site.yard.x + x, site.yard.y + y))
                        .is_some_and(|sample| sample.land_use == LandUse::Cropland)
                })
                .count();
            (
                !front_visible,
                Reverse(cropland),
                manhattan(site.access, Point::new(0, -60_000)),
                site.id,
            )
        })
}

fn select_shore(region: &RegionalWorld) -> Option<RuralRoute> {
    region.atlas().shore_sites().into_iter().find_map(|site| {
        let start = Point::new(site.dry.x - 26, site.dry.y);
        ((start.x..=site.dry.x).all(|x| region.tile(Point::new(x, start.y)).walkable())
            && region.tile(site.water).terrain == Terrain::Water)
            .then_some(RuralRoute::Shore { start, site })
    })
}

fn enter_farmhouse(
    expedition: &mut Expedition,
    site: FarmsteadSite,
    player: Point,
) -> Result<(FarmInterior, VecDeque<Point>), &'static str> {
    if manhattan(player, site.house) != 1
        || expedition.world.door_open(site.house)
        || interact(expedition, site.house) != ActionResult::DoorOpened
    {
        return Err("the player could not open the closed farmhouse entrance from outside");
    }
    let world = &expedition.world;
    let plan = world
        .buildings_in_chunk(site.house.chunk())
        .into_iter()
        .find(|building| building.id == site.house && building.kind == BuildingKind::House)
        .filter(|building| building.props.len() >= 4)
        .ok_or("the farmhouse interior was not furnished")?;
    let destination = plan
        .room_tiles
        .iter()
        .filter_map(|&(point, room)| {
            (room == RoomKind::Rest
                && world.is_walkable(point)
                && plan.props.iter().all(|prop| prop.point != point))
            .then_some((manhattan(point, site.house), point))
        })
        .max()
        .map(|(_, point)| point)
        .ok_or("there is no clear tile in the sleeping room")?;
    let path = route(world, destination, false)
        .filter(|path| path.contains(&site.house))
        .ok_or("the farmhouse entrance did not connect to the sleeping room")?;
    Ok((FarmInterior { plan, destination }, path))
}

fn verify_farmhouse<'a>(
    world: &Sandbox,
    demo: &'a RuralDemo,
    site: FarmsteadSite,
) -> Result<&'a BuildingPlan, &'static str> {
    let interior = demo
        .interior
        .as_ref()
        .ok_or("missing farmhouse interior plan")?;
    let player = world.player();
    if player != interior.destination
        || world.player_level() != 0
        || !world.door_open(site.house)
        || world.active_building_kind() != Some(BuildingKind::House)
        || !world
            .buildings_in_chunk(player.chunk())
            .contains(&interior.plan)
    {
        return Err("the farmhouse position, open door, or furnished plan did not match");
    }
    Ok(&interior.plan)
}

fn verify_shore(world: &Sandbox, site: ShoreSite) -> Result<Value, &'static str> {
    let atlas = world
        .atlas()
        .ok_or("the shore survey has no regional atlas")?;
    let lake = atlas
        .lake_at(site.water)
        .filter(|lake| lake.id == site.lake_id)
        .ok_or("the shore reference did not resolve to the selected lake")?;
    if world.player() != site.dry
        || atlas.is_lake(site.dry)
        || !world.is_walkable(site.dry)
        || world.tile(site.water).terrain != Terrain::Water
        || world.is_walkable(site.water)
    {
        return Err("the shore walk did not finish on dry ground beside impassable lake water");
    }
    let mut water_tiles = 0;
    for x in site.dry.x..=site.water.x {
        let point = Point::new(x, site.dry.y);
        let water = world.tile(point).terrain == Terrain::Water;
        if water != lake.contains(point) {
            return Err("the projected bank transect disagreed with the lake surface");
        }
        water_tiles += u32::from(water);
    }
    if water_tiles < 8 {
        return Err("the shore transect did not enter the lake");
    }
    Ok(json!({
        "dryBank": site.dry, "waterReference": site.water, "waterTilesInTransect": water_tiles,
        "lakeId": lake.id, "lakeAreaSquareMetres": lake.area_square_metres(),
        "lakeSurfaceElevationMetres": lake.surface_elevation_m,
    }))
}

fn walk(expedition: &mut Expedition, demo: &mut RuralDemo, path: VecDeque<Point>) {
    demo.steps += path.len();
    expedition.step_cooldown = 0.34;
    expedition.path = path;
}

fn shot(commands: &mut Commands, expedition: &Expedition, demo: &mut RuralDemo, name: &str) {
    capture_frame(commands, expedition, name);
    demo.views
        .push(json!({"image": name, "position": expedition.world.player()}));
}

fn all_captures_ready(expedition: &Expedition, demo: &RuralDemo) -> bool {
    demo.route
        .captures()
        .iter()
        .all(|name| finished_demo_capture(&expedition.capture_dir.join(name), demo.started))
}

fn write_report(
    expedition: &Expedition,
    demo: &RuralDemo,
    scene: &str,
    details: Value,
) -> Result<(), &'static str> {
    let report = json!({
        "scene": scene, "seed": expedition.world.seed(), "version": expedition.world.generation_version(),
        "start": demo.route.start(), "finalPosition": expedition.world.player(),
        "walkedSteps": demo.steps, "details": details, "views": demo.views,
    });
    let bytes =
        serde_json::to_vec_pretty(&report).map_err(|_| "could not format the survey report")?;
    fs::write(
        expedition.capture_dir.join(format!("{scene}-survey.json")),
        bytes,
    )
    .map_err(|_| "could not write the rural survey report")
}
