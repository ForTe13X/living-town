//! Carry a unit of medical stock from the regional road to an actual ward.
use super::super::venue_walk::{adjacent, follow, route, walk};
use sandbox_world::{Sandbox, stock::ItemKind};
use serde_json::{Value, json};
use std::time::Duration;
use worldgen::{
    Point, RoomKind,
    furnishing::SupplyFamily,
    regional::RegionalWorld,
    storeys::{DwellingPlan, FloorCellKind, FloorPlan, StoreyPosition},
};

pub(super) struct Approaches {
    public: Vec<Point>,
    receiving: Vec<Point>,
}

impl Approaches {
    pub(super) fn find(region: &RegionalWorld, entrance: Point) -> Option<Self> {
        let campus = region
            .medical_campuses()
            .iter()
            .find(|c| c.entrance == entrance)?;
        let public = campus
            .approaches
            .iter()
            .find(|a| a.door == entrance)
            .expect("public approach");
        let receiving = campus
            .approaches
            .iter()
            .find(|a| a.receiving && a.door != entrance)
            .expect("receiving approach");
        Some(Self {
            public: public.points.clone(),
            receiving: receiving.points.clone(),
        })
    }

    pub(super) fn start(&self) -> Point {
        self.receiving[0]
    }

    pub(super) fn receive(
        &self,
        world: &mut Sandbox,
        grade: &FloorPlan,
        checkpoint: &mut impl FnMut(&str, &Sandbox),
    ) -> (ItemKind, Value) {
        let enter = |world: &mut Sandbox,
                     path: &[Point],
                     label,
                     checkpoint: &mut dyn FnMut(&str, &Sandbox)| {
            assert_eq!(world.player(), path[0]);
            let close = path.len().saturating_sub(8);
            for (i, &next) in path.iter().enumerate().skip(1) {
                follow(world, &[next]);
                world.advance_time(Duration::from_millis(90));
                if i == close {
                    checkpoint(label, world);
                }
            }
        };
        enter(world, &self.receiving, "receiving-approach", checkpoint);
        checkpoint("receiving-door", world);
        let mut stores = world.active_stock();
        stores.sort_by_key(|c| {
            (
                c.at.point.x.abs_diff(world.player().x) + c.at.point.y.abs_diff(world.player().y),
                c.at,
            )
        });
        let region = match world.worldgen() {
            sandbox_world::WorldSource::Region(region) => region,
            _ => unreachable!(),
        };
        let (source, stack, to_shelf) = stores
            .into_iter()
            .find_map(|c| {
                if region.clinical_reserve(c.at) != Some(SupplyFamily::Medical) {
                    return None;
                }
                let item = c
                    .stacks
                    .into_iter()
                    .find(|s| s.item == ItemKind::Bandage || s.item == ItemKind::Antiseptic)?;
                let path = adjacent(c.at.point)
                    .into_iter()
                    .filter_map(|p| route(world, grade, p))
                    .min_by_key(Vec::len)?;
                Some((c.at, item, path))
            })
            .expect("reachable medical supplies from receiving");
        follow(world, &to_shelf);
        assert!(world.take_item(source, stack.item));
        checkpoint("receiving-stock", world);

        let public_door = *self.public.last().expect("connected public door");
        walk(world, grade, public_door);
        for &next in self.public.iter().rev().skip(1) {
            follow(world, &[next]);
            world.advance_time(Duration::from_millis(90));
        }
        checkpoint("public-road", world);
        enter(world, &self.public, "public-approach", checkpoint);
        checkpoint("public-entrance", world);
        (
            stack.item,
            json!({"source":source, "item":stack.item, "source_quantity_before":stack.quantity,
            "receiving_approach":self.receiving, "public_approach":self.public,"path_to_shelf":to_shelf}),
        )
    }
}

pub(super) fn deliver(
    world: &mut Sandbox,
    floor: &FloorPlan,
    ward: &DwellingPlan,
    item: ItemKind,
    checkpoint: &mut impl FnMut(&str, &Sandbox),
) -> Value {
    let (bin, path) = world
        .active_stock()
        .into_iter()
        .filter(|c| c.has_space() && ward.cells.binary_search(&c.at.point).is_ok())
        .find_map(|c| {
            let path = adjacent(c.at.point)
                .into_iter()
                .filter(|p| ward.cells.binary_search(p).is_ok())
                .filter_map(|p| route(world, floor, p))
                .min_by_key(Vec::len)?;
            Some((c, path))
        })
        .expect("patient room must have accessible bedside storage");
    follow(world, &path);
    let quantity = |stacks: &[sandbox_world::stock::ItemStack]| {
        stacks
            .iter()
            .find(|s| s.item == item)
            .map_or(0, |s| s.quantity)
    };
    let before = quantity(&bin.stacks);
    assert!(world.put_item(bin.at, item));
    let after = quantity(
        &world
            .active_stock()
            .into_iter()
            .find(|c| c.at == bin.at)
            .unwrap()
            .stacks,
    );
    assert_eq!(after, before + 1);
    checkpoint("ward-supplied", world);
    walk(world, floor, ward.entrance.point);
    json!({"destination":bin.at,"before":before,"after":after,"path_from_ward_door":path})
}

/// Finished floor cells at identical world scale for the plan comparison.
pub(super) fn floor_map(floor: &FloorPlan) -> Value {
    let min = Point::new(
        floor.cells.iter().map(|c| c.point.x).min().unwrap(),
        floor.cells.iter().map(|c| c.point.y).min().unwrap(),
    );
    let max = Point::new(
        floor.cells.iter().map(|c| c.point.x).max().unwrap(),
        floor.cells.iter().map(|c| c.point.y).max().unwrap(),
    );
    let mut rows = vec![];
    let mut named = 0;
    for y in min.y..=max.y {
        let mut row = String::new();
        for x in min.x..=max.x {
            row.push(match floor.cell(Point::new(x, y)) {
                None => ' ',
                Some(FloorCellKind::Wall) => '#',
                Some(FloorCellKind::Door) => '+',
                Some(FloorCellKind::Opening) => 'O',
                Some(FloorCellKind::Room(room)) => {
                    named += 1;
                    match room {
                        RoomKind::Ward => 'W',
                        RoomKind::Nursing => 'N',
                        RoomKind::Examination => 'E',
                        RoomKind::Storage => 'S',
                        RoomKind::Bath => 'B',
                        RoomKind::Reception => 'R',
                        RoomKind::Staff => 'T',
                        RoomKind::Circulation => '.',
                        _ => 'x',
                    }
                }
            });
        }
        rows.push(row);
    }
    json!({"level":floor.level,"min":min,"max":max,"named_cells":named,"rows":rows})
}

pub(super) fn reload_upper_landing(world: &Sandbox) -> StoreyPosition {
    let bytes = world.to_json().unwrap();
    let restored = Sandbox::from_json(&bytes).unwrap();
    assert_eq!(bytes, restored.to_json().unwrap());
    StoreyPosition {
        point: restored.player(),
        level: restored.player_level(),
    }
}
