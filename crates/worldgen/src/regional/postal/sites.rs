use std::collections::{BTreeMap, BTreeSet, VecDeque, btree_map::Entry};

use crate::{BuildingKind, BuildingPlan, Point, Terrain, sample};

use super::{
    PostalBranch, PostalTier, RegionalWorld,
    program::{fit as fit_program, offset},
};
use crate::regional::{
    EstateBuilding, EstateBuildingKind, POSTAL_DRESSING_REGION_GENERATOR_VERSION, TractParcel,
    TractParcelKind, TractTile, tract::site::within,
};

const CARDINAL: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];
const SITE_RANK: u64 = 0x0940_7ac8_bdf9_8215;
const CURB_RANK: u64 = 0xe7b4_200d_967e_be2c;
const MAX_WALK: usize = 28;
const BRANCHES_PER_TIER: usize = 1;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Frontage {
    Straight,
    Flexible,
}

#[derive(Clone, Copy)]
enum Location {
    Tract(Point),
    Urban(Point),
}

struct Fit {
    location: Location,
    municipality: u32,
    parcel: TractParcel,
    branch: PostalBranch,
}

pub(super) fn fit(world: &mut RegionalWorld) -> BTreeMap<Point, PostalBranch> {
    let mut branches = BTreeMap::new();
    let mut towns = BTreeSet::new();
    let mut existing = BTreeMap::new();
    // In a region with an untouched civic office, reuse its shell and threshold.
    for tract in world.settlement_tracts() {
        for parcel in &tract.parcels {
            if let Some(fit) = reuse(world, parcel, |p| tract.tile(p)) {
                existing.insert(parcel.id, (tract.settlement, fit));
            }
        }
    }
    for district in world.urban_districts() {
        for parcel in &district.parcels {
            if let Some(fit) = reuse(world, parcel, |p| district.tile(p)) {
                existing.insert(parcel.id, (district.settlement, fit));
            }
        }
    }
    for parcel in world
        .tracts
        .service_parcels_mut()
        .chain(world.urban.service_parcels_mut())
    {
        if let Some((municipality, (plan, branch))) = existing.remove(&parcel.id)
            && towns.insert(municipality)
        {
            parcel.plan = Some(plan);
            branches.insert(branch.id, branch);
        }
    }
    for frontage in [Frontage::Straight, Frontage::Flexible] {
        if frontage == Frontage::Flexible
            && world.version() < POSTAL_DRESSING_REGION_GENERATOR_VERSION
        {
            break;
        }
        for tier in [PostalTier::District, PostalTier::Local] {
            let already = branches
                .values()
                .filter(|branch| branch.tier == tier)
                .count();
            for fit in infill(
                world,
                (tier, frontage),
                &mut towns,
                BRANCHES_PER_TIER.saturating_sub(already),
            ) {
                let walk = if frontage == Frontage::Flexible {
                    let route = &fit.branch.street_to_entrance;
                    &route[1..route.len() - 1]
                } else {
                    &[]
                };
                match fit.location {
                    Location::Tract(site) => world.tracts.infill_postal(site, fit.parcel, walk),
                    Location::Urban(site) => {
                        world.urban.insert_service_parcel(site, fit.parcel, walk)
                    }
                }
                branches.insert(fit.branch.id, fit.branch);
            }
        }
    }
    branches
}

fn reuse(
    world: &RegionalWorld,
    parcel: &TractParcel,
    surface: impl Fn(Point) -> Option<TractTile>,
) -> Option<(BuildingPlan, PostalBranch)> {
    let plan = parcel.plan_ref()?;
    if parcel.kind != TractParcelKind::Service
        || plan.kind != BuildingKind::Civic
        || plan.civic_venue().is_some()
        || world.neighborhood_hall(parcel.id).is_some()
        || world.vocational_site(parcel.id).is_some()
    {
        return None;
    }
    let [dx, dy] = parcel.forward;
    let origin = offset(plan.door, [dy, -dx], -7);
    if ![9, 12].into_iter().any(|depth| {
        let mut generic = EstateBuilding::new(
            EstateBuildingKind::Office,
            origin,
            parcel.forward,
            14,
            depth,
            false,
        )
        .plan();
        generic.kind = BuildingKind::Civic;
        generic == *plan
    }) {
        return None;
    }
    let curb = |p| roadside_sidewalk(world, &surface, p);
    let front = outside_route(world, parcel.approach, curb, |p| {
        matches!(surface(p), Some(TractTile::Path | TractTile::Sidewalk))
            && world.tile(p).terrain == Terrain::Pavement
    })?;
    let public = front.into_iter().chain([plan.door]).collect();
    program(world, parcel, plan, public, &surface)
}

