//! Continuous, smooth `~1.4 m/s` 24-hour lived-day (`--routine-act full-day`)
//! and multi-waypoint visited-memory scenic biome patrol (`--routine-act nature-roam`) drivers.
//!
//! Uses only real generated building fixtures (bed, toilet, shower, vanity, kitchen counter,
//! dining table/chair, live television), real town `BusLoop` shuttle boarding/riding/alighting,
//! real paid `DialogueAction::BuyItem` retail purchases (zero free `take_item` on shop shelves),
//! and an unbroken monotonic `WorldClock` driven by `TimeScale::{X1, X4, X16}` from Day 1 `06:00`
//! across midnight to Day 2 `06:05`.
#![warn(clippy::unwrap_used)]

use std::{
    cmp::Reverse,
    collections::{BinaryHeap, VecDeque},
};

use bevy::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use sandbox_world::{
    BusAction, Sandbox, WorldSource,
    agents::AgentId,
    ai::utility::LeisureActivity,
    clock::TimeScale,
    dialogue::DialogueAction,
    economy::accounts::AccountId,
    needs::NeedsPacked,
    radio::RadioStation,
    routines::atomic::{AtomicKind, BreakfastVariant, ClothingState, MediaChannel},
    stock::ItemKind,
    television::{TelevisionChannel, TelevisionControl},
};
use worldgen::{
    BuildingKind, ChunkCoord, Feature, Point, PropRole, RoomKind, Terrain,
    furnishing::domestic::DomesticRole, storeys::FloorCellKind,
};

use super::{mark_completed_up_to, trigger_any_buy, trigger_dialogue};
use crate::{
    ActionResult, Expedition, ExplorerMotionOverride, hud::interact::InteractPanelState, interact,
    manhattan, site_observation::telemetry::ShowcaseTelemetry,
};

/// Human walking pace (~1.41 m/s = 1 tile per 0.71 s).
const WALK_STEP_INTERVAL_S: f32 = 0.71;
const WALK_RENDER_MPS: f32 = 1.42;

#[derive(Clone, Copy, Debug)]
struct FixtureSpot {
    fixture: Point,
    stand: Point,
    facing: u8,
}

#[derive(Clone, Copy, Debug)]
struct VenueTarget {
    id: Point,
    door: Point,
    outside: Point,
    inside: Point,
}

#[derive(Clone, Copy, Debug)]
struct BusPlan {
    loop_id: Point,
    stop0_idx: usize,
    stop0_board: Point,
    stop1_idx: usize,
    stop1_dest: Point,
}

pub(super) struct FullDayState {
    initialized: bool,
    pub(super) done: bool,
    stage: usize,
    stage_t: f32,
    entered: bool,
    step_timer: f32,
    route: VecDeque<Point>,
    start_minute_abs: f64,
    last_minute_abs: f64,
    needs_f: [f32; 6], // hunger, thirst, fatigue, warmth, hygiene, morale
    // Real discovered L0 home fixtures
    home_id: Option<Point>,
    home_door: Option<Point>,
    home_outside: Option<Point>,
    home_inside: Point,
    bed: Option<FixtureSpot>,
    wardrobe: Option<FixtureSpot>,
    toilet: Option<FixtureSpot>,
    shower: Option<FixtureSpot>,
    vanity: Option<FixtureSpot>,
    counter: Option<FixtureSpot>,
    dining_chair: Option<FixtureSpot>,
    dining_table: Option<Point>,
    tv_point: Option<Point>,
    tv_stand: Option<Point>,
    sofa_stand: Option<FixtureSpot>,
    tv_powered: bool,
    // Real neighborhood transit & venues
    bus: Option<BusPlan>,
    work_venue: Option<VenueTarget>,
    shop_venue: Option<VenueTarget>,
    work_chair: Option<FixtureSpot>,
    bought_item: Option<ItemKind>,
    sub_flags: u8,
    stall_timer: f32,
    // Multi-waypoint visited-memory patrol for `NatureRoam`
    roam_origin: Point,
    roam_waypoints: VecDeque<Point>,
    roam_visited: FxHashSet<Point>,
    roam_is_shore: bool,
    roam_label: &'static str,
}

impl Default for FullDayState {
    fn default() -> Self {
        Self {
            initialized: false,
            done: false,
            stage: 0,
            stage_t: 0.0,
            entered: false,
            step_timer: 0.0,
            route: VecDeque::new(),
            start_minute_abs: 360.0,
            last_minute_abs: 360.0,
            needs_f: [48.0, 42.0, 14.0, 62.0, 64.0, 78.0],
            home_id: None,
            home_door: None,
            home_outside: None,
            home_inside: Point::new(0, 0),
            bed: None,
            wardrobe: None,
            toilet: None,
            shower: None,
            vanity: None,
            counter: None,
            dining_chair: None,
            dining_table: None,
            tv_point: None,
            tv_stand: None,
            sofa_stand: None,
            tv_powered: false,
            bus: None,
            work_venue: None,
            shop_venue: None,
            work_chair: None,
            bought_item: None,
            sub_flags: 0,
            stall_timer: 0.0,
            roam_origin: Point::new(0, 0),
            roam_waypoints: VecDeque::new(),
            roam_visited: FxHashSet::default(),
            roam_is_shore: false,
            roam_label: "Scenic roam",
        }
    }
}

fn yaw_from_delta(dx: i32, dy: i32) -> f32 {
    (dx as f32).atan2(dy as f32)
}

fn yaw_from_facing(facing: u8) -> f32 {
    [
        std::f32::consts::PI,
        std::f32::consts::FRAC_PI_2,
        0.0,
        -std::f32::consts::FRAC_PI_2,
    ][usize::from(facing % 4)]
}

fn minute_abs_now(world: &Sandbox) -> f64 {
    let clock = world.world_clock();
    f64::from(clock.year.saturating_sub(1)) * 365.0 * 1440.0
        + f64::from(clock.day_of_year) * 1440.0
        + f64::from(clock.minute_of_day)
        + f64::from(world.tick_fraction().clamp(0.0, 0.999))
}

fn clock_tag(world: &Sandbox) -> String {
    world.world_clock().format_hh_mm()
}

fn passable_with_doors(world: &Sandbox, a: Point, b: Point) -> bool {
    world.can_step_between(a, b) || world.interaction_feature_between(a, b) == Some(Feature::Door)
}

fn find_outside_adjacent(world: &Sandbox, door: Point) -> Option<Point> {
    [(-1, 0), (1, 0), (0, -1), (0, 1)]
        .into_iter()
        .map(|(dx, dy)| Point::new(door.x + dx, door.y + dy))
        .find(|&q| {
            world.tile(q).terrain != Terrain::Floor
                && world.is_walkable(q)
                && world.worldgen().building_id_at(q).is_none()
        })
}

