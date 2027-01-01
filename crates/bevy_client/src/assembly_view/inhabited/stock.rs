use super::*;
use crate::assembly_view::Surface as PbrSurface;
use sandbox_world::stock::{ItemKind, ItemStack, StockContainer};

#[path = "stock/clinical_rack.rs"]
mod clinical_rack;
pub(in crate::assembly_view) use clinical_rack::{ReserveFloor, ReserveRack};

const WOOD: [u8; 3] = [142, 99, 58];
const EDGE: [u8; 3] = [200, 163, 111];
const STEEL: [u8; 3] = [66, 78, 77];
const PAPER: [u8; 3] = [239, 219, 171];
#[path = "stock/shelf_layout.rs"]
mod shelf_layout;
pub(in crate::assembly_view) use shelf_layout::SHELF_DECKS;
pub(super) use shelf_layout::current_grip;
use shelf_layout::{RetailFacings, Tray, ordinary_shelf, stock_pocket};

/// The same support selection supplies both the permanent furniture and the
/// positions of removable goods. A kit model owns its declared bounding box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Surface {
    Shelf,
    Top,
    Appliance,
    Model,
}

/// A domestic storage shelf beside a bed carries personal items on its top.
pub(in crate::assembly_view) fn room_fixture_role(
    room: RoomKind,
    slot: PropRole,
    kit: &Kit,
) -> Role {
    let preferred = match (room, slot) {
        (
            RoomKind::Reading | RoomKind::Meeting | RoomKind::Staff | RoomKind::Kitchen,
            PropRole::Chair,
        ) => Role::DiningChair,
        (RoomKind::Living, PropRole::Chair) => Role::Armchair,
        (RoomKind::Rest, PropRole::Shelf | PropRole::Table)
        | (RoomKind::Living, PropRole::Table) => Role::EndTable,
        _ => return fixture_role(slot),
    };
    if kit.style(preferred).model.is_some() {
        preferred
    } else {
        fixture_role(slot)
    }
}

impl Surface {
    fn for_slot(room: RoomKind, role: PropRole, kit: &Kit) -> Option<Self> {
        worldgen::furnishing::stock_surface(room, role)?;
        Some(
            if kit
                .style(room_fixture_role(room, role, kit))
                .model
                .is_some()
            {
                Self::Model
            } else if matches!(
                (room, role),
                (RoomKind::Bath | RoomKind::Kitchen, PropRole::Counter)
            ) {
                Self::Appliance
            } else if role == PropRole::Shelf {
                Self::Shelf
            } else {
                Self::Top
            },
        )
    }
}

#[derive(Clone, Copy)]
pub(in crate::assembly_view) struct Furnishings<'a> {
    pub(in crate::assembly_view) kit: &'a Kit,
    pub(in crate::assembly_view) live: bool,
    pub(in crate::assembly_view) venue: Option<crate::assembly_view::public_venue::Venue>,
    pub(in crate::assembly_view) school: Option<worldgen::design::DesignSchool>,
    pub(in crate::assembly_view) clinical: Option<ReserveFloor<'a>>,
    pub(in crate::assembly_view) dressing: Option<super::super::dressing::Binding<'a>>,
    pub(in crate::assembly_view) workshop: bool,
}

impl Furnishings<'_> {
    pub(in crate::assembly_view) fn at_floor(mut self, level: i8, lod: Lod) -> Self {
        self.venue = self.venue.map(|venue| venue.at_floor(level));
        if let Some(binding) = &mut self.dressing {
            binding.level = level;
        }
        if let Some(floor) = &mut self.clinical {
            floor.level = level;
            floor.lod = lod;
        }
        self
    }
    pub(in crate::assembly_view) fn place(
        self,
        batch: &mut Batch,
        models: &mut Vec<ModelPlacement>,
        room: Option<FloorCellKind>,
        slot: &worldgen::PropSlot,
        origin: Vec3,
    ) -> bool {
        let Some(FloorCellKind::Room(room)) = room else {
            return false;
        };
        if !self.live {
            return false;
        }
        // The signed installation owns its entire footprint. The original
        // prop role can describe any supporting surface, in any room.
        if self.dressing.is_some_and(|fit| {
            fit.installed_service(slot.point)
                || fit.activity_slot(slot.point)
                || fit.guest_slot(slot)
                || fit.domestic_slot(slot)
                || fit.nursing_slot(slot.point)
                || fit.exam_slot(slot)
                || fit.waiting_slot(slot)
                || fit.bank_slot(slot)
                || fit
                    .pottery
                    .is_some_and(|p| pottery::replaces(p, fit.level, slot))
        }) {
            return true;
        }
        if room == RoomKind::Living && self.dressing.is_some_and(|fit| fit.lounge_slot(slot)) {
            return true;
        }
        if slot.role == PropRole::Shelf && self.dressing.is_some_and(|f| f.bookcase(slot.point)) {
            return true;
        }
        if let Some(floor) = self.clinical
            && let Some(rack) = ReserveRack::at(
                floor.source,
                StoreyPosition {
                    point: slot.point,
                    level: floor.level,
                },
                slot.role,
            )
        {
            rack.draw(batch, self.kit, slot.facing, origin, floor.lod);
            return true;
        }
        if super::super::public_venue::fixture(self.venue, batch, room, slot, origin) {
            return true;
        }
        if crate::assembly_view::clinical::fixture(batch, self.kit, room, slot, origin) {
            return true;
        }
        let surface = Surface::for_slot(room, slot.role, self.kit);
        let role = room_fixture_role(room, slot.role, self.kit);
        let placement = ModelPlacement {
            role,
            origin,
            rotation: Quat::from_rotation_y(-FRAC_PI_2 * f32::from(slot.facing)),
            scale: 1.,
        };
        let style = self.kit.style(role);
        if matches!(role, Role::DiningChair | Role::Armchair | Role::EndTable) {
            models.push(placement);
            return true;
        }
        if let Some(school) = self.school
            && style.model.is_none()
            && surface != Some(Surface::Appliance)
            && crate::assembly_view::design::furniture(batch, placement, style, school)
        {
            return true;
        }
        let Some(surface) = surface else {
            return false;
        };
        match surface {
            Surface::Model => models.push(placement),
            Surface::Shelf | Surface::Top => carrier(batch, placement, room, self.kit.style(role)),
            Surface::Appliance => return false,
        }
        true
    }
}

/// Stock fixtures are part of the solid building mesh; their slatted decks stay
/// in place when the last loose item is taken. Deck heights match display_with_tray().
fn carrier(mesh: &mut Batch, at: ModelPlacement, room: RoomKind, style: &Style) {
    let size = Vec3::from_array(style.size) * at.scale;
    let mut block = |x, y, z, w, h, d, tint| {
        mesh.surface_oriented_box(
            at.origin + at.rotation * (Vec3::new(x, y, z) * size),
            Vec3::new(w, h, d) * size,
            at.rotation,
            tint,
            PbrSurface::Concrete,
        );
    };
    let industrial = matches!(
        room,
        RoomKind::Workshop | RoomKind::Service | RoomKind::Storage
    );
    let timber = if industrial {
        mix_color(style.color, [0.27, 0.32, 0.31], 0.62)
    } else {
        mix_color(style.color, [0.49, 0.32, 0.19], 0.62)
    };
    let boards = mix_color(style.accent, [0.77, 0.58, 0.36], 0.65);
    let steel = ink(STEEL);
    if at.role == Role::Counter {
        block(0., 0.45, 0., 0.92, 0.9, 0.82, timber);
        for x in [-0.29, 0.0, 0.29] {
            block(x, 0.45, -0.42, 0.255, 0.68, 0.024, boards);
            block(x, 0.72, -0.445, 0.084, 0.035, 0.035, steel);
        }
        block(0., 0.945, 0., 1., 0.11, 0.94, boards);
    } else {
        let shelf = at.role == Role::Shelf;
        let top = if shelf { 0.86 } else { 1.0 };
        for x in [-0.45, 0.45] {
            for z in [-0.40, 0.4] {
                block(
                    x,
                    top * 0.5,
                    z,
                    0.055,
                    top,
                    0.08,
                    if room == RoomKind::Storage {
                        steel
                    } else {
                        timber
                    },
                );
            }
            if shelf {
                block(x, 0.62, 0.0, 0.055, 0.066, 0.85, timber);
            }
        }
        let decks: &[f32] = if shelf { &SHELF_DECKS } else { &[1.0] };
        for &y in decks {
            for i in 0..4 {
                block(
                    0.,
                    y - 0.033,
                    -0.355 + 0.237 * i as f32,
                    0.98,
                    0.066,
                    0.225,
                    boards,
                );
            }
            block(0., y - 0.085, -0.415, 0.95, 0.08, 0.07, timber);
        }
        if shelf {
            block(0., 0.67, 0.38, 0.9, 0.045, 0.07, steel);
            block(0., 0.12, 0.38, 0.9, 0.065, 0.07, steel);
        } else {
            for x in [-0.45, 0.45] {
                block(x, 0.24, 0., 0.065, 0.085, 0.84, timber);
            }
            block(0., 0.25, 0., 0.95, 0.09, 0.069, boards);
            for z in [-0.40, 0.40] {
                block(0., 0.84, z, 0.92, 0.095, 0.077, timber);
            }
        }
    }
}

impl Tray {
    fn draw(self, mesh: &mut Batch, label: bool) {
        let p = self.top;
        let (w, d) = (self.width, self.depth);
        mesh.surface_box(
            p - Vec3::Y * 0.014,
            Vec3::new(w, 0.028, d),
            ink(WOOD),
            PbrSurface::Oak,
        );
        for sign in [-1., 1.] {
            mesh.surface_box(
                p + Vec3::new(sign * (w - 0.017) * 0.5, 0.02, 0.),
                Vec3::new(0.017, 0.06, d),
                ink(EDGE),
                PbrSurface::Concrete,
            );
            mesh.surface_box(
                p + Vec3::new(0., 0.01, sign * (d - 0.017) * 0.5),
                Vec3::new(w, 0.045, 0.017),
                ink(EDGE),
                PbrSurface::Concrete,
            );
        }
        if label {
            let card = p + Vec3::new(-w * 0.28, -0.014, -d * 0.5 - 0.008);
            mesh.surface_box(
                card,
                Vec3::new(0.105, 0.056, 0.011),
                ink(PAPER),
                PbrSurface::Concrete,
            );
            mesh.surface_box(
                card + Vec3::new(-0.012, 0., -0.007),
                Vec3::new(0.040, 0.007, 0.004),
                ink(STEEL),
                PbrSurface::Sheet,
            );
        }
    }
}

/// The fitted area is either a removable-goods tray or the modeled furniture surface itself.
#[derive(Clone, Copy)]
pub(in crate::assembly_view) enum FittedTop {
    Tray((Vec3, Vec2)),
    Furniture((Vec3, Vec2)),
    Bank((Vec3, Vec2)),
    MedicalShelves,
    Records,
    HomeBookcase,
    KitchenPantry,
    Cabinet(worldgen::furnishing::kitchen::KitchenCounter),
    Occupied,
    BedroomStorage { hanging: bool },
    LinenBridge,
    ProduceCrates,
    ShopDisplay(worldgen::regional::ShopDisplayKind),
    IndustrialRack(worldgen::regional::IndustrialRackKind),
    RecreationCart,
    RetailReserve(worldgen::regional::RetailReserveKind),
    RetailSalesShelf,
    Pottery(pottery::GoodsSurface),
}

pub(in crate::assembly_view) const PRODUCE_RESERVE_UPPER_DECK: f32 =
    0.770 + super::super::retail_reserve::PLINTH;

fn retail_reserve_trays(kind: worldgen::regional::RetailReserveKind) -> &'static [Tray] {
    use super::super::retail_reserve::PLINTH;
    use worldgen::regional::RetailReserveKind;
    const PRODUCE: [Tray; 2] = [
        Tray::deck(0.235 + PLINTH, 0., 0.74, 0.42),
        Tray::deck(PRODUCE_RESERVE_UPPER_DECK, 0., 0.74, 0.42),
    ];
    const TALL: [Tray; 3] = [
        Tray::deck(0.250 + PLINTH, 0., 0.74, 0.42),
        Tray::deck(0.780 + PLINTH, 0., 0.74, 0.42),
        Tray::deck(1.310 + PLINTH, 0., 0.74, 0.42),
    ];
    match kind {
        RetailReserveKind::Produce => &PRODUCE,
        RetailReserveKind::Dry | RetailReserveKind::Hardware => &TALL,
    }
}

fn shop_display_trays(kind: worldgen::regional::ShopDisplayKind) -> &'static [Tray] {
    use worldgen::regional::ShopDisplayKind;
    const ISLAND: [Tray; 2] = [
        Tray::deck(0.552, -0.170, 0.76, 0.25),
        Tray::deck(0.552, 0.170, 0.76, 0.25),
    ];
    const PIER: [Tray; 3] = [
        Tray::deck(0.310, -0.055, 0.70, 0.245),
        Tray::deck(0.610, -0.055, 0.70, 0.245),
        Tray::deck(0.910, -0.055, 0.70, 0.245),
    ];
    const BENCH: [Tray; 2] = [
        Tray::deck(0.331, -0.044, 0.70, 0.245),
        Tray::deck(0.766, 0., 0.73, 0.35),
    ];
    const MARKET: [Tray; 1] = [Tray::deck(0.737, -0.050, 0.684, 0.470)];
    const WRITING: [Tray; 1] = [Tray::deck(0.824, -0.065, 0.676, 0.430)];
    match kind {
        ShopDisplayKind::MarketStall => &MARKET,
        ShopDisplayKind::WritingCabinet => &WRITING,
        ShopDisplayKind::ProduceIsland => &ISLAND,
        ShopDisplayKind::RepairPier => &PIER,
        ShopDisplayKind::RepairDisplay => &BENCH,
    }
}

fn bedroom_storage_trays(hanging: bool) -> [Tray; 2] {
    let (center, width) = if hanging {
        (-0.218, 0.350)
    } else {
        (0., 0.730)
    };
    [0.830, 1.345].map(|height| {
        let mut deck = Tray::deck(height, -0.025, width, 0.420);
        deck.top.x = center;
        deck
    })
}

/// Pack arbitrary player inventory into the measured clear volumes.
struct DisplayCase {
    decks: [crate::assembly_view::fittings::models::Tray; 2],
    layout: [Tray; 2],
}

impl DisplayCase {
    fn linen_bridge() -> Self {
        let decks = crate::assembly_view::fittings::trundle::bridge_decks();
        let layout = decks
            .each_ref()
            .map(|t| Tray::deck(t.y, t.front - t.depth * 0.5, t.width, t.depth));
        Self { decks, layout }
    }

