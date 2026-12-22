#![warn(clippy::unwrap_used)]

use super::{
    Activity, Address, Person, Site,
    paths::Paths,
    plan::{Duties, Plan, Station, identity, offset},
};
use crate::{
    Sandbox,
    bank::{BankCustomer, BankPhase, BankService, slip_counter},
    stock::ItemKind,
};
use std::collections::BTreeSet;
use worldgen::{Point, PropRole, RoomKind, furnishing::InteriorUse, regional::BankBranch};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Post {
    Teller(Point),
    Customer(Point),
}
impl Post {
    pub(super) fn counter(self) -> Point {
        match self {
            Post::Teller(p) | Post::Customer(p) => p,
        }
    }
}

/// Keep the public seat, counter face, teller side and forms approach free of
/// unrelated jobs. Officers and assistants use the actual back-office fixtures.
pub(super) fn roster(
    b: &BankBranch,
    primary: Duties,
    stations: &mut Vec<Station>,
    starts: &mut Vec<Point>,
    posts: &mut Vec<Duties>,
    cells: &BTreeSet<Point>,
) -> usize {
    starts.clear();
    posts.clear();
    let forms = slip_counter(b);
    let mut reserved = BTreeSet::from([b.customer, b.clerk, offset(forms.point, forms.facing)]);
    let waiting: Vec<_> = b
        .waiting_sofa
        .iter()
        .flat_map(|g| g.seats.iter().map(|&p| (p, g.facing)))
        .chain(b.waiting.iter().map(|s| (s.point, s.facing)))
        .collect();
    reserved.extend(waiting.iter().map(|&(p, f)| offset(p, f)));
    if let Some(o) = &b.office {
        reserved.extend(
            o.desk
                .iter()
                .chain(&o.secondary_desk)
                .chain(&o.visitor_table)
                .chain(&o.records)
                .chain([&o.shelf])
                .map(|s| offset(s.point, s.facing)),
        );
    }
    stations.retain(|s| {
        !reserved.contains(&s.stand)
            && !b
                .counter_run
                .iter()
                .chain(&b.public_counter)
                .chain(&b.terminal_files)
                .any(|p| p.point == s.fixture)
            && !waiting.iter().any(|&(p, _)| p == s.fixture)
            && b.office.as_ref().is_none_or(|o| o.shelf.point != s.fixture)
    });
    starts.push(b.clerk);
    posts.push(Duties {
        bank: Some(Post::Teller(b.teller.point)),
        use_: InteriorUse::Service,
        ..primary
    });
    for support in [false, true] {
        let station = stations
            .iter()
            .filter(|s| !starts.contains(&s.stand))
            .min_by_key(|s| {
                (
                    s.room
                        != if support {
                            RoomKind::Storage
                        } else {
                            RoomKind::Staff
                        },
                    s.role
                        != if support {
                            PropRole::DepositBox
                        } else {
                            PropRole::Table
                        },
                    s.fixture,
                    s.stand,
                )
            });
        if let Some(s) = station {
            starts.push(s.stand);
            posts.push(Duties {
                use_: InteriorUse::Meeting,
                support,
                ..primary
            });
        }
    }
    let staff = posts.len();
    if let Some(chair) = waiting
        .into_iter()
        .find(|&(p, f)| cells.contains(&offset(p, f)))
    {
        starts.push(offset(chair.0, chair.1));
        posts.push(Duties {
            bank: Some(Post::Customer(b.teller.point)),
            patron_seat: Some(chair),
            ..primary
        });
    }
    staff
}

fn walk(
    world: &Sandbox,
    plan: &Plan,
    p: &mut Person,
    occupied: &super::OccupiedGrid,
    goal: Point,
) -> bool {
    if p.point == goal {
        return true;
    }
    if let Some((_, f)) = Paths::from(world, plan, p.point, occupied).get(goal) {
        p.point = offset(p.point, f);
        p.facing = f;
        p.activity = Activity::Walking;
    } else {
        p.activity = Activity::Waiting;
    }
    false
}

