//! Observe real material custody and machine state at a signed factory contact.

use super::{Position, Value, json};
use sandbox_world::{
    Sandbox,
    inhabitants::Activity,
    stock::{ItemKind, Process},
};
use serde::Deserialize;
use std::collections::BTreeMap;
use worldgen::Point;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Worker {
    id: u64,
    at: Position,
    carrying: Option<ItemKind>,
    working: Option<bool>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stock {
    at: Position,
    item: ItemKind,
    units: u16,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    pub(super) tick: u64,
    site: Point,
    #[serde(default)]
    production: BTreeMap<Process, u32>,
    machine: Option<Point>,
    worker: Option<Worker>,
    stock: Option<Stock>,
}

impl Watch {
    pub(super) fn valid_at(&self, viewer: Position) -> bool {
        viewer.level >= 0
            && self.site.in_bounds()
            && self
                .machine
                .is_none_or(|p| p.in_bounds() && self.worker.is_some())
            && self
                .worker
                .is_none_or(|w| w.id != 0 && w.at.level == 0 && w.at.point.in_bounds())
            && self
                .stock
                .is_none_or(|s| s.at.level == 0 && s.at.point.in_bounds())
            && (!self.production.is_empty() || self.worker.is_some() || self.stock.is_some())
    }

    pub(super) fn sample(&self, world: &Sandbox) -> (bool, Value) {
        let tick = world.inhabitant_tick();
        let factory = world
            .active_building_plan()
            .and_then(|p| world.industrial_site_at(p.id))
            .filter(|site| site.factory.is_some());
        let site = factory.map(|s| s.id);
        let machine = self
            .machine
            .and_then(|p| factory?.machines().find(|m| m.anchor == p));
        let person = self.worker.and_then(|w| {
            let people = if world.player_level() == 0 {
                world.inhabitants()
            } else {
                world.mill_floor_workers()
            };
            people.into_iter().find(|person| person.id == w.id)
        });
        let units = self.stock.and_then(|s| {
            world
                .stock_on_floor(s.at.level)
                .into_iter()
                .find(|bin| bin.at == s.at)
                .map(|bin| {
                    bin.stacks
                        .iter()
                        .find(|row| row.item == s.item)
                        .map_or(0, |row| row.quantity)
                })
        });
        let totals = world.production_totals();
        let production_matches = self
            .production
            .iter()
            .all(|(process, &count)| totals.get(process).copied().unwrap_or_default() == count);
        let worker_matches = self.worker.is_none_or(|expected| {
            person.as_ref().is_some_and(|actual| {
                actual.at == expected.at
                    && actual.carrying == expected.carrying
                    && expected
                        .working
                        .is_none_or(|working| (actual.activity == Activity::Working) == working)
            })
        });
        let machine_matches = self.machine.is_none()
            || machine.is_some_and(|m| person.as_ref().is_some_and(|p| p.at.point == m.operator));
        let matched = tick == self.tick
            && site == Some(self.site)
            && production_matches
            && worker_matches
            && machine_matches
            && self.stock.is_none_or(|s| units == Some(s.units));
        let observed = json!({
            "site": site,
            "tick": tick,
            "production": totals,
            "machine": machine.map(|m| json!({"anchor":m.anchor,"operator":m.operator,"kind":format!("{:?}",m.kind)})),
            "worker": person.as_ref().map(|p| json!({"id":p.id,"name":p.name,"at":p.at,"carrying":p.carrying,
                "working":p.activity == Activity::Working})),
            "stock":self.stock.map(|s| json!({"at":s.at,"item":s.item,"units":units})),
        });
        (matched, observed)
    }
}