    /// Project the same mesh for an item and for the hand that takes it.
    /// Scaling around its measured base also handles asymmetric objects.
    fn place(&self, mesh: &mut Batch, kind: ItemKind, slot: usize, units: usize) -> Vec3 {
        let first = mesh.positions.len();
        item(mesh, kind, Vec3::ZERO, 1., slot);
        let points = &mut mesh.positions[first..];
        let (lo, hi) = item_bounds(points);
        let size = hi - lo;
        let row = &self.decks[slot % self.decks.len()];
        let (mut base, pitch) = shelf_layout::front_pocket(&self.layout, slot, units);
        // Leave a finger's width above goods on the enclosed decks.
        // The object in hand is built from this same fit.
        let scale = row
            .unit_scale(size, pitch.x, pitch.y)
            .min((row.room - 0.024).max(0.) / size.y)
            .min(0.35);
        // Face goods toward the standing aisle while keeping the full
        // depth of the unit inside its own pocket.
        base.z += size.z * scale * 0.5 - pitch.y * 0.46;
        let pivot = lo + size * Vec3::new(0.5, 0., 0.5);
        for p in points {
            *p = (base + (Vec3::from_array(*p) - pivot) * scale).to_array();
        }
        base + Vec3::new(0., size.y, -size.z) * (scale * 0.5)
    }
}

fn item_bounds(points: &[[f32; 3]]) -> (Vec3, Vec3) {
    points
        .iter()
        .map(|&p| Vec3::from_array(p))
        .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p), hi.max(p))
        })
}

/// Closest material to the middle of the unit's front. A box alone
/// can put the hand in the air between two handles. Project onto
/// the actual triangles only on transfer, never for idle stock.
fn closest(mesh: &Batch, goal: Vec3) -> Option<Vec3> {
    let mut nearest = None;
    let mut best = f32::INFINITY;
    let mut consider = |p: Vec3| {
        let error = goal.distance_squared(p);
        if error < best {
            best = error;
            nearest = Some(p);
        }
    };
    for face in mesh.indices.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|i| Vec3::from_array(mesh.positions[face[i] as usize]));
        let normal = (b - a).cross(c - a);
        let edges = [(a, b), (b, c), (c, a)];
        if let Some(n) = normal.try_normalize()
            && edges
                .iter()
                .all(|&(u, v)| (v - u).cross(goal - u).dot(n) >= 0.)
        {
            consider(goal - n * n.dot(goal - a));
        } else {
            for (start, end) in edges {
                let line = end - start;
                let t = line.dot(goal - start) / line.length_squared().max(1e-12);
                consider(start + line * t.clamp(0., 1.));
            }
        }
    }
    nearest
}
// A produce table has a front row for rolls and a back row for loose
// goods. Reflowing both when a roll leaves moves jars through the
// customer's hand. Keep rows independent, even when one is empty.
struct ProduceRows {
    rows: [Tray; 2],
    counts: [usize; 2],
    taken: [usize; 2],
}

impl ProduceRows {
    fn new(kind: worldgen::regional::ShopDisplayKind, contents: &[ItemStack]) -> Option<Self> {
        use worldgen::regional::ShopDisplayKind;
        let decks = shop_display_trays(kind);
        let rows = match kind {
            ShopDisplayKind::MarketStall => {
                let mut half = decks[0];
                half.depth *= 0.5;
                [-1., 1.].map(|side| Tray {
                    top: half.top + Vec3::Z * (side * half.depth * 0.5),
                    ..half
                })
            }
            ShopDisplayKind::ProduceIsland => [decks[0], decks[1]],
            _ => return None,
        };
        let mut counts = [0; 2];
        for stack in contents {
            counts[usize::from(stack.item != ItemKind::Bread)] += usize::from(stack.quantity);
        }
        // Three normal rolls fit abreast. The empty place stays visible
        // after a sale. More stock still gets a pocket for every unit.
        counts[0] = counts[0].max(3);
        Some(Self {
            rows,
            counts,
            taken: [0; 2],
        })
    }

    fn advance(&mut self, item: ItemKind, units: usize) -> (Vec3, Vec2, usize) {
        let row = usize::from(item != ItemKind::Bread);
        debug_assert!(units > 0);
        self.taken[row] += units;
        let slot = self.taken[row] - 1;
        let (p, pitch) = stock_pocket(&self.rows[row..=row], slot, self.counts[row]);
        (p, pitch, slot)
    }
}

fn sales_shelf_trays() -> [Tray; 2] {
    use super::super::retail_sales::{SUPPORT_DEPTH, SUPPORT_HEIGHTS, SUPPORT_WIDTH};
    SUPPORT_HEIGHTS.map(|y| Tray::deck(y, 0., SUPPORT_WIDTH, SUPPORT_DEPTH))
}

impl FittedTop {
    /// Ordinary loose goods share one placement for the still and moving unit.
    /// Racks with clamps, recesses and mounted tools supply their own contacts.
    fn loose_trays(self) -> Option<Vec<Tray>> {
        Some(match self {
            Self::Furniture((top, size)) | Self::Tray((top, size)) => vec![Tray {
                top,
                width: size.x,
                depth: size.y,
            }],
            Self::BedroomStorage { hanging } => bedroom_storage_trays(hanging).to_vec(),
            Self::RetailSalesShelf => sales_shelf_trays().to_vec(),
            Self::ShopDisplay(kind) => shop_display_trays(kind).to_vec(),
            Self::RetailReserve(kind) => retail_reserve_trays(kind).to_vec(),
            Self::KitchenPantry => [0.821, 1.156]
                .map(|h| Tray::deck(h, 0.060, 0.751, 0.323))
                .to_vec(),
            Self::ProduceCrates => [(0.40, -0.17), (0.68, 0.16)]
                .map(|(h, z)| Tray::deck(h, z, 0.78, 0.27))
                .to_vec(),
            _ => return None,
        })
    }
}

/// Compact recipe for one unit. Resolve geometry on transfer and reuse
/// the same shelf recipe when the unit moves with the fingers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::assembly_view) enum Piece {
    Pocket { base: Vec3, size: f32, slot: usize },
    Bridge { slot: usize, units: usize },
    Roll(Transform),
    Jar(Vec3),
}

/// Material contacts in display space, before fitting the cabinet in the room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::assembly_view) struct Grip {
    pub index: Vec3,
    pub thumb: Option<Vec3>,
}

impl Grip {
    fn single(index: Vec3) -> Self {
        Self { index, thumb: None }
    }

    /// Reach over an exposed edge and oppose the thumb on the front.
    /// Keep the lower finger out of the supporting deck. A thick packet
    /// needs only the first few centimetres of its side. Both pads must
    /// land on material, so handles and recesses can decline this grip.
    fn edge(mesh: &Batch, front: Vec3) -> Option<Self> {
        let (lo, hi) = item_bounds(&mesh.positions);
        let size = hi - lo;
        if !(0.010..=0.22).contains(&size.y) || size.x < 0.047 || !(0.018..=0.27).contains(&size.z)
        {
            return None;
        }
        let depth = (size.y * 0.49).clamp(0.012, 0.024).min(size.z * 0.43);
        let index = closest(mesh, Vec3::new(front.x, hi.y, lo.z + depth))?;
        let thumb = closest(
            mesh,
            Vec3::new(index.x, (index.y - 0.043).max(lo.y + 0.004), lo.z),
        )?;
        if size.y > 0.083 || size.x < 1.5 * size.y {
            // A tall container needs a projecting lip. Probe the front
            // just below the cap and require room to hook under it.
            let rim = closest(mesh, Vec3::new(index.x, hi.y - 0.004, lo.z))?;
            if index.y < hi.y - 0.003
                || rim.z > lo.z + 0.005
                || !(0.001..=0.012).contains(&(thumb.z - rim.z))
                || thumb.y > rim.y - 0.016
            {
                return None;
            }
        }
        let gap = index - thumb;
        (gap.x.abs() < 0.005
            && (0.006..=0.047).contains(&gap.y)
            && (0.006..=0.029).contains(&gap.z)
            && index.y >= hi.y - 0.012)
            .then_some(Self {
                index,
                thumb: Some(thumb),
            })
    }
}

impl Piece {
    fn pocket(bin: &StockContainer, kind: ItemKind, base: Vec3, pitch: Vec2, slot: usize) -> Self {
        if bin.room == RoomKind::Retail && kind == ItemKind::Bread {
            Self::Roll(crate::shop_bread::on_tray(base, pitch))
        } else {
            Self::Pocket {
                base,
                size: footprint(kind, pitch, false),
                slot,
            }
        }
    }

    pub(in crate::assembly_view) fn geometry(self, kind: ItemKind) -> Option<(Batch, Vec3)> {
        let mut mesh = Batch::default();
        let goal = match self {
            Self::Bridge { slot, units } => {
                DisplayCase::linen_bridge().place(&mut mesh, kind, slot, units)
            }
            Self::Pocket { base, size, slot } => {
                item(&mut mesh, kind, base, size, slot);
                let (lo, hi) = item_bounds(&mesh.positions);
                Vec3::new((lo.x + hi.x) * 0.5, (lo.y + hi.y) * 0.5, lo.z)
            }
            Self::Roll(_) | Self::Jar(_) => return None,
        };
        Some((mesh, goal))
    }

    pub(in crate::assembly_view) fn model(self) -> Option<Transform> {
        match self {
            Self::Roll(pose) => Some(pose),
            Self::Jar(p) => Some(Transform::from_translation(p)),
            _ => None,
        }
    }
    pub(in crate::assembly_view) fn contact(self, kind: ItemKind) -> Option<Grip> {
        if let Self::Roll(pose) = self {
            return Some(Grip::single(pose.translation));
        }
        if let Self::Jar(p) = self {
            return Some(Grip::single(p + Vec3::Y * 0.105));
        }
        let (mesh, goal) = self.geometry(kind)?;
        Grip::edge(&mesh, goal).or_else(|| closest(&mesh, goal).map(Grip::single))
    }
}

pub(in crate::assembly_view) fn selected(
    top: FittedTop,
    bin: &StockContainer,
    item: ItemKind,
) -> Option<Piece> {
    let contents = &bin.stacks;
    // On produce stands each commodity has its own row and spacing.
    if let FittedTop::ShopDisplay(kind) = top
        && let Some(mut rows) = ProduceRows::new(kind, contents)
    {
        for stack in contents.iter().filter(|s| s.quantity > 0) {
            let (p, pitch, slot) = rows.advance(stack.item, usize::from(stack.quantity));
            if stack.item == item {
                return Some(Piece::pocket(bin, item, p, pitch, slot));
            }
        }
        return None;
    }
    let mut count = 0;
    let mut last = None;
    for stack in contents {
        count += usize::from(stack.quantity);
        if stack.item == item && stack.quantity != 0 {
            last = Some(count - 1);
        }
    }
    let slot = last?;
    if matches!(top, FittedTop::LinenBridge) {
        return Some(Piece::Bridge { slot, units: count });
    }
    let (base, pitch) = stock_pocket(&top.loose_trays()?, slot, count);
    Some(Piece::pocket(bin, item, base, pitch, slot))
}

fn footprint(kind: ItemKind, pitch: Vec2, industrial: bool) -> f32 {
    // Long tools can use their share of the full shelf width. Keep each
    // stock unit inside its own pocket even on crowded or narrow trays.
    let (width, depth, max_scale) = match kind {
        ItemKind::SteelStock => (0.92, 0.21, 0.64),
        ItemKind::SteelBlank | ItemKind::TurnedSleeve | ItemKind::BearingSleeve => {
            (0.57, 0.57, 0.49)
        }
        ItemKind::Pencil | ItemKind::Timber | ItemKind::Toothbrush | ItemKind::Umbrella => {
            (0.99, 0.28, 0.46)
        }
        ItemKind::Board | ItemKind::RoughBoard if industrial => (0.91, 0.32, 0.66),
        ItemKind::Wrench => (0.96, 0.42, 0.42),
        ItemKind::Notebook
        | ItemKind::ReferenceBook
        | ItemKind::Cloth
        | ItemKind::Nails
        | ItemKind::PreparedBreakfast
        | ItemKind::GamingHandheld
        | ItemKind::PastryBox
        | ItemKind::WinterCoat
        | ItemKind::BedLinens
        | ItemKind::CastIronPan => (0.95, 0.72, 0.35),
        _ => (0.97, 0.80, 0.30),
    };
    (pitch.x * 0.95 / width)
        .min(pitch.y * 0.95 / depth)
        .min(max_scale)
}

pub(in crate::assembly_view) fn display_with_tray(
    bin: &StockContainer,
    kit: &Kit,
    appliance_height: Option<f32>,
    crate_stack: bool,
    grocery: bool,
    rack: Option<ReserveRack>,
    fitted_tray: Option<FittedTop>,
) -> (Batch, Batch, Vec3) {
    display_with_contact(
        bin,
        kit,
        appliance_height,
        crate_stack,
        grocery,
        rack,
        fitted_tray,
        None,
    )
    .0
}