pub(super) fn move_staff(
    world: &mut Sandbox,
    plan: &Plan,
    post: Post,
    p: &mut Person,
    occupied: &super::OccupiedGrid,
    tick: u64,
    owner: Option<BankCustomer>,
) {
    let Some(b) = plan.branch.as_ref() else {
        return;
    };
    if p.hold > 0 {
        p.hold -= 1;
        return;
    }
    let key = plan.key;
    if matches!(post, Post::Teller(_)) {
        if walk(world, plan, p, occupied, b.clerk) {
            p.facing = b.teller.facing;
            p.activity = Activity::Working;
        }
        return;
    }
    let Some(chair) = plan
        .posts
        .iter()
        .find(|d| d.bank == Some(post))
        .and_then(|d| d.patron_seat)
    else {
        return;
    };
    if p.jobs == 0 && tick % 32 >= 16 {
        p.jobs = 1;
    }
    // A paid visitor can leave the window and collect later. The waiting
    // customer keeps the public face clear while that claim is outstanding.
    let reserve_seat = owner == Some(BankCustomer::Player)
        || (p.parcel == Some(ItemKind::DepositSlip) && !roll_available(world, plan));
    if p.jobs == 0 || p.deliveries > 0 || reserve_seat {
        if walk(world, plan, p, occupied, offset(chair.0, chair.1)) {
            p.facing = (chair.1 + 2) % 4;
            p.activity = Activity::Resting;
        }
        return;
    }
    if p.parcel.is_none() && p.jobs == 1 {
        let paper = slip_counter(b);
        if walk(world, plan, p, occupied, offset(paper.point, paper.facing)) {
            p.facing = (paper.facing + 2) % 4;
            if world.withdraw_stock(
                key.building,
                key.at(paper.point),
                p.at(key),
                ItemKind::DepositSlip,
            ) {
                p.parcel = Some(ItemKind::DepositSlip);
                p.jobs = 2;
                p.activity = Activity::Working;
            }
        }
    } else if walk(world, plan, p, occupied, b.customer) {
        p.facing = (b.teller.facing + 2) % 4;
        p.activity = Activity::Waiting;
    }
}

fn roll_available(world: &Sandbox, plan: &Plan) -> bool {
    let Some(branch) = plan.branch.as_ref() else {
        return false;
    };
    world.fixture_has_item(plan.key.at(branch.teller.point), ItemKind::CoinRoll)
}

fn clerk(site: &Site) -> Option<usize> {
    site.duties
        .iter()
        .position(|d| matches!(d.bank, Some(Post::Teller(_))))
}
fn patron(site: &Site) -> Option<usize> {
    site.duties
        .iter()
        .position(|d| matches!(d.bank, Some(Post::Customer(_))))
}
fn finish(site: &mut Site, teller: usize) {
    if let Some(t) = site.people.get_mut(teller) {
        t.parcel = None;
        t.jobs = t.jobs.saturating_add(1);
        t.deliveries = t.deliveries.saturating_add(1);
    }
    site.bank_customer = None;
}

pub(super) fn serve(world: &mut Sandbox, plan: &Plan, site: &mut Site) {
    let Some(b) = plan.branch.as_ref() else {
        return;
    };
    let key = site.address;
    let Some(t) = clerk(site) else {
        return;
    };
    if t >= site.people.len() {
        return;
    }
    let patron = patron(site).filter(|&i| i < site.people.len());
    let patron_id = patron.map(|s| identity(world.seed(), key, s));
    let Some(owner) = site.bank_customer else {
        if let Some(i) = patron
            && site.people[t].deliveries < u32::MAX
            && site.people[i].point == b.customer
            && site.people[i].parcel == Some(ItemKind::DepositSlip)
            && site.people[t].point == b.clerk
            && roll_available(world, plan)
        {
            site.bank_customer = patron_id.map(BankCustomer::Resident);
            site.people[t].hold = 4;
        }
        return;
    };
    if site.people[t].point != b.clerk {
        return;
    }
    let prepared = site.people[t].parcel == Some(ItemKind::CoinRoll);
    let present = match owner {
        BankCustomer::Player => key.visitor_here(world, b.customer),
        BankCustomer::Resident(id) => {
            Some(id) == patron_id && patron.is_some_and(|i| site.people[i].point == b.customer)
        }
    };
    if !present {
        if !prepared {
            site.bank_customer = None;
        }
        return;
    }
    if site.people[t].hold > 0 {
        return;
    }
    if prepared {
        if matches!(owner, BankCustomer::Resident(_)) {
            if let Some(customer) = patron.and_then(|i| site.people.get_mut(i)) {
                customer.parcel = Some(ItemKind::CoinRoll);
                customer.deliveries = 1;
                customer.activity = Activity::Working;
            }
            finish(site, t);
        }
    } else if world.exchange_bank_slip(
        key.building,
        key.at(b.teller.point),
        key.at(b.clerk),
        owner == BankCustomer::Player,
    ) {
        if let BankCustomer::Resident(_) = owner
            && let Some(customer) = patron.and_then(|i| site.people.get_mut(i))
        {
            debug_assert_eq!(customer.parcel, Some(ItemKind::DepositSlip));
            customer.parcel = None;
        }
        site.people[t].parcel = Some(ItemKind::CoinRoll);
        site.people[t].hold = 4;
        site.people[t].activity = Activity::Working;
    } else {
        site.bank_customer = None;
    }
}