fn infill(
    world: &RegionalWorld,
    recipe: (PostalTier, Frontage),
    towns: &mut BTreeSet<u32>,
    count: usize,
) -> Vec<Fit> {
    if count == 0 {
        return Vec::new();
    }
    let rank = |site: Point| sample(world.seed(), SITE_RANK, site.x, site.y);
    let mut catalog: Vec<_> = world
        .settlement_tracts()
        .iter()
        .filter(|site| {
            world.tile(site.access).terrain == Terrain::Road
                && site.road_approach().last() == Some(&site.access)
        })
        .map(|site| (rank(site.id), site.id, Location::Tract(site.id)))
        .chain(
            world
                .urban_districts()
                .iter()
                .filter(|site| {
                    site.accesses
                        .iter()
                        .any(|&access| world.tile(access).terrain == Terrain::Road)
                })
                .map(|site| (rank(site.id), site.id, Location::Urban(site.id))),
        )
        .collect();
    catalog.sort_unstable_by_key(|&(rank, id, _)| (rank, id));
    use rayon::prelude::*;
    let mut admitted = Vec::new();
    let eval_loc = |location: Location, blocked_towns: &BTreeSet<u32>| -> Option<Fit> {
        match location {
            Location::Tract(id) => {
                let site = world
                    .settlement_tracts()
                    .iter()
                    .find(|s| s.id == id)
                    .unwrap();
                (!blocked_towns.contains(&site.settlement))
                    .then(|| {
                        vacant(
                            world,
                            recipe,
                            location,
                            site.settlement,
                            &site.parcels,
                            site.tiles(),
                            |p| site.tile(p),
                        )
                    })
                    .flatten()
            }
            Location::Urban(id) => {
                let site = world.urban_districts().iter().find(|s| s.id == id).unwrap();
                (!blocked_towns.contains(&site.settlement))
                    .then(|| {
                        vacant(
                            world,
                            recipe,
                            location,
                            site.settlement,
                            &site.parcels,
                            site.tiles(),
                            |p| site.tile(p),
                        )
                    })
                    .flatten()
            }
        }
    };
    let mut idx = 0usize;
    while idx < catalog.len() && admitted.len() < count {
        let end = (idx + 16).min(catalog.len());
        let batch = &catalog[idx..end];
        let found = batch
            .par_iter()
            .enumerate()
            .find_map_first(|(rel, &(_, _, location))| {
                eval_loc(location, towns).map(|fit| (rel, fit))
            });
        if let Some((rel, fit)) = found {
            towns.insert(fit.municipality);
            admitted.push(fit);
            idx += rel + 1;
        } else {
            idx = end;
        }
    }
    admitted
}

