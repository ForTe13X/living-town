//! Play the counter exchange, share food and follow a stock clerk.
use super::*;
use sandbox_world::stock::StockContainer;
use serde_json::{Value, json};
use std::time::{Instant, SystemTime};

const SHOTS: [&str; 4] = [
    "01-market-floor.png",
    "02-counter-stock.png",
    "03-market-neighbor.png",
    "04-market-worker.png",
];

#[derive(Resource)]
pub(crate) struct MarketDemo {
    stage: usize,
    elapsed: f32,
    started: SystemTime,
    drain: Option<Instant>,
    events: Vec<Value>,
    samples: Vec<Value>,
    sampled: u64,
    observed: Option<u64>,
}

impl Default for MarketDemo {
    fn default() -> Self {
        Self {
            stage: 0,
            elapsed: 0.,
            started: SystemTime::now(),
            drain: None,
            events: vec![],
            samples: vec![],
            sampled: 0,
            observed: None,
        }
    }
}
impl MarketDemo {
    pub(crate) fn finished(&self) -> bool {
        self.drain.is_some()
    }
}

fn bin_value(bin: &StockContainer) -> Value {
    json!({"at":bin.at, "room":format!("{:?}",bin.room), "surface":format!("{:?}",bin.role), "items":bin.stacks})
}
fn snapshot(world: &Sandbox) -> Value {
    json!({"player":world.player(), "level":world.player_level(), "tick":world.inhabitant_tick(),
        "carrying":world.inventory(), "meals":world.meals_eaten(),
        "fixtures":world.active_stock().iter().map(bin_value).collect::<Vec<_>>(),
        "residents":world.inhabitants()})
}
fn counter_camera(exp: &mut Expedition, close: bool) {
    let Some(bin) = exp.world.nearby_stock() else {
        return;
    };
    let goods = ground(bin.at.point);
    let front = (ground(exp.world.player()) - goods).normalize_or(Vec3::X);
    let side = Vec3::new(-front.z, 0., front.x);
    exp.studio_camera_offset = Some(front * 10. + side * 14. + Vec3::Y * 15.);
    exp.camera_focus = Some(goods + front * if close { 0.3 } else { 1. } + Vec3::Y * 0.65);
    exp.zoom = if close { 0.23 } else { 0.58 };
    exp.camera_snap = true;
}

fn exchange(world: &mut Sandbox, events: &mut Vec<Value>) -> Result<String, String> {
    let bin = world
        .nearby_stock()
        .ok_or("market counter is out of reach")?;
    let item = bin.stacks.first().ok_or("market counter is empty")?.item;
    let before = world.inventory();
    if !world.take_item(bin.at, item)
        || !world.put_item(bin.at, item)
        || world.inventory() != before
    {
        return Err("counter return failed to restore the player's inventory".into());
    }
    let restored = world.nearby_stock().ok_or("lost counter access")?;
    if restored != bin || !world.take_item(bin.at, item) {
        return Err("counter failed the stock round trip".into());
    }
    let mut eaten = None;
    if let Some(food) = world
        .nearby_stock()
        .and_then(|b| b.stacks.into_iter().find(|s| s.item.is_food()))
    {
        if !world.take_item(bin.at, food.item) || !world.eat_item(food.item) {
            return Err("could not consume food from the grocery counter".into());
        }
        eaten = Some(food.item);
    }
    events.push(json!({"action":"take_return_take", "fixture":bin.at, "item":item, "starting":bin.stacks, "after_return":restored.stacks,"eaten":eaten,"after":world.nearby_stock().map(|b|b.stacks),"bag":world.inventory()}));
    Ok(format!(
        "Packed one {}.{}",
        item.label().to_lowercase(),
        eaten.map_or(String::new(), |food| format!(
            " Ate one {}.",
            food.label().to_lowercase()
        ))
    ))
}