/// Return the pre-sale loaf grip alongside the exact shelf mesh that supplied it.
#[allow(clippy::too_many_arguments)]
pub(super) fn display_with_contact(
    bin: &StockContainer,
    kit: &Kit,
    appliance_height: Option<f32>,
    crate_stack: bool,
    grocery: bool,
    rack: Option<ReserveRack>,
    fitted_tray: Option<FittedTop>,
    mut instances: Option<&mut Vec<Transform>>,
) -> ((Batch, Batch, Vec3), Option<Transform>) {
    if matches!(fitted_tray, Some(FittedTop::Occupied)) {
        return Default::default();
    }
    let fitted_tray = if let Some(FittedTop::Cabinet(bank)) = fitted_tray {
        let Some(surface) =
            crate::assembly_view::fittings::counter::Cabinet::new(bank).stock(bin.facing)
        else {
            return Default::default();
        };
        Some(FittedTop::Furniture(surface))
    } else {
        fitted_tray
    };
    if matches!(fitted_tray, Some(FittedTop::HomeBookcase)) {
        return (home_bookcase(bin), None);
    }
    if matches!(fitted_tray, Some(FittedTop::Records)) {
        return (bank_records(bin), None);
    }
    let rack = if matches!(fitted_tray, Some(FittedTop::MedicalShelves)) {
        Some(ReserveRack::Medical)
    } else {
        rack
    };
    let role = room_fixture_role(bin.room, bin.role, kit);
    let style = kit.style(role);
    let [w, h, d] = style.size;
    let surface = if fitted_tray.is_some() {
        Surface::Top
    } else {
        Surface::for_slot(bin.room, bin.role, kit).expect("stock requires a usable surface")
    };
    let mut mesh = Batch::default();
    let tray = |y, z, width, depth| Tray {
        top: Vec3::new(0., y, z),
        width,
        depth,
    };
    let mut fabric = Batch::default();
    let mut trays = Vec::new();
    let cabinet =
        matches!(fitted_tray, Some(FittedTop::LinenBridge)).then(DisplayCase::linen_bridge);
    if let Some(rows) = fitted_tray.and_then(FittedTop::loose_trays) {
        trays = rows;
    } else if let Some(FittedTop::Bank((top, size))) = fitted_tray {
        trays.push(Tray {
            top,
            width: size.x,
            depth: size.y,
        });
    } else if let Some(case) = &cabinet {
        trays.extend(case.layout);
    } else if matches!(fitted_tray, Some(FittedTop::RecreationCart)) {
        trays.extend([tray(0.324, 0.0, 0.72, 0.52), tray(0.714, 0.0, 0.72, 0.52)]);
    } else if let Some(FittedTop::IndustrialRack(kind)) = fitted_tray {
        for &height in kind.deck_heights_mm() {
            trays.push(tray(
                f32::from(height) * 0.001 + super::super::industrial_racks::PLINTH,
                0.,
                0.74,
                0.42,
            ));
        }
    } else if let Some(rack) = rack {
        for elevation in rack.decks() {
            trays.push(tray(
                elevation,
                0.,
                clinical_rack::WIDTH - 0.11,
                clinical_rack::DEPTH - 0.08,
            ));
        }
    } else if crate_stack {
        let [cw, ch, cd] = kit.style(Role::MarketCrates).size;
        trays.push(tray(ch + 0.027, 0., cw * 0.94, cd * 0.94));
    } else if matches!(surface, Surface::Shelf | Surface::Top) {
        if role == Role::Shelf {
            trays.extend(ordinary_shelf([w, h, d]));
        } else if grocery && role == Role::Counter && bin.room == RoomKind::Retail {
            let mut right = tray(h + 0.028, 0., w * 0.52, d * 0.86);
            right.top.x = w * 0.20;
            trays.push(right);
            checkout_scale(&mut mesh, Vec3::new(-w * 0.26, h, 0.));
        } else {
            trays.push(tray(h + 0.028, 0., w * 0.93, d * 0.88));
        }
    } else if surface == Surface::Model {
        trays.push(tray(h + 0.028, 0., w * 0.90, d * 0.86));
    } else {
        // Appliance slots can hold either a metre-high stove or a tall icebox.
        // A freestanding back rack clears the cooker, basin and existing handles.
        let (y, z, width, depth) =
            appliance_height.map_or((1.22, 0.32, 0.82, 0.26), |h| (h + 0.028, 0., 0.76, 0.44));
        for x in [-1., 1.] {
            for side in [-1., 1.] {
                mesh.surface_box(
                    Vec3::new(
                        x * (width * 0.5 - 0.018),
                        y * 0.5,
                        z + side * (depth * 0.5 - 0.018),
                    ),
                    Vec3::new(0.031, y - 0.022, 0.031),
                    ink(STEEL),
                    PbrSurface::Sheet,
                );
            }
        }
        trays.push(tray(y, z, width, depth));
    }
    if rack.is_none()
        && !matches!(
            fitted_tray,
            Some(
                FittedTop::Furniture(_)
                    | FittedTop::Bank(_)
                    | FittedTop::KitchenPantry
                    | FittedTop::BedroomStorage { .. }
                    | FittedTop::LinenBridge
                    | FittedTop::ProduceCrates
                    | FittedTop::ShopDisplay(_)
                    | FittedTop::IndustrialRack(_)
                    | FittedTop::RecreationCart
                    | FittedTop::RetailReserve(_)
                    | FittedTop::RetailSalesShelf
            )
        )
    {
        for &frame in &trays {
            frame.draw(
                &mut mesh,
                matches!(bin.room, RoomKind::Retail | RoomKind::Storage),
            );
        }
    }
    let count: usize = bin.stacks.iter().map(|s| usize::from(s.quantity)).sum();
    let mut ordinal = 0;
    let mut contact = None;
    let mut produce = match fitted_tray {
        Some(FittedTop::ShopDisplay(kind)) => ProduceRows::new(kind, &bin.stacks),
        _ => None,
    };
    // Keep specialized displays and their existing grip solvers paired.
    let mut retail = (bin.room == RoomKind::Retail
        && role == Role::Shelf
        && surface == Surface::Shelf
        && fitted_tray.is_none()
        && !crate_stack
        && rack.is_none())
    .then(|| RetailFacings::new(&trays, count, bin.display_capacity));
    let steel_cradle = matches!(
        fitted_tray,
        Some(FittedTop::IndustrialRack(
            worldgen::regional::IndustrialRackKind::SteelCradle
        ))
    );
    for stack in &bin.stacks {
        for _ in 0..stack.quantity {
            if let Some(case) = &cabinet {
                let target = if stack.item == ItemKind::Cloth {
                    &mut fabric
                } else {
                    &mut mesh
                };
                case.place(target, stack.item, ordinal, count);
                ordinal += 1;
                continue;
            }
            if matches!(fitted_tray, Some(FittedTop::RecreationCart))
                && stack.item == ItemKind::Basketball
            {
                let deck = trays[ordinal / 4];
                let x = if ordinal.is_multiple_of(2) {
                    -0.172
                } else {
                    0.172
                };
                let z = if ordinal % 4 < 2 { -0.129 } else { 0.129 };
                item(
                    &mut mesh,
                    stack.item,
                    deck.top + Vec3::new(x, 0.0, z),
                    1.0,
                    ordinal,
                );
                ordinal += 1;
                continue;
            }
            if steel_cradle && stack.item == ItemKind::SteelStock {
                // Four removable rounds lie full-width on each marked deck.
                let deck = trays[ordinal / 4];
                let at = deck.top + Vec3::new(0., 0., (ordinal % 4) as f32 * 0.098 - 0.147);
                let start = mesh.positions.len();
                super::metalworking::stock_shape(&mut mesh, ItemKind::SteelStock);
                for point in &mut mesh.positions[start..] {
                    *point =
                        (at + Vec3::from_array(*point) * Vec3::new(0.77, 0.40, 0.41)).to_array();
                }
                ordinal += 1;
                continue;
            }
            let (p, pitch, slot) = if let Some(rows) = produce.as_mut() {
                rows.advance(stack.item, 1)
            } else {
                let (slot, slots) = if let Some(layout) = retail.as_mut() {
                    layout.next(stack.item == ItemKind::Bread)
                } else {
                    (ordinal, count)
                };
                let (p, pitch) = stock_pocket(&trays, slot, slots);
                (p, pitch, slot)
            };
            let footprint = footprint(
                stack.item,
                pitch,
                matches!(fitted_tray, Some(FittedTop::IndustrialRack(_))),
            );
            if bin.room == RoomKind::Retail && stack.item == ItemKind::Bread {
                // All decks, including the fitted sales shelf, report their
                // actual final unit. The old batching path remains for previews.
                if let Some(rolls) = instances.as_deref_mut() {
                    let pose = crate::shop_bread::on_tray(p, pitch);
                    rolls.push(pose);
                    contact = Some(pose);
                    ordinal += 1;
                    continue;
                }
                contact = Some(Transform::from_translation(shelf_layout::bread_grip(
                    p, footprint,
                )));
            }
            if let Some(rack) = rack
                && stack.item == ItemKind::Cloth
            {
                rack.folded_linen(&mut fabric, p, footprint, ordinal);
            } else if matches!(fitted_tray, Some(FittedTop::Bank(_))) {
                bank_item(&mut mesh, stack.item, p, footprint, ordinal);
            } else if matches!(fitted_tray, Some(FittedTop::IndustrialRack(_)))
                && matches!(stack.item, ItemKind::Board | ItemKind::RoughBoard)
            {
                let (wood, grain) = if stack.item == ItemKind::Board {
                    ([201, 159, 112], [170, 122, 76])
                } else {
                    ([137, 91, 59], [111, 65, 45])
                };
                mesh.surface_box(
                    p + Vec3::Y * (0.041 * footprint),
                    Vec3::new(0.91, 0.082, 0.32) * footprint,
                    ink(wood),
                    PbrSurface::Oak,
                );
                mesh.surface_box(
                    p + Vec3::new(0.018, 0.083, -0.058) * footprint,
                    Vec3::new(0.79, 0.004, 0.018) * footprint,
                    ink(grain),
                    PbrSurface::Concrete,
                );
            } else {
                item(
                    if stack.item == ItemKind::Cloth {
                        &mut fabric
                    } else {
                        &mut mesh
                    },
                    stack.item,
                    p,
                    footprint,
                    slot,
                );
            }
            ordinal += 1;
        }
    }
    let upper = trays.last().expect("every stock container has a tray");
    (
        (mesh, fabric, upper.top + Vec3::Z * (upper.depth * 0.5)),
        contact,
    )
}

/// Each real volume owns a stable place on one of the four shelves of the music case.
fn home_bookcase(bin: &StockContainer) -> (Batch, Batch, Vec3) {
    let mut mesh = Batch::default();
    let mut places = (0..9)
        .flat_map(|column| {
            // The two fixed score pockets occupy opposing ends of the first and third tiers.
            [(0.491, 0), (0.868, -1), (0.126, 1), (1.237, 0)]
                .into_iter()
                .filter_map(move |(height, pocket)| {
                    if pocket != 0 && column >= 5 {
                        return None;
                    }
                    let x = -0.331 + column as f32 * 0.078;
                    Some(Vec3::new(if pocket == -1 { -x } else { x }, height, 0.112))
                })
        })
        .enumerate();
    'stacks: for stack in &bin.stacks {
        for _ in 0..stack.quantity {
            let Some((n, center)) = places.next() else {
                break 'stacks;
            };
            if matches!(
                stack.item,
                ItemKind::ReferenceBook | ItemKind::Paperback | ItemKind::Notebook
            ) {
                let (w, h, d) = if stack.item == ItemKind::ReferenceBook {
                    (0.069, 0.274, 0.200)
                } else {
                    (0.051, 0.213, 0.154)
                };
                let cloth = [
                    [100, 55, 39],
                    [61, 87, 86],
                    [161, 116, 62],
                    [83, 79, 104],
                    [124, 123, 79],
                ];
                mesh.surface_box(
                    center + Vec3::Y * (h / 2.),
                    Vec3::new(w, h, d),
                    ink(cloth[n % cloth.len()]),
                    PbrSurface::Concrete,
                );
                mesh.surface_box(
                    center + Vec3::new(0., h - 0.005, 0.004),
                    Vec3::new(w - 0.011, 0.012, d - 0.018),
                    ink(PAPER),
                    PbrSurface::Concrete,
                );
                let front = -d * 0.5 - 0.002;
                mesh.surface_box(
                    center + Vec3::new(0., h * 0.57, front),
                    Vec3::new(w * 0.74, 0.034, 0.005),
                    ink([211, 198, 164]),
                    PbrSurface::Concrete,
                );
                for y in [0.027, h - 0.038] {
                    mesh.surface_box(
                        center + Vec3::new(0., y, front),
                        Vec3::new(w * 0.83, 0.006, 0.004),
                        ink([177, 145, 83]),
                        PbrSurface::Concrete,
                    );
                }
            } else {
                bank_item(&mut mesh, stack.item, center, 0.08, n);
            }
        }
    }
    (mesh, Batch::default(), Vec3::new(0., 0.868, -0.012))
}

fn bank_records(bin: &StockContainer) -> (Batch, Batch, Vec3) {
    let mut mesh = Batch::default();
    let shelves = [0.712, 1.152, 0.272];
    let mut n = 0;
    for stack in &bin.stacks {
        for _ in 0..stack.quantity {
            let row = n % 3;
            let col = n / 3;
            if col == 8 {
                break;
            }
            let p = Vec3::new(-0.323 + col as f32 * 0.091, shelves[row], -0.027);
            if matches!(stack.item, ItemKind::Notebook | ItemKind::ReferenceBook) {
                // A bound ledger stands on the actual shelf. Foil rules and a card index
                // keep the spines readable from the clerk's aisle at normal zoom.
                let swatch = [[94, 60, 57], [58, 76, 81], [94, 90, 65], [77, 88, 72]][n % 4];
                let h = 0.266 + (n % 3) as f32 * 0.014;
                mesh.surface_box(
                    p + Vec3::Y * (h / 2.),
                    Vec3::new(0.068, h, 0.221),
                    ink(swatch),
                    PbrSurface::Concrete,
                );
                mesh.surface_box(
                    p + Vec3::new(0., h - 0.008, 0.007),
                    Vec3::new(0.053, 0.014, 0.186),
                    ink(PAPER),
                    PbrSurface::Concrete,
                );
                mesh.surface_box(
                    p + Vec3::new(0., h * 0.64, -0.113),
                    Vec3::new(0.049, 0.048, 0.004),
                    ink([219, 207, 170]),
                    PbrSurface::Concrete,
                );
                for y in [0.042, h - 0.051] {
                    mesh.surface_box(
                        p + Vec3::new(0., y, -0.113),
                        Vec3::new(0.061, 0.006, 0.003),
                        ink([175, 150, 100]),
                        PbrSurface::Concrete,
                    );
                }
            } else {
                bank_item(&mut mesh, stack.item, p, 0.085, n);
            }
            n += 1;
        }
    }
    (mesh, Batch::default(), Vec3::new(0., 1.152, -0.205))
}

fn checkout_scale(mesh: &mut Batch, origin: Vec3) {
    profile(
        mesh,
        origin,
        &[
            [0., 0.12, 0.095],
            [0.045, 0.125, 0.10],
            [0.185, 0.089, 0.073],
            [0.22, 0.065, 0.044],
        ],
        ink([72, 115, 99]),
    );
    profile(
        mesh,
        origin,
        &[
            [0.22, 0.06, 0.04],
            [0.258, 0.15, 0.103],
            [0.27, 0.15, 0.103],
        ],
        ink([164, 171, 157]),
    );
    let dial = origin + Vec3::new(0., 0.132, -0.08);
    let ring = std::array::from_fn::<_, 8, _>(|i| {
        let angle = i as f32 * std::f32::consts::FRAC_PI_4;
        dial + Vec3::new(angle.sin() * 0.070, angle.cos() * 0.068, -0.019)
    });
    for i in [1, 3, 5] {
        mesh.face([ring[0], ring[i], ring[i + 1], ring[i + 2]], ink(PAPER));
    }
    mesh.surface_oriented_box(
        dial + Vec3::new(0.013, 0.018, -0.021),
        Vec3::new(0.008, 0.059, 0.005),
        Quat::from_rotation_z(-0.5),
        ink([158, 63, 45]),
        PbrSurface::Concrete,
    );
    for x in [-0.041, 0., 0.041] {
        mesh.surface_box(
            dial + Vec3::new(x, if x == 0. { 0.052 } else { 0.038 }, -0.021),
            Vec3::new(0.006, 0.009, 0.003),
            ink(STEEL),
            PbrSurface::Sheet,
        );
    }
}

/// A two-sided paper showcard clipped to the rear rail of the main grocery
/// display. The small pitch leaves the illustrated face legible from above.
pub(super) fn showcard(mesh: &mut Batch, base: Vec3) -> [Transform; 2] {
    for x in [-0.16, 0.16] {
        mesh.surface_box(
            base + Vec3::new(x, 0.016, 0.045),
            Vec3::new(0.03, 0.028, 0.12),
            ink(STEEL),
            PbrSurface::Sheet,
        );
        mesh.surface_box(
            base + Vec3::new(x, -0.032, 0.097),
            Vec3::new(0.03, 0.092, 0.027),
            ink(STEEL),
            PbrSurface::Sheet,
        );
    }
    let center = base + Vec3::new(0., -0.095, 0.095);
    let lean = 0.20_f32;
    std::array::from_fn(|i| {
        let sign = if i == 0 { -1.0 } else { 1.0 };
        let turn = Quat::from_rotation_y(if i == 0 { std::f32::consts::PI } else { 0.0 })
            * Quat::from_rotation_x(-lean);
        let face = center + Vec3::Z * (sign * 0.036);
        mesh.surface_oriented_box(
            face,
            Vec3::new(0.502, 0.341, 0.014),
            turn,
            ink(WOOD),
            PbrSurface::Oak,
        );
        Transform::from_translation(face + turn * Vec3::Z * 0.014).with_rotation(turn)
    })
}

