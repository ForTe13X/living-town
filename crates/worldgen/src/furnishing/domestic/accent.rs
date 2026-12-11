//! Choose bedroom furniture finishes on the original signed slots and contacts.

use std::collections::BTreeSet;

use super::{
    BedroomContactKind, BedroomFinishTier, BedroomSize, DomesticBedroomPlan, DomesticRole,
    reachable, step,
};
use crate::{
    BuildingPlan, Point, PropRole, PropSlot, RoomKind,
    design::DesignSchool,
    furnishing::activity::{ActivityRole, activity_groups},
    regional::{DOMESTIC_ACCENT_REGION_GENERATOR_VERSION, RegionalWorld},
    sample,
    storeys::{FloorCellKind, FloorPlan},
};

const FIXTURE: u64 = 0x811e_9d6c_f73a_2b45;
const FORM: u64 = 0x2f94_405f_ebc6_a2da;
const TONE: u64 = 0x73c1_5870_8cbb_5eaf;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum BedroomAccentRole {
    FloorLamp,
    Nightstand,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum BedroomAccentUse {
    Bedside,
    Writing,
    Ambient,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BedroomAccent {
    pub point: Point,
    pub facing: u8,
    pub role: BedroomAccentRole,
    pub use_kind: BedroomAccentUse,
    pub school: DesignSchool,
    /// Floor lamp: 0 upright, 1 directional. Nightstand: 0 open, 1 enclosed.
    pub form: u8,
    pub tone: u8,
    /// Existing operating square served by this fixture, when one is signed.
    pub contact: Option<Point>,
}

impl BedroomAccent {
    /// Index into either role's two forms and two tones per design school.
    pub const fn scene_index(self) -> usize {
        let school = match self.school {
            DesignSchool::ArtsAndCrafts => 0,
            DesignSchool::ArtDeco => 1,
            DesignSchool::Bauhaus => 2,
        };
        school * 4 + self.form as usize * 2 + self.tone as usize
    }
}

/// Resolve render-ready accents in existing fitted private bedrooms.
pub fn bedroom_accents(
    world: &RegionalWorld,
    building: &BuildingPlan,
    floor: &FloorPlan,
) -> Vec<BedroomAccent> {
    if world.version() < DOMESTIC_ACCENT_REGION_GENERATOR_VERSION {
        return Vec::new();
    }
    let rooms = building.domestic_rooms(floor.level);
    if !rooms.iter().any(|room| room.bedroom.is_some()) {
        return Vec::new();
    }
    let school = world.design_school_at(building.id);
    let occupied: BTreeSet<_> = floor
        .props
        .iter()
        .map(|p| p.point)
        .chain(rooms.iter().flat_map(|room| {
            room.fixtures
                .iter()
                .flat_map(|f| f.footprint.iter().copied())
        }))
        .collect();
    let mut accents = Vec::new();
    for room in rooms {
        let Some(bedroom) = &room.bedroom else {
            continue;
        };
        let suite_key = sample(world.seed(), FIXTURE, building.id.x, building.id.y);
        let suite_key = sample(
            suite_key,
            u64::from(floor.level as u8),
            room.anchor.x,
            room.anchor.y,
        );
        let cells: BTreeSet<_> = bedroom
            .zones
            .iter()
            .flat_map(|zone| zone.cells.iter().copied())
            .collect();
        let slots: Vec<_> = floor
            .props
            .iter()
            .filter(|slot| cells.contains(&slot.point))
            .collect();
        let context = SuiteAccent {
            school,
            suite_key,
            bedroom,
        };
        if slots.iter().any(|slot| slot.role == PropRole::Lamp) {
            let tasks = contacts(building, floor, bedroom, &cells, &slots, &occupied);
            for lamp in slots.into_iter().filter(|slot| {
                slot.role == PropRole::Lamp
                    && floor.cell(slot.point) == Some(FloorCellKind::Room(RoomKind::Rest))
            }) {
                let task = nearby_task(lamp.point, bedroom, &tasks);
                accents.push(context.choose(
                    lamp.point,
                    lamp.facing,
                    BedroomAccentRole::FloorLamp,
                    task.map_or(BedroomAccentUse::Ambient, |t| t.use_kind),
                    task.map(|t| t.approach),
                ));
            }
        }
        for stand in room
            .fixtures
            .iter()
            .filter(|f| f.role == DomesticRole::Nightstand)
        {
            let contact = bedroom
                .contacts
                .iter()
                .find(|c| c.kind == BedroomContactKind::Nightstand && c.fixture == stand.point)
                .map(|c| c.stand);
            if contact.is_some() {
                accents.push(context.choose(
                    stand.point,
                    stand.facing,
                    BedroomAccentRole::Nightstand,
                    BedroomAccentUse::Bedside,
                    contact,
                ));
            }
        }
    }
    accents.sort_unstable_by_key(|accent| (accent.point, accent.role));
    accents
}

struct SuiteAccent<'a> {
    school: DesignSchool,
    suite_key: u64,
    bedroom: &'a DomesticBedroomPlan,
}

impl SuiteAccent<'_> {
    fn choose(
        &self,
        point: Point,
        facing: u8,
        role: BedroomAccentRole,
        use_kind: BedroomAccentUse,
        contact: Option<Point>,
    ) -> BedroomAccent {
        let chance_of_second_form = match role {
            BedroomAccentRole::FloorLamp => match use_kind {
                BedroomAccentUse::Writing => 8,
                BedroomAccentUse::Bedside => 2,
                BedroomAccentUse::Ambient => 4,
            },
            BedroomAccentRole::Nightstand => match self.bedroom.size {
                BedroomSize::Compact => 3,
                BedroomSize::Standard => 5,
                BedroomSize::Generous => 7,
            },
        };
        let key = self.suite_key ^ u64::from(role as u8);
        let form = u8::from(sample(key, FORM, point.x, point.y) % 10 < chance_of_second_form);
        let darker_weight = match self.bedroom.tier {
            BedroomFinishTier::Serviceable => 3,
            BedroomFinishTier::Refined => 4,
            BedroomFinishTier::Premium => 5,
        };
        let tone = u8::from(sample(key, TONE, point.x, point.y) % 8 < darker_weight);
        BedroomAccent {
            point,
            facing,
            role,
            use_kind,
            school: self.school,
            form,
            tone,
            contact,
        }
    }
}