fn vacant(
    world: &RegionalWorld,
    (tier, frontage): (PostalTier, Frontage),
    location: Location,
    municipality: u32,
    parcels: &[TractParcel],
    tiles: impl Iterator<Item = (Point, TractTile)>,
    surface: impl Fn(Point) -> Option<TractTile>,
) -> Option<Fit> {
    let (width, depth) = match tier {
        PostalTier::Local => (11, 9),
        PostalTier::District => (14, 12),
    };
    let mut mouths: Vec<_> = tiles
        .filter(|&(_, role)| role == TractTile::Sidewalk)
        .map(|(p, _)| (sample(world.seed(), CURB_RANK, p.x, p.y), p))
        .collect();
    mouths.sort_unstable();
    mouths.dedup();
    for (_, mouth) in mouths {
        if !walkable(world, mouth, Terrain::Pavement) {
            continue;
        }
        for inward in CARDINAL {
            let outside = inward.map(|axis| -axis);
            let other_walk = offset(mouth, outside, 1);
            let street = offset(mouth, outside, 2);
            if surface(other_walk) != Some(TractTile::Sidewalk)
                || !walkable(world, other_walk, Terrain::Pavement)
                || surface(street) != Some(TractTile::Street)
                || world.tile(street).terrain != Terrain::Road
            {
                continue;
            }
            let right = [inward[1], -inward[0]];
            let from = |x, y| offset(offset(mouth, right, x), inward, y);
            for front in [3, 6, 9, 12] {
                if let Some((parcel, branch)) = fit_plot(
                    world,
                    parcels,
                    &surface,
                    from,
                    inward,
                    [width, depth, front],
                    frontage,
                ) {
                    return Some(Fit {
                        location,
                        municipality,
                        parcel,
                        branch,
                    });
                }
            }
        }
    }
    None
}

fn fit_plot(
    world: &RegionalWorld,
    parcels: &[TractParcel],
    surface: &impl Fn(Point) -> Option<TractTile>,
    at: impl Fn(i32, i32) -> Point,
    inward: [i32; 2],
    [width, depth, front]: [i32; 3],
    frontage: Frontage,
) -> Option<(TractParcel, PostalBranch)> {
    let left = -(width / 2);
    let (min, max) = bounds(at(left - 1, 1), at(left + width, front + depth));
    if parcels
        .iter()
        .any(|p| min.x < p.max.x && p.min.x < max.x && min.y < p.max.y && p.min.y < max.y)
        || !rectangle(min, max).all(|p| {
            surface(p) == Some(TractTile::Meadow)
                && world.neighborhood_park_at(p).is_none()
                && world.building_id_at(p).is_none()
                && world.airport_at(p).is_none()
                && world.airport_link_surface_at(p).is_none()
                && world.airport_coach_surface_at(p).is_none()
        })
    {
        return None;
    }
    let level = world.tile(at(0, 0)).elevation;
    let buildable = |p| {
        walkable(world, p, Terrain::Grass)
            && world.atlas().is_dry_ground(p)
            && world.tile(p).elevation == level
    };
    let shell_bounds = bounds(at(left, front), at(left + width - 1, front + depth - 1));
    let shell_cells: BTreeSet<_> = rectangle(shell_bounds.0, shell_bounds.1).collect();
    if !shell_cells.iter().copied().all(buildable)
        || !world.urban_verges.intersecting(&shell_cells).is_empty()
    {
        return None;
    }
    let (path, public_routes) = match frontage {
        Frontage::Straight => {
            // Retain the planted strip on either side of the public approach.
            let path = [1, 0].into_iter().find_map(|half| {
                let path = bounds(at(-half, 1), at(half, front - 1));
                let paving: BTreeSet<_> = rectangle(path.0, path.1).collect();
                (paving.iter().copied().all(buildable)
                    && world.urban_verges.intersecting(&paving).is_empty())
                .then_some(path)
            })?;
            (
                path,
                vec![(0..=front).map(|along| at(0, along)).collect::<Vec<_>>()],
            )
        }
        Frontage::Flexible => {
            let sides = left - 1..=left + width;
            let cells = bounds(at(*sides.start(), 1), at(*sides.end(), front - 1));
            let curb: BTreeSet<_> = sides
                .map(|across| at(across, 0))
                .filter(|&p| {
                    roadside_sidewalk(world, surface, p)
                        && walkable(world, p, Terrain::Pavement)
                        && world.tile(p).elevation == level
                })
                .collect();
            let clear: BTreeSet<_> = rectangle(cells.0, cells.1)
                .filter(|&p| {
                    buildable(p) && world.urban_verges.intersecting(&[p].into()).is_empty()
                })
                .collect();
            let routes = [0, -1, 1, -2, 2, -3, 3]
                .into_iter()
                .filter_map(|across| {
                    let path = outside_route(
                        world,
                        at(across, front - 1),
                        |p| curb.contains(&p),
                        |p| curb.contains(&p) || clear.contains(&p),
                    )?;
                    (path.len() <= front as usize + 7)
                        .then(|| path.into_iter().chain([at(across, front)]).collect())
                })
                .collect::<Vec<_>>();
            ((min, min), routes)
        }
    };
    let mut shell = EstateBuilding::new(
        EstateBuildingKind::Office,
        at(left, front),
        inward,
        width,
        depth,
        false,
    )
    .plan();
    shell.kind = BuildingKind::Civic;
    public_routes.into_iter().find_map(|public| {
        let [.., approach, entry] = public.as_slice() else {
            return None;
        };
        let mut parcel = TractParcel {
            id: *entry,
            kind: TractParcelKind::Service,
            donor: None,
            approach: *approach,
            forward: inward,
            min,
            max,
            compact: None,
            plan: None,
            donor_lot: None,
            path,
        };
        let (plan, branch) = program(world, &parcel, &shell, public, surface)?;
        parcel.plan = Some(plan);
        Some((parcel, branch))
    })
}

