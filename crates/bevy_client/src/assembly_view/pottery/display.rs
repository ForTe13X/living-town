//! Shop displays are dressed from the actual finite contents of the registered stock container.
use super::*;
use sandbox_world::stock::{ItemStack, pottery_display_recipe};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Support {
    Wall,
    Island,
    Table,
}

impl Support {
    fn capacity(self) -> usize {
        match self {
            Self::Wall => 12,
            Self::Island => 6,
            Self::Table => 4,
        }
    }

    fn socket(self, i: usize, front_clearance: f32) -> Vec3 {
        match self {
            Self::Wall => {
                let tier = [2, 1, 3, 0][i % 4];
                Vec3::new(
                    [-0.294, 0.00, 0.294][i / 4],
                    0.216 + tier as f32 * 0.368,
                    -0.454 + tier as f32 * 0.174 + front_clearance,
                )
            }
            Self::Island => {
                let tier = [2, 1, 0][i % 3];
                Vec3::new(
                    [-0.184, 0.181][i / 3],
                    0.216 + tier as f32 * 0.368,
                    -0.454 + tier as f32 * 0.174 + front_clearance,
                )
            }
            Self::Table => Vec3::new(
                [-0.215, 0.208, -0.215, 0.208][i],
                0.834,
                [-0.144, 0.137, 0.143, -0.148][i],
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) struct Plan {
    support: Support,
    nominal: [Option<ItemKind>; 12],
}

impl Plan {
    pub(super) fn new(seed: u64, shop: &PotteryShop, slot: PropSlot, support: Support) -> Self {
        let (capacity, stacks) = pottery_display_recipe(seed, shop, slot)
            .expect("registered pottery sales furniture has a stock recipe");
        debug_assert_eq!(usize::from(capacity), support.capacity());
        Self::from_stacks(support, stacks)
    }

    fn from_stacks(support: Support, mut stock: Vec<ItemStack>) -> Self {
        let mut nominal = [None; 12];
        // Alternate the supplied shapes before moving to the next tier.
        let mut sockets = nominal[..support.capacity()].iter_mut();
        while stock.iter().any(|stack| stack.quantity > 0) {
            for stack in stock.iter_mut().filter(|stack| stack.quantity > 0) {
                let socket = sockets.next().expect("recipe fits the case");
                *socket = Some(stack.item);
                stack.quantity -= 1;
            }
        }
        Self { support, nominal }
    }

    fn current(self, stock: &[ItemStack]) -> [Option<ItemKind>; 12] {
        let limit = self.support.capacity();
        let mut remaining = stock.to_vec();
        let mut placed = [None; 12];
        for (i, expected) in self.nominal[..limit].iter().enumerate() {
            if let Some(stack) = remaining
                .iter_mut()
                .find(|s| Some(s.item) == *expected && s.quantity > 0)
            {
                placed[i] = Some(stack.item);
                stack.quantity -= 1;
            }
        }
        // A newly deposited product uses unassigned space before a sold item's original socket.
        let empty: Vec<_> = (0..limit)
            .filter(|&i| self.nominal[i].is_none())
            .chain((0..limit).filter(|&i| self.nominal[i].is_some() && placed[i].is_none()))
            .collect();
        let extras = remaining
            .iter()
            .flat_map(|s| std::iter::repeat_n(s.item, usize::from(s.quantity)));
        for (i, item) in empty.into_iter().zip(extras) {
            placed[i] = Some(item);
        }
        placed
    }

    fn placement(
        self,
        i: usize,
        item: ItemKind,
        seed: u32,
        units: &[Option<ItemKind>],
    ) -> (Vec3, bool, Option<usize>) {
        let boxed = matches!(
            item,
            ItemKind::StonewareMug | ItemKind::GlazedBowl | ItemKind::EarthenwareJug
        ) && seed % 4 == 1;
        // The caddy, foot ring or easel sits just inside the physical oak nosing.
        let clearance = if boxed {
            0.153
        } else if item == ItemKind::ReferenceBook {
            0.055
        } else {
            0.103
        };
        let base = self.stack_base(i, units);
        let foot = self.support.socket(base.unwrap_or(i), clearance);
        (
            foot + Vec3::Y * if base.is_some() { 0.026 } else { 0. },
            boxed,
            base,
        )
    }

    pub(super) fn changed_grip(
        self,
        point: Point,
        before: &[ItemStack],
        after: &[ItemStack],
        item: ItemKind,
    ) -> Option<Vec3> {
        let old = self.current(before);
        let new = self.current(after);
        let i = (0..self.support.capacity())
            .find(|&i| old[i] != new[i] && (old[i] == Some(item) || new[i] == Some(item)))?;
        let units = if new[i] == Some(item) { &new } else { &old };
        let salt = point
            .x
            .wrapping_mul(23)
            .wrapping_add(point.y.wrapping_mul(17)) as u32;
        let (foot, _, _) = self.placement(i, item, salt.wrapping_add(i as u32 * 7), units);
        Some(
            foot + Vec3::Y
                * if item == ItemKind::CeramicPlate {
                    0.03
                } else {
                    0.095
                },
        )
    }

    fn stack_base(self, index: usize, units: &[Option<ItemKind>]) -> Option<usize> {
        // One level displays two nested plates, each removed individually, above the same base.
        let bottom = match (self.support, index) {
            (Support::Wall, 7) => 3,
            (Support::Island, 4) => 1,
            (Support::Table, 2) => 0,
            _ => return None,
        };
        (units[index] == Some(ItemKind::CeramicPlate) && units[bottom] == units[index])
            .then_some(bottom)
    }
}

pub(super) struct Models {
    wall: Scene,
    island: Scene,
    tables: [Scene; 2],
    books: [Scene; 3],
    vessels: [[Scene; 3]; 4],
    carton: Scene,
    easel: Scene,
}

impl Models {
    pub(super) fn load(server: &AssetServer) -> Self {
        let model = |part: &str| load(server, &format!("pottery-display64-{part}"));
        Self {
            wall: model("wall"),
            island: model("island"),
            tables: [model("table-left"), model("table-right")],
            books: ["kiln", "slip", "form"].map(|binding| model(&format!("book-{binding}"))),
            vessels: ["mug", "bowl", "jug", "plate"].map(|form| {
                ["cobalt", "vermilion", "buttermilk"]
                    .map(|finish| model(&format!("{form}-{finish}")))
            }),
            carton: model("carton"),
            easel: model("plate-rest"),
        }
    }

    pub(super) fn place(&self, cmd: &mut Commands, shop: &PotteryShop, view: &mut View) {
        for &slot in &shop.wares {
            view.fixture(
                cmd,
                slot,
                if shop.retail_island.contains(&slot) {
                    &self.island
                } else {
                    &self.wall
                },
            );
        }
        for pair in &shop.entrance_tables {
            let axis = ground(pair[1].point) - ground(pair[0].point);
            let direction = Quat::from_rotation_y(-axis.z.atan2(axis.x));
            for (slot, model) in pair.iter().zip(&self.tables) {
                let half = view.socket(cmd, slot.point, direction);
                mount(cmd, half, model, Transform::IDENTITY);
            }
        }
    }

    pub(super) fn stock(
        &self,
        cmd: &mut Commands,
        bin: &StockContainer,
        plan: &Plan,
        parent: Entity,
        assets: &ViewAssets,
        meshes: &mut Assets<Mesh>,
    ) {
        let units = plan.current(&bin.stacks);
        let bay = bin
            .at
            .point
            .x
            .wrapping_mul(23)
            .wrapping_add(bin.at.point.y.wrapping_mul(17)) as u32;
        let mut other = Batch::default();
        for (i, unit) in units.iter().copied().enumerate() {
            let Some(item) = unit else { continue };
            let seed = bay.wrapping_add(i as u32 * 7);
            let (anchor, boxed, stack_base) = plan.placement(i, item, seed, &units);
            let loc = Transform::from_translation(anchor);
            let finish = (seed % 3) as usize;
            let twist = ((seed % 5) as f32 - 2.) * 0.07;
            let shape = match item {
                ItemKind::StonewareMug => 0,
                ItemKind::GlazedBowl => 1,
                ItemKind::EarthenwareJug => 2,
                ItemKind::CeramicPlate => 3,
                ItemKind::ReferenceBook => {
                    mount(
                        cmd,
                        parent,
                        &self.books[finish],
                        loc.with_rotation(Quat::from_rotation_y(twist)),
                    );
                    continue;
                }
                _ => {
                    inhabited::stock::item(&mut other, item, anchor, 0.21, i);
                    continue;
                }
            };
            let supported_stack = units
                .iter()
                .enumerate()
                .any(|(other, _)| plan.stack_base(other, &units) == Some(i));
            let model = &self.vessels[shape][finish];
            let transform = if shape == 3 && stack_base.is_none() && !supported_stack {
                mount(cmd, parent, &self.easel, loc);
                let tilt = -1.14_f32;
                let scale = 1.13;
                Transform::from_translation(
                    anchor + Vec3::new(0., 0.128 * scale * tilt.sin().abs() + 0.015, 0.006),
                )
                .with_rotation(Quat::from_rotation_x(tilt))
                .with_scale(Vec3::splat(scale))
            } else if boxed {
                mount(cmd, parent, &self.carton, loc);
                Transform::from_translation(anchor + Vec3::Y * 0.024)
                    .with_rotation(Quat::from_rotation_y(twist))
            } else {
                loc.with_rotation(Quat::from_rotation_y(twist))
                    .with_scale(Vec3::splat(if shape == 2 { 1.12 } else { 1.16 }))
            };
            mount(cmd, parent, model, transform);
        }
        other.spawn(cmd, meshes, assets, parent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn borrowing_one_book_leaves_the_other_stock_in_its_original_sockets() {
        use ItemKind::{EarthenwareJug, ReferenceBook};
        let stack = |item, quantity| ItemStack { item, quantity };
        let baseline = vec![stack(ReferenceBook, 3), stack(EarthenwareJug, 5)];
        let plan = Plan::from_stacks(Support::Wall, baseline.clone());
        let full = plan.current(&baseline);
        let borrowed = plan.current(&[stack(ReferenceBook, 2), stack(EarthenwareJug, 5)]);
        let changes: Vec<_> = full
            .iter()
            .zip(&borrowed)
            .filter(|(old, new)| old != new)
            .collect();
        assert_eq!(changes, vec![(&Some(ReferenceBook), &None)]);
        assert!(plan.current(&[]).iter().all(Option::is_none));
        assert_eq!(full, plan.current(&baseline));
    }
}
