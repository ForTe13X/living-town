//! Street-to-household research visits. Every saved square is reached by ordinary movement.
use super::{
    indoor_walk::{path_to, paths},
    venue_walk::{adjacent, follow},
};
use sandbox_world::{
    Sandbox, WORLD_TICK,
    inhabitants::Resident,
    stock::{ItemKind, ItemStack, StockContainer},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
};
use worldgen::{
    BuildingPlan, Point, PropRole, RoomKind,
    furnishing::{
        dressing::{DressingKind, room_dressings},
        houseplants::{Houseplant, PlantMount, PlantSpecies, houseplants},
        seating::{SeatForm, SeatingGroup, seating_groups},
    },
    regional::RegionalWorld,
    storeys::{FloorCellKind, FloorPlan, StoreyPosition, plan_building},
};

pub type E = Box<dyn Error>;
pub use worldgen::regional::HOUSEPLANT_REGION_GENERATOR_VERSION as CURRENT;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Window,
    Cabinet,
    Clear,
    Rug,
    Upper(i8),
}
impl Family {
    pub fn parse(s: &str) -> Result<Self, E> {
        match s {
            "window" => Ok(Self::Window),
            "cabinet" => Ok(Self::Cabinet),
            "clear" => Ok(Self::Clear),
            "rug" => Ok(Self::Rug),
            "upper" => Ok(Self::Upper(1)),
            _ if s.starts_with("upper-") => {
                let level: i8 = s[6..].parse()?;
                if level < 1 {
                    return Err("upper level must be positive".into());
                }
                Ok(Self::Upper(level))
            }
            _ => Err("expected window, cabinet, clear, upper or upper-N".into()),
        }
    }
    fn level(self) -> i8 {
        match self {
            Self::Upper(level) => level,
            _ => 0,
        }
    }
}
pub(crate) fn at(point: Point, level: i8) -> StoreyPosition {
    StoreyPosition { point, level }
}
pub(crate) fn pos(w: &Sandbox) -> StoreyPosition {
    at(w.player(), w.player_level())
}
pub(crate) fn dist(p: Point, q: Point) -> u32 {
    p.x.abs_diff(q.x) + p.y.abs_diff(q.y)
}
pub(crate) fn walk(w: &mut Sandbox, f: &FloorPlan, target: Point) -> Result<(), E> {
    for _ in 0..40 {
        let available = paths(w, f);
        if available.contains_key(&target) {
            follow(w, &path_to(&available, target));
            return Ok(());
        }
        w.advance_time(WORLD_TICK);
    }
    Err(format!("No walk from {:?} to {target:?}", pos(w)).into())
}
fn plant_info(p: &Houseplant, level: i8) -> Value {
    json!({"species":format!("{:?}",p.species),"at":at(p.anchor,level),"facing":p.facing,"approach":at(p.approach,level),
    "window_facing":p.window_facing,"mount":match p.mount {PlantMount::Floor=>json!("floor"),PlantMount::Surface(s)=>json!({"role":format!("{:?}",s.role),"at":at(s.point,level),"facing":s.facing})}})
}
#[derive(Clone)]
pub struct Site {
    pub door: Point,
    street: Point,
    level: i8,
    group: SeatingGroup,
    unit: BTreeSet<Point>,
    pub plant: Option<Houseplant>,
    require_rug: bool,
    pub score: (bool, bool, bool, bool, u32, Point, Point),
}
pub fn find(region: &RegionalWorld, family: Family, address: Option<Point>) -> Vec<Site> {
    let level = family.level();
    let mut choices = Vec::new();
    let mut inspect = |b: &BuildingPlan, street: Point| {
        if address.is_some_and(|p| p != b.door) {
            return;
        }
        let floors = plan_building(b);
        let Some(f) = floors.floor(level) else { return };
        let plants = houseplants(region.seed(), region.version(), b, f);
        let marks = room_dressings(region.seed(), region.version(), b, f);
        let groups = seating_groups(region.seed(), region.version(), b, f);
        for group in &groups {
            let seat = group.seats[0];
            if f.cell(seat) != Some(FloorCellKind::Room(RoomKind::Living)) {
                continue;
            }
            let living = f.room_region(seat, |_| true);
            let private = b
                .dwellings
                .iter()
                .find(|s| s.entrance.level == level && s.cells.binary_search(&seat).is_ok());
            if level > 0 && private.is_none() {
                continue;
            }
            let unit: BTreeSet<_> = if let Some(private) = private {
                private.cells.iter().copied().collect()
            } else {
                f.cells.iter().map(|c| c.point).collect()
            };
            let available: Vec<_> = plants
                .iter()
                .filter(|p| living.contains(&p.anchor))
                .collect();
            let walls = marks
                .iter()
                .filter(|m| m.kind == DressingKind::Painting && living.contains(&m.anchor))
                .count();
            let plant = match family {
                Family::Rug if group.rug.is_none() => continue,
                Family::Rug | Family::Window => available
                    .iter()
                    .copied()
                    .filter(|p| {
                        p.mount == PlantMount::Floor
                            && (family == Family::Rug || p.window_facing.is_some())
                    })
                    .min_by_key(|p| {
                        (
                            p.species != PlantSpecies::SnakePlant,
                            dist(p.anchor, seat),
                            p.anchor,
                        )
                    }),
                Family::Cabinet => available.iter().copied().find(|p| {
                    p.species == PlantSpecies::Bonsai
                        && matches!(p.mount, PlantMount::Surface(_))
                        && group.side_table == Some(p.anchor)
                }),
                Family::Clear if !available.is_empty() || walls > 0 => continue,
                Family::Clear => None,
                Family::Upper(_) => available
                    .iter()
                    .copied()
                    .min_by_key(|p| (p.window_facing.is_none(), dist(p.anchor, seat), p.anchor)),
            };
            if matches!(family, Family::Rug | Family::Window | Family::Cabinet) && plant.is_none() {
                continue;
            }
            let has_kitchen = f.props.iter().any(|p| {
                unit.contains(&p.point)
                    && f.cell(p.point) == Some(FloorCellKind::Room(RoomKind::Kitchen))
            });
            if level == 0 && !has_kitchen {
                continue;
            }
            let score = (
                level > 0 && plant.is_none(),
                group.form != SeatForm::Sofa,
                plant.is_some_and(|p| {
                    family == Family::Window && p.species != PlantSpecies::SnakePlant
                }),
                !matches!(group.facing, 1 | 2),
                plant.map_or(0, |p| dist(p.anchor, seat)),
                b.door,
                seat,
            );
            choices.push(Site {
                door: b.door,
                street,
                level,
                group: group.clone(),
                unit,
                plant: plant.cloned(),
                require_rug: family == Family::Rug,
                score,
            });
        }
    };
    if level > 0 {
        if let Some(point) = address {
            for t in region.studio_transfers_near(point) {
                inspect(&t.receiver.build_plan(region.seed()), t.receiver.street)
            }
        } else {
            for t in region.studio_transfers().take(18) {
                inspect(&t.receiver.build_plan(region.seed()), t.receiver.street)
            }
        }
    } else {
        for s in region
            .fringe_sites()
            .iter()
            .take(if address.is_some() { usize::MAX } else { 360 })
        {
            if address.is_none_or(|p| p == s.id)
                && let Some(b) = region.fringe_house_plan(s.id)
            {
                inspect(&b, s.access)
            }
        }
    }
    choices.sort_by_key(|s| s.score);
    choices
}
#[derive(Default)]
pub struct Export {
    pub saves: BTreeMap<String, String>,
    pub routes: BTreeMap<String, Value>,
    pub report: Value,
}
impl Export {
    pub(crate) fn save(&mut self, w: &Sandbox, label: &str) -> Result<(), E> {
        self.saves.insert(label.into(), w.to_json()?);
        Ok(())
    }
    pub(crate) fn stop(
        &mut self,
        w: &Sandbox,
        label: &str,
        stops: &mut Vec<Value>,
    ) -> Result<(), E> {
        self.save(w, label)?;
        stops.push(json!({"name":label,"at":pos(w)}));
        Ok(())
    }
    pub(crate) fn route(&mut self, w: &Sandbox, label: &str, stops: Vec<Value>) {
        self.routes.insert(
            label.into(),
            json!({"seed":w.seed(),"generator":w.generation_version(),"stops":stops}),
        );
    }
}
fn enter(
    region: RegionalWorld,
    site: &Site,
    out: &mut Export,
    stops: &mut Vec<Value>,
) -> Result<(Sandbox, FloorPlan), E> {
    let mut w = Sandbox::from_region_at(region, site.street).ok_or("no regional street")?;
    out.stop(&w, "street", stops)?;
    let dx = (site.door.x - site.street.x).signum();
    let dy = (site.door.y - site.street.y).signum();
    if dx != 0 && dy != 0 {
        return Err("site does not have a straight registered frontage".into());
    }
    for step in 1..=dist(site.street, site.door) as i32 {
        follow(
            &mut w,
            &[Point::new(
                site.street.x + step * dx,
                site.street.y + step * dy,
            )],
        )
    }
    if w.active_building_plan().is_none_or(|b| b.id != site.door) {
        return Err("wrong street entrance".into());
    }
    out.stop(&w, "entrance", stops)?;
    let floors = plan_building(w.active_building_plan().unwrap());
    for lower in 0..site.level {
        let f = floors.floor(lower).ok_or("intermediate floor")?;
        let p = paths(&w, f);
        let stair = floors
            .stairs
            .iter()
            .find(|s| {
                s.lower.level == lower
                    && s.upper.level == lower + 1
                    && p.contains_key(&s.lower.point)
            })
            .ok_or("no public stair")?;
        walk(&mut w, f, stair.lower.point)?;
        let foot = if lower == 0 {
            "stair-foot".to_string()
        } else {
            format!("stair-foot-{lower}")
        };
        out.stop(&w, &foot, stops)?;
        if !w.use_stairs(true) || pos(&w) != stair.upper {
            return Err("wrong stair landing".into());
        }
        let landing = if lower == 0 {
            "landing".to_string()
        } else {
            format!("landing-{}", lower + 1)
        };
        out.stop(&w, &landing, stops)?;
    }
    Ok((
        w,
        floors.floor(site.level).ok_or("household floor")?.clone(),
    ))
}
fn living_view(w: &Sandbox, f: &FloorPlan, s: &Site) -> Result<Point, E> {
    let path = paths(w, f);
    let room = f.room_region(s.group.seats[0], |_| true);
    let desire = s.plant.as_ref().map_or(s.group.seats[0], |p| p.anchor);
    let faces: Vec<_> = s
        .group
        .seats
        .iter()
        .map(|p| adjacent(*p)[usize::from(s.group.facing)])
        .collect();
    room.into_iter()
        .filter(|p| {
            path.contains_key(p)
                && !faces.contains(p)
                && s.plant
                    .as_ref()
                    .is_none_or(|plant| *p != plant.anchor && *p != plant.approach)
        })
        .min_by_key(|p| {
            (
                dist(*p, Point::new(desire.x + 1, desire.y + 1)),
                dist(*p, s.group.seats[0]),
                *p,
            )
        })
        .ok_or_else(|| "no nonblocking living-room observation point".into())
}
fn available_bin(
    w: &Sandbox,
    f: &FloorPlan,
    s: &Site,
    kitchen: bool,
    existing: Option<StoreyPosition>,
) -> Result<(StockContainer, Point), E> {
    let living = f.room_region(s.group.seats[0], |_| true);
    let path = paths(w, f);
    w.active_stock()
        .into_iter()
        .filter(|b| b.at.level == s.level && s.unit.contains(&b.at.point) && !b.stacks.is_empty())
        .filter(|b| existing.is_none_or(|p| p == b.at))
        .filter_map(|b| {
            let is_kitchen = f.cell(b.at.point) == Some(FloorCellKind::Room(RoomKind::Kitchen));
            if kitchen && !(is_kitchen || s.level > 0 && b.role == PropRole::Counter) {
                return None;
            }
            if !kitchen && !living.contains(&b.at.point) {
                return None;
            }
            let preferred = adjacent(b.at.point)[usize::from(b.facing)];
            let stand = adjacent(b.at.point)
                .into_iter()
                .filter(|p| path.contains_key(p) && f.edge_between(*p, b.at.point).is_none())
                .min_by_key(|p| (*p != preferred, dist(*p, w.player()), *p))?;
            let score = (
                kitchen && !is_kitchen,
                !kitchen && s.group.side_table != Some(b.at.point),
                !kitchen && b.role != PropRole::Shelf,
                b.role != PropRole::Counter,
                dist(b.at.point, s.group.seats[0]),
                b.at,
            );
            Some((score, b, stand))
        })
        .min_by_key(|(k, ..)| *k)
        .map(|(_, b, p)| (b, p))
        .ok_or_else(|| {
            if kitchen {
                "household has no reachable stocked kitchen counter".into()
            } else {
                "no usable fitted living room stock".into()
            }
        })
}
fn bin_count(w: &Sandbox, at: StoreyPosition) -> Result<StockContainer, E> {
    w.stock_within_reach()
        .into_iter()
        .find(|b| b.at == at)
        .ok_or_else(|| "fixture is out of normal reach".into())
}
fn qty(items: &[ItemStack], what: ItemKind) -> u16 {
    items
        .iter()
        .filter(|s| s.item == what)
        .map(|s| s.quantity)
        .sum()
}
fn exchange(w: &mut Sandbox, b: &StockContainer, name: &str, out: &mut Export) -> Result<Value, E> {
    let item = b.stacks[0].item;
    let original = w.to_json()?;
    let snapshot = |w: &Sandbox| -> Result<Value, E> {
        let bin = bin_count(w, b.at)?;
        Ok(
            json!({"at":bin.at,"item":item,"item_units":qty(&bin.stacks,item),"total":bin.stacks.iter().map(|s|u32::from(s.quantity)).sum::<u32>(),"carried":qty(&w.inventory(),item)}),
        )
    };
    let before = snapshot(w)?;
    let start = format!("{name}-stocked");
    out.save(w, &start)?;
    let mut stops = vec![json!({"name":start,"at":pos(w),"shop_stock":before})];
    if !w.take_item(b.at, item) {
        return Err("player withdrawal failed".into());
    }
    let pocket = w.inventory();
    let mut after = snapshot(w)?;
    after["action"] = json!("take");
    assert_eq!(
        after["carried"].as_u64(),
        Some(before["carried"].as_u64().unwrap() + 1)
    );
    assert_eq!(
        after["item_units"].as_u64().unwrap() + 1,
        before["item_units"].as_u64().unwrap()
    );
    let label = format!("{name}-borrowed");
    out.save(w, &label)?;
    stops.push(json!({"name":label,"at":pos(w),"shop_stock":after}));
    let saved = w.to_json()?;
    let cold = Sandbox::from_json(&saved)?;
    assert_eq!(cold.to_json()?, saved);
    *w = cold;
    if !w.put_item(b.at, item) {
        return Err("player return failed".into());
    }
    let returned = snapshot(w)?;
    assert_eq!(before, returned);
    assert_eq!(w.to_json()?, original);
    let mut gate = returned.clone();
    gate["action"] = json!("return");
    let label = format!("{name}-restored");
    out.save(w, &label)?;
    stops.push(json!({"name":label,"at":pos(w),"shop_stock":gate}));
    out.route(w, &format!("{name}-route"), stops);
    Ok(
        json!({"before":before,"during":after,"pocket_during":pocket,"after":returned,"full_save_restored":true,"standing":pos(w),"role":format!("{:?}",b.role)}),
    )
}