#[derive(Clone, Copy)]
struct TaskContact {
    fixture: Point,
    approach: Point,
    use_kind: BedroomAccentUse,
}

fn contacts(
    building: &BuildingPlan,
    floor: &FloorPlan,
    bedroom: &DomesticBedroomPlan,
    cells: &BTreeSet<Point>,
    slots: &[&PropSlot],
    occupied: &BTreeSet<Point>,
) -> Vec<TaskContact> {
    let mut tasks = bedroom
        .contacts
        .iter()
        .filter(|c| {
            matches!(
                c.kind,
                BedroomContactKind::Bed | BedroomContactKind::Nightstand
            )
        })
        .map(|c| TaskContact {
            fixture: c.fixture,
            approach: c.stand,
            use_kind: BedroomAccentUse::Bedside,
        })
        .collect::<Vec<_>>();
    let reachable = reachable(floor, bedroom.threshold.inside, occupied);
    let mut add_desk = |fixture, approach| {
        if cells.contains(&fixture)
            && cells.contains(&approach)
            && reachable.contains(&approach)
            && same_subroom(bedroom, fixture, approach)
        {
            tasks.push(TaskContact {
                fixture,
                approach,
                use_kind: BedroomAccentUse::Writing,
            });
        }
    };
    for desk in activity_groups(building, floor.level)
        .flat_map(|g| &g.fixtures)
        .filter(|f| matches!(f.role, ActivityRole::LampDesk | ActivityRole::ComputerDesk))
    {
        add_desk(desk.point, desk.approach);
    }
    for table in slots.iter().filter(|slot| slot.role == PropRole::Table) {
        let approach = step(table.point, table.facing);
        if floor.edge_between(table.point, approach).is_none()
            && slots.iter().any(|chair| {
                let seat_approach = step(chair.point, chair.facing);
                chair.role == PropRole::Chair
                    && distance(table.point, chair.point) <= 2
                    && same_subroom(bedroom, table.point, chair.point)
                    && same_subroom(bedroom, chair.point, seat_approach)
                    && reachable.contains(&seat_approach)
                    && floor.edge_between(chair.point, seat_approach).is_none()
            })
        {
            add_desk(table.point, approach);
        }
    }
    tasks
}

fn nearby_task(
    lamp: Point,
    bedroom: &DomesticBedroomPlan,
    tasks: &[TaskContact],
) -> Option<TaskContact> {
    tasks
        .iter()
        .copied()
        .filter(|task| same_subroom(bedroom, lamp, task.fixture))
        .filter_map(|task| {
            let distance = distance(lamp, task.fixture);
            let reach = if task.use_kind == BedroomAccentUse::Writing {
                3
            } else {
                2
            };
            (distance <= reach).then_some((
                distance,
                task.use_kind,
                task.fixture,
                task.approach,
                task,
            ))
        })
        .min_by_key(|&(distance, kind, fixture, approach, _)| (distance, kind, fixture, approach))
        .map(|(_, _, _, _, task)| task)
}

fn same_subroom(bedroom: &DomesticBedroomPlan, first: Point, second: Point) -> bool {
    bedroom.subdivision.as_ref().is_none_or(|suite| {
        suite.rooms.iter().any(|room| {
            room.cells.binary_search(&first).is_ok() && room.cells.binary_search(&second).is_ok()
        })
    })
}

fn distance(a: Point, b: Point) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}