pub(super) fn bank_item(mesh: &mut Batch, kind: ItemKind, p: Vec3, s: f32, ordinal: usize) {
    let block = |m: &mut Batch, xyz: Vec3, size: Vec3, tone| {
        m.surface_box(p + xyz * s, size * s, ink(tone), PbrSurface::Concrete)
    };
    match kind {
        ItemKind::DepositSlip => {
            block(
                mesh,
                Vec3::Y * 0.012,
                Vec3::new(0.78, 0.023, 0.43),
                [231, 220, 192],
            );
            block(
                mesh,
                Vec3::new(0., 0.026, -0.12),
                Vec3::new(0.67, 0.004, 0.057),
                [105, 134, 138],
            );
            for (z, width) in [(-0.040, 0.35), (0.048, 0.41), (0.116, 0.27)] {
                block(
                    mesh,
                    Vec3::new(-0.084, 0.026, z),
                    Vec3::new(width, 0.004, 0.012),
                    [121, 122, 112],
                );
            }
            block(
                mesh,
                Vec3::new(0.248, 0.026, 0.060),
                Vec3::new(0.14, 0.004, 0.102),
                [179, 186, 177],
            );
        }
        ItemKind::CoinRoll => {
            // Wrapped stacks lie on their sides. Polygon rings at each crimp expose the coin ends.
            let ring = |m: &mut Batch, start: f32, end: f32, r: f32, tone| {
                for i in 0..14 {
                    let v = |x, t: f32| p + Vec3::new(x, 0.132 + r * t.cos(), r * t.sin()) * s;
                    let a = i as f32 * std::f32::consts::TAU / 14.;
                    let b = (i + 1) as f32 * std::f32::consts::TAU / 14.;
                    m.face([v(start, a), v(start, b), v(end, b), v(end, a)], ink(tone));
                }
            };
            ring(mesh, -0.30, 0.30, 0.130, [194, 148, 99]);
            for sign in [-1., 1.] {
                let x = sign * 0.267;
                ring(mesh, x - 0.018, x + 0.018, 0.132, [143, 66, 55]);
                let normal = Vec3::X * sign;
                let centre = p + Vec3::new(sign * 0.301, 0.132, 0.) * s;
                for i in 0..14 {
                    let end = |n| {
                        let t = n as f32 * std::f32::consts::TAU / 14.;
                        centre + Vec3::new(0., t.cos(), t.sin()) * s * 0.119
                    };
                    let (a, b) = (end(i), end(i + 1));
                    let pm = |v: Vec3| v.lerp(centre, 0.998);
                    let face = if normal.x > 0. {
                        [a, b, pm(b), pm(a)]
                    } else {
                        [b, a, pm(a), pm(b)]
                    };
                    mesh.face(face, ink([180, 170, 146]));
                }
            }
        }
        _ => item(mesh, kind, p, s, ordinal),
    }
}
pub(in crate::assembly_view) fn item(
    mesh: &mut Batch,
    item: ItemKind,
    origin: Vec3,
    scale: f32,
    ordinal: usize,
) {
    use ItemKind::*;
    let start = mesh.positions.len();
    let shape = |mesh: &mut Batch, xyz: [f32; 3], rows: &[[f32; 3]], swatch| {
        profile(mesh, Vec3::from_array(xyz), rows, ink(swatch));
    };
    let block = |m: &mut Batch, xyz: [f32; 3], dims: [f32; 3], swatch| {
        m.surface_box(
            Vec3::from_array(xyz),
            Vec3::from_array(dims),
            ink(swatch),
            PbrSurface::Concrete,
        );
    };
    let sage = [92, 129, 99];
    let red = [177, 59, 40];
    match item {
        BlankPaper | ReadingGuide => {
            block(
                mesh,
                [0., 0.008, 0.],
                [0.154, 0.016, 0.214],
                [224, 220, 198],
            );
            if item == ReadingGuide {
                block(
                    mesh,
                    [0., 0.017, -0.077],
                    [0.132, 0.002, 0.041],
                    [46, 91, 77],
                );
            }
        }
        Basketball => basketball(mesh, ordinal),
        SteelStock | SteelBlank | TurnedSleeve | BearingSleeve => {
            super::metalworking::stock_shape(mesh, item)
        }
        CrudeSoyOil => {
            block(mesh, [0., 0.109, 0.], [0.180, 0.218, 0.134], [182, 139, 55]);
            block(mesh, [0., 0.124, -0.069], [0.129, 0.086, 0.006], PAPER);
            block(mesh, [0.049, 0.229, 0.023], [0.053, 0.022, 0.049], STEEL);
            for x in [-0.057, 0.004] {
                block(mesh, [x, 0.240, -0.004], [0.015, 0.042, 0.022], sage);
            }
            block(mesh, [-0.026, 0.263, -0.004], [0.076, 0.014, 0.022], sage);
        }
        PelletedFeed | SoybeanMeal => {
            let kraft = if item == PelletedFeed {
                [167, 142, 99]
            } else {
                [122, 124, 78]
            };
            shape(
                mesh,
                [0., 0., 0.],
                &[
                    [0.012, 0.47, 0.30],
                    [0.082, 0.56, 0.40],
                    [0.31, 0.52, 0.38],
                    [0.37, 0.40, 0.28],
                ],
                kraft,
            );
            block(mesh, [0., 0.375, 0.0], [0.40, 0.016, 0.24], [184, 158, 111]);
            block(
                mesh,
                [0., 0.19, -0.187],
                [0.34, 0.10, 0.018],
                if item == PelletedFeed {
                    [109, 71, 48]
                } else {
                    [54, 91, 57]
                },
            );
        }
        CornGrain => {
            shape(
                mesh,
                [0., 0., 0.],
                &[
                    [0.02, 0.42, 0.32],
                    [0.12, 0.53, 0.39],
                    [0.36, 0.49, 0.35],
                    [0.44, 0.33, 0.26],
                ],
                [165, 139, 91],
            );
            block(mesh, [0., 0.449, 0.], [0.29, 0.025, 0.18], [196, 177, 141]);
            block(
                mesh,
                [0., 0.248, -0.187],
                [0.28, 0.13, 0.015],
                [200, 159, 62],
            );
        }
        LocalNewspaper | DailyNewspaper | Magazine | Paperback | PictureBook | PhotoBook => {
            let (height, cover) = match item {
                LocalNewspaper => (0.036, [201, 196, 173]),
                DailyNewspaper => (0.048, [185, 184, 166]),
                Magazine => (0.064, [152, 102, 74]),
                Paperback => (0.151, [85, 118, 109]),
                PhotoBook => (0.190, [111, 78, 68]),
                _ => (0.135, [99, 115, 146]),
            };
            block(mesh, [0., height / 2., 0.], [0.73, height, 0.54], PAPER);
            block(mesh, [0., height, 0.], [0.75, 0.013, 0.56], cover);
            for z in [-0.12, -0.07, 0.15] {
                block(
                    mesh,
                    [0., height + 0.009, z],
                    [0.54, 0.006, 0.022],
                    [68, 65, 58],
                );
            }
        }
        VideoCassette => {
            block(mesh, [0., 0.063, 0.], [0.78, 0.126, 0.43], [52, 53, 48]);
            for x in [-0.235, 0.235] {
                shape(
                    mesh,
                    [x, 0.126, 0.],
                    &[[0., 0.090, 0.090], [0.008, 0.090, 0.090]],
                    [147, 148, 132],
                );
            }
            block(mesh, [0., 0.13, 0.03], [0.234, 0.008, 0.174], PAPER);
        }
        SnowGlobe => {
            shape(
                mesh,
                [0.; 3],
                &[[0., 0.22, 0.22], [0.13, 0.26, 0.26], [0.17, 0.19, 0.19]],
                [124, 82, 54],
            );
            shape(
                mesh,
                [0., 0.17, 0.],
                &[
                    [0., 0.15, 0.15],
                    [0.11, 0.23, 0.23],
                    [0.28, 0.20, 0.20],
                    [0.40, 0.02, 0.02],
                ],
                [151, 181, 176],
            );
        }
        MusicDisc | PortableCdPlayer => {
            let player = item == PortableCdPlayer;
            let h = if player { 0.14 } else { 0.018 };
            shape(
                mesh,
                [0.; 3],
                &[[0., 0.32, 0.32], [h, 0.32, 0.32]],
                if player {
                    [77, 85, 87]
                } else {
                    [167, 177, 182]
                },
            );
            shape(
                mesh,
                [0., h, 0.],
                &[[0., 0.102, 0.102], [0.006, 0.102, 0.102]],
                [111, 132, 123],
            );
            if player {
                block(
                    mesh,
                    [0.16, h + 0.008, 0.13],
                    [0.14, 0.014, 0.078],
                    [150, 172, 151],
                );
            }
        }
        StonewareMug => {
            let glaze = [[66, 108, 102], [159, 88, 61], [129, 148, 155]][ordinal % 3];
            shape(
                mesh,
                [0.; 3],
                &[[0., 0.19, 0.19], [0.065, 0.22, 0.22]],
                [159, 119, 84],
            );
            // Turn the lip back into the cup so the camera sees its hollow interior.
            shape(
                mesh,
                [0.; 3],
                &[
                    [0.065, 0.22, 0.22],
                    [0.16, 0.28, 0.28],
                    [0.51, 0.285, 0.285],
                    [0.545, 0.295, 0.295],
                    [0.545, 0.249, 0.249],
                    [0.12, 0.19, 0.19],
                ],
                glaze,
            );
            for (a, b) in [
                ([0.25, 0.44, 0.], [0.40, 0.42, 0.]),
                ([0.40, 0.42, 0.], [0.42, 0.26, 0.]),
                ([0.42, 0.26, 0.], [0.26, 0.18, 0.]),
            ] {
                let (a, b) = (Vec3::from_array(a), Vec3::from_array(b));
                let edge = b - a;
                mesh.surface_oriented_box(
                    (a + b) * 0.5,
                    Vec3::new(0.063, edge.length() + 0.025, 0.088),
                    Quat::from_rotation_arc(Vec3::Y, edge.normalize()),
                    ink(glaze),
                    PbrSurface::FacadeGlass,
                );
            }
        }
        Clay | WaterMeasure | UnfiredMug | Igniter | GlazedBowl | EarthenwareJug | CeramicPlate => {
            // Compact silhouettes for non-pottery inventories and generic carriers.
            let (height, width, tone) = match item {
                Clay => (0.43, 0.85, [157, 103, 76]),
                WaterMeasure => (0.58, 0.52, [159, 183, 181]),
                UnfiredMug => (0.57, 0.53, [174, 115, 83]),
                Igniter => (0.18, 0.48, [154, 90, 63]),
                GlazedBowl => (0.39, 0.84, [88, 140, 134]),
                EarthenwareJug => (0.87, 0.62, [173, 119, 74]),
                _ => (0.13, 0.92, [113, 138, 164]),
            };
            if matches!(item, Clay | Igniter) {
                block(
                    mesh,
                    [0., height / 2., 0.],
                    [width, height, width * 0.65],
                    tone,
                );
            } else {
                shape(
                    mesh,
                    [0., 0., 0.],
                    &[
                        [0., width * 0.27, width * 0.27],
                        [height * 0.6, width * 0.49, width * 0.49],
                        [height, width * 0.5, width * 0.5],
                    ],
                    tone,
                );
            }
        }
        DepositSlip | AdmissionTicket => {
            let paper = if item == DepositSlip {
                [224, 222, 202]
            } else {
                [207, 136, 113]
            };
            block(mesh, [0., 0.021, 0.], [0.69, 0.042, 0.34], paper);
            for z in [-0.08, 0.02, 0.09] {
                block(mesh, [-0.035, 0.046, z], [0.41, 0.006, 0.012], [92, 91, 84]);
            }
        }
        CoinRoll | FilmCan => {
            let (radius, height, color) = if item == FilmCan {
                (0.42, 0.12, [112, 125, 127])
            } else {
                (0.17, 0.41, [181, 139, 93])
            };
            shape(
                mesh,
                [0.; 3],
                &[[0., radius, radius], [height, radius, radius]],
                color,
            );
            shape(
                mesh,
                [0., height, 0.],
                &[[0., radius, radius], [0.024, radius, radius]],
                [177, 177, 160],
            );
            block(
                mesh,
                [0., height + 0.029, 0.],
                [radius, 0.01, radius * 0.55],
                [228, 215, 170],
            );
        }
        Popcorn => {
            block(mesh, [0., 0.19, 0.], [0.49, 0.38, 0.38], [202, 165, 123]);
            for x in [-0.16, 0., 0.16] {
                block(mesh, [x, 0.19, -0.193], [0.054, 0.36, 0.008], red);
                for z in [-0.115, 0., 0.115] {
                    let y = if x == 0. { 0.40 } else { 0.37 };
                    shape(
                        mesh,
                        [x, y, z],
                        &[[0., 0.085, 0.073], [0.09, 0.06, 0.055]],
                        [236, 216, 154],
                    );
                }
            }
        }
        Bandage => {
            shape(
                mesh,
                [0.; 3],
                &[
                    [0., 0.34, 0.30],
                    [0.04, 0.38, 0.33],
                    [0.35, 0.38, 0.33],
                    [0.38, 0.34, 0.30],
                ],
                [224, 216, 195],
            );
            for (y, r) in [(0.06, 0.381), (0.16, 0.382), (0.27, 0.381)] {
                shape(
                    mesh,
                    [0., y, 0.],
                    &[[0., r, 0.336], [0.021, r, 0.336]],
                    [194, 186, 167],
                );
            }
            shape(
                mesh,
                [0., 0.38, 0.],
                &[[0., 0.12, 0.10], [0.009, 0.12, 0.10]],
                [117, 105, 83],
            );
            block(
                mesh,
                [0.28, 0.036, -0.10],
                [0.28, 0.054, 0.24],
                [232, 223, 204],
            );
        }
        Fiber => {
            shape(
                mesh,
                [0.; 3],
                &[
                    [0., 0.35, 0.22],
                    [0.12, 0.47, 0.29],
                    [0.29, 0.37, 0.25],
                    [0.35, 0.22, 0.16],
                ],
                [232, 220, 189],
            );
            for x in [-0.20, 0.20] {
                block(mesh, [x, 0.178, 0.], [0.052, 0.351, 0.49], [139, 101, 56]);
            }
        }
        RoughBoard | Board => {
            let planed = item == Board;
            let tint = if planed {
                [201, 159, 112]
            } else {
                [137, 91, 59]
            };
            for i in 0..3 {
                block(
                    mesh,
                    [-0.01 + 0.015 * (i % 2) as f32, 0.04 + 0.09 * i as f32, 0.],
                    [0.91, 0.082, 0.32],
                    tint,
                );
            }
        }
        Preserves => preserves(mesh, ordinal),
        FruitMash => {
            shape(
                mesh,
                [0.; 3],
                &[
                    [0., 0.23, 0.22],
                    [0.07, 0.29, 0.27],
                    [0.43, 0.29, 0.27],
                    [0.49, 0.24, 0.23],
                ],
                [184, 121, 58],
            );
            block(mesh, [0., 0.51, 0.], [0.48, 0.06, 0.46], [175, 178, 168]);
            block(
                mesh,
                [0., 0.25, -0.26],
                [0.30, 0.16, 0.014],
                [232, 219, 174],
            );
        }
        Antiseptic => {
            shape(
                mesh,
                [0.; 3],
                &[
                    [0., 0.20, 0.17],
                    [0.05, 0.25, 0.21],
                    [0.53, 0.25, 0.21],
                    [0.63, 0.14, 0.14],
                    [0.69, 0.13, 0.13],
                ],
                [154, 96, 43],
            );
            shape(
                mesh,
                [0., 0.66, 0.],
                &[[0., 0.15, 0.15], [0.12, 0.15, 0.15]],
                [218, 224, 209],
            );
            shape(
                mesh,
                [0., 0.16, 0.],
                &[[0., 0.255, 0.214], [0.28, 0.255, 0.214]],
                [223, 218, 188],
            );
            block(
                mesh,
                [0., 0.32, -0.213],
                [0.17, 0.048, 0.015],
                [43, 111, 109],
            );
        }
        Bread => {
            shape(
                mesh,
                [0.; 3],
                &[
                    [0., 0.36, 0.21],
                    [0.11, 0.47, 0.28],
                    [0.28, 0.43, 0.26],
                    [0.39, 0.26, 0.16],
                ],
                [215, 145, 71],
            );
            for x in [-0.13, 0.10] {
                mesh.surface_oriented_box(
                    Vec3::new(x, 0.396, 0.),
                    Vec3::new(0.066, 0.015, 0.212),
                    Quat::from_rotation_y(-0.40),
                    ink([252, 212, 135]),
                    PbrSurface::Concrete,
                );
            }
        }
        Apple => {
            let fruit = [[180, 53, 42], [207, 71, 42], [165, 67, 39]][ordinal % 3];
            shape(
                mesh,
                [0.; 3],
                &[
                    [0., 0.19, 0.19],
                    [0.17, 0.34, 0.32],
                    [0.46, 0.39, 0.37],
                    [0.59, 0.26, 0.24],
                    [0.56, 0.09, 0.09],
                ],
                fruit,
            );
            block(mesh, [0., 0.64, 0.], [0.035, 0.19, 0.036], WOOD);
            mesh.surface_oriented_box(
                Vec3::new(0.10, 0.66, 0.),
                Vec3::new(0.18, 0.03, 0.071),
                Quat::from_rotation_z(-0.32),
                ink(sage),
                PbrSurface::Concrete,
            );
        }
        Tea | Beans | Spool => {
            let (body, band) = match item {
                Tea => ([145, 91, 41], PAPER),
                Beans => (red, PAPER),
                _ => ([51, 117, 117], EDGE),
            };
            if item == Tea {
                shape(
                    mesh,
                    [0.; 3],
                    &[
                        [0., 0.23, 0.23],
                        [0.06, 0.26, 0.26],
                        [0.71, 0.26, 0.26],
                        [0.85, 0.13, 0.13],
                        [1.02, 0.13, 0.13],
                    ],
                    body,
                );
                shape(
                    mesh,
                    [0., 0.975, 0.],
                    &[[0., 0.15, 0.15], [0.085, 0.15, 0.15]],
                    red,
                );
                shape(
                    mesh,
                    [0., 0.18, 0.],
                    &[[0., 0.266, 0.266], [0.34, 0.266, 0.266]],
                    band,
                );
            } else {
                let r = if item == Spool { 0.23 } else { 0.29 };
                shape(mesh, [0.; 3], &[[0., r, r], [0.66, r, r]], body);
                for y in [0.005, 0.61] {
                    shape(
                        mesh,
                        [0., y, 0.],
                        &[[0., r + 0.032, r + 0.032], [0.068, r + 0.032, r + 0.032]],
                        if item == Spool { EDGE } else { [182, 183, 164] },
                    );
                }
                if item == Beans {
                    shape(
                        mesh,
                        [0., 0.24, 0.],
                        &[[0., r + 0.005, r + 0.005], [0.21, r + 0.005, r + 0.005]],
                        band,
                    );
                    block(mesh, [0., 0.35, -0.302], [0.15, 0.065, 0.022], sage);
                } else {
                    for y in [0.16, 0.26, 0.36, 0.46] {
                        shape(
                            mesh,
                            [0., y, 0.],
                            &[[0., r + 0.011, r + 0.011], [0.021, r + 0.011, r + 0.011]],
                            [101, 154, 137],
                        );
                    }
                }
            }
        }
        Notebook | ReferenceBook | Soap | Cloth | Nails => {
            let (w, h, d, cover) = match item {
                Notebook => (0.78, 0.18, 0.60, [56, 104, 110]),
                ReferenceBook => (
                    0.88,
                    0.29,
                    0.64,
                    [[83, 101, 78], [125, 65, 49], [56, 83, 108]][ordinal % 3],
                ),
                Soap => (0.69, 0.29, 0.43, [173, 195, 140]),
                Cloth => (0.92, 0.30, 0.66, [102, 138, 165]),
                _ => (0.81, 0.36, 0.59, [160, 108, 67]),
            };
            block(
                mesh,
                [0., h * 0.5, 0.],
                [w, h, d],
                if matches!(item, Notebook | ReferenceBook) {
                    PAPER
                } else {
                    cover
                },
            );
            if matches!(item, Notebook | ReferenceBook) {
                for y in [0.03, h] {
                    block(mesh, [0., y, 0.], [w + 0.029, 0.033, d + 0.03], cover);
                }
                block(mesh, [-w * 0.49, h * 0.5, 0.], [0.055, h, d + 0.03], cover);
                if item == ReferenceBook {
                    let brass = [203, 175, 111];
                    for z in [-0.21, 0.21] {
                        block(
                            mesh,
                            [-w * 0.49, h * 0.52, z],
                            [0.061, h + 0.008, 0.027],
                            brass,
                        );
                    }
                    block(mesh, [0.05, h + 0.022, -0.06], [0.39, 0.01, 0.032], brass);
                    block(mesh, [0.05, h + 0.022, 0.005], [0.23, 0.01, 0.02], brass);
                } else {
                    block(mesh, [0.07, h + 0.021, -0.04], [0.30, 0.011, 0.14], PAPER);
                }
            } else if item == Cloth {
                block(
                    mesh,
                    [0., 0.305, 0.015],
                    [w * 0.88, 0.065, d * 0.93],
                    [139, 163, 174],
                );
                for x in [-0.24, -0.16] {
                    block(mesh, [x, 0.343, 0.015], [0.025, 0.011, d * 0.93], PAPER);
                }
            } else if item == Nails {
                block(
                    mesh,
                    [0., h + 0.01, 0.],
                    [w * 0.89, 0.027, d * 0.82],
                    [77, 64, 48],
                );
                for (x, z, angle) in [
                    (-0.14, -0.033, 0.44),
                    (-0.06, 0.065, -0.38),
                    (0.14, -0.01, 0.63),
                ] {
                    let rotation = Quat::from_rotation_y(angle);
                    let center = Vec3::new(x, h + 0.038, z);
                    mesh.surface_oriented_box(
                        center,
                        Vec3::new(0.048, 0.04, 0.275),
                        rotation,
                        ink([179, 188, 178]),
                        PbrSurface::Concrete,
                    );
                    mesh.surface_oriented_box(
                        center + rotation * Vec3::Z * 0.12,
                        Vec3::new(0.123, 0.056, 0.04),
                        rotation,
                        ink([202, 202, 183]),
                        PbrSurface::Concrete,
                    );
                }
                block(
                    mesh,
                    [0., 0.18, -d * 0.505],
                    [w * 0.49, 0.127, 0.018],
                    PAPER,
                );
            } else {
                block(
                    mesh,
                    [0., h * 0.5 + 0.006, 0.],
                    [w * 0.32, h + 0.022, d + 0.022],
                    PAPER,
                );
                block(
                    mesh,
                    [0., h + 0.024, 0.],
                    [w * 0.20, 0.012, d * 0.27],
                    if item == Soap { sage } else { STEEL },
                );
            }
        }
        Pencil => {
            // Six lacquered faces taper into exposed wood and a graphite point.
            let rings = [
                (-0.46, 0.069),
                (-0.375, 0.069),
                (-0.305, 0.062),
                (0.265, 0.062),
                (0.424, 0.022),
                (0.48, 0.004),
            ];
            let at = |(x, r): (f32, f32), n: i32| {
                let (y, z) = (n as f32 * std::f32::consts::TAU / 6.).sin_cos();
                Vec3::new(x, 0.066 + r * y, r * z)
            };
            for &face in &[1, 3] {
                mesh.face(
                    [
                        at(rings[0], 0),
                        at(rings[0], face),
                        at(rings[0], face + 1),
                        at(rings[0], face + 2),
                    ],
                    ink(red),
                );
            }
            for (i, pair) in rings.windows(2).enumerate() {
                let tint = [red, [182, 171, 131], [228, 160, 41], [218, 183, 123], STEEL][i];
                for face in 0..6 {
                    mesh.face(
                        [
                            at(pair[0], face),
                            at(pair[1], face),
                            at(pair[1], face + 1),
                            at(pair[0], face + 1),
                        ],
                        ink(tint),
                    );
                }
            }
        }
        Wrench => {
            let chrome = [186, 195, 183];
            block(mesh, [-0.12, 0.064, 0.], [0.67, 0.10, 0.14], chrome);
            block(mesh, [-0.23, 0.067, 0.], [0.42, 0.12, 0.17], [58, 82, 83]);
            block(
                mesh,
                [-0.224, 0.13, 0.],
                [0.27, 0.012, 0.061],
                [109, 144, 135],
            );
            block(mesh, [0.18, 0.07, 0.], [0.17, 0.14, 0.32], chrome);
            for (z, angle) in [(-0.128, -0.23), (0.128, 0.23)] {
                mesh.surface_oriented_box(
                    Vec3::new(0.307, 0.075, z),
                    Vec3::new(0.238, 0.14, 0.09),
                    Quat::from_rotation_y(angle),
                    ink(chrome),
                    PbrSurface::Sheet,
                );
            }
            block(mesh, [0.144, 0.146, 0.], [0.062, 0.04, 0.19], STEEL);
        }
        Timber => {
            block(mesh, [0., 0.13, 0.], [0.95, 0.26, 0.26], WOOD);
            block(mesh, [0.02, 0.267, 0.026], [0.79, 0.01, 0.023], EDGE);
            for sign in [-1., 1.] {
                block(
                    mesh,
                    [sign * 0.475, 0.13, 0.],
                    [0.006, 0.244, 0.246],
                    [193, 148, 91],
                );
                block(
                    mesh,
                    [sign * 0.480, 0.104, 0.025],
                    [0.005, 0.019, 0.157],
                    WOOD,
                );
            }
        }
        Ham => {
            // Wrapped cured ham slices on a shallow butcher tray.
            block(mesh, [0., 0.028, 0.], [0.74, 0.056, 0.52], [225, 220, 204]);
            shape(
                mesh,
                [0., 0.056, 0.],
                &[[0., 0.28, 0.20], [0.06, 0.31, 0.22], [0.14, 0.27, 0.19]],
                [198, 108, 102],
            );
            block(mesh, [0.16, 0.13, 0.], [0.14, 0.11, 0.30], [234, 214, 198]);
        }
        Bacon => {
            // Rashers of smoked bacon in a flat wax-paper pack.
            block(mesh, [0., 0.020, 0.], [0.78, 0.040, 0.44], [228, 222, 200]);
            for i in -1..=1 {
                let z = i as f32 * 0.105;
                block(mesh, [0., 0.056, z], [0.66, 0.032, 0.078], [164, 62, 54]);
                block(
                    mesh,
                    [0., 0.074, z + 0.014],
                    [0.64, 0.012, 0.026],
                    [233, 210, 192],
                );
            }
        }
        Egg => {
            // Compact pulp egg carton / shell egg silhouette.
            block(mesh, [0., 0.045, 0.], [0.58, 0.090, 0.40], [183, 169, 141]);
            for x in [-0.15, 0.15] {
                shape(
                    mesh,
                    [x, 0.090, 0.],
                    &[
                        [0., 0.10, 0.10],
                        [0.07, 0.125, 0.125],
                        [0.16, 0.095, 0.095],
                        [0.21, 0.030, 0.030],
                    ],
                    [236, 224, 198],
                );
            }
        }
        Orange => {
            let citrus = [[218, 118, 34], [228, 131, 38], [206, 108, 30]][ordinal % 3];
            shape(
                mesh,
                [0.; 3],
                &[
                    [0., 0.17, 0.17],
                    [0.15, 0.33, 0.33],
                    [0.36, 0.36, 0.36],
                    [0.54, 0.25, 0.25],
                    [0.59, 0.08, 0.08],
                ],
                citrus,
            );
            block(mesh, [0., 0.60, 0.], [0.07, 0.03, 0.07], sage);
        }
        SaladGreens => {
            // Crisp salad greens piled in a shallow produce bowl.
            shape(
                mesh,
                [0.; 3],
                &[[0., 0.22, 0.22], [0.14, 0.36, 0.36], [0.18, 0.39, 0.39]],
                [215, 212, 194],
            );
            for (x, z, tone) in [
                (-0.10, -0.06, [76, 134, 68]),
                (0.11, -0.04, [95, 154, 79]),
                (0.0, 0.10, [64, 118, 59]),
            ] {
                shape(
                    mesh,
                    [x, 0.15, z],
                    &[[0., 0.14, 0.12], [0.11, 0.19, 0.17], [0.21, 0.09, 0.08]],
                    tone,
                );
            }
        }
        Mushrooms => {
            // Punnet with three button/cremini mushrooms.
            block(mesh, [0., 0.055, 0.], [0.64, 0.11, 0.48], [139, 152, 126]);
            for (x, z) in [(-0.14, -0.05), (0.13, -0.04), (0.0, 0.11)] {
                shape(
                    mesh,
                    [x, 0.11, z],
                    &[[0., 0.055, 0.055], [0.11, 0.065, 0.065]],
                    [226, 217, 198],
                );
                shape(
                    mesh,
                    [x, 0.21, z],
                    &[[0., 0.12, 0.12], [0.07, 0.13, 0.13], [0.12, 0.05, 0.05]],
                    [153, 121, 92],
                );
            }
        }
        CoffeeGrounds => {
            // Roasted coffee tin / sealed bag with band.
            shape(
                mesh,
                [0.; 3],
                &[
                    [0., 0.24, 0.24],
                    [0.06, 0.26, 0.26],
                    [0.64, 0.26, 0.26],
                    [0.70, 0.24, 0.24],
                ],
                [88, 55, 38],
            );
            shape(
                mesh,
                [0., 0.22, 0.],
                &[[0., 0.265, 0.265], [0.24, 0.265, 0.265]],
                [214, 186, 134],
            );
            shape(
                mesh,
                [0., 0.70, 0.],
                &[[0., 0.25, 0.25], [0.05, 0.25, 0.25]],
                [58, 43, 35],
            );
        }
        BrewedCoffee => {
            // Ceramic mug filled with dark brewed coffee.
            let glaze = [[66, 108, 102], [186, 174, 152], [159, 88, 61]][ordinal % 3];
            shape(
                mesh,
                [0.; 3],
                &[
                    [0., 0.20, 0.20],
                    [0.10, 0.27, 0.27],
                    [0.50, 0.28, 0.28],
                    [0.53, 0.285, 0.285],
                ],
                glaze,
            );
            shape(
                mesh,
                [0., 0.48, 0.],
                &[[0., 0.24, 0.24], [0.02, 0.24, 0.24]],
                [56, 33, 21],
            );
            block(mesh, [0.33, 0.30, 0.], [0.14, 0.24, 0.075], glaze);
        }
        OrangeJuice => {
            // Tall bottle/carafe of bright orange juice.
            shape(
                mesh,
                [0.; 3],
                &[
                    [0., 0.22, 0.22],
                    [0.06, 0.25, 0.25],
                    [0.58, 0.25, 0.25],
                    [0.72, 0.12, 0.12],
                    [0.86, 0.12, 0.12],
                ],
                [231, 144, 34],
            );
            shape(
                mesh,
                [0., 0.85, 0.],
                &[[0., 0.135, 0.135], [0.07, 0.135, 0.135]],
                [235, 228, 206],
            );
            block(mesh, [0., 0.34, -0.254], [0.22, 0.22, 0.015], PAPER);
        }
        PreparedBreakfast => {
            // Ceramic plate with fried egg, ham slice, and toast triangle.
            shape(
                mesh,
                [0.; 3],
                &[[0., 0.28, 0.28], [0.04, 0.41, 0.41], [0.075, 0.43, 0.43]],
                [232, 229, 218],
            );
            // Egg white + yolk
            shape(
                mesh,
                [-0.10, 0.075, -0.05],
                &[[0., 0.15, 0.13], [0.025, 0.14, 0.12]],
                [244, 241, 232],
            );
            shape(
                mesh,
                [-0.10, 0.095, -0.05],
                &[[0., 0.065, 0.065], [0.035, 0.05, 0.05]],
                [232, 168, 38],
            );
            // Ham & toast
            block(
                mesh,
                [0.12, 0.095, -0.06],
                [0.20, 0.035, 0.16],
                [198, 108, 102],
            );
            block(
                mesh,
                [0.06, 0.095, 0.14],
                [0.24, 0.04, 0.18],
                [202, 149, 82],
            );
        }
        ConvenienceSandwich => {
            // Stacked sandwich wrap in clear/kraft wedge box.
            block(mesh, [0., 0.045, 0.], [0.68, 0.09, 0.48], [218, 182, 121]);
            block(mesh, [0., 0.110, 0.], [0.65, 0.045, 0.45], [89, 146, 72]);
            block(mesh, [0., 0.155, 0.], [0.66, 0.045, 0.46], [192, 112, 92]);
            block(mesh, [0., 0.215, 0.], [0.68, 0.08, 0.48], [218, 182, 121]);
        }
        GamingHandheld => {
            // Compact portable handheld console with backlit screen and D-pad/buttons.
            let body = [[56, 72, 86], [72, 62, 94], [62, 84, 78]][ordinal % 3];
            block(mesh, [0., 0.055, 0.], [0.80, 0.11, 0.44], body);
            block(mesh, [0., 0.114, 0.], [0.42, 0.012, 0.30], [116, 174, 152]);
            block(mesh, [-0.29, 0.116, 0.], [0.11, 0.018, 0.04], [42, 44, 46]);
            block(mesh, [-0.29, 0.116, 0.], [0.04, 0.018, 0.11], [42, 44, 46]);
            block(mesh, [0.29, 0.116, -0.04], [0.05, 0.018, 0.05], red);
            block(
                mesh,
                [0.26, 0.116, 0.05],
                [0.05, 0.018, 0.05],
                [218, 180, 74],
            );
        }
        Toothbrush => {
            // Slender handle + angled bristle head.
            let handle = [[64, 136, 146], [174, 78, 66], [88, 142, 98]][ordinal % 3];
            block(mesh, [-0.08, 0.042, 0.], [0.70, 0.055, 0.085], handle);
            block(mesh, [0.34, 0.046, 0.], [0.22, 0.055, 0.11], handle);
            block(
                mesh,
                [0.35, 0.105, 0.],
                [0.18, 0.068, 0.095],
                [238, 237, 226],
            );
        }
        MokaPot => {
            // Classic faceted aluminum stovetop espresso maker with black handle & knob.
            let alloy = [194, 198, 196];
            shape(
                mesh,
                [0.; 3],
                &[
                    [0., 0.25, 0.25],
                    [0.32, 0.19, 0.19],
                    [0.36, 0.17, 0.17],
                    [0.68, 0.24, 0.24],
                ],
                alloy,
            );
            shape(
                mesh,
                [0., 0.68, 0.],
                &[[0., 0.24, 0.24], [0.11, 0.07, 0.07]],
                alloy,
            );
            block(mesh, [0., 0.82, 0.], [0.11, 0.07, 0.11], [44, 46, 48]);
            block(mesh, [0.28, 0.50, 0.], [0.16, 0.24, 0.07], [44, 46, 48]);
        }
        Milk => {
            // Glass dairy bottle / gable-top milk carton.
            shape(
                mesh,
                [0.; 3],
                &[
                    [0., 0.22, 0.22],
                    [0.54, 0.22, 0.22],
                    [0.72, 0.10, 0.10],
                    [0.82, 0.10, 0.10],
                ],
                [235, 238, 240],
            );
            shape(
                mesh,
                [0., 0.82, 0.],
                &[[0., 0.11, 0.11], [0.07, 0.11, 0.11]],
                [66, 118, 178],
            );
        }
        Meat => {
            // Wrapped butcher cut with bone and marbling highlight.
            block(mesh, [0., 0.09, 0.], [0.64, 0.18, 0.42], [176, 62, 54]);
            block(
                mesh,
                [0.06, 0.185, 0.02],
                [0.46, 0.02, 0.28],
                [228, 210, 198],
            );
            block(
                mesh,
                [-0.14, 0.10, -0.06],
                [0.12, 0.20, 0.12],
                [238, 232, 214],
            );
        }
        Manure => {
            // Tied burlap compost / fertilizer sack.
            shape(
                mesh,
                [0.; 3],
                &[
                    [0., 0.28, 0.22],
                    [0.26, 0.34, 0.26],
                    [0.58, 0.22, 0.18],
                    [0.66, 0.12, 0.10],
                ],
                [138, 112, 76],
            );
            shape(
                mesh,
                [0., 0.64, 0.],
                &[[0., 0.13, 0.11], [0.11, 0.18, 0.15]],
                [96, 74, 48],
            );
        }
        FishFillet => {
            // Chilled fishmonger tray with salmon fillet, silver skin edge & lemon wedge.
            block(mesh, [0., 0.028, 0.], [0.74, 0.056, 0.46], [216, 228, 236]);
            block(
                mesh,
                [-0.04, 0.088, 0.],
                [0.58, 0.072, 0.28],
                [224, 126, 98],
            );
            block(
                mesh,
                [-0.04, 0.058, 0.135],
                [0.58, 0.028, 0.022],
                [164, 174, 182],
            );
            for x in [-0.18, -0.04, 0.10] {
                block(mesh, [x, 0.126, 0.], [0.026, 0.010, 0.26], [242, 222, 212]);
            }
            block(
                mesh,
                [0.27, 0.084, -0.08],
                [0.11, 0.06, 0.12],
                [238, 206, 66],
            );
        }
        PastaPack => {
            // Upright Italian dry pasta carton with clear cellophane spaghetti window.
            let box_col = [[46, 76, 126], [166, 54, 48], [58, 108, 72]][ordinal % 3];
            block(mesh, [0., 0.33, 0.], [0.52, 0.66, 0.24], box_col);
            block(
                mesh,
                [0., 0.30, -0.123],
                [0.34, 0.34, 0.014],
                [230, 194, 96],
            );
            block(mesh, [0., 0.56, -0.124], [0.40, 0.11, 0.014], PAPER);
            for x in [-0.10, -0.03, 0.04, 0.11] {
                block(
                    mesh,
                    [x, 0.30, -0.132],
                    [0.014, 0.31, 0.008],
                    [202, 162, 68],
                );
            }
        }
        CraftSoda => {
            // Slender fluted craft soda glass bottle with crown cap & waist label.
            let glass = [[194, 118, 42], [176, 56, 72], [78, 146, 86]][ordinal % 3];
            shape(
                mesh,
                [0.; 3],
                &[
                    [0., 0.18, 0.18],
                    [0.08, 0.20, 0.20],
                    [0.50, 0.20, 0.20],
                    [0.66, 0.10, 0.10],
                    [0.82, 0.10, 0.10],
                ],
                glass,
            );
            shape(
                mesh,
                [0., 0.22, 0.],
                &[[0., 0.206, 0.206], [0.22, 0.206, 0.206]],
                PAPER,
            );
            shape(
                mesh,
                [0., 0.82, 0.],
                &[[0., 0.115, 0.115], [0.055, 0.115, 0.115]],
                [198, 200, 194],
            );
        }
        PastryBox => {
            // Patisserie gift carton tied with baker's ribbon & golden croissant window.
            block(mesh, [0., 0.13, 0.], [0.74, 0.26, 0.56], [242, 234, 222]);
            block(mesh, [0., 0.265, 0.], [0.42, 0.014, 0.30], [216, 152, 74]);
            block(mesh, [0., 0.135, 0.], [0.065, 0.28, 0.58], red);
            block(mesh, [0., 0.135, 0.], [0.76, 0.28, 0.065], red);
            block(mesh, [0., 0.295, 0.], [0.14, 0.055, 0.14], red);
        }
        OliveOil => {
            // Tall dark-emerald Mediterranean olive oil bottle with gold foil neck.
            shape(
                mesh,
                [0.; 3],
                &[
                    [0., 0.19, 0.19],
                    [0.54, 0.19, 0.19],
                    [0.70, 0.09, 0.09],
                    [0.88, 0.09, 0.09],
                ],
                [54, 92, 52],
            );
            shape(
                mesh,
                [0., 0.72, 0.],
                &[[0., 0.098, 0.098], [0.18, 0.098, 0.098]],
                [202, 168, 72],
            );
            block(mesh, [0., 0.30, -0.196], [0.22, 0.26, 0.012], PAPER);
            block(mesh, [0., 0.30, -0.204], [0.16, 0.045, 0.008], sage);
        }
        ColdMedicine => {
            // White/crimson OTC cold & fever pharmacy carton + amber dosage phial.
            block(mesh, [-0.08, 0.17, 0.], [0.48, 0.34, 0.24], [236, 238, 240]);
            block(
                mesh,
                [-0.08, 0.24, -0.124],
                [0.46, 0.09, 0.012],
                [198, 52, 56],
            );
            block(
                mesh,
                [-0.08, 0.12, -0.124],
                [0.12, 0.036, 0.012],
                [198, 52, 56],
            );
            block(
                mesh,
                [-0.08, 0.12, -0.124],
                [0.036, 0.12, 0.012],
                [198, 52, 56],
            );
            shape(
                mesh,
                [0.26, 0., 0.],
                &[
                    [0., 0.10, 0.10],
                    [0.24, 0.10, 0.10],
                    [0.31, 0.06, 0.06],
                    [0.37, 0.06, 0.06],
                ],
                [158, 94, 42],
            );
            shape(
                mesh,
                [0.26, 0.36, 0.],
                &[[0., 0.072, 0.072], [0.06, 0.072, 0.072]],
                [238, 236, 228],
            );
        }
        Shampoo => {
            // Contoured oval bath shampoo bottle with flip-top cap.
            let body = [[66, 152, 166], [134, 114, 174], [82, 152, 108]][ordinal % 3];
            shape(
                mesh,
                [0.; 3],
                &[
                    [0., 0.22, 0.14],
                    [0.14, 0.26, 0.16],
                    [0.60, 0.24, 0.15],
                    [0.72, 0.12, 0.10],
                ],
                body,
            );
            shape(
                mesh,
                [0., 0.72, 0.],
                &[[0., 0.12, 0.10], [0.10, 0.12, 0.10]],
                [236, 236, 232],
            );
            block(mesh, [0., 0.38, -0.158], [0.24, 0.26, 0.012], PAPER);
        }
        Detergent => {
            // Heavy-duty laundry detergent jug with side handle & dosing cap.
            let jug = [[48, 116, 186], [224, 128, 42], [58, 148, 126]][ordinal % 3];
            block(mesh, [-0.05, 0.30, 0.], [0.46, 0.60, 0.34], jug);
            block(mesh, [0.24, 0.34, 0.], [0.10, 0.38, 0.12], jug);
            block(mesh, [0.18, 0.54, 0.], [0.16, 0.08, 0.12], jug);
            block(mesh, [0.18, 0.14, 0.], [0.16, 0.08, 0.12], jug);
            shape(
                mesh,
                [-0.08, 0.60, 0.],
                &[[0., 0.11, 0.11], [0.14, 0.10, 0.10]],
                [238, 154, 44],
            );
            block(mesh, [-0.05, 0.31, -0.175], [0.34, 0.28, 0.012], PAPER);
        }
        WinterCoat => {
            // Thick quilted folded winter coat with fleece collar & brass toggles.
            let wool = [[54, 66, 86], [62, 78, 66], [88, 56, 54]][ordinal % 3];
            block(mesh, [0., 0.13, 0.], [0.80, 0.26, 0.56], wool);
            block(mesh, [0., 0.28, -0.16], [0.56, 0.11, 0.18], [218, 210, 194]);
            block(mesh, [0., 0.268, 0.06], [0.06, 0.022, 0.32], [38, 42, 48]);
            for z in [-0.04, 0.08, 0.20] {
                block(mesh, [0., 0.282, z], [0.11, 0.022, 0.032], [198, 166, 88]);
            }
        }
        RainBoots => {
            // Pair of glossy weather Wellington boots with lugged rubber soles.
            let rubber = [[224, 178, 46], [58, 102, 74], [176, 52, 54]][ordinal % 3];
            for sx in [-0.18_f32, 0.18] {
                block(mesh, [sx, 0.03, -0.05], [0.22, 0.06, 0.42], [44, 46, 48]);
                block(mesh, [sx, 0.11, -0.07], [0.20, 0.12, 0.36], rubber);
                shape(
                    mesh,
                    [sx, 0.06, 0.05],
                    &[[0., 0.11, 0.11], [0.44, 0.12, 0.12], [0.54, 0.135, 0.135]],
                    rubber,
                );
            }
        }
        Umbrella => {
            // Slender rolled rain umbrella with brass cinch band & wooden J-hook handle.
            let cloth = [[142, 44, 52], [44, 68, 108], [48, 92, 68]][ordinal % 3];
            block(mesh, [0.06, 0.08, 0.], [0.64, 0.14, 0.14], cloth);
            block(
                mesh,
                [0.04, 0.08, 0.],
                [0.055, 0.155, 0.155],
                [202, 174, 96],
            );
            block(
                mesh,
                [0.42, 0.08, 0.],
                [0.10, 0.045, 0.045],
                [186, 192, 190],
            );
            block(mesh, [-0.33, 0.08, 0.], [0.16, 0.055, 0.055], WOOD);
            block(mesh, [-0.41, 0.08, 0.075], [0.055, 0.055, 0.16], WOOD);
            block(mesh, [-0.36, 0.08, 0.13], [0.11, 0.055, 0.055], WOOD);
        }
        BedLinens => {
            // Crisp tri-folded cotton sheet & quilted duvet stack with linen band.
            block(mesh, [0., 0.06, 0.], [0.84, 0.12, 0.58], [238, 236, 228]);
            block(mesh, [0., 0.18, 0.], [0.82, 0.11, 0.56], [192, 212, 224]);
            block(mesh, [0., 0.29, 0.], [0.80, 0.11, 0.54], [244, 242, 234]);
            block(mesh, [0., 0.18, 0.], [0.12, 0.36, 0.60], [166, 140, 106]);
        }
        LightBulb => {
            // Frosted glass LED/filament bulb resting on a small corrugated bulb carton.
            block(mesh, [0., 0.11, 0.], [0.36, 0.22, 0.36], [224, 196, 116]);
            shape(
                mesh,
                [0., 0.22, 0.],
                &[[0., 0.095, 0.095], [0.12, 0.095, 0.095]],
                [196, 166, 76],
            );
            shape(
                mesh,
                [0., 0.34, 0.],
                &[
                    [0., 0.09, 0.09],
                    [0.10, 0.17, 0.17],
                    [0.24, 0.19, 0.19],
                    [0.34, 0.12, 0.12],
                    [0.38, 0.03, 0.03],
                ],
                [246, 240, 210],
            );
        }
        BatteryPack => {
            // Blister backing card holding 4 copper-top cylindrical AA dry cells.
            block(mesh, [0., 0.026, 0.], [0.68, 0.052, 0.44], [46, 62, 84]);
            block(
                mesh,
                [0., 0.054, -0.15],
                [0.60, 0.012, 0.10],
                [224, 174, 54],
            );
            for i in 0..4 {
                let x = -0.21 + i as f32 * 0.14;
                shape(
                    mesh,
                    [x, 0.052, 0.05],
                    &[[0., 0.052, 0.052], [0.22, 0.052, 0.052]],
                    [42, 44, 48],
                );
                shape(
                    mesh,
                    [x, 0.272, 0.05],
                    &[[0., 0.052, 0.052], [0.095, 0.052, 0.052]],
                    [196, 122, 54],
                );
                shape(
                    mesh,
                    [x, 0.367, 0.05],
                    &[[0., 0.024, 0.024], [0.025, 0.024, 0.024]],
                    [192, 196, 194],
                );
            }
        }
        CastIronPan => {
            // Heavy matte seasoned cast-iron skillet with long handle & helper tab.
            let iron = [46, 48, 52];
            shape(
                mesh,
                [-0.08, 0., 0.],
                &[
                    [0., 0.29, 0.29],
                    [0.03, 0.32, 0.32],
                    [0.14, 0.34, 0.34],
                    [0.14, 0.29, 0.29],
                    [0.035, 0.27, 0.27],
                ],
                iron,
            );
            block(mesh, [0.30, 0.125, 0.], [0.30, 0.036, 0.078], iron);
            block(mesh, [-0.41, 0.125, 0.], [0.08, 0.036, 0.11], iron);
        }
        CutFlowers => {
            // Kraft-paper bouquet cone filled with greenery & vibrant seasonal blooms.
            shape(
                mesh,
                [0.; 3],
                &[[0., 0.11, 0.11], [0.16, 0.16, 0.16], [0.44, 0.25, 0.25]],
                [192, 162, 118],
            );
            shape(
                mesh,
                [0., 0.40, 0.],
                &[[0., 0.22, 0.22], [0.14, 0.28, 0.28], [0.22, 0.18, 0.18]],
                [68, 126, 62],
            );
            for (x, y, z, petal) in [
                (-0.11, 0.56, -0.06, [218, 62, 82]),
                (0.11, 0.58, -0.05, [242, 196, 54]),
                (0.0, 0.62, 0.09, [238, 228, 222]),
                (0.0, 0.54, -0.13, [178, 92, 186]),
            ] {
                shape(
                    mesh,
                    [x, y, z],
                    &[[0., 0.065, 0.065], [0.08, 0.085, 0.085], [0.12, 0.03, 0.03]],
                    petal,
                );
            }
        }
    }
    // Construct at a comfortable modelling scale; translation and uniform scale
    // leave face normals unchanged.
    for p in &mut mesh.positions[start..] {
        *p = (origin + Vec3::from_array(*p) * scale).to_array();
    }
}