fn rectangle(min: Point, max: Point) -> impl Iterator<Item = Point> {
    (min.y..max.y).flat_map(move |y| (min.x..max.x).map(move |x| Point::new(x, y)))
}

fn program(
    world: &RegionalWorld,
    parcel: &TractParcel,
    shell: &BuildingPlan,
    public: Vec<Point>,
    surface: &impl Fn(Point) -> Option<TractTile>,
) -> Option<(BuildingPlan, PostalBranch)> {
    let mirror = if sample(world.seed(), SITE_RANK, parcel.id.x, parcel.id.y) & 1 == 0 {
        1
    } else {
        -1
    };
    let fits = [mirror, -mirror].into_iter().filter_map(|mirror| {
        fit_program(
            shell,
            parcel.forward,
            mirror,
            public.clone(),
            |door, outward| {
                let start = offset(door, outward, 1);
                let curb = |p| roadside_sidewalk(world, surface, p);
                let allowed = |p| {
                    if public.iter().skip(1).any(|&q| q == p) || shell.tiles.contains(&p) {
                        return false;
                    }
                    let rule = match surface(p) {
                        Some(TractTile::Meadow | TractTile::Lawn)
                            if within(p, parcel.min, parcel.max)
                                && world.atlas().is_dry_ground(p)
                                && world.urban_verge_plant_at(p).is_none() =>
                        {
                            Terrain::Grass
                        }
                        Some(TractTile::Path | TractTile::Sidewalk) => Terrain::Pavement,
                        _ => return false,
                    };
                    walkable(world, p, rule)
                };
                outside_route(world, start, curb, allowed)
                    .map(|path| path.into_iter().chain([door]).collect())
            },
        )
    });
    fits.min_by_key(|(_, branch)| branch.staff_approach.as_ref().map_or(usize::MAX, Vec::len))
}

fn roadside_sidewalk(
    world: &RegionalWorld,
    surface: &impl Fn(Point) -> Option<TractTile>,
    p: Point,
) -> bool {
    surface(p) == Some(TractTile::Sidewalk)
        && CARDINAL.into_iter().any(|step| {
            let near = offset(p, step, 1);
            let far = offset(p, step, 2);
            [
                (near, true),
                (far, surface(near) == Some(TractTile::Sidewalk)),
            ]
            .into_iter()
            .any(|(next, joins)| {
                joins
                    && surface(next) == Some(TractTile::Street)
                    && world.tile(next).terrain == Terrain::Road
            })
        })
}

fn walkable(world: &RegionalWorld, point: Point, terrain: Terrain) -> bool {
    let tile = world.tile(point);
    tile.terrain == terrain
        && tile.feature.is_none()
        && world.building_id_at(point).is_none()
        && !world.ground_detail_blocks_at(point)
}