fn find_inside_adjacent(world: &Sandbox, building_id: Point, door: Point) -> Option<Point> {
    let mut best: Option<(i32, Point)> = None;
    for dy in -5_i32..=5 {
        for dx in -5_i32..=5 {
            let d = dx.abs() + dy.abs();
            if !(1..=5).contains(&d) {
                continue;
            }
            let q = Point::new(door.x + dx, door.y + dy);
            if world.tile(q).terrain == Terrain::Floor
                && world.is_walkable(q)
                && world.worldgen().building_id_at(q) == Some(building_id)
            {
                let open = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .into_iter()
                    .filter(|&(nx, ny)| world.can_step_between(q, Point::new(q.x + nx, q.y + ny)))
                    .count() as i32;
                let score = open * 10 - (d - 2).abs();
                if best.is_none_or(|(bs, _)| score > bs) {
                    best = Some((score, q));
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

/// Checks if a tile sits directly in the south-east (`+x, +z`) camera occlusion shadow
/// of a building exterior (`CAMERA_OFFSET = (36, 43, 40)`).
#[allow(dead_code)]
fn camera_occluded_by_building(world: &Sandbox, p: Point) -> bool {
    if world.worldgen().building_id_at(p).is_some() {
        return false;
    }
    for d in 1_i32..=6 {
        let q = Point::new(p.x + d, p.y + d);
        if world.worldgen().building_id_at(q).is_some() {
            return true;
        }
        if d <= 4
            && (world
                .worldgen()
                .building_id_at(Point::new(p.x + d, p.y + d - 1))
                .is_some()
                || world
                    .worldgen()
                    .building_id_at(Point::new(p.x + d - 1, p.y + d))
                    .is_some())
        {
            return true;
        }
    }
    false
}

/// Weighted A* router preferring paved sidewalks (`Terrain::Pavement`), avoiding cutting
/// through yards and staying clear of south-east building facades so the Explorer stays visible.
fn plan_weighted_route(
    world: &Sandbox,
    from: Point,
    goal: Point,
    visited_penalty: Option<&FxHashSet<Point>>,
    meander: bool,
) -> Option<VecDeque<Point>> {
    if from == goal {
        return Some(VecDeque::new());
    }
    let active_bldg_id = world.active_building_plan().map(|p| p.id);
    let goal_bldg_id = world.worldgen().building_id_at(goal);
    let indoor = active_bldg_id.is_some() && active_bldg_id == goal_bldg_id;
    let max_expand: usize = if indoor { 1_800 } else { 2_800 };

    let mut heap: BinaryHeap<Reverse<(u32, u32, i32, i32)>> = BinaryHeap::new();
    let mut g_cost: FxHashMap<Point, u32> = FxHashMap::default();
    let mut parent: FxHashMap<Point, Point> = FxHashMap::default();

    g_cost.insert(from, 0);
    heap.push(Reverse((manhattan(from, goal) * 16, 0, from.x, from.y)));

    let mut expanded = 0_usize;
    let mut best_close = (manhattan(from, goal), from);

    while let Some(Reverse((_, g, x, y))) = heap.pop() {
        let cur = Point::new(x, y);
        if cur == goal {
            return Some(reconstruct_path(&parent, from, goal));
        }
        if g > *g_cost.get(&cur).unwrap_or(&u32::MAX) {
            continue;
        }
        let rem = manhattan(cur, goal);
        if rem < best_close.0 {
            best_close = (rem, cur);
        }
        expanded += 1;
        if expanded >= max_expand {
            break;
        }
        let prev_dir = parent.get(&cur).map(|p| (cur.x - p.x, cur.y - p.y));
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let next = Point::new(x + dx, y + dy);
            if !passable_with_doors(world, cur, next) {
                continue;
            }
            // Indoor routes must NEVER detour out the front door into the street.
            // Outdoor routes must NEVER cut through unrelated third-party buildings.
            let next_bldg = world.worldgen().building_id_at(next);
            if indoor && next_bldg != active_bldg_id {
                continue;
            }
            let allowed_bldg =
                next_bldg.is_some() && (next_bldg == active_bldg_id || next_bldg == goal_bldg_id);
            let near_endpoints = manhattan(next, from) <= 4 || manhattan(next, goal) <= 4;
            let t = world.tile(next);
            if !indoor && !allowed_bldg && !near_endpoints && t.terrain == Terrain::Floor {
                continue;
            }
            let mut step_w = match t.terrain {
                Terrain::Floor => 10_u32,
                Terrain::Pavement => 10,
                Terrain::Road | Terrain::Bridge => 15,
                Terrain::Sand => 20,
                Terrain::Grass => {
                    if meander {
                        12
                    } else {
                        26
                    }
                }
                Terrain::Forest => {
                    if meander {
                        12
                    } else {
                        34
                    }
                }
                _ => 26,
            };
            if let Some(vis) = visited_penalty
                && vis.contains(&next)
                && next != goal
            {
                step_w += 55;
            }
            if meander {
                // Soft wave cost breaks up long ruler-straight grid runs naturally.
                let wave = ((next.x as f32 * 0.27 + next.y as f32 * 0.19).sin()
                    * (next.x as f32 * 0.13 - next.y as f32 * 0.29).cos()
                    * 7.0
                    + 7.0) as u32;
                step_w += wave;
            } else if let Some(pd) = prev_dir
                && pd != (dx, dy)
            {
                // Slight turn cost outdoors prevents stair-step diagonal jitter on open grass.
                step_w += 2;
            }
            let ng = g.saturating_add(step_w);
            if ng < *g_cost.get(&next).unwrap_or(&u32::MAX) {
                g_cost.insert(next, ng);
                parent.insert(next, cur);
                let h = manhattan(next, goal) * 16;
                heap.push(Reverse((ng.saturating_add(h), ng, next.x, next.y)));
            }
        }
    }
    if best_close.1 != from && best_close.0 < manhattan(from, goal) {
        Some(reconstruct_path(&parent, from, best_close.1))
    } else {
        None
    }
}

fn reconstruct_path(parent: &FxHashMap<Point, Point>, from: Point, goal: Point) -> VecDeque<Point> {
    let mut rev = Vec::new();
    let mut cur = goal;
    while cur != from {
        rev.push(cur);
        let Some(&prev) = parent.get(&cur) else {
            break;
        };
        cur = prev;
    }
    rev.reverse();
    rev.into()
}

fn best_walkable_neighbor(
    world: &Sandbox,
    target: Point,
    prefer_room: Option<RoomKind>,
) -> Option<Point> {
    let lvl = world.player_level();
    let floor = world.active_interior().and_then(|s| s.floor(lvl));
    [(0, 1), (1, 0), (-1, 0), (0, -1)]
        .into_iter()
        .map(|(dx, dy)| Point::new(target.x + dx, target.y + dy))
        .filter(|&q| world.is_walkable(q))
        .max_by_key(|&q| {
            let room_match = i32::from(prefer_room.is_some_and(|rk| {
                floor.is_some_and(|f| f.cell(q) == Some(FloorCellKind::Room(rk)))
            }));
            let open = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .into_iter()
                .filter(|&(nx, ny)| world.can_step_between(q, Point::new(q.x + nx, q.y + ny)))
                .count() as i32;
            (room_match, open, q.x + q.y)
        })
}

fn find_chair_near_table(
    world: &Sandbox,
    prefer_room: Option<RoomKind>,
) -> Option<(FixtureSpot, Option<Point>)> {
    let interior = world.active_interior()?;
    let floor = interior.floor(world.player_level())?;
    let tables: Vec<Point> = floor
        .props
        .iter()
        .filter(|p| p.role == PropRole::Table)
        .map(|p| p.point)
        .collect();
    let mut best: Option<(i32, FixtureSpot, Option<Point>)> = None;
    for slot in &floor.props {
        if slot.role != PropRole::Chair {
            continue;
        }
        let in_pref =
            prefer_room.is_some_and(|rk| floor.cell(slot.point) == Some(FloorCellKind::Room(rk)));
        let adj_table = tables
            .iter()
            .copied()
            .find(|&t| manhattan(t, slot.point) == 1);
        let stand = if world.is_walkable(slot.point) {
            slot.point
        } else if let Some(n) = best_walkable_neighbor(world, slot.point, prefer_room) {
            n
        } else {
            continue;
        };
        let score = i32::from(in_pref) * 20
            + i32::from(adj_table.is_some()) * 12
            + i32::from(stand == slot.point) * 8;
        let spot = FixtureSpot {
            fixture: slot.point,
            stand,
            facing: slot.facing,
        };
        if best.is_none_or(|(bs, _, _)| score > bs) {
            best = Some((score, spot, adj_table));
        }
    }
    best.map(|(_, s, t)| (s, t))
}

fn seat_pose_for(spot: FixtureSpot, look_at: Option<Point>, player: Point) -> (f32, Vec3) {
    let yaw = if let Some(tgt) = look_at {
        yaw_from_delta(tgt.x - spot.fixture.x, tgt.y - spot.fixture.y)
    } else {
        yaw_from_facing(spot.facing)
    };
    let offset = Vec3::new(
        (spot.fixture.x - player.x) as f32 * 0.85,
        0.06,
        (spot.fixture.y - player.y) as f32 * 0.85,
    );
    (yaw, offset)
}

fn nearest_resident_tile(world: &Sandbox, max_dist: u32) -> Option<Point> {
    let p = world.player();
    let lvl = world.player_level();
    let npc = world
        .inhabitants()
        .into_iter()
        .filter(|r| r.at.level == lvl)
        .map(|r| (manhattan(p, r.at.point), r.at.point))
        .filter(|&(d, _)| d <= max_dist)
        .min_by_key(|&(d, _)| d)?
        .1;
    if manhattan(p, npc) <= 2 {
        return Some(p);
    }
    [(0, 1), (1, 0), (-1, 0), (0, -1), (1, 1), (-1, 1)]
        .into_iter()
        .map(|(dx, dy)| Point::new(npc.x + dx, npc.y + dy))
        .find(|&q| world.is_walkable(q))
}

fn clear_atomic(world: &mut Sandbox) {
    let _ = world.abort_agent_atomic(AgentId(0), true);
}

fn ease_zoom(exp: &mut Expedition, target: f32, dt: f32) {
    let t = 1.0 - (-dt * 2.4).exp();
    exp.zoom += (target - exp.zoom) * t;
}

fn apply_needs(world: &mut Sandbox, nf: [f32; 6]) {
    let fatigue = nf[2].clamp(0.0, 100.0).round() as u8;
    let hunger = nf[0].clamp(0.0, 100.0).round() as u8;
    let thirst = nf[1].clamp(0.0, 100.0).round() as u8;
    let warmth = nf[3].clamp(0.0, 100.0).round() as u8;
    let hygiene = nf[4].clamp(0.0, 100.0).round() as u8;
    let morale = nf[5].clamp(0.0, 100.0).round() as u8;
    let stress = ((f32::from(fatigue) * 0.22 + f32::from(hunger) * 0.16)
        - (f32::from(morale) - 70.0) * 0.35)
        .clamp(2.0, 65.0)
        .round() as u8;
    world.set_player_needs(NeedsPacked {
        hunger,
        thirst,
        fatigue,
        warmth,
        hygiene,
        health: 100,
        stress,
        morale,
    });
}

fn step_needs_smooth(s: &mut FullDayState, world: &mut Sandbox) {
    let now = minute_abs_now(world);
    let dm = (now - s.last_minute_abs).clamp(0.0, 40.0) as f32;
    s.last_minute_abs = now;
    if dm <= 0.0001 {
        return;
    }
    let atomic = world
        .agent_routine(AgentId(0))
        .and_then(|r| r.active_atomic.as_ref().map(|a| a.kind));
    match atomic {
        Some(AtomicKind::Sleep) => {
            s.needs_f[0] = (s.needs_f[0] + dm * 0.032).min(55.0);
            s.needs_f[1] = (s.needs_f[1] + dm * 0.030).min(50.0);
            s.needs_f[2] = (s.needs_f[2] - dm * 0.165).max(10.0);
            s.needs_f[3] = (s.needs_f[3] + dm * 0.04).min(68.0);
            s.needs_f[4] = (s.needs_f[4] - dm * 0.012).max(60.0);
            s.needs_f[5] = (s.needs_f[5] + dm * 0.03).min(94.0);
        }
        Some(AtomicKind::TakeShower) => {
            s.needs_f[4] = (s.needs_f[4] + dm * 4.2).min(97.0);
            s.needs_f[3] = (s.needs_f[3] + dm * 0.8).min(69.0);
            s.needs_f[5] = (s.needs_f[5] + dm * 1.1).min(90.0);
        }
        Some(AtomicKind::BrushTeeth) => {
            s.needs_f[4] = (s.needs_f[4] + dm * 2.8).min(96.0);
            s.needs_f[5] = (s.needs_f[5] + dm * 0.4).min(94.0);
        }
        Some(AtomicKind::EatMeal | AtomicKind::LunchBreak) => {
            s.needs_f[0] = (s.needs_f[0] - dm * 4.4).max(12.0);
            s.needs_f[1] = (s.needs_f[1] - dm * 3.0).max(14.0);
            s.needs_f[5] = (s.needs_f[5] + dm * 0.9).min(94.0);
        }
        Some(
            AtomicKind::MakeCoffeeElectric
            | AtomicKind::MakeCoffeeMokaPot
            | AtomicKind::RecreationBreak,
        ) => {
            s.needs_f[1] = (s.needs_f[1] - dm * 1.4).max(18.0);
            s.needs_f[2] = (s.needs_f[2] - dm * 0.6).max(8.0);
            s.needs_f[5] = (s.needs_f[5] + dm * 0.6).min(92.0);
        }
        _ => {
            s.needs_f[0] = (s.needs_f[0] + dm * 0.068).min(86.0);
            s.needs_f[1] = (s.needs_f[1] + dm * 0.062).min(84.0);
            s.needs_f[2] = (s.needs_f[2] + dm * 0.072).min(86.0);
            let target_w = if world.active_building_plan().is_some() {
                64.0
            } else {
                55.0
            };
            s.needs_f[3] += (target_w - s.needs_f[3]) * (dm * 0.05).min(1.0);
            s.needs_f[4] = (s.needs_f[4] - dm * 0.024).max(48.0);
            s.needs_f[5] = (s.needs_f[5] - dm * 0.008).clamp(62.0, 96.0);
        }
    }
    apply_needs(world, s.needs_f);
}

fn find_venue(
    world: &Sandbox,
    home_id: Point,
    anchor: Point,
    kind: BuildingKind,
    prefer_near: Point,
    max_d: u32,
) -> Option<VenueTarget> {
    let cc = prefer_near.chunk();
    let mut best: Option<(u32, VenueTarget)> = None;
    for cy in cc.y - 7..=cc.y + 7 {
        for cx in cc.x - 7..=cc.x + 7 {
            for b in world.worldgen().buildings_in_chunk(ChunkCoord::new(cx, cy)) {
                if b.id == home_id || b.kind != kind {
                    continue;
                }
                let Some(outside) = find_outside_adjacent(world, b.door) else {
                    continue;
                };
                let Some(inside) = find_inside_adjacent(world, b.id, b.door) else {
                    continue;
                };
                if !passable_with_doors(world, outside, b.door) {
                    continue;
                }
                let d_anchor = manhattan(anchor, outside);
                if d_anchor < 8 || d_anchor > max_d {
                    continue;
                }
                let d_pref = manhattan(prefer_near, outside);
                let bonus = if kind == BuildingKind::Shop
                    && world.shop_goods_at(b.id) == worldgen::regional::ShopGoods::Groceries
                {
                    0
                } else if kind == BuildingKind::Shop {
                    40
                } else {
                    0
                };
                let score = d_pref.saturating_add(bonus);
                if best.is_none_or(|(bs, _)| score < bs) {
                    best = Some((
                        score,
                        VenueTarget {
                            id: b.id,
                            door: b.door,
                            outside,
                            inside,
                        },
                    ));
                }
            }
        }
    }
    best.map(|(_, v)| v)
}

impl FullDayState {
    fn init_full_day(&mut self, world: &mut Sandbox, telemetry: &mut ShowcaseTelemetry) {
        if self.initialized {
            return;
        }
        self.initialized = true;
        // Start cleanly at Day 1 06:00 and let the REAL `advance_scaled_time` clock run continuously!
        world.set_clock_minute_of_day(6 * 60);
        world.set_time_scale(TimeScale::X1);
        let m0 = minute_abs_now(world);
        self.start_minute_abs = m0;
        self.last_minute_abs = m0;
        self.needs_f = [46.0, 40.0, 16.0, 64.0, 62.0, 78.0];
        apply_needs(world, self.needs_f);
        if world.player_cents() < 12_500 {
            world
                .economy_mut()
                .accounts
                .seed_account(AccountId::Player, 12_500);
        }

        self.home_inside = world.player();
        if let Some(plan) = world.active_building_plan() {
            let home_id = plan.id;
            self.home_id = Some(home_id);
            self.home_door = Some(plan.door);
            self.home_outside = find_outside_adjacent(world, plan.door);
            let anchor = self.home_outside.unwrap_or(plan.door);

            if let Some(interior) = world.active_interior() {
                for room in interior.domestic_rooms(0) {
                    for f in &room.fixtures {
                        let stand = f
                            .working
                            .iter()
                            .copied()
                            .find(|&w| world.is_walkable(w))
                            .or_else(|| best_walkable_neighbor(world, f.point, None));
                        let Some(stand) = stand else {
                            continue;
                        };
                        let spot = FixtureSpot {
                            fixture: f.point,
                            stand,
                            facing: f.facing,
                        };
                        match f.role {
                            DomesticRole::Bed if f.footprint == [f.point] && self.bed.is_none() => {
                                self.bed = Some(spot);
                            }
                            DomesticRole::Toilet if self.toilet.is_none() => {
                                self.toilet = Some(spot);
                            }
                            DomesticRole::Shower if self.shower.is_none() => {
                                self.shower = Some(spot);
                            }
                            DomesticRole::Vanity if self.vanity.is_none() => {
                                self.vanity = Some(spot);
                            }
                            DomesticRole::Nightstand if self.wardrobe.is_none() => {
                                self.wardrobe = Some(spot);
                            }
                            _ => {}
                        }
                    }
                    if let Some(bedroom) = room.bedroom.as_ref() {
                        for bay in bedroom
                            .storage
                            .iter()
                            .filter(|b| !b.reused)
                            .chain(bedroom.storage.iter().filter(|b| b.reused))
                        {
                            let stand = if world.is_walkable(bay.stand) {
                                Some(bay.stand)
                            } else {
                                best_walkable_neighbor(world, bay.slot.point, Some(RoomKind::Rest))
                            };
                            if let Some(stand) = stand {
                                self.wardrobe = Some(FixtureSpot {
                                    fixture: bay.slot.point,
                                    stand,
                                    facing: bay.slot.facing,
                                });
                                break;
                            }
                        }
                    }
                }
                if self.wardrobe.is_none() {
                    self.wardrobe = self.bed;
                }
                if let Some(floor) = interior.floor(0) {
                    // Kitchen counter working spot
                    self.counter = floor
                        .props
                        .iter()
                        .filter(|p| {
                            p.role == PropRole::Counter
                                && floor.cell(p.point)
                                    == Some(FloorCellKind::Room(RoomKind::Kitchen))
                        })
                        .find_map(|p| {
                            best_walkable_neighbor(world, p.point, Some(RoomKind::Kitchen)).map(
                                |stand| FixtureSpot {
                                    fixture: p.point,
                                    stand,
                                    facing: p.facing,
                                },
                            )
                        });
                }
                if let Some(groups) = interior.seating.get(&0) {
                    for g in groups {
                        if let Some(tv) = g.television {
                            self.tv_point = Some(tv.point);
                            self.tv_stand =
                                best_walkable_neighbor(world, tv.point, Some(RoomKind::Living));
                            if let Some(&seat_pt) = g.seats.first() {
                                let stand = if world.is_walkable(seat_pt) {
                                    seat_pt
                                } else {
                                    best_walkable_neighbor(world, seat_pt, Some(RoomKind::Living))
                                        .unwrap_or(seat_pt)
                                };
                                self.sofa_stand = Some(FixtureSpot {
                                    fixture: seat_pt,
                                    stand,
                                    facing: g.facing,
                                });
                            }
                            break;
                        }
                    }
                }
            }
            if let Some((chair, table)) = find_chair_near_table(world, Some(RoomKind::Kitchen)) {
                self.dining_chair = Some(chair);
                self.dining_table = table;
            }
            if let Some(in_pt) = find_inside_adjacent(world, home_id, plan.door) {
                self.home_inside = in_pt;
            }

            // Nearest real BusLoop within reasonable walking reach (<= 160 m)
            if let WorldSource::Region(region) = world.worldgen()
                && let Some((line, s0)) = region
                    .bus_loops()
                    .flat_map(|l| (0..l.stops.len()).map(move |i| (l, i)))
                    .min_by_key(|(l, i)| manhattan(anchor, l.stops[*i].boarding))
                && manhattan(anchor, line.stops[s0].boarding) <= 160
                && line.stops.len() >= 2
            {
                let s1 = (s0 + 1) % line.stops.len();
                self.bus = Some(BusPlan {
                    loop_id: line.id,
                    stop0_idx: s0,
                    stop0_board: line.stops[s0].boarding,
                    stop1_idx: s1,
                    stop1_dest: line.stops[s1].destination,
                });
            }

            let shop_hint = self.bus.map_or(anchor, |b| b.stop0_board);
            self.shop_venue =
                find_venue(world, home_id, anchor, BuildingKind::Shop, shop_hint, 240);

            let work_hint = self.bus.map_or(anchor, |b| b.stop1_dest);
            let shop_id = self.shop_venue.map(|v| v.id);
            self.work_venue = [
                BuildingKind::Civic,
                BuildingKind::Workshop,
                BuildingKind::Hospital,
                BuildingKind::Hotel,
                BuildingKind::Motel,
            ]
            .into_iter()
            .find_map(|kind| {
                find_venue(world, home_id, anchor, kind, work_hint, 220)
                    .filter(|v| Some(v.id) != shop_id)
            });

            // Position the resident beside the real L0 bedroom mattress before Frame 1 so
            // Stage 0 calls `rest_on_bed` honestly on the bed (never sleeping on the kitchen floor!).
            if let Some(bed) = self.bed
                && let Some(route) =
                    plan_weighted_route(world, world.player(), bed.stand, None, false)
            {
                for next in route {
                    let cur = world.player();
                    if world.interaction_feature_between(cur, next) == Some(Feature::Door)
                        && !world.can_step_between(cur, next)
                    {
                        let _ = world.interact(next);
                    }
                    if !world.step(next.x - cur.x, next.y - cur.y) {
                        break;
                    }
                }
            }

            eprintln!(
                "[full-day] init home={:?} bed={} bus={} work={:?} shop={:?}",
                home_id,
                self.bed.is_some(),
                self.bus.is_some(),
                self.work_venue.map(|v| v.door),
                self.shop_venue.map(|v| v.door),
            );

            telemetry.push_event(
                "init_home",
                serde_json::json!({
                    "home": [home_id.x, home_id.y],
                    "has_bed": self.bed.is_some(),
                    "has_toilet": self.toilet.is_some(),
                    "has_shower": self.shower.is_some(),
                    "has_vanity": self.vanity.is_some(),
                    "has_counter": self.counter.is_some(),
                    "has_dining_chair": self.dining_chair.is_some(),
                    "has_tv": self.tv_point.is_some(),
                    "has_bus": self.bus.is_some(),
                    "work_door": self.work_venue.map(|v| [v.door.x, v.door.y]),
                    "shop_door": self.shop_venue.map(|v| [v.door.x, v.door.y]),
                }),
            );
        }
    }

    fn init_roam(&mut self, world: &mut Sandbox, telemetry: &mut ShowcaseTelemetry) {
        if self.initialized {
            return;
        }
        self.initialized = true;
        world.set_clock_minute_of_day(9 * 60 + 40);
        world.set_time_scale(TimeScale::X4);
        let m0 = minute_abs_now(world);
        self.start_minute_abs = m0;
        self.last_minute_abs = m0;
        self.needs_f = [24.0, 20.0, 14.0, 62.0, 90.0, 88.0];
        apply_needs(world, self.needs_f);
        if world.player_cents() < 12_500 {
            world
                .economy_mut()
                .accounts
                .seed_account(AccountId::Player, 12_500);
        }
        // Explicitly clear any stale routine atomic so HUD never shows `COMMUTE` during a roam!
        clear_atomic(world);
        world.set_agent_clothing(AgentId(0), ClothingState::Everyday);

        let origin = world.player();
        self.roam_origin = origin;
        self.roam_visited.insert(origin);

        let near_water = (-8_i32..=8).any(|dy| {
            (-8_i32..=8).any(|dx| {
                world.tile(Point::new(origin.x + dx, origin.y + dy)).terrain == Terrain::Water
            })
        });
        self.roam_is_shore = near_water;
        self.roam_label = if near_water {
            "Scenic shoreline patrol"
        } else if world.tile(origin).terrain == Terrain::Forest {
            "Woodland glade loop"
        } else {
            "Town park meadow stroll"
        };

        self.build_roam_waypoints(world);
        telemetry.push_event(
            "init_roam",
            serde_json::json!({
                "origin": [origin.x, origin.y],
                "shore": self.roam_is_shore,
                "waypoints": self.roam_waypoints.len(),
                "label": self.roam_label,
            }),
        );
    }

    fn build_roam_waypoints(&mut self, world: &Sandbox) {
        self.roam_waypoints.clear();
        let origin = self.roam_origin;
        let is_open_land = |pt: Point| -> bool {
            let t = world.tile(pt);
            t.terrain != Terrain::Water
                && t.terrain != Terrain::Floor
                && world.is_walkable(pt)
                && world.worldgen().building_id_at(pt).is_none()
                && !camera_occluded_by_building(world, pt)
        };
        let min_water_dist = |pt: Point| -> i32 {
            let mut best = 99;
            for dy in -5_i32..=5 {
                for dx in -5_i32..=5 {
                    if world.tile(Point::new(pt.x + dx, pt.y + dy)).terrain == Terrain::Water {
                        best = best.min(dx.abs() + dy.abs());
                    }
                }
            }
            best
        };

        if self.roam_is_shore {
            // Collect connected shoreline candidates (1-3 tiles from water) up to 44 m out,
            // then pick greedy spaced waypoints along the bank so the patrol sweeps the whole shore.
            let mut cands = Vec::new();
            for dy in -42_i32..=42 {
                for dx in -42_i32..=42 {
                    let d = dx.abs() + dy.abs();
                    if !(4..=46).contains(&d) {
                        continue;
                    }
                    let pt = Point::new(origin.x + dx, origin.y + dy);
                    if !is_open_land(pt) {
                        continue;
                    }
                    let wd = min_water_dist(pt);
                    if (1..=3).contains(&wd) {
                        cands.push((pt, wd));
                    }
                }
            }
            let mut picked: Vec<Point> = vec![origin];
            for _ in 0..8 {
                let prev = *picked.last().unwrap_or(&origin);
                let next = cands
                    .iter()
                    .copied()
                    .filter(|&(pt, _)| {
                        let d_prev = manhattan(prev, pt);
                        (9..=18).contains(&d_prev)
                            && picked.iter().all(|&old| manhattan(old, pt) >= 9)
                    })
                    .min_by_key(|&(pt, wd)| {
                        let ideal_d = manhattan(prev, pt).abs_diff(12);
                        let shore_pen = wd.unsigned_abs().abs_diff(2) * 3;
                        ideal_d + shore_pen
                    })
                    .map(|(pt, _)| pt);
                if let Some(pt) = next {
                    picked.push(pt);
                    self.roam_waypoints.push_back(pt);
                } else {
                    break;
                }
            }
        }

        // For Woodland / Town Park (or fallback if shoreline had few spaced points), build a
        // 6-waypoint curved meandering loop around `origin` (14-24 m radius) avoiding straight lines.
        if self.roam_waypoints.len() < 4 {
            let angles_deg: [f32; 6] = [18.0, 74.0, 134.0, 196.0, 252.0, 312.0];
            let radii: [f32; 6] = [15.0, 21.0, 17.0, 22.0, 16.0, 19.0];
            for (deg, rad) in angles_deg.into_iter().zip(radii) {
                let a = deg.to_radians();
                let hx = origin.x + (a.cos() * rad).round() as i32;
                let hy = origin.y + (a.sin() * rad).round() as i32;
                let mut found = None;
                'search: for r in 0_i32..=9 {
                    for oy in -r..=r {
                        for ox in -r..=r {
                            if ox.abs() != r && oy.abs() != r {
                                continue;
                            }
                            let pt = Point::new(hx + ox, hy + oy);
                            if is_open_land(pt) {
                                found = Some(pt);
                                break 'search;
                            }
                        }
                    }
                }
                if let Some(pt) = found {
                    self.roam_waypoints.push_back(pt);
                }
            }
        }
    }

    fn walk_to(
        &mut self,
        exp: &mut Expedition,
        motion: &mut ExplorerMotionOverride,
        dt: f32,
        goal: Point,
        tol: u32,
        visited_pen: Option<&FxHashSet<Point>>,
        meander: bool,
    ) -> bool {
        let p = exp.world.player();
        motion.smooth_walk_mps = Some(if exp.world.active_building_plan().is_none() {
            2.15
        } else {
            WALK_RENDER_MPS
        });
        motion.seated_pose = None;
        motion.standing_facing = None;
        motion.standing_offset = Vec3::ZERO;

        if manhattan(p, goal) <= tol && exp.path.is_empty() && exp.door_transfer.is_none() {
            self.route.clear();
            motion.lookahead_tile = None;
            self.stall_timer = 0.0;
            return true;
        }
        if exp.door_transfer.is_some() || exp.stair_motion.is_some() {
            return false;
        }
        self.step_timer = (self.step_timer - dt).max(0.0);
        if !exp.path.is_empty() || self.step_timer > 0.0 {
            motion.lookahead_tile = self.route.front().copied();
            return false;
        }
        if self.route.is_empty() {
            if let Some(path) = plan_weighted_route(&exp.world, p, goal, visited_pen, meander) {
                self.route = path;
            } else {
                // Back off replanning on unreachable goals so we never burn 12k A* expansions/frame.
                self.step_timer = 1.5;
                self.stall_timer += 1.5;
                return false;
            }
        }
        if let Some(&next) = self.route.front() {
            if manhattan(p, next) != 1 {
                self.route.clear();
                self.step_timer = 0.5;
                return false;
            }
            if exp.world.interaction_feature_between(p, next) == Some(Feature::Door)
                && !exp.world.can_step_between(p, next)
            {
                let res = interact(exp, next);
                if res == ActionResult::DoorOpened {
                    self.step_timer = 0.30;
                } else {
                    self.route.clear();
                    self.step_timer = 0.6;
                }
                return false;
            }
            if exp.world.can_step_between(p, next) {
                exp.path.push_back(next);
                self.route.pop_front();
                motion.lookahead_tile = self.route.front().copied();
                let outdoors = exp.world.active_building_plan().is_none();
                self.step_timer = if outdoors { 0.46 } else { WALK_STEP_INTERVAL_S };
                self.stall_timer = 0.0;
            } else {
                self.route.clear();
                self.step_timer = 0.6;
                self.stall_timer += dt;
            }
        }
        false
    }

    fn advance_to(&mut self, next_stage: usize, telemetry: &mut ShowcaseTelemetry, name: &str) {
        self.stage = next_stage;
        self.stage_t = 0.0;
        self.entered = false;
        self.sub_flags = 0;
        self.stall_timer = 0.0;
        self.route.clear();
        telemetry.custom_seated = false;
        eprintln!("[full-day] stage={} name={}", self.stage, name);
        telemetry.push_event(
            "stage",
            serde_json::json!({ "stage": self.stage, "name": name }),
        );
    }

    fn advance(&mut self, telemetry: &mut ShowcaseTelemetry, name: &str) {
        self.advance_to(self.stage + 1, telemetry, name);
    }
}

pub(super) fn drive_full_day(
    s: &mut FullDayState,
    dt: f32,
    exp: &mut Expedition,
    hud: &mut InteractPanelState,
    motion: &mut ExplorerMotionOverride,
    telemetry: &mut ShowcaseTelemetry,
) {
    s.init_full_day(&mut exp.world, telemetry);
    step_needs_smooth(s, &mut exp.world);
    telemetry.clock_rate = f32::from(exp.world.time_scale().multiplier()) / 0.65;

    s.stage_t += dt;
    let first = !s.entered;
    s.entered = true;
    motion.smooth_walk_mps = Some(if exp.world.active_building_plan().is_none() {
        2.15
    } else {
        WALK_RENDER_MPS
    });
    hud.routine_stage_hint = Some(match s.stage {
        0..=4 => sandbox_world::routines::chains::LifeCycleStage::MorningWakeUpHygiene,
        5..=12 => sandbox_world::routines::chains::LifeCycleStage::BreakfastAndMedia,
        13..=16 => sandbox_world::routines::chains::LifeCycleStage::DressingAndCommute,
        17..=20 => sandbox_world::routines::chains::LifeCycleStage::WorkdayAndReturn,
        21..=26 => sandbox_world::routines::chains::LifeCycleStage::EveningLeisure,
        _ => sandbox_world::routines::chains::LifeCycleStage::BedtimeAndSleep,
    });

    match s.stage {
        // Stage 0: Day 1 06:00 — Start genuinely asleep on the real Bed, then wake & sit up, leave bed.
        0 => {
            exp.world.set_time_scale(TimeScale::X1);
            telemetry.set_timelapse(1.0, "");
            ease_zoom(exp, 0.44, dt);
            if first {
                let on_bed = s.bed.is_some_and(|bed| exp.world.rest_on_bed(bed.fixture));
                if on_bed {
                    exp.world.start_player_routine_step(
                        AtomicKind::Sleep,
                        MediaChannel::None,
                        ClothingState::Sleepwear,
                    );
                    let hh = clock_tag(&exp.world);
                    exp.status = "Sleeping in bed before morning alarm".into();
                    hud.push_banner(
                        format!("{hh} | DAY 1 DAWN - WAKING IN BED"),
                        "Resting on the bedroom mattress - alarm rings to start a full 24-hour day.",
                        3.6,
                    );
                } else {
                    s.sub_flags = 1;
                    exp.world.start_player_routine_step(
                        AtomicKind::WakeUp,
                        MediaChannel::None,
                        ClothingState::Sleepwear,
                    );
                    let hh = clock_tag(&exp.world);
                    exp.status = "Waking up at Day 1 dawn".into();
                    hud.push_banner(
                        format!("{hh} | DAY 1 DAWN - MORNING WAKE-UP"),
                        "Stretching awake at 06:00 to begin a continuous 24-hour day.",
                        3.4,
                    );
                }
            }
            if s.sub_flags == 0 && s.stage_t >= 2.2 {
                s.sub_flags = 1;
                let _ = exp.world.leave_bed();
                exp.world.start_player_routine_step(
                    AtomicKind::WakeUp,
                    MediaChannel::None,
                    ClothingState::Sleepwear,
                );
                let hh = clock_tag(&exp.world);
                exp.status = "Waking up and stretching beside the bed".into();
                hud.push_banner(
                    format!("{hh} | ALARM - WAKING UP"),
                    "Stepping out of bed and stretching awake.",
                    2.6,
                );
            }
            if s.stage_t >= 4.0 {
                clear_atomic(&mut exp.world);
                let _ = exp.world.leave_bed();
                s.advance(telemetry, "walk_toilet");
            }
        }
        // Stage 1: Walk smoothly at 1.4 m/s to real L0 BathShower Toilet working tile.
        1 => {
            ease_zoom(exp, 0.50, dt);
            hud.activity_hint = Some("Walking to bathroom".into());
            if let Some(toilet) = s.toilet {
                if s.walk_to(exp, motion, dt, toilet.stand, 0, None, false) || s.stage_t >= 22.0 {
                    s.advance(telemetry, "use_toilet");
                }
            } else {
                s.advance_to(3, telemetry, "walk_shower");
            }
        }
        // Stage 2: Use real Toilet inside RoomKind::Bath.
        2 => {
            ease_zoom(exp, 0.42, dt);
            hud.activity_hint = None;
            if let Some(toilet) = s.toilet {
                motion.standing_facing = Some(yaw_from_facing(toilet.facing));
                let p = exp.world.player();
                motion.standing_offset = Vec3::new(
                    (toilet.fixture.x - p.x) as f32 * 0.72,
                    0.06,
                    (toilet.fixture.y - p.y) as f32 * 0.72,
                );
            }
            if first {
                exp.world.start_player_routine_step(
                    AtomicKind::UseToilet,
                    MediaChannel::None,
                    ClothingState::Sleepwear,
                );
                let hh = clock_tag(&exp.world);
                exp.status = "Morning hygiene - bathroom toilet".into();
                hud.push_banner(
                    format!("{hh} | MORNING HYGIENE - TOILET"),
                    "Using the real bathroom toilet fixture.",
                    2.6,
                );
            }
            if s.stage_t >= 2.8 {
                clear_atomic(&mut exp.world);
                motion.standing_facing = None;
                motion.standing_offset = Vec3::ZERO;
                s.advance(telemetry, "walk_shower");
            }
        }
        // Stage 3: Step over to the real glass Shower working tile.
        3 => {
            ease_zoom(exp, 0.44, dt);
            hud.activity_hint = Some("Stepping to shower".into());
            if let Some(shower) = s.shower {
                if s.walk_to(exp, motion, dt, shower.stand, 0, None, false) || s.stage_t >= 10.0 {
                    s.advance(telemetry, "take_shower");
                }
            } else {
                s.advance_to(5, telemetry, "walk_kitchen");
            }
        }
        // Stage 4: Warm shower inside BathShower beside real Shower + ShowerScreen.
        4 => {
            ease_zoom(exp, 0.41, dt);
            hud.activity_hint = None;
            if let Some(shower) = s.shower {
                motion.standing_facing = Some(yaw_from_delta(
                    shower.fixture.x - shower.stand.x,
                    shower.fixture.y - shower.stand.y,
                ));
                let p = exp.world.player();
                motion.standing_offset = Vec3::new(
                    (shower.fixture.x - p.x) as f32 * 0.82,
                    0.08,
                    (shower.fixture.y - p.y) as f32 * 0.82,
                );
            }
            if first {
                exp.world.start_player_routine_step(
                    AtomicKind::TakeShower,
                    MediaChannel::None,
                    ClothingState::Sleepwear,
                );
                let hh = clock_tag(&exp.world);
                exp.status = "Warm morning shower (+hygiene)".into();
                hud.push_banner(
                    format!("{hh} | WARM SHOWER"),
                    "Showering inside the glass enclosure as hygiene restores.",
                    3.4,
                );
            }
            if s.stage_t >= 3.6 {
                clear_atomic(&mut exp.world);
                motion.standing_facing = None;
                motion.standing_offset = Vec3::ZERO;
                mark_completed_up_to(&mut exp.world, 1);
                s.advance(telemetry, "walk_kitchen");
            }
        }
        // Stage 5: Walk cleanly (no shower label!) to the real Kitchen Counter.
        5 => {
            ease_zoom(exp, 0.50, dt);
            hud.activity_hint = Some("Walking to kitchen".into());
            if s.sub_flags == 0
                && trigger_dialogue(exp, hud, DialogueAction::Converse, "MORNING CHAT")
            {
                s.sub_flags = 1;
            }
            if let Some(ctr) = s.counter {
                if s.walk_to(exp, motion, dt, ctr.stand, 0, None, false) || s.stage_t >= 26.0 {
                    s.advance(telemetry, "coffee_drip");
                }
            } else {
                s.advance(telemetry, "coffee_drip");
            }
        }
        // Stage 6: Drip coffee at Kitchen Counter + Morning Radio.
        6 => {
            ease_zoom(exp, 0.41, dt);
            hud.activity_hint = None;
            if let Some(ctr) = s.counter {
                motion.standing_facing = Some(yaw_from_delta(
                    ctr.fixture.x - ctr.stand.x,
                    ctr.fixture.y - ctr.stand.y,
                ));
            }
            if first {
                exp.world.start_player_routine_step(
                    AtomicKind::MakeCoffeeElectric,
                    MediaChannel::Radio(RadioStation::LocalNews),
                    ClothingState::Sleepwear,
                );
                let hh = clock_tag(&exp.world);
                hud.push_banner(
                    format!("{hh} | KITCHEN COUNTER - DRIP COFFEE"),
                    "Brewing hot morning coffee at the kitchen counter with Local News radio.",
                    3.8,
                );
            }
            if s.stage_t >= 3.0 {
                s.advance(telemetry, "coffee_moka");
            }
        }
        // Stage 7: Stovetop Moka Pot espresso pour at Kitchen Counter.
        7 => {
            ease_zoom(exp, 0.40, dt);
            if let Some(ctr) = s.counter {
                motion.standing_facing = Some(yaw_from_delta(
                    ctr.fixture.x - ctr.stand.x,
                    ctr.fixture.y - ctr.stand.y,
                ));
            }
            if first {
                exp.world.start_player_routine_step(
                    AtomicKind::MakeCoffeeMokaPot,
                    MediaChannel::Radio(RadioStation::LocalNews),
                    ClothingState::Sleepwear,
                );
                let hh = clock_tag(&exp.world);
                hud.push_banner(
                    format!("{hh} | STOVETOP MOKA POT"),
                    "Pouring espresso from the aluminum moka pot into a warm mug.",
                    2.8,
                );
            }
            if s.stage_t >= 3.0 {
                s.advance(telemetry, "cook_breakfast");
            }
        }
        // Stage 8: Cook fried egg & bacon in cast-iron skillet at Kitchen Counter.
        8 => {
            ease_zoom(exp, 0.40, dt);
            if let Some(ctr) = s.counter {
                motion.standing_facing = Some(yaw_from_delta(
                    ctr.fixture.x - ctr.stand.x,
                    ctr.fixture.y - ctr.stand.y,
                ));
            }
            if first {
                exp.world.start_player_routine_step(
                    AtomicKind::PrepareBreakfastVariant(BreakfastVariant::FriedEgg),
                    MediaChannel::Radio(RadioStation::Jazz),
                    ClothingState::Sleepwear,
                );
                let hh = clock_tag(&exp.world);
                hud.push_banner(
                    format!("{hh} | COOKING BREAKFAST"),
                    "Frying sunny-side egg & crispy bacon at the counter with Jazz radio.",
                    3.2,
                );
            }
            if s.stage_t >= 3.4 {
                clear_atomic(&mut exp.world);
                motion.standing_facing = None;
                s.advance(telemetry, "walk_table");
            }
        }
        // Stage 9: Walk to the real Kitchen Chair beside the Kitchen Table.
        9 => {
            ease_zoom(exp, 0.45, dt);
            hud.activity_hint = Some("Walking to kitchen table".into());
            if let Some(chair) = s.dining_chair {
                if s.walk_to(exp, motion, dt, chair.stand, 0, None, false) || s.stage_t >= 16.0 {
                    s.advance(telemetry, "eat_breakfast");
                }
            } else {
                s.advance(telemetry, "eat_breakfast");
            }
        }
        // Stage 10: Seated breakfast at the real Kitchen Table!
        10 => {
            ease_zoom(exp, 0.40, dt);
            hud.activity_hint = None;
            if let Some(chair) = s.dining_chair {
                motion.seated_pose = Some(seat_pose_for(chair, s.dining_table, exp.world.player()));
                telemetry.custom_seated = true;
            }
            if first {
                exp.world.start_player_routine_step(
                    AtomicKind::EatMeal,
                    MediaChannel::Radio(RadioStation::Jazz),
                    ClothingState::Sleepwear,
                );
                let hh = clock_tag(&exp.world);
                exp.status = "Eating breakfast at the kitchen table".into();
                hud.push_banner(
                    format!("{hh} | SEATED BREAKFAST AT TABLE"),
                    "Seated on the kitchen chair enjoying freshly cooked egg, bacon & toast.",
                    5.0,
                );
            }
            if s.stage_t >= 3.8 {
                clear_atomic(&mut exp.world);
                motion.seated_pose = None;
                telemetry.custom_seated = false;
                s.advance(telemetry, "walk_tv");
            }
        }
        // Stage 11: Walk adjacent to the real Living Room TelevisionFixture & power it ON!
        11 => {
            ease_zoom(exp, 0.46, dt);
            hud.activity_hint = Some("Turning on living room TV".into());
            if first {
                exp.status = "Walking to living room television".into();
            }
            if let Some(tv_st) = s.tv_stand {
                if s.walk_to(exp, motion, dt, tv_st, 0, None, false) || s.stage_t >= 14.0 {
                    if let Some(tv_pt) = s.tv_point
                        && manhattan(exp.world.player(), tv_pt) == 1
                        && !s.tv_powered
                    {
                        let _ = crate::television::operate(exp, TelevisionControl::Power);
                        let _ = crate::television::operate(exp, TelevisionControl::SetVolume(0.55));
                        let st = crate::television::operate(exp, TelevisionControl::NextChannel);
                        s.tv_powered = true;
                        telemetry.push_event(
                            "tv",
                            serde_json::json!({ "action": "power_on_channel", "state": st }),
                        );
                    }
                    s.advance(telemetry, "watch_tv_sofa");
                }
            } else {
                mark_completed_up_to(&mut exp.world, 2);
                s.advance_to(13, telemetry, "change_clothes");
            }
        }
        // Stage 12: Sit on the real Living Room Sofa facing the live Television!
        12 => {
            ease_zoom(exp, 0.44, dt);
            if s.sub_flags == 0 {
                hud.activity_hint = Some("Sitting on sofa".into());
                if let Some(sofa) = s.sofa_stand {
                    if s.walk_to(exp, motion, dt, sofa.stand, 0, None, false) || s.stage_t >= 8.0 {
                        s.sub_flags = 1;
                        s.stage_t = 0.0;
                        let hh = clock_tag(&exp.world);
                        hud.activity_hint = Some("Watching live morning TV".into());
                        hud.push_banner(
                            format!("{hh} | LIVING ROOM - WATCHING TV"),
                            "Seated on the sofa watching live local television before work.",
                            3.0,
                        );
                        exp.world.start_player_routine_step(
                            AtomicKind::DrinkTea,
                            MediaChannel::Television(TelevisionChannel::Weather),
                            ClothingState::Sleepwear,
                        );
                    }
                } else {
                    s.advance_to(13, telemetry, "change_clothes");
                }
            } else {
                if let Some(sofa) = s.sofa_stand {
                    motion.seated_pose = Some(seat_pose_for(sofa, s.tv_point, exp.world.player()));
                    telemetry.custom_seated = true;
                }
                if s.stage_t >= 3.2 {
                    clear_atomic(&mut exp.world);
                    motion.seated_pose = None;
                    telemetry.custom_seated = false;
                    mark_completed_up_to(&mut exp.world, 2);
                    s.advance_to(13, telemetry, "change_clothes");
                }
            }
        }
        // Stage 13: Walk to bedroom wardrobe/dresser before changing Sleepwear -> WorkUniform (G3).
        13 => {
            if s.sub_flags == 0 {
                ease_zoom(exp, 0.56, dt);
                hud.activity_hint = Some("Walking to wardrobe".into());
                let arrived = match s.wardrobe {
                    Some(spot) => s.walk_to(exp, motion, dt, spot.stand, 0, None, false),
                    None => true,
                };
                if arrived || s.stage_t >= 18.0 {
                    s.sub_flags = 1;
                    s.stage_t = 0.0;
                    s.route.clear();
                    exp.path.clear();
                    if let Some(spot) = s.wardrobe {
                        let p = exp.world.player();
                        motion.standing_facing =
                            Some(yaw_from_delta(spot.fixture.x - p.x, spot.fixture.y - p.y));
                    }
                    let commute_outfit = exp.world.recommended_commute_clothing(
                        exp.world.player(),
                        ClothingState::WorkUniform,
                    );
                    exp.world.start_player_routine_step(
                        AtomicKind::ChangeClothes,
                        MediaChannel::None,
                        commute_outfit,
                    );
                    let hh = clock_tag(&exp.world);
                    hud.activity_hint = None;
                    let (banner_title, banner_body) = if commute_outfit
                        == ClothingState::ColdWeather
                    {
                        (
                            format!("{hh} | WARDROBE - WINTER OUTERWEAR"),
                            "Below 6 C outdoors; equipping insulated cold-weather coat at the bedroom wardrobe.",
                        )
                    } else {
                        (
                            format!("{hh} | WARDROBE - CHANGING INTO WORKWEAR"),
                            "Swapping sleepwear for teal workwear at the bedroom wardrobe.",
                        )
                    };
                    hud.push_banner(banner_title, banner_body, 3.2);
                }
            } else {
                ease_zoom(exp, 0.44, dt);
                hud.activity_hint = None;
                if s.stage_t >= 2.8 {
                    clear_atomic(&mut exp.world);
                    s.advance(telemetry, "walk_bus_stop");
                }
            }
        }
        // Stage 14: Exit front door first, then walk at ~1.4 m/s along sidewalks to BusLoop Stop 0!
        14 => {
            ease_zoom(exp, 0.72, dt);
            hud.activity_hint = Some(if s.bus.is_some() {
                "Walking to bus stop".into()
            } else {
                "Leaving home for town".into()
            });
            let outdoors = exp.world.active_building_plan().is_none();
            if outdoors && s.sub_flags == 1 {
                telemetry.set_timelapse(4.0, "Walk to bus stop (1.4 m/s)");
            } else {
                telemetry.set_timelapse(1.0, "");
            }
            if first {
                exp.status = "Leaving home for morning commute".into();
                let hh = clock_tag(&exp.world);
                hud.push_banner(
                    format!("{hh} | LEAVING HOME FOR COMMUTE"),
                    "Stepping out the front door onto neighborhood sidewalks at 1.4 m/s.",
                    4.0,
                );
                if outdoors {
                    s.sub_flags = 1;
                }
            }
            if s.sub_flags == 0 {
                if let Some(hout) = s.home_outside {
                    if (s.walk_to(exp, motion, dt, hout, 0, None, false) && outdoors)
                        || s.stage_t >= 18.0
                    {
                        s.sub_flags = 1;
                    }
                } else {
                    s.sub_flags = 1;
                }
                if s.sub_flags == 0 {
                    return;
                }
            }
            if let Some(bus) = s.bus {
                if s.walk_to(exp, motion, dt, bus.stop0_board, 0, None, false) {
                    telemetry.set_timelapse(1.0, "");
                    s.advance(telemetry, "wait_for_bus");
                    return;
                }
                if s.stage_t >= 48.0 {
                    telemetry.set_timelapse(1.0, "");
                    s.advance(telemetry, "wait_for_bus");
                }
            } else {
                telemetry.set_timelapse(1.0, "");
                mark_completed_up_to(&mut exp.world, 3);
                s.advance_to(17, telemetry, "walk_work_venue");
            }
        }
        // Stage 15: Wait at the real sheltered bus stop w/ paperback -> headphones -> handheld until shuttle arrives!
        15 => {
            exp.world.set_time_scale(TimeScale::X4);
            telemetry.set_timelapse(1.0, "");
            ease_zoom(exp, 0.56, dt);
            hud.activity_hint = None;
            let wet_weather = matches!(
                exp.world.weather().kind,
                sandbox_world::WeatherKind::Rain | sandbox_world::WeatherKind::Storm
            );
            let media_phase = ((s.stage_t / 2.8) as u8).min(2);
            if first || s.sub_flags != media_phase + 1 {
                s.sub_flags = media_phase + 1;
                let (channel, title, body) = if wet_weather {
                    (
                        MediaChannel::Headphones(ItemKind::PortableCdPlayer),
                        "BUS SHELTER - RAIN WAIT",
                        "Keeping paper & electronics dry in the rain while listening on headphones.",
                    )
                } else {
                    match media_phase {
                        0 => (
                            MediaChannel::Reading(ItemKind::Paperback),
                            "BUS SHELTER - READING",
                            "Reading a paperback at the real bus shelter while awaiting the shuttle.",
                        ),
                        1 => (
                            MediaChannel::Headphones(ItemKind::PortableCdPlayer),
                            "BUS SHELTER - HEADPHONES",
                            "Listening to music on over-ear headphones at the transit stop.",
                        ),
                        _ => (
                            MediaChannel::HandheldGame(ItemKind::GamingHandheld),
                            "BUS SHELTER - HANDHELD GAME",
                            "Playing a handheld game as the local shuttle approaches the berth.",
                        ),
                    }
                };
                let commute_outfit = exp
                    .world
                    .recommended_commute_clothing(exp.world.player(), ClothingState::WorkUniform);
                exp.world.start_player_routine_step(
                    AtomicKind::CommuteTravel,
                    channel,
                    commute_outfit,
                );
                let hh = clock_tag(&exp.world);
                hud.push_banner(format!("{hh} | {title}"), body, 2.7);
            }
            if let Some(bus) = s.bus {
                let berthed =
                    exp.world.bus_pose(bus.loop_id).and_then(|p| p.berth) == Some(bus.stop0_idx);
                // Show all 3 wait activities (~6.5 s min), then board immediately when shuttle opens doors!
                if s.stage_t >= 6.5 && berthed && exp.world.player() == bus.stop0_board {
                    let commute_outfit = exp.world.recommended_commute_clothing(
                        exp.world.player(),
                        ClothingState::WorkUniform,
                    );
                    exp.world.start_player_routine_step(
                        AtomicKind::CommuteTravel,
                        MediaChannel::None,
                        commute_outfit,
                    );
                    if crate::transit::interact(exp) == Some(BusAction::Boarded) {
                        telemetry.push_event(
                            "bus_board",
                            serde_json::json!({
                                "loop": [bus.loop_id.x, bus.loop_id.y],
                                "stop": bus.stop0_idx,
                                "at": [bus.stop0_board.x, bus.stop0_board.y],
                            }),
                        );
                        let hh = clock_tag(&exp.world);
                        hud.push_banner(
                            format!("{hh} | BOARDED LOCAL SHUTTLE"),
                            "Riding the regional bus loop toward the Fieldhouse stop.",
                            4.0,
                        );
                        s.advance(telemetry, "ride_bus");
                        return;
                    }
                }
            }
            if s.stage_t >= 18.0 {
                clear_atomic(&mut exp.world);
                exp.world.set_time_scale(TimeScale::X1);
                s.advance_to(17, telemetry, "walk_work_venue");
            }
        }
        // Stage 16: Real Bus Ride across the 358 m town loop until berthed at Stop 1!
        16 => {
            exp.world.set_time_scale(TimeScale::X4);
            telemetry.set_timelapse(2.0, "Local shuttle ride");
            ease_zoom(exp, 0.80, dt);
            if first {
                exp.status = "Riding the local shuttle toward the workplace".into();
                let commute_outfit = exp
                    .world
                    .recommended_commute_clothing(exp.world.player(), ClothingState::WorkUniform);
                exp.world.start_player_routine_step(
                    AtomicKind::CommuteTravel,
                    MediaChannel::Reading(ItemKind::Paperback),
                    commute_outfit,
                );
            }
            if exp.world.riding_bus().is_none() {
                clear_atomic(&mut exp.world);
                exp.world.set_time_scale(TimeScale::X1);
                telemetry.set_timelapse(1.0, "");
                mark_completed_up_to(&mut exp.world, 3);
                s.advance(telemetry, "walk_work_venue");
                return;
            }
            if let Some(bus) = s.bus {
                let at_stop1 =
                    exp.world.bus_pose(bus.loop_id).and_then(|p| p.berth) == Some(bus.stop1_idx);
                if s.stage_t >= 2.0 && at_stop1 && exp.world.can_alight_bus() {
                    if crate::transit::interact(exp) == Some(BusAction::Alighted) {
                        telemetry.push_event(
                            "bus_alight",
                            serde_json::json!({
                                "loop": [bus.loop_id.x, bus.loop_id.y],
                                "stop": bus.stop1_idx,
                                "at": [exp.world.player().x, exp.world.player().y],
                            }),
                        );
                        clear_atomic(&mut exp.world);
                        exp.world.set_time_scale(TimeScale::X1);
                        telemetry.set_timelapse(1.0, "");
                        mark_completed_up_to(&mut exp.world, 3);
                        let hh = clock_tag(&exp.world);
                        hud.push_banner(
                            format!("{hh} | ARRIVED - ALIGHTED AT STOP 2"),
                            "Stepped off the local shuttle right beside the Civic Fieldhouse.",
                            3.6,
                        );
                        s.advance(telemetry, "walk_work_venue");
                    }
                } else if s.stage_t >= 32.0 && exp.world.can_alight_bus() {
                    let _ = crate::transit::interact(exp);
                    clear_atomic(&mut exp.world);
                    exp.world.set_time_scale(TimeScale::X1);
                    telemetry.set_timelapse(1.0, "");
                    mark_completed_up_to(&mut exp.world, 3);
                    s.advance(telemetry, "walk_work_venue");
                }
            }
        }
        // Stage 17: Walk from Stop 1 into the real Civic Fieldhouse / Workplace.
        17 => {
            exp.world.set_time_scale(TimeScale::X1);
            ease_zoom(exp, 0.64, dt);
            hud.activity_hint = Some("Walking into workplace".into());
            if let Some(venue) = s.work_venue {
                let dist = manhattan(exp.world.player(), venue.outside);
                if dist > 20 && s.sub_flags == 0 {
                    telemetry.set_timelapse(4.0, "Walk to workplace (1.4 m/s)");
                } else {
                    telemetry.set_timelapse(1.0, "");
                }
                if s.sub_flags == 0 {
                    if s.walk_to(exp, motion, dt, venue.outside, 0, None, false) {
                        s.sub_flags = 1;
                    }
                } else if s.walk_to(exp, motion, dt, venue.inside, 0, None, false)
                    && exp.world.active_building_plan().is_some()
                {
                    s.work_chair = find_chair_near_table(&exp.world, None).map(|(c, _)| c);
                    telemetry.set_timelapse(1.0, "");
                    s.advance(telemetry, "work_morning");
                    return;
                }
                if s.stage_t >= 45.0 {
                    telemetry.set_timelapse(1.0, "");
                    s.work_chair = find_chair_near_table(&exp.world, None).map(|(c, _)| c);
                    s.advance(telemetry, "work_morning");
                }
            } else {
                mark_completed_up_to(&mut exp.world, 4);
                s.advance_to(21, telemetry, "walk_shop");
            }
        }
        // Stage 18: Morning shift (clock in, clipboard duties, coworker chat & local rumor).
        18 => {
            exp.world.set_time_scale(TimeScale::X4);
            telemetry.set_timelapse(1.0, "");
            ease_zoom(exp, 0.48, dt);
            hud.activity_hint = None;
            if first {
                exp.world.start_player_routine_step(
                    AtomicKind::WorkShift,
                    MediaChannel::None,
                    ClothingState::WorkUniform,
                );
                let hh = clock_tag(&exp.world);
                hud.push_banner(
                    format!("{hh} | WORKDAY - SHIFT STARTED"),
                    "Checking floor duties with clipboard & pen inside the workplace.",
                    3.6,
                );
            }
            if s.sub_flags & 1 == 0
                && s.stage_t >= 1.6
                && trigger_dialogue(exp, hud, DialogueAction::Converse, "COWORKER CHAT")
            {
                s.sub_flags |= 1;
            }
            if s.sub_flags & 2 == 0
                && s.stage_t >= 4.2
                && trigger_dialogue(exp, hud, DialogueAction::AskRumors, "LOCAL RUMOR")
            {
                s.sub_flags |= 2;
            }
            if s.stage_t >= 6.5 {
                clear_atomic(&mut exp.world);
                s.advance(telemetry, "work_break_lunch");
            }
        }
        // Stage 19: Midday coffee break + seated lunch break (if a real chair is inside).
        19 => {
            exp.world.set_time_scale(TimeScale::X1);
            ease_zoom(exp, 0.44, dt);
            if s.sub_flags == 0 {
                hud.activity_hint = None;
                if first {
                    exp.world.start_player_routine_step(
                        AtomicKind::RecreationBreak,
                        MediaChannel::None,
                        ClothingState::WorkUniform,
                    );
                    let hh = clock_tag(&exp.world);
                    hud.push_banner(
                        format!("{hh} | MIDDAY COFFEE BREAK"),
                        "Short steaming coffee break before lunch.",
                        3.4,
                    );
                }
                if s.stage_t >= 3.8 {
                    clear_atomic(&mut exp.world);
                    s.sub_flags = 1;
                    s.stage_t = 0.0;
                }
            } else if s.sub_flags == 1 {
                hud.activity_hint = Some("Walking to lunch seat".into());
                if let Some(chair) = s.work_chair {
                    if s.walk_to(exp, motion, dt, chair.stand, 0, None, false) || s.stage_t >= 12.0
                    {
                        s.sub_flags = 2;
                        s.stage_t = 0.0;
                    }
                } else {
                    s.sub_flags = 2;
                    s.stage_t = 0.0;
                }
            } else {
                hud.activity_hint = None;
                if let Some(chair) = s.work_chair {
                    motion.seated_pose = Some(seat_pose_for(chair, None, exp.world.player()));
                    telemetry.custom_seated = true;
                } else {
                    // Seat comfortably if the civic interior has open bench space; otherwise drink tea honestly.
                    telemetry.custom_seated = false;
                }
                if s.stage_t <= dt * 1.5 {
                    let act = if s.work_chair.is_some() {
                        AtomicKind::LunchBreak
                    } else {
                        AtomicKind::DrinkTea
                    };
                    exp.world.start_player_routine_step(
                        act,
                        MediaChannel::None,
                        ClothingState::WorkUniform,
                    );
                    let hh = clock_tag(&exp.world);
                    hud.push_banner(
                        format!("{hh} | MIDDAY LUNCH BREAK"),
                        if s.work_chair.is_some() {
                            "Seated for lunch break inside the venue."
                        } else {
                            "Midday tea break inside the venue."
                        },
                        4.0,
                    );
                }
                if s.stage_t >= 4.4 {
                    clear_atomic(&mut exp.world);
                    motion.seated_pose = None;
                    telemetry.custom_seated = false;
                    s.advance(telemetry, "work_afternoon");
                }
            }
        }
        // Stage 20: Continuous afternoon shift at real TimeScale::X16 until 16:05 (ZERO clock jump!).
        20 => {
            ease_zoom(exp, 0.50, dt);
            let target_abs = s.start_minute_abs + (10 * 60 + 5) as f64; // Day 1 16:05
            let cur_abs = minute_abs_now(&exp.world);
            if first {
                exp.world.start_player_routine_step(
                    AtomicKind::WorkShift,
                    MediaChannel::None,
                    ClothingState::WorkUniform,
                );
                let hh = clock_tag(&exp.world);
                hud.push_banner(
                    format!("{hh} | AFTERNOON SHIFT (16x CLOCK)"),
                    "Continuous afternoon work shift with unbroken real-time clock progression.",
                    4.0,
                );
            }
            if cur_abs < target_abs && s.stage_t < 10.5 {
                exp.world.set_time_scale(TimeScale::X16);
                telemetry.set_timelapse(2.0, "Afternoon shift");
            } else {
                exp.world.set_time_scale(TimeScale::X1);
                telemetry.set_timelapse(1.0, "");
                clear_atomic(&mut exp.world);
                exp.world
                    .set_agent_clothing(AgentId(0), ClothingState::Everyday);
                mark_completed_up_to(&mut exp.world, 4);
                s.advance(telemetry, "walk_shop");
            }
        }
        // Stage 21: Exit workplace first, then walk along sidewalks to the real Shop!
        21 => {
            exp.world.set_time_scale(TimeScale::X4);
            ease_zoom(exp, 0.74, dt);
            hud.activity_hint = Some("Walking to local shop".into());
            let outdoors = exp.world.active_building_plan().is_none();
            if outdoors && s.sub_flags == 1 {
                telemetry.set_timelapse(4.0, "Walk to shop (1.4 m/s)");
            } else {
                telemetry.set_timelapse(1.0, "");
            }
            if first {
                exp.status = "Walking to neighborhood shop".into();
                let hh = clock_tag(&exp.world);
                hud.push_banner(
                    format!("{hh} | OFF WORK - WALKING TO SHOP"),
                    "Clocked out in everyday clothes and walking to the neighborhood shop.",
                    3.8,
                );
                if outdoors {
                    s.sub_flags = 1;
                }
            }
            if let Some(shop) = s.shop_venue {
                if s.sub_flags == 0 {
                    if let Some(exit_out) = s.work_venue.map(|v| v.outside).or(s.home_outside) {
                        if (s.walk_to(exp, motion, dt, exit_out, 0, None, false) && outdoors)
                            || s.stage_t >= 16.0
                        {
                            s.sub_flags = 1;
                        }
                    } else {
                        s.sub_flags = 1;
                    }
                } else if s.sub_flags == 1 {
                    if s.walk_to(exp, motion, dt, shop.outside, 0, None, false) {
                        s.sub_flags = 2;
                    }
                } else if s.walk_to(exp, motion, dt, shop.inside, 0, None, false)
                    && exp
                        .world
                        .active_building_plan()
                        .is_some_and(|p| p.id == shop.id)
                {
                    telemetry.set_timelapse(1.0, "");
                    s.advance(telemetry, "paid_shopping");
                    return;
                }
                if s.stage_t >= 58.0 {
                    telemetry.set_timelapse(1.0, "");
                    s.advance(telemetry, "paid_shopping");
                }
            } else {
                telemetry.set_timelapse(1.0, "");
                s.advance_to(23, telemetry, "walk_home");
            }
        }
        // Stage 22: Real PAID purchase inside Shop (`DialogueAction::BuyItem`, ZERO free `take_item`!).
        22 => {
            exp.world.set_time_scale(TimeScale::X1);
            telemetry.set_timelapse(1.0, "");
            ease_zoom(exp, 0.46, dt);
            hud.activity_hint = Some("Shopping & paying clerk".into());
            if let Some(npc_goal) = nearest_resident_tile(&exp.world, 18) {
                let _ = s.walk_to(exp, motion, dt, npc_goal, 1, None, false);
            }
            if s.sub_flags & 1 == 0
                && s.stage_t >= 1.0
                && trigger_dialogue(exp, hud, DialogueAction::Converse, "SHOP CLERK")
            {
                s.sub_flags |= 1;
            }
            if s.sub_flags & 2 == 0
                && s.stage_t >= 3.0
                && let Some((item, cents_delta)) = trigger_any_buy(exp, hud)
            {
                s.sub_flags |= 2;
                s.bought_item = Some(item);
                telemetry.push_event(
                    "acquire",
                    serde_json::json!({
                        "item": item.label(),
                        "from_retail": true,
                        "paid": cents_delta < 0,
                        "cents_delta": cents_delta,
                        "balance_after": exp.world.player_cents(),
                    }),
                );
            }
            if s.stage_t >= 7.0 || (s.sub_flags & 2 != 0 && s.stage_t >= 5.5) {
                clear_atomic(&mut exp.world);
                s.advance(telemetry, "walk_home");
            }
        }
        // Stage 23: Exit shop first, then afternoon/golden-hour walk back home!
        23 => {
            exp.world.set_time_scale(TimeScale::X4);
            ease_zoom(exp, 0.74, dt);
            hud.activity_hint = Some("Walking home".into());
            let outdoors = exp.world.active_building_plan().is_none();
            if outdoors && s.sub_flags == 1 {
                telemetry.set_timelapse(4.0, "Walk home (1.4 m/s)");
            } else {
                telemetry.set_timelapse(1.0, "");
            }
            if first {
                exp.status = "Walking home along evening sidewalks".into();
                let hh = clock_tag(&exp.world);
                hud.push_banner(
                    format!("{hh} | EVENING WALK HOME"),
                    if s.bought_item.is_some() {
                        "Carrying paid shop purchase back home along the evening sidewalks."
                    } else {
                        "Strolling back home along the evening sidewalks as streetlights glow."
                    },
                    4.6,
                );
                if outdoors {
                    s.sub_flags = 1;
                }
            }
            if s.sub_flags == 0 {
                if let Some(sout) = s.shop_venue.map(|v| v.outside) {
                    if s.walk_to(exp, motion, dt, sout, 0, None, false) && outdoors {
                        s.sub_flags = 1;
                    }
                } else {
                    s.sub_flags = 1;
                }
            } else if s.sub_flags == 1 {
                if let Some(hout) = s.home_outside {
                    if s.walk_to(exp, motion, dt, hout, 0, None, false) {
                        s.sub_flags = 2;
                    }
                } else {
                    s.sub_flags = 2;
                }
            } else if s.walk_to(exp, motion, dt, s.home_inside, 0, None, false)
                && exp.world.active_building_plan().is_some()
            {
                telemetry.set_timelapse(1.0, "");
                if let Some(item) = s.bought_item {
                    let stored = exp
                        .world
                        .nearby_stock()
                        .is_some_and(|bin| exp.world.put_item(bin.at, item))
                        || s.wardrobe.is_some_and(|spot| {
                            exp.world.put_item(
                                worldgen::storeys::StoreyPosition {
                                    point: spot.fixture,
                                    level: exp.world.player_level(),
                                },
                                item,
                            )
                        });
                    if stored {
                        s.bought_item = None;
                    }
                }
                s.advance(telemetry, "evening_walk_table");
                return;
            }
            if s.stage_t >= 68.0 {
                telemetry.set_timelapse(1.0, "");
                s.advance(telemetry, "evening_walk_table");
            }
        }
        // Stage 24: Walk to real Kitchen Chair for honest evening dinner at home!
        24 => {
            ease_zoom(exp, 0.48, dt);
            hud.activity_hint = Some("Walking to kitchen table".into());
            if first {
                exp.status = "Walking to the kitchen table for dinner".into();
            }
            if exp.world.active_building_plan().is_none() {
                if s.walk_to(exp, motion, dt, s.home_inside, 0, None, false) || s.stage_t >= 18.0 {
                    s.route.clear();
                } else {
                    return;
                }
            }
            if let Some(chair) = s.dining_chair {
                if s.walk_to(exp, motion, dt, chair.stand, 0, None, false) || s.stage_t >= 20.0 {
                    s.advance(telemetry, "evening_dinner");
                }
            } else {
                s.advance_to(26, telemetry, "evening_leisure_sofa");
            }
        }
        // Stage 25: Seated evening dinner at Kitchen Table (plus optional housemate greeting).
        25 => {
            exp.world.set_time_scale(TimeScale::X4);
            ease_zoom(exp, 0.41, dt);
            hud.activity_hint = None;
            if let Some(chair) = s.dining_chair {
                motion.seated_pose = Some(seat_pose_for(chair, s.dining_table, exp.world.player()));
                telemetry.custom_seated = true;
            }
            if first {
                exp.world.start_player_routine_step(
                    AtomicKind::EatMeal,
                    MediaChannel::Radio(RadioStation::Jazz),
                    ClothingState::Everyday,
                );
                let hh = clock_tag(&exp.world);
                exp.status = "Eating evening dinner at the kitchen table".into();
                hud.push_banner(
                    format!("{hh} | EVENING DINNER AT HOME"),
                    "Seated at the kitchen table for dinner with soft evening Jazz radio.",
                    3.2,
                );
            }
            if s.stage_t >= 3.4 {
                clear_atomic(&mut exp.world);
                motion.seated_pose = None;
                telemetry.custom_seated = false;
                s.advance(telemetry, "evening_leisure_sofa");
            }
        }
        // Stage 26: Honest evening relaxation on the real Living Room Sofa (reading + evening TV).
        26 => {
            let dusk_target = s.start_minute_abs + (16 * 60) as f64; // Day 1 22:00
            if s.sub_flags == 0 {
                exp.world.set_time_scale(TimeScale::X1);
                hud.activity_hint = Some("Walking to living room sofa".into());
                if let Some(sofa) = s.sofa_stand {
                    if s.walk_to(exp, motion, dt, sofa.stand, 0, None, false) || s.stage_t >= 12.0 {
                        s.sub_flags = 1;
                        s.stage_t = 0.0;
                    }
                } else {
                    s.sub_flags = 1;
                    s.stage_t = 0.0;
                }
            } else {
                ease_zoom(exp, 0.43, dt);
                hud.activity_hint = None;
                if let Some(sofa) = s.sofa_stand {
                    motion.seated_pose = Some(seat_pose_for(sofa, s.tv_point, exp.world.player()));
                    telemetry.custom_seated = true;
                }
                if s.stage_t <= dt * 1.5 {
                    exp.world.start_player_routine_step(
                        AtomicKind::LeisureActivity(LeisureActivity::Reading),
                        MediaChannel::Reading(ItemKind::Paperback),
                        ClothingState::Everyday,
                    );
                    let hh = clock_tag(&exp.world);
                    exp.status = "Relaxing on the living room sofa with a book".into();
                    hud.push_banner(
                        format!("{hh} | EVENING RELAXATION"),
                        "Unwinding on the living room sofa with a book before bedtime.",
                        3.6,
                    );
                }
                if minute_abs_now(&exp.world) < dusk_target {
                    exp.world.set_time_scale(TimeScale::X16);
                } else {
                    exp.world.set_time_scale(TimeScale::X1);
                }
                if s.stage_t >= 4.2
                    && (minute_abs_now(&exp.world) >= dusk_target - 30.0 || s.stage_t >= 24.0)
                {
                    clear_atomic(&mut exp.world);
                    motion.seated_pose = None;
                    telemetry.custom_seated = false;
                    exp.world.set_time_scale(TimeScale::X1);
                    mark_completed_up_to(&mut exp.world, 5);
                    s.advance(telemetry, "walk_vanity");
                }
            }
        }
        // Stage 27: Walk to the real Bathroom Vanity + Mirror for toothbrushing.
        27 => {
            exp.world.set_time_scale(TimeScale::X1);
            ease_zoom(exp, 0.48, dt);
            hud.activity_hint = Some("Walking to bathroom vanity".into());
            if first {
                exp.status = "Walking to the bathroom vanity mirror".into();
            }
            if let Some(vanity) = s.vanity {
                if s.walk_to(exp, motion, dt, vanity.stand, 0, None, false) || s.stage_t >= 16.0 {
                    s.advance(telemetry, "brush_teeth");
                }
            } else {
                s.advance_to(29, telemetry, "walk_bed");
            }
        }
        // Stage 28: Brush teeth facing the real Bathroom Vanity + Mirror (`room == "Bath"`!).
        28 => {
            ease_zoom(exp, 0.41, dt);
            hud.activity_hint = None;
            if let Some(vanity) = s.vanity {
                motion.standing_facing = Some(yaw_from_delta(
                    vanity.fixture.x - vanity.stand.x,
                    vanity.fixture.y - vanity.stand.y,
                ));
            }
            if first {
                exp.world.start_player_routine_step(
                    AtomicKind::BrushTeeth,
                    MediaChannel::None,
                    ClothingState::Sleepwear,
                );
                let hh = clock_tag(&exp.world);
                exp.status = "Brushing teeth at the bathroom vanity mirror".into();
                hud.push_banner(
                    format!("{hh} | BEDTIME - BRUSHING TEETH"),
                    "Changed into sleepwear and brushing teeth at the bathroom vanity mirror.",
                    3.0,
                );
            }
            if s.stage_t >= 3.2 {
                clear_atomic(&mut exp.world);
                motion.standing_facing = None;
                s.advance(telemetry, "walk_bed");
            }
        }
        // Stage 29: Walk to the real Bed working tile (`bed.stand`).
        29 => {
            ease_zoom(exp, 0.46, dt);
            hud.activity_hint = Some("Walking to bedroom".into());
            exp.status = "Walking from bathroom vanity to bedroom bed".into();
            if let Some(bed) = s.bed {
                if s.walk_to(exp, motion, dt, bed.stand, 0, None, false) || s.stage_t >= 20.0 {
                    s.advance(telemetry, "sleep_overnight");
                }
            } else {
                s.advance(telemetry, "sleep_overnight");
            }
        }
        // Stage 30: Get onto the real Bed (`rest_on_bed`) & sleep smoothly across midnight to Day 2 06:05!
        30 => {
            ease_zoom(exp, 0.43, dt);
            hud.activity_hint = None;
            let wake_abs = s.start_minute_abs + (24 * 60 + 5) as f64; // Day 2 06:05
            // If a roommate briefly delayed Stage 29, keep walking to `bed.stand` for up to 12 s
            // before starting overnight rest so the resident genuinely gets onto the mattress.
            if exp.world.player_bed_rest().is_none()
                && s.sub_flags == 0
                && let Some(bed) = s.bed
            {
                let reached = manhattan(exp.world.player(), bed.stand) == 0
                    || s.walk_to(exp, motion, dt, bed.stand, 0, None, false);
                if reached && exp.world.rest_on_bed(bed.fixture) {
                    s.sub_flags = 1;
                    exp.world.start_player_routine_step(
                        AtomicKind::Sleep,
                        MediaChannel::None,
                        ClothingState::Sleepwear,
                    );
                    let hh = clock_tag(&exp.world);
                    exp.status = "Sleeping soundly on bedroom bed".into();
                    hud.push_banner(
                        format!("{hh} | GOOD NIGHT - SLEEPING ON BED"),
                        "Sleeping through the night across midnight to Day 2 dawn (fatigue recovering).",
                        3.8,
                    );
                } else if s.stage_t < 12.0 {
                    exp.world.set_time_scale(TimeScale::X1);
                    telemetry.set_timelapse(1.0, "");
                    exp.status = "Heading to bedroom bed".into();
                    return;
                } else {
                    s.sub_flags = 2;
                    let hh = clock_tag(&exp.world);
                    exp.status = "Winding down indoors overnight".into();
                    hud.push_banner(
                        format!("{hh} | NIGHTFALL - RESTING INDOORS"),
                        "Passing the quiet overnight hours until Day 2 dawn.",
                        3.4,
                    );
                }
            } else if first && s.bed.is_none() {
                s.sub_flags = 2;
                exp.status = "Winding down indoors overnight".into();
            }
            if s.stage_t < 2.6 {
                exp.world.set_time_scale(TimeScale::X1);
                telemetry.set_timelapse(1.0, "");
            } else if minute_abs_now(&exp.world) < wake_abs && s.stage_t < 32.0 {
                exp.world.set_time_scale(TimeScale::X16);
                telemetry.set_timelapse(4.0, "Overnight sleep (16x clock)");
            } else {
                exp.world.set_time_scale(TimeScale::X1);
                telemetry.set_timelapse(1.0, "");
                s.advance(telemetry, "day2_wakeup");
            }
        }
        // Stage 31: Day 2 06:05 — Dawn wake-up on the real bed, leave bed, complete 24-hour cycle!
        _ => {
            exp.world.set_time_scale(TimeScale::X1);
            telemetry.set_timelapse(1.0, "");
            ease_zoom(exp, 0.45, dt);
            if first {
                mark_completed_up_to(&mut exp.world, 6);
                let _ = exp.world.leave_bed();
                exp.world.start_player_routine_step(
                    AtomicKind::WakeUp,
                    MediaChannel::None,
                    ClothingState::Sleepwear,
                );
                let hh = clock_tag(&exp.world);
                exp.status = "Day 2 wake-up - 24h cycle complete".into();
                hud.push_banner(
                    format!("{hh} | DAY 2 MORNING - FULL 24H COMPLETE"),
                    "Waking refreshed after a continuous 24-hour day from bed to bed.",
                    3.8,
                );
            }
            if s.sub_flags == 0 && s.stage_t >= 2.0 {
                s.sub_flags = 1;
                clear_atomic(&mut exp.world);
                let _ = exp.world.leave_bed();
                hud.activity_hint = Some("Ready for Day 2".into());
            }
            if s.stage_t >= 4.0 {
                s.done = true;
            }
        }
    }
}

/// Multi-waypoint visited-memory scenic patrol for outdoor biomes (`wetland`, `woodland`, `park`).
/// Walks smoothly at `~1.4 m/s`, never sets `CommuteTravel`, avoids straight-line runs and
/// 2x2 oscillation loops, and breathes the camera gently between close foliage and wide vista.
pub(super) fn drive_nature_roam(
    s: &mut FullDayState,
    dt: f32,
    exp: &mut Expedition,
    hud: &mut InteractPanelState,
    motion: &mut ExplorerMotionOverride,
    telemetry: &mut ShowcaseTelemetry,
) {
    s.init_roam(&mut exp.world, telemetry);
    step_needs_smooth(s, &mut exp.world);
    telemetry.clock_rate = f32::from(exp.world.time_scale().multiplier()) / 0.65;
    telemetry.set_timelapse(1.0, "");
    s.stage_t += dt;

    let zoom_wave = (s.stage_t * 0.22).sin() * 0.5 + 0.5;
    ease_zoom(exp, 0.54 + 0.28 * zoom_wave, dt);
    hud.activity_hint = Some(s.roam_label.into());

    if !s.entered {
        s.entered = true;
        let hh = clock_tag(&exp.world);
        let (title, msg) = if s.roam_is_shore {
            (
                "RIVERBANK & WETLAND PATROL",
                "Continuous shoreline walk at 1.4 m/s along dry-rooted reeds, cattails & water.",
            )
        } else if exp.world.tile(exp.world.player()).terrain == Terrain::Forest {
            (
                "WOODLAND UNDERSTORY LOOP",
                "Winding glade walk beneath fading oak/birch canopies, ferns & moss.",
            )
        } else {
            (
                "TOWN PARK & MEADOW LOOP",
                "Meandering stroll across wind-swayed meadow grass, clover & shade trees.",
            )
        };
        exp.status = title.into();
        hud.push_banner(format!("{hh} | {title}"), msg, 5.2);
    }

    let cur = exp.world.player();
    s.roam_visited.insert(cur);

    if let Some(&wp) = s.roam_waypoints.front() {
        let vis_snapshot = s.roam_visited.clone();
        let arrived = s.walk_to(exp, motion, dt, wp, 1, Some(&vis_snapshot), true);
        if arrived || s.stall_timer >= 2.2 {
            s.roam_waypoints.pop_front();
            s.roam_waypoints.push_back(wp);
            s.route.clear();
            s.stall_timer = 0.0;
        }
    } else {
        s.build_roam_waypoints(&exp.world);
    }
}

fn init_standalone_home(s: &mut FullDayState, world: &Sandbox) {
    if s.initialized {
        return;
    }
    s.initialized = true;
    let level = world.player_level();
    let unit_cells: Option<Vec<Point>> = world.occupied_dwelling().map(|u| u.cells.clone());
    let in_unit = |pt: Point| {
        unit_cells
            .as_ref()
            .is_none_or(|cells| cells.binary_search(&pt).is_ok())
    };
    if let Some(plan) = world.active_building_plan() {
        s.home_id = Some(plan.id);
        s.home_door = Some(plan.door);
        s.home_outside = find_outside_adjacent(world, plan.door);
        s.home_inside = find_inside_adjacent(world, plan.id, plan.door).unwrap_or(plan.door);
    }
    if let Some(interior) = world.active_interior() {
        let p0 = world.player();
        let mut best_bed: Option<(u32, FixtureSpot)> = None;
        for room in interior.domestic_rooms(level) {
            for f in &room.fixtures {
                if !in_unit(f.point) {
                    continue;
                }
                let stand = f
                    .working
                    .iter()
                    .copied()
                    .find(|&w| world.is_walkable(w))
                    .or_else(|| {
                        (f.role != DomesticRole::Bed)
                            .then(|| best_walkable_neighbor(world, f.point, None))
                            .flatten()
                    });
                let Some(stand) = stand else {
                    continue;
                };
                let spot = FixtureSpot {
                    fixture: f.point,
                    stand,
                    facing: f.facing,
                };
                match f.role {
                    DomesticRole::Bed if f.footprint == [f.point] => {
                        let d = manhattan(p0, stand);
                        if best_bed.is_none_or(|(bd, _)| d < bd) {
                            best_bed = Some((d, spot));
                        }
                    }
                    DomesticRole::Toilet if s.toilet.is_none() => s.toilet = Some(spot),
                    DomesticRole::Shower if s.shower.is_none() => s.shower = Some(spot),
                    DomesticRole::Vanity if s.vanity.is_none() => s.vanity = Some(spot),
                    DomesticRole::Tub if s.shower.is_none() && s.vanity.is_none() => {
                        s.vanity = Some(spot);
                    }
                    _ => {}
                }
            }
        }
        s.bed = best_bed.map(|(_, sp)| sp);
        if let Some(floor) = interior.floor(level) {
            s.counter = floor
                .props
                .iter()
                .filter(|pr| {
                    in_unit(pr.point)
                        && matches!(pr.role, PropRole::Counter)
                        && floor.cell(pr.point) == Some(FloorCellKind::Room(RoomKind::Kitchen))
                })
                .filter_map(|pr| {
                    let stand = best_walkable_neighbor(world, pr.point, Some(RoomKind::Kitchen))?;
                    Some(FixtureSpot {
                        fixture: pr.point,
                        stand,
                        facing: pr.facing,
                    })
                })
                .min_by_key(|sp| manhattan(p0, sp.stand));
        }
        if let Some((mut chair, table)) = find_chair_near_table(world, Some(RoomKind::Kitchen))
            .filter(|(c, _)| in_unit(c.fixture))
            .or_else(|| find_chair_near_table(world, None).filter(|(c, _)| in_unit(c.fixture)))
        {
            if let Some(adj) = best_walkable_neighbor(world, chair.fixture, Some(RoomKind::Kitchen))
                .or_else(|| best_walkable_neighbor(world, chair.fixture, None))
                .filter(|&pt| in_unit(pt) && world.tile(pt).feature != Some(Feature::Door))
            {
                chair.stand = adj;
            }
            s.dining_chair = Some(chair);
            s.dining_table = table;
        }
    }
    let anchor = s.home_outside.unwrap_or_else(|| world.player());
    if let WorldSource::Region(region) = world.worldgen()
        && let Some((line, s0)) = region
            .bus_loops()
            .flat_map(|l| (0..l.stops.len()).map(move |i| (l, i)))
            .min_by_key(|(l, i)| manhattan(anchor, l.stops[*i].boarding))
        && manhattan(anchor, line.stops[s0].boarding) <= 160
        && line.stops.len() >= 2
    {
        let s1 = (s0 + 1) % line.stops.len();
        s.bus = Some(BusPlan {
            loop_id: line.id,
            stop0_idx: s0,
            stop0_board: line.stops[s0].boarding,
            stop1_idx: s1,
            stop1_dest: line.stops[s1].destination,
        });
    }
}

/// Arrival-gated standalone `--routine-act` driver for `Morning`, `Breakfast`, `Commute`, and
/// `Bedtime` across arbitrary dwellings and upper-storey apartment units (V6-09 / G1).
pub(super) fn drive_standalone_home_act(
    act: super::RoutineAct,
    s: &mut FullDayState,
    dt: f32,
    exp: &mut Expedition,
    hud: &mut InteractPanelState,
    motion: &mut ExplorerMotionOverride,
    telemetry: &mut ShowcaseTelemetry,
) {
    init_standalone_home(s, &exp.world);
    s.stage_t += dt;
    hud.routine_stage_hint = Some(match act {
        super::RoutineAct::Morning => {
            sandbox_world::routines::chains::LifeCycleStage::MorningWakeUpHygiene
        }
        super::RoutineAct::Breakfast => {
            sandbox_world::routines::chains::LifeCycleStage::BreakfastAndMedia
        }
        super::RoutineAct::Commute => {
            sandbox_world::routines::chains::LifeCycleStage::DressingAndCommute
        }
        _ => sandbox_world::routines::chains::LifeCycleStage::BedtimeAndSleep,
    });
    let moving = !exp.path.is_empty() || exp.door_transfer.is_some();

    match act {
        super::RoutineAct::Morning => {
            ease_zoom(exp, 0.56, dt);
            if s.stage == 0 {
                clear_atomic(&mut exp.world);
                exp.world
                    .set_agent_clothing(AgentId(0), ClothingState::Sleepwear);
                let target = s.shower.or(s.vanity);
                hud.activity_hint = Some(if s.shower.is_some() {
                    "Walking to shower".into()
                } else {
                    "Walking to bathroom sink".into()
                });
                let arrived =
                    target.is_some_and(|sp| s.walk_to(exp, motion, dt, sp.stand, 0, None, false));
                if arrived {
                    s.stage = 1;
                    s.stage_t = 0.0;
                    s.route.clear();
                    exp.path.clear();
                    if let Some(sp) = target {
                        let p = exp.world.player();
                        motion.standing_facing =
                            Some(yaw_from_delta(sp.fixture.x - p.x, sp.fixture.y - p.y));
                    }
                    hud.activity_hint = None;
                    if s.shower.is_some() {
                        exp.world.start_player_routine_step(
                            AtomicKind::TakeShower,
                            MediaChannel::None,
                            ClothingState::Sleepwear,
                        );
                        hud.push_banner(
                            "MORNING | SHOWER",
                            "Arrived at the bathroom shower fixture.",
                            4.5,
                        );
                    } else {
                        telemetry.push_event(
                            "fixture_missing",
                            serde_json::json!({ "wanted": "Shower", "fallback": "Vanity" }),
                        );
                        hud.activity_hint = Some("Washing up at bathroom sink".into());
                        hud.push_banner(
                            "MORNING | WASH AT SINK",
                            "No shower installed in this unit — washing up at the vanity sink.",
                            4.5,
                        );
                    }
                } else if target.is_none() && !moving {
                    hud.activity_hint = Some("No bath fixture on this floor".into());
                }
            }
        }
        super::RoutineAct::Breakfast => {
            ease_zoom(exp, 0.56, dt);
            if s.stage == 0 {
                clear_atomic(&mut exp.world);
                exp.world
                    .set_agent_clothing(AgentId(0), ClothingState::Everyday);
                if let Some(chair) = s.dining_chair {
                    hud.activity_hint = Some("Walking to dining table".into());
                    if s.walk_to(exp, motion, dt, chair.stand, 0, None, false) {
                        s.stage = 1;
                        s.stage_t = 0.0;
                        s.route.clear();
                        exp.path.clear();
                        let p = exp.world.player();
                        motion.seated_pose = Some(seat_pose_for(chair, s.dining_table, p));
                        telemetry.custom_seated = true;
                        hud.activity_hint = None;
                        exp.world.start_player_routine_step(
                            AtomicKind::EatMeal,
                            MediaChannel::Radio(RadioStation::Jazz),
                            ClothingState::Everyday,
                        );
                        hud.push_banner(
                            "BREAKFAST | SEATED MEAL",
                            "Seated at the table having breakfast with morning radio.",
                            5.0,
                        );
                    }
                } else if let Some(cnt) = s.counter {
                    hud.activity_hint = Some("Walking to kitchen counter".into());
                    if s.walk_to(exp, motion, dt, cnt.stand, 0, None, false) {
                        s.stage = 1;
                        s.route.clear();
                        exp.path.clear();
                        let p = exp.world.player();
                        motion.standing_facing =
                            Some(yaw_from_delta(cnt.fixture.x - p.x, cnt.fixture.y - p.y));
                        hud.activity_hint = None;
                        exp.world.start_player_routine_step(
                            AtomicKind::PrepareBreakfastVariant(BreakfastVariant::FriedEgg),
                            MediaChannel::Radio(RadioStation::Jazz),
                            ClothingState::Everyday,
                        );
                    }
                } else if !moving {
                    telemetry.push_event(
                        "fixture_missing",
                        serde_json::json!({ "wanted": "DiningChair", "fallback": "StandSnack" }),
                    );
                    hud.activity_hint = Some("No dining table in this unit".into());
                }
            }
        }
        super::RoutineAct::Commute => {
            ease_zoom(exp, 0.72, dt);
            let outdoors = exp.world.active_building_plan().is_none()
                && exp
                    .world
                    .worldgen()
                    .building_id_at(exp.world.player())
                    .is_none();
            if s.stage == 0 {
                clear_atomic(&mut exp.world);
                let commute_outfit = exp
                    .world
                    .recommended_commute_clothing(exp.world.player(), ClothingState::WorkUniform);
                exp.world.set_agent_clothing(AgentId(0), commute_outfit);
                hud.activity_hint = Some("Exiting home for commute".into());
                if outdoors {
                    s.home_outside = Some(exp.world.player());
                    s.stage = 1;
                    s.stage_t = 0.0;
                    s.route.clear();
                } else if exp.world.player_level() > 0 {
                    let lvl = exp.world.player_level();
                    let stair_top = exp.world.active_interior().and_then(|int| {
                        let p = exp.world.player();
                        int.stairs
                            .iter()
                            .filter(|fl| fl.upper.level == lvl)
                            .map(|fl| fl.upper.point)
                            .min_by_key(|&pt| manhattan(p, pt))
                    });
                    if let Some(top) = stair_top
                        && s.walk_to(exp, motion, dt, top, 0, None, false)
                    {
                        let _ = crate::begin_stair(exp, false);
                        s.route.clear();
                        s.initialized = false;
                        init_standalone_home(s, &exp.world);
                    }
                } else if let Some(out_pt) = s.home_outside {
                    if s.walk_to(exp, motion, dt, out_pt, 0, None, false) {
                        s.stage = 1;
                        s.stage_t = 0.0;
                        s.route.clear();
                    }
                } else if let Some(door) = s.home_door {
                    let _ = s.walk_to(exp, motion, dt, door, 0, None, false);
                }
            } else if s.stage == 1 {
                let goal = s
                    .bus
                    .map(|b| b.stop0_board)
                    .unwrap_or_else(|| s.home_outside.unwrap_or_else(|| exp.world.player()));
                hud.activity_hint = Some("Walking toward transit stop".into());
                let arrived = s.walk_to(exp, motion, dt, goal, 1, None, false);
                if arrived || (outdoors && s.stage_t >= 4.0) {
                    s.stage = 2;
                    s.route.clear();
                    exp.path.clear();
                }
            } else if !moving {
                let wet = matches!(
                    exp.world.weather().kind,
                    sandbox_world::WeatherKind::Rain | sandbox_world::WeatherKind::Storm
                );
                let media = if wet {
                    MediaChannel::Headphones(ItemKind::PortableCdPlayer)
                } else {
                    MediaChannel::Reading(ItemKind::Paperback)
                };
                if s.sub_flags == 0 {
                    s.sub_flags = 1;
                    hud.activity_hint = None;
                    let commute_outfit = exp.world.recommended_commute_clothing(
                        exp.world.player(),
                        ClothingState::WorkUniform,
                    );
                    exp.world.start_player_routine_step(
                        AtomicKind::CommuteTravel,
                        media,
                        commute_outfit,
                    );
                    hud.push_banner(
                        "COMMUTE | TRANSIT WAIT",
                        if wet {
                            "Waiting outdoors in wet weather on headphones."
                        } else {
                            "Waiting outside on the curb with a paperback."
                        },
                        5.0,
                    );
                }
            }
        }
        _ => {
            // Bedtime: route to a valid unit bed (`footprint == [point]`, `bed.working`), then rest_on_bed.
            ease_zoom(exp, 0.56, dt);
            if s.stage == 0 {
                clear_atomic(&mut exp.world);
                if let Some(bed) = s.bed {
                    hud.activity_hint = Some("Walking to bed".into());
                    if s.walk_to(exp, motion, dt, bed.stand, 0, None, false) {
                        s.stage = 1;
                        s.stage_t = 0.0;
                        s.route.clear();
                        exp.path.clear();
                        exp.world
                            .set_agent_clothing(AgentId(0), ClothingState::Sleepwear);
                        if exp.world.rest_on_bed(bed.fixture) {
                            hud.activity_hint = None;
                            exp.world.start_player_routine_step(
                                AtomicKind::Sleep,
                                MediaChannel::None,
                                ClothingState::Sleepwear,
                            );
                            hud.push_banner(
                                "BEDTIME | GOOD NIGHT",
                                "Sleeping soundly in bed with lights dimmed.",
                                5.0,
                            );
                        } else {
                            telemetry.push_event(
                                "bed_rest_rejected",
                                serde_json::json!({ "fixture": [bed.fixture.x, bed.fixture.y] }),
                            );
                            hud.activity_hint = Some("Bed occupied or unreachable".into());
                        }
                    }
                } else if !moving {
                    telemetry.push_event("fixture_missing", serde_json::json!({ "wanted": "Bed" }));
                    hud.activity_hint = Some("No single bed in this unit".into());
                }
            }
        }
    }
}
