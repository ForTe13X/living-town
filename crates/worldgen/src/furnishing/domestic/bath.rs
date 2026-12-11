use super::{DomesticFixture, DomesticRole, DomesticRoomVariant, Group, Room, step};
use crate::{
    Point,
    storeys::{FloorCellKind, FloorEdgeKind},
};

const SHORTLIST: usize = 16;

pub(super) fn fit(room: &Room<'_>) -> Option<Group> {
    let vanities = room.one_cell_candidates(DomesticRole::Vanity);
    let toilets = room.one_cell_candidates(DomesticRole::Toilet);

    let tubs = if room.cells.len() >= 10 {
        tubs(room)
    } else {
        Vec::new()
    };
    let showers: Vec<_> = room
        .one_cell_candidates(DomesticRole::Shower)
        .into_iter()
        .filter(|fixture| screen(room, fixture).is_some())
        .collect();

    let (variant, mut fittings) = [
        (DomesticRoomVariant::BathTub, tubs.as_slice()),
        (DomesticRoomVariant::BathShower, showers.as_slice()),
        (DomesticRoomVariant::BathWash, &[]),
    ]
    .into_iter()
    .find_map(|(variant, bathing)| {
        select(
            room,
            &vanities,
            &toilets,
            bathing,
            variant == DomesticRoomVariant::BathWash,
        )
        .map(|group| (variant, group))
    })?;

    let [vanity, toilet, ..] = fittings.as_slice() else {
        return None;
    };
    let mirror = room.mounted(DomesticRole::Mirror, vanity.point, vanity.facing, 15);
    let wc = toilet.point;
    let towels_near = fittings
        .get(2)
        .map_or(vanity.point, |fixture| fixture.point);
    if let Some(shower) = fittings.get(2)
        && shower.role == DomesticRole::Shower
        && let Some(panel) = screen(room, shower)
    {
        fittings.push(panel);
    }
    fittings.push(mirror);
    if let Some(fixture) = room.spare_mount(&fittings, DomesticRole::TowelRail, towels_near, 11) {
        fittings.push(fixture);
    }
    if let Some(fixture) = room.spare_mount(&fittings, DomesticRole::PaperHolder, wc, 7) {
        fittings.push(fixture);
    }
    Some((variant, fittings))
}

fn select(
    room: &Room<'_>,
    vanities: &[DomesticFixture],
    toilets: &[DomesticFixture],
    baths: &[DomesticFixture],
    wash_only: bool,
) -> Option<Vec<DomesticFixture>> {
    for vanity in vanities.iter().take(SHORTLIST) {
        for toilet in toilets.iter().take(SHORTLIST) {
            if vanity.point == toilet.point
                || vanity.working.contains(&toilet.point)
                || toilet.working.contains(&vanity.point)
            {
                continue;
            }
            if wash_only && room.accepts(&[vanity, toilet]) {
                return Some(vec![vanity.clone(), toilet.clone()]);
            }
            for bath in baths.iter().take(SHORTLIST) {
                if room.accepts(&[vanity, toilet, bath]) {
                    return Some(vec![vanity.clone(), toilet.clone(), bath.clone()]);
                }
            }
        }
    }
    None
}

fn tubs(room: &Room<'_>) -> Vec<DomesticFixture> {
    let mut candidates = Vec::new();
    for &point in &room.cells {
        for facing in 0..4 {
            let end = step(point, facing + 1);
            if ![point, end]
                .into_iter()
                .all(|p| room.clear_body(p) && room.solid_wall(p, facing))
                || room.floor.edge_between(point, end).is_some()
            {
                continue;
            }
            let working: Vec<Point> = [point, end]
                .into_iter()
                .filter_map(|p| {
                    let side = step(p, facing);
                    room.contact(p, side).then_some(side)
                })
                .collect();
            if working.is_empty() {
                continue;
            }
            let mut tub = room.fixture(DomesticRole::Tub, point, facing);
            tub.footprint = vec![point, end];
            tub.working = working;
            candidates.push(tub);
        }
    }
    candidates.sort_unstable_by_key(|f| {
        (
            std::cmp::Reverse(f.working.len()),
            room.rank(f.role, f.point, f.facing),
            f.point,
            f.facing,
        )
    });
    candidates
}

fn screen(room: &Room<'_>, shower: &DomesticFixture) -> Option<DomesticFixture> {
    let facing = (shower.facing + 1) % 4;
    let end = step(shower.point, facing);
    if room.reserved.protects_opening(end)
        || matches!(
            room.floor.cell(end),
            Some(FloorCellKind::Door | FloorCellKind::Opening)
        )
        || matches!(
            room.floor
                .edge_between(shower.point, end)
                .map(|edge| edge.kind),
            Some(FloorEdgeKind::Door { .. } | FloorEdgeKind::Window)
        )
    {
        return None;
    }
    let mut panel = room.fixture(DomesticRole::ShowerScreen, shower.point, facing);
    panel.screen_edge = Some([shower.point, end]);
    Some(panel)
}