fn outside_route(
    world: &RegionalWorld,
    start: Point,
    curb: impl Fn(Point) -> bool,
    allowed: impl Fn(Point) -> bool,
) -> Option<Vec<Point>> {
    if !allowed(start) {
        return None;
    }
    let mut visits = BTreeMap::from([(start, start)]);
    let mut queue = VecDeque::from([(start, 0)]);
    while let Some((point, steps)) = queue.pop_front() {
        if curb(point) {
            let mut route = vec![point];
            while *route.last()? != start {
                route.push(visits[route.last()?]);
            }
            return Some(route);
        }
        if steps == MAX_WALK {
            continue;
        }
        let grade = world.tile(point).elevation;
        for side in CARDINAL {
            let next = offset(point, side, 1);
            if allowed(next)
                && world.tile(next).elevation.abs_diff(grade) <= 1
                && let Entry::Vacant(visit) = visits.entry(next)
            {
                visit.insert(point);
                queue.push_back((next, steps + 1));
            }
        }
    }
    None
}

fn bounds(a: Point, b: Point) -> (Point, Point) {
    (
        Point::new(a.x.min(b.x), a.y.min(b.y)),
        Point::new(a.x.max(b.x) + 1, a.y.max(b.y) + 1),
    )
}

#[cfg(all(test, feature = "legacy-worldgen"))]
mod tests {
    use super::*;
    use crate::regional::POSTAL_BRANCH_REGION_GENERATOR_VERSION;

    #[test]
    fn postal_detour_paves_the_signed_cells_without_removing_verge_plants() {
        let archived =
            RegionalWorld::with_version(13781, POSTAL_BRANCH_REGION_GENERATOR_VERSION).unwrap();
        assert!(archived.postal_branches().next().is_none());
        let world = RegionalWorld::new(13781).unwrap();
        let branch = world
            .postal_branches()
            .find(|branch| branch.tier == PostalTier::Local)
            .expect("the Local branch fits beside the planting");
        let route = &branch.street_to_entrance;
        let moves: BTreeSet<_> = route
            .windows(2)
            .map(|p| [p[1].x - p[0].x, p[1].y - p[0].y])
            .collect();
        assert!(moves.len() > 1 && moves.iter().all(|step| CARDINAL.contains(step)));
        assert_eq!(route.last(), Some(&branch.entrance));
        let parcel = world
            .urban_districts()
            .iter()
            .flat_map(|s| &s.parcels)
            .chain(world.settlement_tracts().iter().flat_map(|s| &s.parcels))
            .find(|parcel| parcel.id == branch.id)
            .unwrap();
        let plan = parcel.plan_ref().unwrap();
        assert_eq!(plan.id, branch.entrance);
        assert_eq!(plan.resolved_storeys.as_ref().unwrap().id, branch.entrance);
        assert_eq!(world.building_id_at(branch.entrance), Some(branch.id));
        assert_eq!(
            offset(route[route.len() - 2], parcel.forward, 1),
            branch.entrance
        );
        let paved: BTreeSet<_> = route[1..route.len() - 1].iter().copied().collect();
        assert_eq!(archived.tile(route[0]).terrain, Terrain::Pavement);
        assert!(paved.iter().all(|&p| {
            archived.tile(p).terrain == Terrain::Grass
                && world.tile(p).terrain == Terrain::Pavement
                && !world.ground_detail_blocks_at(p)
                && within(p, parcel.min, parcel.max)
        }));
        assert!(archived.urban_verges.intersecting(&paved).is_empty());
        assert!(world.urban_verges.intersecting(&paved).is_empty());
        let chunks: BTreeSet<_> = route.iter().map(|p| p.chunk()).collect();
        for chunk in chunks {
            assert_eq!(
                archived.urban_verge_plants_in_chunk(chunk),
                world.urban_verge_plants_in_chunk(chunk)
            );
        }
        println!("seed 13781 Local outlet {:?}, route {:?}", route[0], route);
    }
}