// Pressed glass shoulder, rolled metal lid and a two-sided paper band.
// Keep the entire unit in the old stock pocket, including the label.
fn preserves(mesh: &mut Batch, ordinal: usize) {
    use std::f32::consts::{PI, TAU};
    const SIDES: usize = 16;
    const JAM: [u8; 3] = [147, 39, 29];
    const BERRY: [u8; 3] = [99, 24, 28];
    const INK: [u8; 3] = [82, 44, 37];
    const GOLD: [u8; 3] = [188, 123, 57];
    const CREAM: [u8; 3] = [240, 215, 165];
    // Height and radius in modelling units. Close pairs form a crimp
    // or a printed edge without an overlapping label or square cap.
    let rows = [
        (0., 0.205, BERRY),
        (0.019, 0.245, [109, 53, 29]),
        (0.049, 0.26, BERRY),
        (0.116, 0.26, JAM),
        (0.124, 0.262, INK),
        (0.129, 0.262, CREAM),
        (0.145, 0.262, CREAM),
        (0.152, 0.262, GOLD),
        (0.159, 0.262, CREAM),
        (0.322, 0.262, CREAM),
        (0.328, 0.262, GOLD),
        (0.334, 0.262, CREAM),
        (0.35, 0.262, CREAM),
        (0.355, 0.26, JAM),
        (0.402, 0.26, [171, 55, 30]),
        (0.431, 0.249, [162, 61, 30]),
        (0.46, 0.219, BERRY),
        (0.477, 0.219, INK),
        (0.482, 0.24, [126, 80, 38]),
        (0.495, 0.24, GOLD),
        (0.504, 0.234, [211, 165, 92]),
        (0.53, 0.234, [151, 93, 50]),
        (0.54, 0.221, [224, 181, 105]),
        (0.54, 0.198, GOLD),
        (0.533, 0.19, [157, 99, 48]),
    ];
    let turn = 0.11 * ((ordinal % 3) as f32 - 1.);
    let radial: [Vec3; SIDES] = std::array::from_fn(|i| {
        let (s, c) = (turn + TAU * i as f32 / SIDES as f32).sin_cos();
        Vec3::new(s, 0., c)
    });
    let base = mesh.positions.len() as u32;
    for (i, &(y, r, tint)) in rows.iter().enumerate() {
        let (y0, r0, _) = rows[i.saturating_sub(1)];
        let (y1, r1, _) = rows[(i + 1).min(rows.len() - 1)];
        for (col, dir) in radial.iter().enumerate() {
            mesh.positions.push((*dir * r + Vec3::Y * y).to_array());
            mesh.normals.push(
                (*dir * (y1 - y0) + Vec3::Y * (r0 - r1))
                    .normalize_or(Vec3::Y)
                    .to_array(),
            );
            let flute = if (20..=21).contains(&i) && col % 2 == 1 {
                0.77
            } else {
                1.
            };
            let mut rgba = ink(tint);
            for v in &mut rgba[..3] {
                *v *= flute;
            }
            mesh.colors.push(rgba);
            if i + 1 < rows.len() {
                let row = base + (i * SIDES) as u32;
                let a = row + col as u32;
                let b = row + ((col + 1) % SIDES) as u32;
                let n = SIDES as u32;
                mesh.indices.extend([a, b, b + n, a, b + n, a + n]);
            }
        }
    }
    let cap = |d: Vec3| (d * 0.19 + Vec3::Y * 0.533, ink([201, 145, 75]));
    mesh.triangle_fan_colors(&radial.map(cap), Vec3::Y);
    let mut bottom = radial.map(|d| (d * 0.205, ink(BERRY)));
    bottom.reverse();
    mesh.triangle_fan_colors(&bottom, Vec3::NEG_Y);
    // Tiny fruit and leaf, readable from both aisles. Keep each ink
    // shape against the band as its surface turns away from the viewer.
    for theta in [turn, turn + PI] {
        let (s, c) = theta.sin_cos();
        let normal = Vec3::new(s, 0., c);
        let mut stamp = |x: f32, y: f32, w: f32, h: f32, tilt: f32, z: f32, dye| {
            let outline: [_; 12] = std::array::from_fn(|i| {
                let (v, u) = (TAU * i as f32 / 12.).sin_cos();
                let (a, b) = (theta + (x + w * u) / 0.262).sin_cos();
                (Vec3::new(a * z, y + h * v + tilt * u, b * z), ink(dye))
            });
            mesh.triangle_fan_colors(&outline, normal);
        };
        stamp(0., 0.223, 0.055, 0.049, 0., 0.270, JAM);
        stamp(0.026, 0.282, 0.032, 0.012, 0.014, 0.270, [58, 92, 68]);
        stamp(-0.022, 0.235, 0.010, 0.015, -0.006, 0.272, CREAM);
    }
}

