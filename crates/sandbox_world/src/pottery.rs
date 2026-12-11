//! Finite wheel and kiln jobs at signed pottery stations.
use crate::{Sandbox, WorldSource, stock::ItemKind};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use worldgen::{
    Point, PropSlot, RoomKind,
    regional::{PotteryProgram, PotteryShop, VocationalRoom, VocationalSite},
    storeys::{FloorCellKind, StoreyPosition},
};

pub const FORM_TICKS: u16 = 10;
pub const FIRE_TICKS: u16 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PotteryStage {
    Idle,
    Forming,
    WheelReady,
    Firing,
    KilnReady,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PotteryOperator {
    Player,
    Resident(u64),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct PotteryMachine {
    pub at: StoreyPosition,
    pub stage: PotteryStage,
    pub remaining: u16,
    pub total: u16,
    pub operator: Option<PotteryOperator>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct PotteryWorkshop {
    pub building: Point,
    pub wheels: Vec<PotteryMachine>,
    pub kiln: Option<PotteryMachine>,
    pub formed: u32,
    pub fired: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Batch {
    at: StoreyPosition,
    kiln: bool,
    operator: PotteryOperator,
    remaining: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Ledger {
    pub building: Point,
    formed: u32,
    fired: u32,
    batches: Vec<Batch>,
}

pub(crate) fn shop(source: &WorldSource, id: Point) -> Option<&PotteryShop> {
    if let WorldSource::Region(r) = source {
        r.pottery_shop(id)
    } else {
        None
    }
}
pub(crate) fn signed(s: PropSlot, level: i8) -> StoreyPosition {
    StoreyPosition {
        point: s.point,
        level,
    }
}
pub(crate) fn work_positions(s: &PotteryShop) -> impl Iterator<Item = (PropSlot, bool)> + '_ {
    s.wheels
        .iter()
        .map(|w| (w[0], false))
        .chain(s.kiln.map(|k| (k[0], true)))
}

#[derive(Clone, Copy)]
enum Venue<'a> {
    Shop(&'a PotteryShop),
    Studio(&'a VocationalSite),
}

impl<'a> Venue<'a> {
    fn at(source: &'a WorldSource, id: Point) -> Option<Self> {
        if let Some(shop) = shop(source, id) {
            return Some(Self::Shop(shop));
        }
        let WorldSource::Region(region) = source else {
            return None;
        };
        region.vocational_site(id).map(Self::Studio)
    }

    fn accepts_resident(self, seed: u64, id: u64) -> bool {
        matches!(self, Self::Shop(shop) if id == crate::inhabitants::potter_id(seed, shop))
    }

    fn building(self) -> Point {
        match self {
            Self::Shop(s) => s.building,
            Self::Studio(s) => s.entrance,
        }
    }

    fn stations(self) -> impl Iterator<Item = (StoreyPosition, Point, bool)> + 'a {
        let (shops, studios) = match self {
            Self::Shop(shop) => (Some(shop), None),
            Self::Studio(studio) => (None, Some(studio)),
        };
        shops
            .into_iter()
            .flat_map(|s| {
                work_positions(s).map(move |(slot, kiln)| {
                    (signed(slot, s.level), PotteryShop::working_side(slot), kiln)
                })
            })
            .chain(studios.into_iter().flat_map(|s| {
                s.wheels.iter().map(|wheel| {
                    (
                        StoreyPosition {
                            point: wheel.at,
                            level: 0,
                        },
                        wheel.contact,
                        false,
                    )
                })
            }))
    }

    fn fixture(self, at: StoreyPosition) -> Option<(Point, bool)> {
        self.stations()
            .find_map(|(position, contact, kiln)| (position == at).then_some((contact, kiln)))
    }
}

impl Ledger {
    fn new(building: Point) -> Self {
        Self {
            building,
            formed: 0,
            fired: 0,
            batches: Vec::new(),
        }
    }
    fn machine(&self, at: StoreyPosition, kiln: bool) -> PotteryMachine {
        let b = self.batches.iter().find(|b| b.at == at);
        PotteryMachine {
            at,
            total: if kiln { FIRE_TICKS } else { FORM_TICKS },
            remaining: b.map_or(0, |b| b.remaining),
            operator: b.map(|b| b.operator),
            stage: match (kiln, b.map(|b| b.remaining)) {
                (_, None) => PotteryStage::Idle,
                (true, Some(0)) => PotteryStage::KilnReady,
                (true, _) => PotteryStage::Firing,
                (false, Some(0)) => PotteryStage::WheelReady,
                (false, _) => PotteryStage::Forming,
            },
        }
    }
    pub(crate) fn validate(&self, world: &Sandbox, balance: &mut BTreeMap<ItemKind, i64>) -> bool {
        use ItemKind::*;
        let Some(venue) = Venue::at(world.worldgen(), self.building) else {
            return false;
        };
        if self.formed == 0 && self.fired == 0
            || !self.batches.windows(2).all(|s| s[0].at < s[1].at)
        {
            return false;
        }
        let mut count = [0u32; 2];
        for b in &self.batches {
            if !venue.fixture(b.at).is_some_and(|(_, kiln)| kiln == b.kiln)
                || b.remaining > if b.kiln { FIRE_TICKS } else { FORM_TICKS }
            {
                return false;
            }
            if let PotteryOperator::Resident(id) = b.operator
                && !venue.accepts_resident(world.seed(), id)
            {
                return false;
            }
            count[usize::from(b.kiln)] += 1;
            *balance
                .entry(if b.kiln { StonewareMug } else { UnfiredMug })
                .or_default() -= 1;
        }
        if count[0] > self.formed
            || count[1] > self.fired
            || self.fired > 0 && !venue.stations().any(|(_, _, kiln)| kiln)
        {
            return false;
        }
        let (wet, hot) = (i64::from(self.formed), i64::from(self.fired));
        for (k, n) in [
            (Clay, -wet),
            (WaterMeasure, -wet),
            (UnfiredMug, wet - hot),
            (Timber, -hot),
            (StonewareMug, hot),
        ] {
            *balance.entry(k).or_default() += n;
        }
        true
    }
}

impl Sandbox {
    fn pottery_site(&self) -> Option<Venue<'_>> {
        Venue::at(self.worldgen(), self.active_building_plan()?.id)
    }

    /// The public sales floor and the ground-floor production room use ceramic tile.
    pub fn pottery_step_surface(&self) -> Option<&'static str> {
        if self.player_level() != 0 {
            return None;
        }
        let site = self.pottery_site()?;
        let ceramic = match site {
            Venue::Shop(shop) => matches!(
                (
                    self.active_interior()?.floor(0)?.cell(self.player())?,
                    shop.program
                ),
                (FloorCellKind::Room(RoomKind::Retail), _)
                    | (
                        FloorCellKind::Room(RoomKind::Workshop),
                        PotteryProgram::Production
                    )
            ),
            Venue::Studio(studio) => matches!(
                studio.room(self.player()),
                Some(VocationalRoom::Workshop | VocationalRoom::Washroom)
            ),
        };
        ceramic.then_some("Ceramic")
    }

    pub fn pottery_workshop(&self) -> Option<PotteryWorkshop> {
        let s = self.pottery_site()?;
        let building = s.building();
        let unused = Ledger::new(building);
        let l = self.stock.pottery.get(&building).unwrap_or(&unused);
        let count = |kiln| {
            l.batches
                .iter()
                .filter(|b| b.kiln == kiln && b.remaining > 0)
                .count() as u32
        };
        Some(PotteryWorkshop {
            building,
            wheels: s
                .stations()
                .filter(|&(_, _, kiln)| !kiln)
                .map(|(at, _, _)| l.machine(at, false))
                .collect(),
            kiln: s
                .stations()
                .find_map(|(at, _, kiln)| kiln.then(|| l.machine(at, true))),
            formed: l.formed - count(false),
            fired: l.fired - count(true),
        })
    }
    pub fn pottery_machine(&self, at: StoreyPosition) -> Option<PotteryMachine> {
        let s = self.pottery_site()?;
        let (_, kiln) = s.fixture(at)?;
        let building = s.building();
        let unused = Ledger::new(building);
        Some(
            self.stock
                .pottery
                .get(&building)
                .unwrap_or(&unused)
                .machine(at, kiln),
        )
    }
    pub fn pottery_station_in_reach(&self) -> Option<StoreyPosition> {
        self.pottery_site()?
            .stations()
            .find_map(|(at, contact, _)| {
                (at.level == self.player_level() && contact == self.player()).then_some(at)
            })
    }
    pub fn operate_pottery(&mut self, at: StoreyPosition) -> bool {
        if !self.activity.is_free() {
            return false;
        }
        let Some(s) = self.pottery_site() else {
            return false;
        };
        let Some((contact, kiln)) = s.fixture(at) else {
            return false;
        };
        if at.level != self.player_level() || contact != self.player() {
            return false;
        }
        let id = s.building();
        match self.pottery_machine(at).unwrap().stage {
            PotteryStage::Idle => self.start_pottery(id, at, kiln, PotteryOperator::Player),
            PotteryStage::WheelReady | PotteryStage::KilnReady => self
                .collect_pottery(id, at, PotteryOperator::Player)
                .is_some(),
            _ => false,
        }
    }
    /// Cancel an unfinished player-owned wheel job from its working side.
    pub fn cancel_pottery(&mut self, at: StoreyPosition) -> bool {
        if !self.activity.is_free() {
            return false;
        }
        let Some(venue) = self.pottery_site() else {
            return false;
        };
        if at.level != self.player_level() || venue.fixture(at) != Some((self.player(), false)) {
            return false;
        }
        let id = venue.building();
        let Some(i) = self.stock.pottery.get(&id).and_then(|l| {
            l.batches.iter().position(|b| {
                b.at == at && !b.kiln && b.remaining > 0 && b.operator == PotteryOperator::Player
            })
        }) else {
            return false;
        };
        if !self.refund_clay_and_water() {
            return false;
        }
        let l = self.stock.pottery.get_mut(&id).unwrap();
        l.batches.remove(i);
        l.formed -= 1;
        if l.formed == 0 && l.fired == 0 {
            self.stock.pottery.remove(&id);
        }
        true
    }
    pub(crate) fn start_pottery(
        &mut self,
        id: Point,
        at: StoreyPosition,
        kiln: bool,
        operator: PotteryOperator,
    ) -> bool {
        let old = self.stock.pottery.get(&id);
        if old.is_some_and(|l| {
            l.batches.iter().any(|b| b.at == at)
                || if kiln {
                    l.fired == u32::MAX
                } else {
                    l.formed == u32::MAX
                }
        }) {
            return false;
        }
        if !self.charge_pottery(id, at, kiln, operator == PotteryOperator::Player) {
            return false;
        }
        let l = self
            .stock
            .pottery
            .entry(id)
            .or_insert_with(|| Ledger::new(id));
        if kiln {
            l.fired += 1
        } else {
            l.formed += 1
        };
        let i = l.batches.partition_point(|b| b.at < at);
        l.batches.insert(
            i,
            Batch {
                at,
                kiln,
                operator,
                remaining: if kiln { FIRE_TICKS } else { FORM_TICKS },
            },
        );
        true
    }
    pub(crate) fn collect_pottery(
        &mut self,
        id: Point,
        at: StoreyPosition,
        operator: PotteryOperator,
    ) -> Option<ItemKind> {
        let l = self.stock.pottery.get(&id)?;
        let i = l
            .batches
            .iter()
            .position(|b| b.at == at && b.operator == operator && b.remaining == 0)?;
        let item = if l.batches[i].kiln {
            ItemKind::StonewareMug
        } else {
            ItemKind::UnfiredMug
        };
        if operator == PotteryOperator::Player && !self.pocket_unit(item) {
            return None;
        }
        self.stock.pottery.get_mut(&id)?.batches.remove(i);
        Some(item)
    }
    pub(crate) fn work_wheel(&mut self, id: Point, at: StoreyPosition, owner: PotteryOperator) {
        if let Some(b) = self.stock.pottery.get_mut(&id).and_then(|l| {
            l.batches
                .iter_mut()
                .find(|b| b.at == at && !b.kiln && b.operator == owner)
        }) {
            b.remaining = b.remaining.saturating_sub(1)
        }
    }
    pub(crate) fn advance_pottery_clock(&mut self, ticks: u64) {
        if self.stock.pottery.is_empty() {
            return;
        }
        let player = self.pottery_station_in_reach();
        let n = u16::try_from(ticks).unwrap_or(u16::MAX);
        for l in self.stock.pottery.values_mut() {
            for b in &mut l.batches {
                if b.kiln || (Some(b.at) == player && b.operator == PotteryOperator::Player) {
                    b.remaining = b.remaining.saturating_sub(n);
                }
            }
        }
    }
}
