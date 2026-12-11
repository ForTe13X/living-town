//! Arrangements that fit the unused rear-left patch of a signed living cabinet.
use crate::{Point, PropRole, design::DesignSchool, furnishing::seating::SeatingGroup};

use super::{
    LivingDecor, LivingDecorKind, LivingDecorMount, LivingFinishTier, LivingLayout, LivingRoomPlan,
    RoomFit, distance, step,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum LivingCompositionKind {
    Reading,
    Catchall,
    Stoneware,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct LivingComposition {
    pub kind: LivingCompositionKind,
    pub school: DesignSchool,
    /// Two authored colorways for each arrangement and design tradition.
    pub tone: u8,
}

impl LivingComposition {
    pub const fn scene_index(self) -> usize {
        let school = match self.school {
            DesignSchool::ArtsAndCrafts => 0,
            DesignSchool::ArtDeco => 1,
            DesignSchool::Bauhaus => 2,
        };
        let kind = match self.kind {
            LivingCompositionKind::Reading => 0,
            LivingCompositionKind::Catchall => 1,
            LivingCompositionKind::Stoneware => 2,
        };
        school * 6 + kind * 2 + self.tone as usize
    }
}

pub(super) fn fit(
    room: &RoomFit<'_>,
    plan: &LivingRoomPlan,
    school: DesignSchool,
    draw: u64,
    seats: &[SeatingGroup],
    clear: impl Fn(Point) -> bool,
) -> Option<LivingDecor> {
    if plan.tier == LivingFinishTier::Serviceable && !(draw >> 8).is_multiple_of(3) {
        return None;
    }
    let contact = seats
        .iter()
        .filter_map(|seat| {
            let point = seat.side_table.filter(|&p| clear(p))?;
            let use_distance = plan
                .contacts
                .iter()
                .filter(|c| {
                    c.fixture.role == PropRole::Chair && seat.seats.contains(&c.fixture.point)
                })
                .map(|c| distance(point, c.fixture.point))
                .min()?;
            let cabinet = plan.contacts.iter().find(|c| {
                c.fixture.point == point
                    && c.fixture.role == PropRole::Table
                    && c.fixture.facing == seat.facing
                    && c.stand == step(point, seat.facing)
            })?;
            Some((
                (
                    use_distance,
                    cabinet.route.len(),
                    room.rank(point, 0x277a_5cfd),
                    point,
                ),
                cabinet,
            ))
        })
        .min_by_key(|&(priority, _)| priority)?
        .1;
    let point = contact.fixture.point;
    let has_bookshelf = plan
        .contacts
        .iter()
        .any(|c| c.fixture.role == PropRole::Shelf && distance(contact.stand, c.stand) <= 3);
    let variety = room.rank(point, 0x277a_5cfe) % 3;
    let kind = match plan.layout {
        LivingLayout::Reading => LivingCompositionKind::Reading,
        LivingLayout::Dining => LivingCompositionKind::Stoneware,
        LivingLayout::Media | LivingLayout::Conversation if has_bookshelf && variety == 0 => {
            LivingCompositionKind::Reading
        }
        LivingLayout::Conversation if variety == 1 => LivingCompositionKind::Stoneware,
        LivingLayout::Media | LivingLayout::Conversation => LivingCompositionKind::Catchall,
    };
    Some(LivingDecor {
        kind: LivingDecorKind::Composition(LivingComposition {
            kind,
            school,
            tone: (room.rank(point, 0x277a_5cff) & 1) as u8,
        }),
        mount: LivingDecorMount::Surface {
            support: contact.fixture,
            offset_mm: [-205, 120],
        },
    })
}