fn archive(exp: &Expedition, demo: &MarketDemo) -> Result<(), String> {
    save_world(&exp.world, &exp.save_path)?;
    let restored = load_world(&exp.save_path)?;
    let at_save = snapshot(&exp.world);
    if at_save != snapshot(&restored) {
        return Err("restored market state differs from the live world".into());
    }
    let report = json!({"seed":exp.world.seed(),"building":exp.world.active_building_plan().map(|p|p.id),"shots":SHOTS,"events":demo.events,"observations":demo.samples,"checkpoint":at_save,"restored":true});
    fs::write(
        exp.capture_dir.join("market-day.json"),
        serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<MarketDemo>()
        .add_systems(Update, advance.in_set(gameplay::ObserveWorld));
}

fn advance(
    mut commands: Commands,
    demo: Option<ResMut<MarketDemo>>,
    mut exp: ResMut<Expedition>,
    time: Res<Time>,
    mut exit: MessageWriter<AppExit>,
    mut observer: ResMut<gameplay::ObservedPerson>,
) {
    let Some(mut demo) = demo else {
        return;
    };
    if let Some(at) = demo.drain {
        if SHOTS
            .iter()
            .all(|s| finished_demo_capture(&exp.capture_dir.join(s), demo.started))
        {
            exit.write(AppExit::Success);
        } else if at.elapsed() > Duration::from_secs(45) {
            eprintln!("Market screenshots timed out.");
            exit.write(AppExit::error());
        }
        return;
    }
    let tick = exp.world.inhabitant_tick();
    if tick != demo.sampled {
        demo.sampled = tick;
        demo.samples.push(json!({"tick":tick,"people":exp.world.inhabitants(),"stock_revision":exp.world.stock_revision()}));
    }
    demo.elapsed += time.delta_secs();
    let result = step(&mut commands, &mut demo, &mut exp);
    observer.0 = demo.observed;
    if let Err(err) = result {
        eprintln!("Market visit failed: {err}");
        exit.write(AppExit::error());
    }
}

fn step(
    commands: &mut Commands,
    demo: &mut MarketDemo,
    exp: &mut Expedition,
) -> Result<(), String> {
    match demo.stage {
        0 => {
            counter_camera(exp, false);
            demo.events
                .push(json!({"action":"arrived","state":snapshot(&exp.world)}));
        }
        1 if demo.elapsed >= 2. => capture_frame(commands, exp, SHOTS[0]),
        2 if demo.elapsed >= 0.6 => {
            exp.status = exchange(&mut exp.world, &mut demo.events)?;
            counter_camera(exp, true);
        }
        3 if demo.elapsed >= 1.8 => capture_frame(commands, exp, SHOTS[1]),
        4 if demo.elapsed >= 0.6 => {
            exp.camera_focus = None;
            exp.studio_camera_offset = None;
            exp.zoom = 0.44;
            if let Some(bin) = exp.world.nearby_stock()
                && let Some(row) = bin.stacks.iter().find(|s| s.item.is_food())
            {
                exp.world.take_item(bin.at, row.item);
            }
            exp.status = "Walking over to the shop staff.".into();
        }
        5 => {
            let food = exp.world.inventory().into_iter().find(|s| s.item.is_food());
            let staff = exp.world.inhabitants();
            let player = exp.world.player();
            let mut reachable = staff
                .iter()
                .filter_map(|p| route(&exp.world, p.at.point, true).map(|r| (p, r)))
                .collect::<Vec<_>>();
            reachable.sort_by_key(|(p, r)| (p.hunger < 10, r.len(), p.id));
            let Some((person, path)) = reachable.into_iter().next() else {
                if demo.elapsed < 15. {
                    return Ok(());
                }
                return Err("no reachable worker on the sales floor".into());
            };
            if manhattan(player, person.at.point) != 1 {
                exp.path = path;
                if demo.elapsed > 30. {
                    return Err("could not approach staff".into());
                }
                return Ok(());
            }
            exp.path.clear();
            let given = food.is_some_and(|s| exp.world.offer_meal(person.id, s.item));
            if food.is_some() && !given && demo.elapsed < 20. {
                return Ok(());
            }
            exp.camera_focus =
                Some(ground(player).midpoint(ground(person.at.point)) + Vec3::Y * 0.7);
            exp.studio_camera_offset = Some(Vec3::new(13., 16., 15.));
            exp.zoom = 0.31;
            exp.camera_snap = true;
            exp.status = if given {
                format!("Shared lunch with {}.", person.name)
            } else {
                format!("On shift with {}.", person.name)
            };
            demo.events.push(json!({"action":"meet_worker","person":person.id,"at":player,"offered_food":given,"tick":exp.world.inhabitant_tick()}));
        }
        6 if demo.elapsed >= 1.2 => capture_frame(commands, exp, SHOTS[2]),
        7 if demo.elapsed >= 0.5 => {
            let people = exp.world.inhabitants();
            if people.is_empty() {
                return Err("no shop staff appeared".into());
            }
            let worker = people
                .iter()
                .find(|p| p.occupation == "Stock clerk")
                .or_else(|| people.first())
                .unwrap();
            demo.observed = Some(worker.id);
            let target = ground(worker.at.point);
            exp.camera_focus = Some(target + Vec3::Y * 0.65);
            exp.studio_camera_offset = Some(Vec3::new(13., 21., 15.));
            exp.zoom = 0.32;
            exp.camera_snap = true;
            exp.status = format!("{} / {}", worker.name, worker.occupation);
        }
        8 => {
            let people = exp.world.inhabitants();
            if let Some(worker) = people
                .iter()
                .find(|p| p.occupation == "Stock clerk")
                .or_else(|| people.first())
            {
                exp.camera_focus = Some(ground(worker.at.point) + Vec3::Y * 0.65);
                if demo.elapsed < 4.
                    || (worker.carrying.is_none() && worker.deliveries == 0 && demo.elapsed < 18.)
                {
                    return Ok(());
                }
                exp.status = format!("{} / {}", worker.name, worker.activity.label());
            }
            capture_frame(commands, exp, SHOTS[3]);
        }
        9 if demo.elapsed >= 1. => {
            if exp
                .world
                .inhabitants()
                .iter()
                .any(|p| p.occupation == "Stock clerk" && p.deliveries == 0)
                && demo.elapsed < 30.
            {
                return Ok(());
            }
            archive(exp, demo)?;
            demo.drain = Some(Instant::now());
        }
        _ => return Ok(()),
    }
    demo.stage += 1;
    demo.elapsed = 0.;
    Ok(())
}
