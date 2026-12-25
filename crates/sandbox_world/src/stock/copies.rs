use super::*;
use crate::SaveError;

/// The origin square and per-title copy number identify an object within a generated world.
/// Moving it (including to another property) never rewrites this address.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StockCopy {
    pub building: Point,
    pub at: StoreyPosition,
    pub item: ItemKind,
    pub serial: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Custody {
    Fixture { building: Point, at: StoreyPosition },
    Pocket,
    Agent(crate::agents::AgentId),
}

impl Custody {
    #[inline]
    pub(super) fn for_actor(actor: crate::agents::AgentId) -> Self {
        if actor == crate::agents::AgentId(0) {
            Self::Pocket
        } else {
            Self::Agent(actor)
        }
    }

    #[inline]
    fn matches_actor(self, actor: crate::agents::AgentId) -> bool {
        match self {
            Self::Pocket => actor == crate::agents::AgentId(0),
            Self::Agent(id) => id == actor,
            Self::Fixture { .. } => false,
        }
    }
}

impl StockCopy {
    fn origin(self) -> Custody {
        Custody::Fixture {
            building: self.building,
            at: self.at,
        }
    }
}

impl Sandbox {
    pub fn fixture_item_copies(&self, at: StoreyPosition, item: ItemKind) -> Vec<StockCopy> {
        if !item.individually_tracked() {
            return Vec::new();
        }
        let Some(building) = self.active_building_plan().map(|b| b.id) else {
            return Vec::new();
        };
        let Some(base) = self.base_stock(at.level).and_then(|f| f.get(&at.point)) else {
            return Vec::new();
        };
        let owned = Custody::Fixture { building, at };
        let count = base
            .stacks
            .iter()
            .find(|s| s.item == item)
            .map_or(0, |s| s.quantity);
        let mut copies: Vec<_> = (0..count)
            .map(|serial| StockCopy {
                building,
                at,
                item,
                serial,
            })
            .filter(|id| !self.stock.copies.contains_key(id))
            .collect();
        copies.extend(
            self.stock.copies.iter().filter_map(|(&id, &location)| {
                (location == owned && id.item == item).then_some(id)
            }),
        );
        copies.sort_unstable();
        copies
    }

    pub fn carried_item_copies(&self, item: ItemKind) -> Vec<StockCopy> {
        let active = self.active_protagonist_id();
        self.stock
            .copies
            .iter()
            .filter_map(|(&id, &location)| {
                (location.matches_actor(active) && id.item == item).then_some(id)
            })
            .collect()
    }

    pub fn actor_item_copies(
        &self,
        actor: crate::agents::AgentId,
        item: ItemKind,
    ) -> Vec<StockCopy> {
        self.stock
            .copies
            .iter()
            .filter_map(|(&id, &location)| {
                (location.matches_actor(actor) && id.item == item).then_some(id)
            })
            .collect()
    }

    pub(super) fn move_copy(&mut self, id: StockCopy, destination: Custody) {
        if id.origin() == destination {
            self.stock.copies.remove(&id);
        } else {
            self.stock.copies.insert(id, destination);
        }
    }

    /// Reconcile sparse movements with every typed count in fixtures and player custody.
    /// Swaps of two editions can leave all counts unchanged and must still survive a reload.
    pub(super) fn restore_copies(
        &self,
        stock: &mut Stock,
        moves: Vec<(StockCopy, Custody)>,
    ) -> Result<(), SaveError> {
        let mut balance = BTreeMap::<(Custody, ItemKind), i32>::new();
        let mut baselines = BTreeMap::new();
        for (id, owner) in moves {
            if !id.item.individually_tracked()
                || owner == id.origin()
                || !id.building.in_bounds()
                || !self.worldgen().contains_chunk(id.building.chunk().origin())
                || !id.at.point.in_bounds()
                || stock.copies.insert(id, owner).is_some()
            {
                return Err(SaveError::InvalidStock);
            }
            let base = baselines
                .entry((id.building, id.at))
                .or_insert_with(|| self.regional_bin(id.building, id.at));
            if !base.as_ref().is_some_and(|b| {
                (b.wall_mounted || b.weight_limit.is_some())
                    && b.stacks
                        .iter()
                        .any(|s| s.item == id.item && id.serial < s.quantity)
            }) {
                return Err(SaveError::InvalidStock);
            }
            *balance.entry((id.origin(), id.item)).or_default() -= 1;
            let norm_owner = match owner {
                Custody::Agent(_) => Custody::Pocket,
                other => other,
            };
            *balance.entry((norm_owner, id.item)).or_default() += 1;
        }
        for (&(building, at), edits) in &stock.changes {
            for (&item, &delta) in edits.iter().filter(|(item, _)| item.individually_tracked()) {
                *balance
                    .entry((Custody::Fixture { building, at }, item))
                    .or_default() -= i32::from(delta);
            }
        }
        for (&item, &qty) in stock
            .pocket
            .iter()
            .filter(|(item, _)| item.individually_tracked())
        {
            *balance.entry((Custody::Pocket, item)).or_default() -= i32::from(qty);
        }
        if balance.values().any(|&q| q != 0) {
            return Err(SaveError::InvalidStock);
        }
        Ok(())
    }
}
