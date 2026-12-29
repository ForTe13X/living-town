//! Jointly fit the landing, common vertical shaft and occupied floor plans.
//! Identical storeys share their survey and their solved interior. A tower
//! therefore costs one search per actual setback, not one per storey.
use super::*;

struct Template {
    plate: Plate,
    program: Program,
}

fn templates(b: &NonGridBuilding, survey: &Plate, structure: &TownStructure) -> Vec<Template> {
    let mut plans = vec![];
    let mut add = |level, outline| {
        let plate = survey.clip(level, outline);
        let program = Program::new(b, level > 0, plate.shell);
        plans.push(Template { plate, program });
    };
    for band in structure.bands() {
        add(band.start, band.plate);
        if band.start == 0 && band.end > 1 {
            add(1, band.plate);
        }
    }
    plans
}

impl Template {
    fn layout(
        &self,
        core: Option<StairCore>,
        role: NonGridBuildingRole,
    ) -> Option<(TownFloor, i32)> {
        let (mut floor, mut cost) = furnishing::fit(&self.plate, core, role, &self.program)?;
        if !matches!(
            role,
            NonGridBuildingRole::HotelLodging | NonGridBuildingRole::ClinicApothecary
        ) {
            return Some((floor, cost));
        }

        rooms::private_rooms(&self.plate, &mut floor, role);
        let exposed = |plan: &TownFloor| {
            plan.fixtures
                .iter()
                .any(|f| f.kind == NonGridFixtureKind::Bed && f.room == 0)
        };
        if !exposed(&floor) {
            return Some((floor, cost));
        }

        // Optimising the service count can favour a second counter over
        // a separate treatment bay. Re-run the affected plate with the
        // first enclosed bed ranked as a service, before moving the shaft.
        let mut brief = self.program.clone();
        brief.prioritize_enclosure = true;
        if let Some((mut alternative, loss)) = furnishing::fit(&self.plate, core, role, &brief)
            && loss < furnishing::MISSING_SERVICE * 2
        {
            rooms::private_rooms(&self.plate, &mut alternative, role);
            if !exposed(&alternative) {
                return Some((alternative, loss));
            }
        }
        // If the lot is too tight, fall back to a public service floor.
        // An exposed bed never becomes an advertised guest or patient slot.
        floor
            .fixtures
            .retain(|f| f.kind != NonGridFixtureKind::Bed || f.room != 0);
        floor.exits = furnishing::prepare(&self.plate, &floor)?.links;
        cost += furnishing::MISSING_SERVICE * 2;
        Some((floor, cost))
    }
}

fn try_layout(
    sheets: &[Template],
    core: Option<StairCore>,
    role: NonGridBuildingRole,
    limit: i32,
) -> Option<(i32, Vec<TownFloor>)> {
    let mut floors = Vec::with_capacity(sheets.len());
    let mut cost = 0;
    for t in sheets {
        let (floor, penalty) = t.layout(core, role)?;
        cost += penalty;
        if cost >= limit {
            return None;
        }
        floors.push(floor);
    }
    Some((cost, floors))
}