fn ready(w: &Sandbox, f: &FloorPlan, s: &Site, wanted: StoreyPosition) -> Result<(), E> {
    if wanted.level != s.level || !s.unit.contains(&wanted.point) || f.cell(wanted.point).is_none()
    {
        return Err("plant selected outside the household".into());
    }
    if s.level > 0 && w.occupied_dwelling().is_none() {
        return Err("visitor is outside the private upper suite".into());
    }
    Ok(())
}
fn plant_handles(w: &Sandbox, level: i8) -> Value {
    json!(w.houseplants_on_floor(level).iter().map(|p|json!({"origin":{"building":p.origin.building,"at":p.origin.at},"plant":plant_info(&p.plant,level)})).collect::<Vec<_>>())
}
fn pot_move(
    w: &mut Sandbox,
    f: &FloorPlan,
    s: &Site,
    p: &Houseplant,
    out: &mut Export,
) -> Result<Value, E> {
    let origin = at(p.anchor, s.level);
    walk(w, f, p.approach)?;
    ready(w, f, s, origin)?;
    let source_view = pos(w);
    let id = json!({"building":s.door,"at":origin});
    let original_stock = w.active_stock();
    let original_plants = plant_handles(w, s.level);
    let mut steps = Vec::new();
    let mut mark = |w: &Sandbox,
                    label: &str,
                    dest: StoreyPosition,
                    held: bool,
                    action: Option<&str>|
     -> Result<(), E> {
        let mut gate = json!({"origin":id,"at":dest,"held":held});
        if let Some(a) = action {
            gate["action"] = json!(a)
        }
        out.save(w, label)?;
        steps.push(json!({"name":label,"at":pos(w),"houseplant":gate}));
        Ok(())
    };
    mark(w, "plant-original", origin, false, None)?;
    if !w.lift_plant(origin) {
        return Err("houseplant will not lift at its registered working side".into());
    }
    let held = w.carried_plant().ok_or("pot did not enter custody")?;
    assert_eq!((held.origin.at, held.origin.building), (origin, s.door));
    assert!(
        !w.houseplants_on_floor(s.level)
            .iter()
            .any(|q| q.origin == held.origin)
    );
    mark(w, "plant-held", origin, true, Some("lift"))?;
    let suspended = w.to_json()?;
    assert!(!w.lift_plant(origin));
    assert!(!w.place_plant(at(p.anchor, s.level + 1)));
    assert_eq!(w.to_json()?, suspended);
    *w = Sandbox::from_json(&suspended)?;
    assert_eq!(w.to_json()?, suspended);
    let available = paths(w, f);
    let mut options = Vec::new();
    let building = w.active_building_plan().ok_or("household")?;
    let targets = s
        .unit
        .iter()
        .copied()
        .filter(|q| *q != p.anchor && dist(*q, p.anchor) <= 12);
    for q in targets {
        if s.require_rug
            && !s
                .group
                .rug
                .as_ref()
                .is_some_and(|rug| rug.cells.contains(&q))
        {
            continue;
        }
        if let Some(other) = worldgen::furnishing::houseplants::placement(
            w.seed(),
            w.generation_version(),
            building,
            f,
            p,
            q,
        ) && available.contains_key(&other.approach)
        {
            let key = (
                f.cell(q) != f.cell(p.anchor),
                !matches!(other.mount, PlantMount::Floor),
                dist(q, p.anchor) < 2,
                other.window_facing.is_none(),
                dist(other.approach, p.approach),
                q,
            );
            options.push((key, other))
        }
    }
    options.sort_by_key(|(k, _)| *k);
    let mut relocated = None;
    for (_, candidate) in options {
        walk(w, f, candidate.approach)?;
        let dest = at(candidate.anchor, s.level);
        if !w.nearby_plant_destinations().contains(&dest) {
            continue;
        }
        if !w.place_plant(dest) {
            return Err("advertised placement was rejected".into());
        }
        let placed = w
            .houseplants_on_floor(s.level)
            .into_iter()
            .find(|q| q.origin == held.origin)
            .ok_or("lost plant after placement")?;
        assert_eq!(placed.plant.anchor, dest.point);
        mark(w, "plant-moved", dest, false, Some("place"))?;
        let saved = w.to_json()?;
        *w = Sandbox::from_json(&saved)?;
        assert_eq!(w.to_json()?, saved);
        if !w.lift_plant(dest) {
            return Err("could not lift the relocated pot".into());
        }
        mark(w, "plant-return-held", dest, true, Some("lift"))?;
        let mut position = plant_info(&placed.plant, s.level);
        if s.require_rug {
            assert_eq!(placed.plant.mount, PlantMount::Floor);
            position["on_registered_rug"] = json!(true);
        }
        relocated = Some(position);
        break;
    }
    walk(w, f, source_view.point)?;
    if !w.place_plant(origin) {
        return Err("unable to return pot to original support".into());
    }
    mark(w, "plant-restored", origin, false, Some("place"))?;
    assert!(w.carried_plant().is_none());
    assert_eq!(plant_handles(w, s.level), original_plants);
    assert_eq!(w.active_stock(), original_stock);
    if matches!(p.mount, PlantMount::Floor) && relocated.is_none() {
        return Err("no second legitimate plant placement in this home".into());
    }
    out.route(w, "plant-route", steps);
    Ok(
        json!({"source":plant_info(p,s.level),"relocated":relocated,"returned":true,"invalid_storey_unchanged":true,"custody_cold_exact":true,"same_stock":true}),
    )
}
fn resident_break(
    w: &mut Sandbox,
    f: &FloorPlan,
    s: &Site,
    out: &mut Export,
) -> Result<Option<Value>, E> {
    let living = f.room_region(s.group.seats[0], |_| true);
    let mut rested: Option<Resident> = None;
    for _ in 0..144 {
        w.advance_time(WORLD_TICK);
        if let Some(r) = w.inhabitants().into_iter().find(|r| {
            r.occupation == "Resident"
                && r.seated_at
                    .is_some_and(|a| a == r.at && a.level == s.level && living.contains(&a.point))
        }) {
            rested = Some(r);
            break;
        }
    }
    let Some(r) = rested else { return Ok(None) };
    let cushion = f
        .props
        .iter()
        .find(|p| p.point == r.at.point && p.role == PropRole::Chair)
        .ok_or("resident missing the fitted chair")?;
    assert_eq!(r.facing, cushion.facing);
    let tick = w.inhabitant_tick();
    out.save(w, "seated")?;
    let saved = w.to_json()?;
    let mut cold = Sandbox::from_json(&saved)?;
    assert_eq!(cold.to_json()?, saved);
    let mut left = None;
    for _ in 0..24 {
        w.advance_time(WORLD_TICK);
        cold.advance_time(WORLD_TICK);
        assert_eq!(w.to_json()?, cold.to_json()?);
        if left.is_none()
            && w.inhabitants()
                .iter()
                .any(|p| p.id == r.id && p.seated_at.is_none())
        {
            out.save(w, "after-rest")?;
            left = Some(w.inhabitant_tick());
        }
    }
    Ok(Some(
        json!({"tick":tick,"resident":r,"rose_tick":left,"cold_replay_ticks":24}),
    ))
}
pub fn visit(region: RegionalWorld, s: &Site, archive: bool) -> Result<Export, E> {
    let mut out = Export::default();
    let mut stops = Vec::new();
    let (mut w, f) = enter(region, s, &mut out, &mut stops)?;
    let stand = living_view(&w, &f, s)?;
    walk(&mut w, &f, stand)?;
    if s.level > 0 && w.occupied_dwelling().is_none() {
        return Err("not inside an occupied upper residence".into());
    }
    out.stop(&w, "living-room", &mut stops)?;
    let living = f.room_region(s.group.seats[0], |_| true);
    let marks = room_dressings(
        w.seed(),
        w.generation_version(),
        w.active_building_plan().unwrap(),
        &f,
    );
    let pictures: Vec<_> = marks
        .iter()
        .filter(|m| m.kind == DressingKind::Painting && living.contains(&m.anchor))
        .map(|m| json!({"at":at(m.anchor,s.level),"facing":m.facing,"variant":m.variant}))
        .collect();
    let initial_plants = plant_handles(&w, s.level);
    if archive {
        assert_eq!(initial_plants, json!([]))
    }
    let residents = w.inhabitants();
    let mut plant_state = None;
    if let Some(p) = s.plant.as_ref() {
        if !archive {
            walk(&mut w, &f, p.approach)?;
            out.stop(&w, "plant-view", &mut stops)?;
            plant_state = Some(pot_move(&mut w, &f, s, p, &mut out)?);
        } else if paths(&w, &f).contains_key(&p.approach) {
            walk(&mut w, &f, p.approach)?;
            out.stop(&w, "plant-view", &mut stops)?;
        }
    }
    let cabinet = available_bin(&w, &f, s, false, None);
    let mut cabinet_record = None;
    if let Ok((b, p)) = cabinet {
        walk(&mut w, &f, p)?;
        out.stop(&w, "cabinet-view", &mut stops)?;
        cabinet_record = Some(exchange(&mut w, &b, "cabinet", &mut out)?);
    }
    let kitchen = available_bin(&w, &f, s, true, None);
    let mut kitchen_record = None;
    if let Ok((b, p)) = kitchen {
        walk(&mut w, &f, p)?;
        out.stop(&w, "kitchen", &mut stops)?;
        kitchen_record = Some(exchange(&mut w, &b, "kitchen", &mut out)?);
    } else if s.level == 0 {
        return Err("grade home has no accessible stocked kitchen".into());
    }
    walk(&mut w, &f, stand)?;
    out.stop(&w, "seat-view", &mut stops)?;
    out.route(&w, "street-route", stops);
    let rest = resident_break(&mut w, &f, s, &mut out)?;
    out.report = json!({"seed":w.seed(),"generator":w.generation_version(),"entrance":s.door,"street":s.street,"level":s.level,"observer":at(stand,s.level),"private_unit":w.occupied_dwelling().map(|u|u.entrance),"group":{"seats":s.group.seats,"facing":s.group.facing,"side_table":s.group.side_table},"wall_pictures":pictures,"plants_before":initial_plants,"plant_move":plant_state,"cabinet":cabinet_record,"kitchen":kitchen_record,"rest":rest,"residents":residents});
    Ok(out)
}