pub(super) fn valid(seed: u64, plan: &Plan, site: &Site) -> bool {
    let Some(t) = clerk(site) else {
        return site.bank_customer.is_none();
    };
    let Some(till) = site.people.get(t) else {
        return false;
    };
    let Some(b) = plan.branch.as_ref() else {
        return false;
    };
    if till.jobs != till.deliveries || (till.parcel.is_some() && till.point != b.clerk) {
        return false;
    }
    if !matches!(till.parcel, None | Some(ItemKind::CoinRoll))
        || (till.parcel.is_some() && site.bank_customer.is_none())
    {
        return false;
    }
    let Some(i) = patron(site) else {
        return !matches!(site.bank_customer, Some(BankCustomer::Resident(_)));
    };
    let Some(customer) = site.people.get(i) else {
        return false;
    };
    let prepared =
        site.bank_customer == Some(BankCustomer::Resident(identity(seed, site.address, i)));
    if matches!(site.bank_customer, Some(BankCustomer::Resident(_))) && !prepared {
        return false;
    }
    if prepared {
        till.point == b.clerk
            && customer.point == b.customer
            && customer.jobs == 2
            && customer.deliveries == 0
            && customer.parcel
                == if till.parcel.is_some() {
                    None
                } else {
                    Some(ItemKind::DepositSlip)
                }
    } else {
        matches!(
            (customer.deliveries, customer.jobs, customer.parcel),
            (0, 0 | 1, None)
                | (0, 2, Some(ItemKind::DepositSlip))
                | (1, 2, Some(ItemKind::CoinRoll))
        ) && customer.deliveries <= till.deliveries
    }
}

impl Sandbox {
    pub fn bank_service(&self) -> Option<BankService> {
        let b = crate::bank::branch(self.worldgen(), self.active_building_plan()?.id)?;
        let key = Address {
            building: b.building,
            level: b.level,
            home: None,
        };
        if self.player_level() != b.level {
            return None;
        }
        let site = self.life.sites.get(self.life.index(key).ok()?)?;
        let t = clerk(site)?;
        let teller = site.people.get(t)?;
        Some(BankService {
            counter: key.at(b.teller.point),
            staff: key.at(b.clerk),
            customer_side: key.at(b.customer),
            teller: identity(self.seed(), key, t),
            customer: site.bank_customer,
            phase: match (site.bank_customer, teller.parcel) {
                (None, _) => BankPhase::Idle,
                (_, None) => BankPhase::Requested,
                _ => BankPhase::Ready,
            },
            completed: teller.deliveries,
            has_rolls: self.fixture_has_item(key.at(b.teller.point), ItemKind::CoinRoll),
        })
    }
    /// Queue one already-held form at the public face. Items remain with the
    /// customer until a teller can actually make the exchange.
    pub fn request_bank_service(&mut self) -> bool {
        if !self.activity.is_free() {
            return false;
        }
        let Some(s) = self.bank_service() else {
            return false;
        };
        let Some(key) = Address::current(self) else {
            return false;
        };
        if s.completed == u32::MAX
            || s.phase != BankPhase::Idle
            || !key.visitor_here(self, s.customer_side.point)
            || !self
                .inventory()
                .iter()
                .any(|i| i.item == ItemKind::DepositSlip)
            || !s.has_rolls
        {
            return false;
        }
        let Ok(i) = self.life.index(key) else {
            return false;
        };
        let Some(site) = self.life.sites.get_mut(i) else {
            return false;
        };
        let Some(t) = clerk(site) else {
            return false;
        };
        let Some(teller) = site.people.get_mut(t) else {
            return false;
        };
        teller.hold = 4;
        site.bank_customer = Some(BankCustomer::Player);
        true
    }
    pub fn collect_bank_service(&mut self) -> bool {
        if !self.activity.is_free() {
            return false;
        }
        let Some(s) = self.bank_service() else {
            return false;
        };
        let Some(key) = Address::current(self) else {
            return false;
        };
        let Ok(i) = self.life.index(key) else {
            return false;
        };
        let Some(site) = self.life.sites.get(i) else {
            return false;
        };
        let Some(t) = clerk(site) else {
            return false;
        };
        let Some(teller_pos) = site.people.get(t).map(|p| p.at(key)) else {
            return false;
        };
        if s.phase != BankPhase::Ready
            || s.customer != Some(BankCustomer::Player)
            || !key.visitor_here(self, s.customer_side.point)
            || teller_pos != s.staff
            || !self.receive_bank_roll()
        {
            return false;
        }
        let Some(site) = self.life.sites.get_mut(i) else {
            return false;
        };
        finish(site, t);
        true
    }
}