fn basketball(mesh: &mut Batch, ordinal: usize) {
    const RADIUS: f32 = 0.118;
    use std::f32::consts::{PI, TAU};
    let center = Vec3::Y * RADIUS;
    let turn = Quat::from_euler(EulerRot::YXZ, ordinal as f32 * 0.64, 0.35, 0.16);
    let at = |lat: f32, lon: f32| {
        let (a, c) = lat.sin_cos();
        let (b, d) = lon.sin_cos();
        center + turn * Vec3::new(c * d, a, c * b) * RADIUS
    };
    for row in 0_usize..10 {
        let a = PI * (row as f32 / 10.0 - 0.5);
        let b = a + PI / 10.0;
        for col in 0..20 {
            let u = TAU * col as f32 / 20.0;
            let v = u + TAU / 20.0;
            let tint = if (row + col).is_multiple_of(3) {
                [191, 88, 35]
            } else {
                [177, 75, 30]
            };
            mesh.face([at(a, u), at(b, u), at(b, v), at(a, v)], ink(tint));
        }
    }
    // Narrow channels mark the center and two intersecting longitudinal seams.
    let line = |basis: Quat, theta: f32, side: f32| {
        center + turn * basis * Vec3::new(theta.cos(), side, theta.sin()) * (RADIUS + 0.002)
    };
    for rotation in [
        Quat::IDENTITY,
        Quat::from_rotation_x(PI * 0.5),
        Quat::from_rotation_z(PI * 0.5),
    ] {
        for segment in 0..24 {
            let a = TAU * segment as f32 / 24.0;
            let b = a + TAU / 24.0;
            let p = |t, offset| line(rotation, t, offset);
            mesh.face(
                [p(a, -0.027), p(a, 0.027), p(b, 0.027), p(b, -0.027)],
                ink([51, 38, 31]),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandbox_world::stock::ItemStack;

    #[test]
    fn the_raised_shelves_fit_real_stock_and_follow_the_last_unit_to_the_hand() {
        use ItemKind::*;
        let case = DisplayCase::linen_bridge();
        let kit = Kit::builtin("survey").expect("standard kit");
        let items = [
            Spool,
            Beans,
            WinterCoat,
            Cloth,
            Detergent,
            BedLinens,
            OliveOil,
            CutFlowers,
            SteelStock,
            CastIronPan,
            MokaPot,
            Toothbrush,
            Umbrella,
            Basketball,
            LightBulb,
        ];
        for n in 0..=items.len() {
            let bin = StockContainer {
                at: worldgen::storeys::StoreyPosition {
                    point: worldgen::Point::new(0, 0),
                    level: 5,
                },
                role: PropRole::Shelf,
                room: RoomKind::Rest,
                facing: 2,
                stacks: items[..n]
                    .iter()
                    .map(|&item| ItemStack { item, quantity: 2 })
                    .collect(),
                wall_mounted: false,
                display_capacity: None,
                weight_limit: None,
            };
            let top = FittedTop::LinenBridge;
            let (mesh, fabric, _) =
                display_with_tray(&bin, &kit, None, false, false, None, Some(top));
            let mut regular = Batch::default();
            let mut cloth = Batch::default();
            for slot in 0..2 * n {
                let kind = items[slot / 2];
                let batch = if kind == Cloth {
                    &mut cloth
                } else {
                    &mut regular
                };
                let start = batch.positions.len();
                let grip = case.place(batch, kind, slot, 2 * n);
                let t = &case.decks[slot % 2];
                let mut bottom = f32::INFINITY;
                let mut highest = 0.0_f32;
                let (center, pitch) = shelf_layout::front_pocket(&case.layout, slot, 2 * n);
                for &[x, y, z] in &batch.positions[start..] {
                    bottom = bottom.min(y);
                    highest = highest.max(y);
                    assert!(
                        (center.x - x).abs() < pitch.x * 0.5
                            && (center.z - z).abs() < pitch.y * 0.5
                    );
                    assert!(y >= t.y && y <= t.y + t.room, "{kind:?} {y}");
                }
                assert!((bottom - t.y - 0.001).abs() < 1e-5);
                assert!((grip.y - (bottom + highest) * 0.5).abs() < 1e-5);
                if slot % 2 == 1 {
                    let piece = selected(top, &bin, kind).expect("selected unit");
                    let grip = piece.contact(kind).expect("material to grip");
                    let pad = grip.index;
                    if matches!(kind, Spool | Beans) && n <= 6 {
                        assert!(grip.thumb.is_some(), "{kind:?} rim at {n} stacks");
                        assert!(highest <= t.y + t.room - 0.022);
                    }
                    if let Some(thumb) = grip.thumb {
                        let unit = piece.geometry(kind).unwrap().0;
                        assert!(pad.y > thumb.y && pad.z > thumb.z && thumb.y >= bottom - 1e-6);
                        for p in [pad, thumb] {
                            assert!(closest(&unit, p).unwrap().distance(p) < 1e-5);
                        }
                    }
                    assert!(pad.z < -0.10, "{kind:?} inaccessible point {pad:?}");
                    assert_eq!(
                        piece.geometry(kind).unwrap().0.positions,
                        batch.positions[start..]
                    );
                    assert!(pad.y >= bottom - 1e-6 && pad.y <= highest + 1e-6);
                    assert!((pad.x - center.x).abs() < pitch.x * 0.5);
                    assert!((pad.z - center.z).abs() < pitch.y * 0.5);
                }
            }
            assert_eq!(mesh.positions, regular.positions);
            assert_eq!(fabric.positions, cloth.positions);
            assert!(selected(top, &bin, Bread).is_none());
        }
    }

    #[test]
    fn only_one_mesh_can_own_an_installed_surface_on_each_storey() {
        use crate::assembly_view::dressing::{Binding, Index};
        use worldgen::furnishing::service::WashFitting;
        let index = Index::default();
        let kit = Kit::builtin("survey").unwrap();
        let (mut wet, mut dry, mut combined, mut paired) = (0, 0, 0, 0);
        for (seed, visit) in [
            (42, "grid-suite"),
            (573114, "grid-bath"),
            (99173, "grid-shower"),
        ] {
            let args = format!("--region --visit {visit} --seed {seed} --kit survey --hour 7");
            let options =
                crate::Options::parse_args(args.split_whitespace().map(str::to_owned)).unwrap();
            let exp = crate::build_ordinary_expedition(&options).unwrap();
            let w = &exp.world;
            let plan = w.active_building_plan().expect("occupied floor plan");
            let binding = Binding::with_index(&index, true, w, plan).unwrap();
            let sandbox_world::WorldSource::Region(region) = w.worldgen() else {
                unreachable!()
            };
            for floor in &w.active_interior().unwrap().floors {
                let level = floor.level;
                let fixtures = region.floor_fixtures(plan, level);
                let furniture = Furnishings {
                    kit: &kit,
                    live: true,
                    venue: None,
                    school: None,
                    clinical: None,
                    dressing: Some(binding),
                    workshop: false,
                }
                .at_floor(level, Lod::Near);
                for f in &fixtures.washing {
                    if f.fitting == WashFitting::Combined {
                        combined += 1;
                    }
                    if let WashFitting::Tub { other } = f.fitting {
                        assert!(furniture.dressing.unwrap().installed_service(other));
                        paired += 1;
                    }
                }
                for slot in &floor.props {
                    let bath = fixtures
                        .washing
                        .iter()
                        .any(|s| s.side.at.point == slot.point);
                    if bath {
                        wet += 1;
                    } else if fixtures.counter_at(slot.point).is_some() {
                        dry += 1;
                    } else {
                        continue;
                    }
                    let mut parts = Batch::default();
                    let mut models = Vec::new();
                    assert!(
                        furniture.place(
                            &mut parts,
                            &mut models,
                            floor.cell(slot.point),
                            slot,
                            Vec3::ZERO
                        ),
                        "{seed} L{level} {slot:?}"
                    );
                    assert!(parts.positions.is_empty() && models.is_empty());
                }
            }
        }
        eprintln!(
            "single surface ownership: {wet} wet, {dry} kitchen, {combined} combined, {paired} tubs"
        );
        assert!(wet > 0 && dry > 0 && combined > 0 && paired > 0);
    }

    #[test]
    fn generated_outpost_shelves_use_the_same_support_as_their_inventory_in_both_kits() {
        let world = Sandbox::new(731);
        let entrance = world.first_outpost();
        let plan = world
            .buildings_in_chunk(entrance.chunk())
            .into_iter()
            .find(|p| p.id == entrance)
            .unwrap();
        let shelf = plan
            .props
            .iter()
            .find(|s| s.role == PropRole::Shelf)
            .unwrap();
        let chunk = shelf.point.chunk();
        let pos = ground(shelf.point) - ground(chunk.origin()) + Vec3::Y * FLOOR;
        for id in ["coastal", "survey"] {
            let mut assets = ViewAssets {
                kit: Kit::builtin(id).expect("built-in test kit"),
                ..ViewAssets::for_tests()
            };
            let legacy = BuildingGeometry::assemble(
                &plan,
                &world,
                chunk,
                Lod::Near,
                &assets.chunk_config(),
                (None, None),
                None,
            );
            assert!(
                legacy
                    .models
                    .iter()
                    .any(|p| p.origin == pos && p.role == Role::Shelf)
            );
            assets.live = Some(LiveAssets {
                upper_drapes: Default::default(),
                pottery: Default::default(),
                pottery_fittings: Default::default(),
                retail_signs: Default::default(),
                mill_steel: Default::default(),
                woodworks: Default::default(),
                metalworking: Default::default(),
                steam: Default::default(),
                steam_sprite: Default::default(),
                surfaces: Default::default(),
                substrate: None,
                orchard_print: Handle::default(),
                resident_fabrics: None,
                linen: Handle::default(),
            });
            let live = BuildingGeometry::assemble(
                &plan,
                &world,
                chunk,
                Lod::Near,
                &assets.chunk_config(),
                (None, None),
                None,
            );
            assert!(
                !live
                    .models
                    .iter()
                    .any(|p| p.origin == pos && p.role == Role::Shelf)
            );
            let room = plan
                .room_tiles
                .iter()
                .find(|(p, _)| *p == shelf.point)
                .unwrap()
                .1;
            let mut rack = Batch::default();
            assert!(assets.furnishings(&world, &plan).place(
                &mut rack,
                &mut Vec::new(),
                Some(FloorCellKind::Room(room)),
                shelf,
                pos
            ));
            assert!(
                live.interior
                    .positions
                    .windows(rack.positions.len())
                    .any(|p| p == rack.positions)
            );
            let empty = StockContainer {
                at: StoreyPosition {
                    level: 0,
                    point: shelf.point,
                },
                room,
                role: shelf.role,
                facing: shelf.facing,
                wall_mounted: false,
                display_capacity: None,
                weight_limit: None,
                stacks: Vec::new(),
            };
            let (trays, _, _) =
                display_with_tray(&empty, &assets.kit, None, false, false, None, None);
            let h = assets.kit.style(Role::Shelf).size[1];
            for deck in SHELF_DECKS {
                assert!(
                    rack.positions
                        .iter()
                        .any(|p| (p[1] - pos.y - h * deck).abs() < 1e-5)
                );
                assert!(
                    trays
                        .positions
                        .iter()
                        .any(|p| (p[1] - h * deck).abs() < 1e-5)
                );
            }
        }
    }

    #[test]
    fn shop_projection_a_sale_leaves_the_jars_where_they_were() {
        use ItemKind::{Bread, Preserves};
        use worldgen::regional::ShopDisplayKind;
        let kit = Kit::default();
        for kind in [ShopDisplayKind::MarketStall, ShopDisplayKind::ProduceIsland] {
            let mut reference = None;
            let mut seen = Vec::new();
            for bread in [3, 2, 1, 0, 1, 2, 3] {
                let mut stacks = vec![ItemStack {
                    item: Preserves,
                    quantity: 2,
                }];
                if bread > 0 {
                    let index = if bread == 1 { 1 } else { 0 };
                    stacks.insert(
                        index,
                        ItemStack {
                            item: Bread,
                            quantity: bread,
                        },
                    );
                }
                let bin = StockContainer {
                    at: StoreyPosition {
                        point: Point::new(-4, 5),
                        level: 0,
                    },
                    room: RoomKind::Retail,
                    role: PropRole::Table,
                    facing: 3,
                    wall_mounted: false,
                    display_capacity: Some(14),
                    weight_limit: None,
                    stacks,
                };
                let mut units = Vec::new();
                let ((other, _, _), last) = display_with_contact(
                    &bin,
                    &kit,
                    None,
                    false,
                    false,
                    None,
                    Some(FittedTop::ShopDisplay(kind)),
                    Some(&mut units),
                );
                assert_eq!(units.len(), usize::from(bread));
                assert_eq!(last, units.last().copied());
                assert_eq!(
                    last.map(|pose| pose.translation),
                    selected(FittedTop::ShopDisplay(kind), &bin, Bread)
                        .and_then(|unit| unit.contact(Bread))
                        .map(|grip| grip.index)
                );
                let jar = selected(FittedTop::ShopDisplay(kind), &bin, Preserves).unwrap();
                let single = jar.geometry(Preserves).unwrap().0;
                assert!(other.positions.len() >= 960);
                assert!(other.positions.ends_with(&single.positions));
                assert!(other.colors.ends_with(&single.colors));
                let kept = (
                    other.positions,
                    other.colors,
                    jar.contact(Preserves).unwrap(),
                );
                assert_eq!(&kept, reference.get_or_insert_with(|| kept.clone()));
                if seen.is_empty() {
                    seen = units.clone();
                }
                assert_eq!(&seen[..units.len()], &units);
                for roll in &units {
                    assert!(roll.scale.x > 0.62);
                    let back = roll.translation.z + 0.086 * roll.scale.z;
                    assert!(kept.0.iter().all(|p| p[2] > back));
                }
            }
        }
    }

    #[test]
    fn shop_projection_jam_lid_and_label_share_the_unit_and_fit_the_pocket() {
        for i in 0..3 {
            let mut jar = Batch::default();
            preserves(&mut jar, i);
            assert!(jar.positions.len() <= 520);
            assert_eq!(jar.positions.len(), jar.normals.len());
            assert_eq!(jar.positions.len(), jar.colors.len());
            for [x, y, z] in &jar.positions {
                assert!(x.hypot(*z) < 0.274 && (0.0..=0.541).contains(y));
            }
            for ids in jar.indices.chunks_exact(3) {
                let [a, b, c] =
                    std::array::from_fn(|k| Vec3::from_array(jar.positions[ids[k] as usize]));
                let n = (b - a).cross(c - a);
                let authored: Vec3 = ids
                    .iter()
                    .map(|&k| Vec3::from_array(jar.normals[k as usize]))
                    .sum();
                assert!(
                    n.dot(authored) > 1e-8,
                    "jar {:?} has inverted or collapsed face {ids:?}",
                    i
                );
            }
        }
    }

    #[test]
    fn each_stock_unit_disappears_but_the_empty_tray_and_sign_stay() {
        use ItemKind::*;
        let kit = Kit::default();
        let mut bin = StockContainer {
            at: StoreyPosition {
                point: Point::new(1, 2),
                level: 0,
            },
            room: RoomKind::Retail,
            role: PropRole::Shelf,
            facing: 3,
            wall_mounted: false,
            display_capacity: None,
            weight_limit: None,
            stacks: Vec::new(),
        };
        let (empty, _, rail) = display_with_tray(&bin, &kit, None, false, true, None, None);
        for item in [
            Bread,
            Preserves,
            Apple,
            Beans,
            Tea,
            Soap,
            Cloth,
            Notebook,
            Pencil,
            Spool,
            Nails,
            Wrench,
            Timber,
            DepositSlip,
            CoinRoll,
            AdmissionTicket,
            Popcorn,
            FilmCan,
            ReferenceBook,
            StonewareMug,
            Ham,
            Bacon,
            Egg,
            Orange,
            SaladGreens,
            Mushrooms,
            CoffeeGrounds,
            BrewedCoffee,
            OrangeJuice,
            PreparedBreakfast,
            ConvenienceSandwich,
            GamingHandheld,
            Toothbrush,
            MokaPot,
            Milk,
            Meat,
            Manure,
            FishFillet,
            PastaPack,
            CraftSoda,
            PastryBox,
            OliveOil,
            ColdMedicine,
            Shampoo,
            Detergent,
            WinterCoat,
            RainBoots,
            Umbrella,
            BedLinens,
            LightBulb,
            BatteryPack,
            CastIronPan,
            CutFlowers,
        ] {
            let mut previous = empty.positions.len();
            for quantity in 1..=24 {
                bin.stacks = vec![ItemStack { item, quantity }];
                let (mesh, fabric, sign) =
                    display_with_tray(&bin, &kit, None, false, true, None, None);
                assert_eq!(sign, rail);
                assert_eq!(fabric.positions.is_empty(), item != Cloth);
                if item == Cloth {
                    assert_eq!(
                        mesh.positions, empty.positions,
                        "only the dyed fabric contains cloth units"
                    );
                }
                assert!(
                    mesh.positions.len() + fabric.positions.len() > previous,
                    "{item:?} x{quantity}"
                );
                assert!(mesh.positions.iter().chain(&fabric.positions).all(|p| {
                    p.iter().all(|v| v.is_finite()) && p[0].abs() < 0.5 && p[2].abs() < 0.5
                }));
                previous = mesh.positions.len() + fabric.positions.len();
            }
        }
        bin.stacks.clear();
        let (depleted, fabric, sign) = display_with_tray(&bin, &kit, None, false, true, None, None);
        assert_eq!(depleted.positions, empty.positions);
        assert!(fabric.positions.is_empty());
        assert_eq!(sign, rail);
    }

    #[test]
    fn fitted_sales_shelf_reports_the_removable_instance_without_a_second_loaf() {
        let kit = Kit::default();
        let mut bin = StockContainer {
            at: StoreyPosition {
                point: Point::new(9, 6),
                level: 0,
            },
            room: RoomKind::Retail,
            role: PropRole::Shelf,
            facing: 3,
            wall_mounted: false,
            display_capacity: None,
            weight_limit: None,
            stacks: vec![ItemStack {
                item: ItemKind::Bread,
                quantity: 2,
            }],
        };
        let mut first = None;
        for count in (0..=2).rev() {
            bin.stacks[0].quantity = count;
            let mut rolls = Vec::new();
            let ((other, _, _), grip) = display_with_contact(
                &bin,
                &kit,
                None,
                false,
                false,
                None,
                Some(FittedTop::RetailSalesShelf),
                Some(&mut rolls),
            );
            assert_eq!(rolls.len(), usize::from(count));
            assert!(other.positions.is_empty());
            assert_eq!(grip, rolls.last().copied());
            if count == 2 {
                first = Some(rolls[0]);
                assert!(rolls[1].translation.y > rolls[0].translation.y);
            } else if count == 1 {
                assert_eq!(grip, first);
            } else {
                assert!(grip.is_none());
            }
        }
    }

    #[test]
    fn fitted_sales_shelf_projects_only_goods_on_the_authored_decks() {
        use super::super::super::retail_sales::{SUPPORT_DEPTH, SUPPORT_HEIGHTS, SUPPORT_WIDTH};

        let kit = Kit::default();
        let mut bin = StockContainer {
            at: StoreyPosition {
                point: Point::new(1, 2),
                level: 0,
            },
            room: RoomKind::Retail,
            role: PropRole::Shelf,
            facing: 3,
            wall_mounted: false,
            display_capacity: None,
            weight_limit: None,
            stacks: vec![],
        };
        let top = Some(FittedTop::RetailSalesShelf);
        let (empty, _, _) = display_with_tray(&bin, &kit, None, false, false, None, top);
        assert!(empty.positions.is_empty());
        bin.stacks.push(ItemStack {
            item: ItemKind::Notebook,
            quantity: 2,
        });
        let (goods, _, _) = display_with_tray(&bin, &kit, None, false, false, None, top);
        assert!(
            SUPPORT_HEIGHTS
                .into_iter()
                .all(|y| { goods.positions.iter().any(|p| (p[1] - y).abs() < 0.005) })
        );
        assert!(
            goods
                .positions
                .iter()
                .all(|p| { p[0].abs() < SUPPORT_WIDTH * 0.5 && p[2].abs() < SUPPORT_DEPTH * 0.5 })
        );
    }
}