pub(super) fn fit(b: NonGridBuilding, fx: &mut NonGridInteriorFixtures) {
    let structure = b.structure();
    let mut survey = Plate::survey(&b, &fx.interior_tiles, fx.entry, fx.stair_tile);
    let spine = structure.spine().expanded(-OUTER_WALL_MM);
    let target = survey.nodes[survey.stair.unwrap_or(survey.entry)].local;
    // Preserve the previous landing when it belongs to the common shaft.
    // Setbacks and a short rear wing can move it towards the street.
    let mut landings = survey
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(i, node)| {
            (i != survey.entry
                && spine
                    .expanded(-OUTER_WALL_MM - WALK_CLEARANCE_MM)
                    .contains(node.local))
            .then_some((dist2(target, node.local), i))
        })
        .collect::<Vec<_>>();
    landings.sort_unstable();
    if survey.stair.is_none() {
        landings = vec![(0, survey.entry)];
    }
    // A tight clinic or hotel can need a different shaft to separate
    // beds from public space while keeping an accessible washroom.
    let (turns, service_budget, total_budget) = if matches!(
        fx.role,
        NonGridBuildingRole::HotelLodging | NonGridBuildingRole::ClinicApothecary
    ) {
        (24, 80, 100)
    } else {
        (12, 28, 52)
    };
    let mut best = i32::MAX;
    let mut attempts = 0;
    'landing: for (_, landing) in landings {
        if b.storeys > 1 {
            survey.stair = Some(landing);
        }
        let sheets = templates(&b, &survey, &structure);
        let mut common = sheets[0].plate.clone();
        common.shell = spine;
        let mut stairs = rooms::stair_options(&common);
        let mut core = survey.stair.and_then(|_| stairs.next());
        if core.is_none() && survey.stair.is_some() {
            continue;
        }
        for _ in 0..turns {
            attempts += 1;
            if let Some((score, floors)) = try_layout(&sheets, core, fx.role, best) {
                best = score;
                fx.floors = floors;
                if survey.stair.is_some() {
                    fx.stair_tile = survey.nodes[landing].point;
                }
            }
            if core.is_none()
                || best < 50
                || (attempts >= 3 && best < 460)
                || (attempts >= 12 && best < furnishing::MISSING_SERVICE)
            {
                break 'landing;
            }
            core = stairs.next();
            if core.is_none() {
                break;
            }
        }
        // A small wing can leave only one useful orientation. Move the landing
        // before giving up a service or the privacy of the washroom.
        if best < furnishing::MISSING_SERVICE
            || (attempts >= service_budget && best < furnishing::MISSING_ESSENTIAL)
            || (attempts >= total_budget && best < i32::MAX)
        {
            break;
        }
    }
    assert!(!fx.floors.is_empty(), "infeasible structure {b:?}");
    // Scale departments only on the winning templates.
    if survey.stair.is_some() {
        survey.stair = Some(survey.index(fx.stair_tile));
    }
    for floor in &mut fx.floors {
        departments::equip(&survey, floor, fx.role);
        if fx.role == NonGridBuildingRole::WorkshopIndustrial {
            floor.benches = workshop::plan(&survey, floor);
        }
        if fx.role == NonGridBuildingRole::CinemaEntertainment {
            let entry = (floor.start_level == 0).then(|| b.interior_point_mm(fx.entry));
            let ceiling_mm = (1000. * b.storey_height_m()).round() as i32 - 120;
            let local = |n: usize| survey.nodes[n].local;
            let mut paths: Vec<_> = survey
                .edges()
                .filter(|&(i, _, d)| floor.exits[i] & (1 << d) != 0)
                .map(|(i, j, _)| (local(i), local(j)))
                .collect();
            if let Some(landing) = survey.stair.map(local) {
                paths.push((landing, landing));
            }
            if let Some(entry) = entry {
                paths.push((survey.door, entry));
            }
            let show = auditorium::plan(floor, entry, ceiling_mm, &paths);
            if !show.screens.is_empty() {
                floor.auditorium = Some(Box::new(show));
            }
        }
    }
    index_uses(&b, fx);
}

fn index_uses(b: &NonGridBuilding, fx: &mut NonGridInteriorFixtures) {
    for level in 0..fx.storey_count {
        let floor = fx
            .floors
            .iter()
            .rev()
            .find(|f| f.start_level <= level)
            .unwrap();
        for f in &floor.fixtures {
            let [x, z] = f.bounds.center();
            let [px, pz] = local_point(b, f.point);
            let (s, c) = b.obb.angle_rad.sin_cos();
            let (dx, dz) = (f64::from(x - px), f64::from(z - pz));
            let (u, v) = (dx * c - dz * s, dx * s + dz * c);
            let facing = if u.abs() > v.abs() {
                if u > 0. { 1 } else { 3 }
            } else if v > 0. {
                2
            } else {
                0
            };
            let a = NonGridFixtureAnchor {
                kind: f.kind,
                point: f.point,
                level: level as i8,
                facing,
            };
            fx.anchors.push(a);
            use NonGridFixtureKind::*;
            match f.kind {
                Bed => &mut fx.beds,
                Toilet => &mut fx.toilets,
                Vanity => &mut fx.vanities,
                Shower => &mut fx.showers,
                Stove | Fridge => &mut fx.kitchens,
                DiningSeat => &mut fx.dining_seats,
                Workstation => &mut fx.workstations,
                RetailShelf => &mut fx.retail_shelves,
                EntertainmentSeat | ArcadeCabinet | BookshopShelf | StageSeat => {
                    &mut fx.entertainment_seats
                }
            }
            .push(a);
        }
    }
}
