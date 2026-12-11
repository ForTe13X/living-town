use super::*;

/// Short, interruptible hand action on a high wooden ledge. Inventory changes at completion.
pub(crate) struct WallTransfer {
    direction: StockTransfer,
    fixture: StoreyPosition,
    stand: StoreyPosition,
    building: Point,
    item: ItemKind,
    started: u64,
    phase: f32,
    duration: f32,
}

impl WallTransfer {
    pub(super) fn start(
        exp: &mut Expedition,
        direction: StockTransfer,
        bin: &StockContainer,
        item: ItemKind,
    ) -> bool {
        if exp.wall_transfer.is_some() || exp.plant_motion.is_some() {
            return false;
        }
        let world = &exp.world;
        let available = match direction {
            StockTransfer::Take => bin.stacks.iter().any(|s| s.item == item && s.quantity != 0),
            StockTransfer::Return => {
                bin.can_hold_one(item) && world.inventory().iter().any(|s| s.item == item)
            }
        };
        if !available {
            return false;
        }
        let Some(building) = world.active_building_plan().map(|b| b.id) else {
            return false;
        };
        let stand = StoreyPosition {
            point: world.player(),
            level: world.player_level(),
        };
        // A neutral bag-to-fixture action costs 50 units per weight, capped at weight 3.
        // At nominal speed the action clock advances 0.8 units per sixtieth of a second.
        let units = 50.0 * (f32::from(item.weight_hundredths()) / 100.0).min(3.0);
        let duration = units / (0.8 * 60.0) / sandbox_world::WORLD_TICK.as_secs_f32();
        if let Some(local) = assembly_view::wall_shelf_grip(world, bin.at, item) {
            let relative = local
                + Vec3::new(
                    (bin.at.point.x - stand.point.x) as f32,
                    0.,
                    (bin.at.point.y - stand.point.y) as f32,
                );
            exp.shelf_reach = Some(explorer_figure::ShelfReach::mounted(
                world, relative, bin, duration,
            ));
        }
        exp.wall_transfer = Some(Self {
            direction,
            fixture: bin.at,
            stand,
            building,
            item,
            started: world.inhabitant_tick(),
            phase: world.tick_fraction(),
            duration,
        });
        sound(
            exp,
            match direction {
                StockTransfer::Take => footfall_audio::Cue::WoodShelf,
                StockTransfer::Return => footfall_audio::Cue::BagRustle,
            },
        );
        true
    }
}

pub(super) fn finish(exp: &mut Expedition) {
    let Some(work) = &exp.wall_transfer else {
        return;
    };
    let world = &exp.world;
    if world.player() != work.stand.point
        || world.player_level() != work.stand.level
        || world
            .active_building_plan()
            .is_none_or(|b| b.id != work.building)
    {
        exp.wall_transfer = None;
        exp.shelf_reach = None;
        exp.status = "Stepped away from the shelf.".into();
        return;
    }
    let elapsed = world.inhabitant_tick().saturating_sub(work.started) as f32
        + world.tick_fraction()
        - work.phase;
    if elapsed < work.duration {
        return;
    }
    let work = exp.wall_transfer.take().unwrap();
    let changed = match work.direction {
        StockTransfer::Take => exp.world.take_item(work.fixture, work.item),
        StockTransfer::Return => exp.world.put_item(work.fixture, work.item),
    };
    exp.status = if changed {
        let (word, cue) = match work.direction {
            StockTransfer::Take => ("Took", footfall_audio::Cue::BagRustle),
            StockTransfer::Return => ("Returned", footfall_audio::Cue::WoodShelf),
        };
        sound(exp, cue);
        format!("{word} one {}.", work.item.label().to_lowercase())
    } else {
        "The shelf contents changed.".into()
    };
}
