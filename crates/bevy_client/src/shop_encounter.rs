//! This is a short-lived view of one completed transaction. It owns no food,
//! balances or future actions. Leaving, loading or dismissing it is safe.
#[path = "shop_walk.rs"]
pub(crate) mod walk;
use crate::Expedition;
use bevy::prelude::*;
use sandbox_world::{Sandbox, inhabitants::MealReply};
use worldgen::storeys::StoreyPosition;

#[derive(Default)]
pub(crate) struct Conversation {
    focus: Option<(StoreyPosition, u64)>,
    notify_menu: bool,
    pub(super) beat: Option<Exchange>,
}

pub(super) const DURATION: f32 = 3.55;
pub(super) const CAN_REPEAT: f32 = 2.68;
/// Seconds after the offer at which the last hand returns to its idle curl.
pub(super) const GRIP_RELAXED: f32 = 3140. / 1000.;

#[derive(Clone, Debug)]
pub(super) struct Exchange {
    pub id: u64,
    pub name: String,
    pub reply: MealReply,
    pub at: StoreyPosition,
    pub elapsed: f32,
    start_turn: f32,
    // Only the movement that was still finishing when this offer began.
    // No second command, inventory item or audio cue survives here.
    previous: Option<(MealReply, f32)>,
    tick: u64,
}

/// Shared blocking for a greeting and the transaction it may lead to.
/// A glance started by the resident may aim the head, never the camera.
#[derive(Clone, Copy)]
pub(crate) struct Facing<'a> {
    pub id: u64,
    pub at: StoreyPosition,
    pub elapsed: f32,
    pub offer: Option<&'a Exchange>,
    pub active: bool,
    keep_turn: bool,
    declines: bool,
    reply: Option<(f32, bool)>,
    pub hand: Option<f32>,
}

impl<'a> Facing<'a> {
    pub(crate) fn sample(e: &'a Expedition) -> Option<Self> {
        if !e.is_archviz() || !e.ordinary_play || e.proc_interior.is_some() {
            return None;
        }
        if let Some(b) = e.bread.beat.as_ref() {
            return Some(Self {
                id: b.id,
                at: b.at,
                elapsed: b.elapsed,
                offer: Some(b),
                active: true,
                keep_turn: e.visit.open(),
                declines: false,
                reply: None,
                hand: None,
            });
        }
        let (n, t, active) = e.visit.listener()?;
        Some(Self {
            id: n.id,
            at: n.at,
            elapsed: t,
            offer: None,
            active,
            keep_turn: active,
            declines: e.visit.personal_line().is_some_and(|(r, _)| {
                r.answer != sandbox_world::inhabitants::bonds::Answer::Welcome
            }),
            reply: e.visit.reply(),
            hand: e.visit.hold(),
        })
    }

    pub(crate) fn glance_at_hands(self, receiving: bool) -> f32 {
        self.hand.map_or(0., |t| {
            if receiving {
                window(t, 0.26, 0.44, 1.05, 1.36)
            } else {
                window(t, 0.15, 0.34, 0.81, 1.13)
            }
        })
    }

    pub(crate) fn body(self) -> f32 {
        if let Some(b) = self.offer {
            if self.keep_turn && b.elapsed > 2.80 {
                1.
            } else {
                b.body()
            }
        } else {
            smooth(self.elapsed, 0., 0.48)
                * if self.active {
                    1.
                } else {
                    1. - smooth(self.elapsed, 0.96, 1.56)
                }
        }
    }

    pub(crate) fn performance(self, receiving: bool) -> crate::character_gaze::Attention {
        if let Some(b) = self.offer {
            return b.performance(receiving);
        }
        let mut pose = crate::character_gaze::Attention::default();
        if let Some(t) = self.hand {
            // Look down before the lean. Return to the other person's
            // eyes before the hand is released.
            let down = window(t, if receiving { 0.30 } else { 0.17 }, 0.71, 1.10, 1.62);
            let ease = window(t, 1.39, 1.77, 2.03, 2.61);
            pose.head = Vec2::new(
                (if receiving { -0.083 } else { 0.074 }) * down,
                -0.20 * down
                    + if receiving {
                        -0.044 * ease
                    } else {
                        0.023 * ease
                    },
            );
            pose.eyes.y = -0.145 * self.glance_at_hands(receiving);
            return pose;
        }
        if receiving {
            let t = self.elapsed;
            pose.head.y = 0.047 * window(t, 0.02, 0.19, 0.25, 0.41)
                - 0.072 * window(t, 0.31, 0.49, 0.52, 0.81);
        }
        if let Some((t, news)) = self.reply {
            if self.declines && receiving {
                // "Another time" gets a small shake rather than the
                // nod used for a welcome. Eyes return before the chin.
                let shake = 0.147 * window(t, 0.16, 0.43, 0.48, 0.69)
                    - 0.139 * window(t, 0.49, 0.72, 0.76, 1.06);
                pose.head.x += shake;
                pose.head.y -= 0.059 * window(t, 0.3, 0.63, 0.75, 1.25);
                pose.eyes.x -= 0.62 * shake;
            } else if receiving {
                pose.head.x +=
                    (if news { -0.115 } else { 0.046 }) * window(t, 0.28, 0.61, 0.73, 1.15);
                pose.head.y += 0.037 * window(t, 0.12, 0.37, 0.45, 0.65)
                    - 0.073 * window(t, 0.52, 0.81, 0.88, 1.27);
            } else {
                pose.head.y -= 0.043 * window(t, 0., 0.17, 0.21, 0.39)
                    + 0.078 * window(t, 1.05, 1.23, 1.26, 1.58);
            }
        }
        pose
    }
}

pub(crate) fn in_shop(exp: &Expedition) -> bool {
    exp.ordinary_play
        && exp.proc_interior.is_none()
        && exp.world.active_building_kind() == Some(worldgen::BuildingKind::Shop)
}

/// The map explorer is placed at pad height. The skinned body uses sole height.
pub(super) fn sole_offset(exp: &Expedition) -> Vec3 {
    if in_shop(exp) && exp.world.player_level() == 0 && !exp.force_exterior {
        Vec3::Y * crate::assembly_view::FINISHED_FLOOR
    } else {
        Vec3::ZERO
    }
}

/// Visible panels and their actions must agree during both the reach and the reply.
pub(crate) fn performing(exp: &Expedition) -> bool {
    exp.visit.open()
        || exp.is_archviz()
            && (exp.bread.beat.is_some()
                || exp
                    .shelf_reach
                    .as_ref()
                    .is_some_and(|reach| reach.pickup(&exp.world).is_some()))
}

/// After release the player can resume control while the bag settles.
/// Keep ambient labels out of that close shot. Input still uses performing().
pub(crate) fn quiet_hud(exp: &Expedition) -> bool {
    performing(exp)
        || exp.is_archviz()
            && exp
                .shelf_reach
                .as_ref()
                .is_some_and(|r| r.presentation(&exp.world).is_some())
}

fn here(world: &Sandbox) -> StoreyPosition {
    StoreyPosition {
        point: world.player(),
        level: world.player_level(),
    }
}

impl Conversation {
    pub(super) fn partner(&self, world: &Sandbox) -> Option<u64> {
        self.focus
            .filter(|(at, _)| *at == here(world))
            .map(|(_, id)| id)
    }

    pub(crate) fn select(&mut self, at: StoreyPosition, person: u64) {
        self.focus = Some((at, person));
        self.notify_menu = true;
    }

    /// Only an actual selection or reply may change the dialogue partner.
    /// A G press alone can be a different inventory action or a stretcher grip.
    pub(super) fn take_menu_target(&mut self) -> Option<u64> {
        if std::mem::take(&mut self.notify_menu) {
            self.focus.map(|(_, id)| id)
        } else {
            None
        }
    }

    pub(super) fn busy(&self) -> bool {
        self.beat.as_ref().is_some_and(|b| b.elapsed < CAN_REPEAT)
    }

    fn continuing(&self, id: u64, at: StoreyPosition) -> Option<&Exchange> {
        self.beat
            .as_ref()
            .filter(|b| b.id == id && b.at == at && (CAN_REPEAT..DURATION).contains(&b.elapsed))
    }

    /// We only need to revalidate the other end when the simulation advances.
    pub(super) fn update(
        &mut self,
        world: &Sandbox,
        dt: f32,
    ) -> Option<crate::footfall_audio::Cue> {
        if self.partner(world).is_none() {
            *self = Self::default();
            return None;
        }
        if let Some(b) = self.beat.as_mut() {
            let before = b.elapsed;
            b.elapsed += dt;
            if b.elapsed >= DURATION
                || (b.tick != world.inhabitant_tick()
                    && !world
                        .inhabitants()
                        .iter()
                        .any(|r| r.id == b.id && r.at == b.at))
            {
                self.beat = None;
            } else {
                b.tick = world.inhabitant_tick();
                return b.foley(before);
            }
        }
        None
    }
}

pub(super) fn cycle_person(exp: &mut Expedition, by: i8) -> Result<String, &'static str> {
    if exp.bread.busy() {
        return Err("Finish the handoff first.");
    }
    let chosen = exp.bread.partner(&exp.world);
    let people = exp.world.bread_neighbors();
    if people.is_empty() {
        exp.bread = Conversation::default();
        return Err("Stand beside a resident first.");
    }
    let next = people
        .iter()
        .position(|r| Some(r.id) == chosen)
        .map_or(0, |i| {
            (i as isize + isize::from(by)).rem_euclid(people.len() as isize) as usize
        });
    let who = &people[next];
    exp.bread.select(here(&exp.world), who.id);
    if in_shop(exp) {
        crate::shop_menu::cancel(exp);
    }
    exp.visit.focus_on(who.id);
    if exp.bread.beat.take().is_some() {
        exp.camera_snap = true;
    }
    Ok(format!("Selected {} for the bread offer.", who.name))
}

pub(super) fn address(exp: &mut Expedition, cycle: bool) -> Result<String, &'static str> {
    if exp.bread.busy() {
        return Err("Finish the handoff first.");
    }
    if exp.wall_transfer.is_some()
        || exp.shelf_reach.as_ref().is_some_and(|r| {
            r.pickup(&exp.world).is_some() || r.before_contact(&exp.world).is_some()
        })
    {
        return Err("Finish reaching for the shelf first.");
    }
    if cycle {
        return cycle_person(exp, 1);
    }
    let chosen = exp.bread.partner(&exp.world).or_else(|| exp.visit.target());
    if in_shop(exp)
        && !exp.visit.open()
        && exp
            .world
            .inventory()
            .iter()
            .any(|s| s.item == sandbox_world::stock::ItemKind::Bread && s.quantity > 0)
        && let Some(who) = chosen.or_else(|| exp.world.bread_neighbors().first().map(|n| n.id))
        && !crate::shop_menu::willing(exp, who)
    {
        if exp.visit.rebuffed() {
            return Ok(exp.status.clone());
        }
        return Err("They moved away. Choose another neighbor.");
    }
    let (speaker, reply) = exp.world.offer_carried_bread(chosen)?;
    exp.visit.focus_on(speaker.id);
    let status = match reply {
        MealReply::Accepted => format!("Shared bread with {}", speaker.name),
        MealReply::Full => format!("{} is full. You kept the loaf.", speaker.name),
        MealReply::AlreadyServed => {
            format!("{} already has food. You kept the loaf.", speaker.name)
        }
    };
    exp.bread.select(here(&exp.world), speaker.id);
    let prior = exp.bread.continuing(speaker.id, speaker.at);
    let start_turn = prior.map_or_else(
        || {
            exp.visit
                .greeting(speaker.id)
                .map_or(0., |t| smooth(t, 0., 0.48))
        },
        Exchange::body,
    );
    let previous = prior.map(|b| (b.reply, b.elapsed));
    // The tactical view has no close-up. Keep identity and the result but
    // do not invisibly hold its simulation clock for a performance.
    exp.bread.beat = exp.is_archviz().then_some(Exchange {
        start_turn,
        previous,
        id: speaker.id,
        name: speaker.name,
        at: speaker.at,
        reply,
        elapsed: 0.0,
        tick: exp.world.inhabitant_tick(),
    });
    exp.shelf_reach = None;
    if exp.bread.beat.is_some() {
        exp.path.clear();
    }
    Ok(status)
}

pub(super) fn smooth(t: f32, start: f32, stop: f32) -> f32 {
    let p = ((t - start) / (stop - start)).clamp(0.0, 1.0);
    p * p * (3.0 - 2.0 * p)
}

pub(super) fn window(t: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    smooth(t, a, b) * (1.0 - smooth(t, c, d))
}

impl Exchange {
    pub(super) fn line(&self) -> &'static str {
        match self.reply {
            MealReply::Accepted => "Thanks. I needed that.",
            MealReply::Full => "I'm full, thanks.",
            MealReply::AlreadyServed => "Thanks, I have food.",
        }
    }

    fn speaking(&self) -> bool {
        let span = if self.accepted() {
            1.55..3.26
        } else {
            1.23..RETURN_CUT
        };
        span.contains(&self.elapsed)
    }

    pub(super) fn accepted(&self) -> bool {
        self.reply == MealReply::Accepted
    }

    pub(super) fn body(&self) -> f32 {
        (self.start_turn + (1. - self.start_turn) * smooth(self.elapsed, 0., 0.54))
            * (1. - smooth(self.elapsed, 2.80, 3.52))
    }

    /// Share the target with the lids so a glance also narrows the aperture.
    pub(super) fn glance(&self, receiving: bool) -> f32 {
        let t = self.elapsed;
        if receiving {
            // Follow the crust until the palm takes its share of the
            // weight. A person declining checks the bread only briefly.
            return if self.accepted() {
                window(t, 0.44, 0.62, RELEASE + 0.03, 1.725)
            } else {
                window(t, 0.44, 0.61, 1.04, 1.25)
            };
        }
        // Only the giver checks the returning loaf before meeting the eyes again.
        let back = if self.accepted() {
            0.
        } else {
            window(t, 2.18, 2.34, 2.44, 2.64)
        };
        window(t, 0.30, 0.51, 0.93, 1.12) + back
    }

    /// The neck follows the eyes more slowly. Keep the chin over
    /// the loaf until the giving hand has let go.
    pub(super) fn weighing(&self) -> f32 {
        if self.accepted() {
            window(self.elapsed, 0.50, 0.83, RELEASE + 0.03, 1.717)
        } else {
            0.
        }
    }

    /// The eyes inspect the food before returning to the face. The two replies
    /// have different rhythm and direction. The player watches for a response.
    #[allow(clippy::approx_constant)]
    pub(super) fn performance(&self, receiving: bool) -> crate::character_gaze::Attention {
        use crate::character_gaze::Attention;
        let t = self.elapsed;
        if !receiving {
            let ack = if self.accepted() {
                0.
            } else {
                window(t, 2.38, 2.70, 2.76, 3.14)
            };
            return Attention {
                head: Vec2::new(
                    0.025 * ack,
                    -0.105 * window(t, 0.25, 0.62, 1.10, 1.44) - 0.113 * ack,
                ),
                eyes: Vec2::new(0.0, -0.15 * window(t, 0.19, 0.37, 1.02, 1.20)),
            };
        }
        let inspect = if self.accepted() {
            0.247 * self.weighing()
        } else {
            0.125 * window(t, 0.50, 0.80, 1.14, 1.46)
        };
        let nod = if self.accepted() {
            // The bottom of the nod falls under the blink. On reopening,
            // come back up with the eyes instead of peering under the brow.
            -0.167 * window(t, 1.566, 1.768, 1.86, 2.15) + 0.031 * window(t, 2.05, 2.27, 2.35, 2.62)
        } else {
            0.017 * window(t, 1.12, 1.41, 1.93, 2.52) - 0.047 * window(t, 1.68, 1.98, 2.09, 2.60)
        };
        let shake = if self.accepted() {
            0.0
        } else {
            0.215 * window(t, 1.18, 1.42, 1.46, 1.71) - 0.235 * window(t, 1.50, 1.75, 1.80, 2.03)
                + 0.118 * window(t, 1.83, 2.08, 2.14, 2.43)
        };
        Attention {
            head: Vec2::new(shake, nod - inspect),
            eyes: Vec2::new(
                -0.58 * shake,
                -0.14 * window(t, 0.36, 0.58, 0.99, 1.24) - nod * 0.38,
            ),
        }
    }

    // Follow the same clock as the visible hands. Only the most recent
    // onset can sound after a missed frame. A cancelled or loaded exchange
    // has no pending work to drain.
    fn foley(&self, before: f32) -> Option<crate::footfall_audio::Cue> {
        use crate::footfall_audio::Cue;
        let answer = if self.accepted() {
            // The receiving palm takes weight before the giver lets go.
            (TOUCH, Cue::ShelfHandling)
        } else {
            // A retreating sleeve, then the returned loaf in the bag.
            (2.69, Cue::BagRustle)
        };
        let sleeve = if self.accepted() { 0.8 } else { 0.96 };
        [answer, (sleeve, Cue::ClothRustle), (0.077, Cue::BagRustle)]
            .into_iter()
            .find(|(time, _)| before < *time && (0.0..0.25).contains(&(self.elapsed - time)))
            .map(|(_, cue)| cue)
    }

    pub(super) fn settling(&self) -> Option<(MealReply, f32)> {
        let (reply, at) = self.previous?;
        let t = at + self.elapsed;
        (t < DURATION).then_some((reply, t))
    }

    /// The last receiving palm comes down before it can reach again.
    /// In a refusal the offered hand is already at the next starting mark.
    pub(super) fn lowering(&self) -> Option<f32> {
        let (reply, t) = self.settling()?;
        (reply == MealReply::Accepted && t < 3.18).then_some(t)
    }

    // Keep the original eyeline if the pair are already turned in.
    // Starting from a walk still gives the head time to come round.
    pub(super) fn eye_contact(&self, turn: f32) -> f32 {
        let acquire = smooth(self.elapsed, 0.31, 0.63);
        turn * acquire + self.start_turn.min(turn) * (1. - acquire)
    }

    // If the visitor is still lowering a declined offer, carry their
    // wrist and finger pose smoothly back to the same pickup position.
    fn offer_weight(&self, onset: f32, held: f32, let_go: f32, idle: f32) -> f32 {
        let old = self.previous.map_or(0., |(reply, t)| {
            if reply == MealReply::Accepted {
                0.
            } else {
                1. - smooth(t, let_go, idle)
            }
        });
        old + (1. - old) * smooth(self.elapsed, onset, held)
    }

    pub(super) fn present(&self) -> f32 {
        let (release, rest) = if self.accepted() {
            (RELEASE, 2.21)
        } else {
            (2.66, 3.22)
        };
        self.offer_weight(0.04, 0.32, 2.66, 3.22) * (1. - smooth(self.elapsed, release, rest))
    }

    pub(super) fn grip(&self, receiving: bool) -> f32 {
        if receiving {
            if let Some(t) = self.lowering() {
                return 1. - smooth(t, 2.67, GRIP_RELAXED);
            }
            let (release, rest) = if self.accepted() {
                (2.67, GRIP_RELAXED)
            } else {
                (1.94, 2.52)
            };
            window(self.elapsed, 0.78, 1.14, release, rest)
        } else {
            let (release, rest) = if self.accepted() {
                (RELEASE, 1.81)
            } else {
                (2.67, GRIP_RELAXED)
            };
            self.offer_weight(0.07, 0.29, 2.67, GRIP_RELAXED)
                * (1. - smooth(self.elapsed, release, rest))
        }
    }

    /// Open softly, hold the refusal, then let the digits fold before
    /// the wrist falls. A hand carrying bread never uses this correction.
    pub(super) fn relax_fingers(&self) -> f32 {
        if self.accepted() || self.lowering().is_some() {
            return 0.;
        }
        let t = self.elapsed;
        self.receive()
            * (0.81 + 0.17 * window(t, 0.86, 1.10, 1.14, 1.41) + 0.19 * smooth(t, 1.50, 1.91))
    }

    pub(super) fn receive(&self) -> f32 {
        if let Some(t) = self.lowering() {
            1. - smooth(t, 2.66, 3.18)
        } else if self.accepted() {
            window(self.elapsed, 0.75, TOUCH, 2.66, 3.18)
        } else {
            window(self.elapsed, 0.88, 1.36, 1.85, 2.46)
        }
    }
}

#[derive(Resource, Default)]
pub(crate) struct Framing {
    pub(super) shot: Option<Shot>,
    track: Option<CameraTrack>,
}

#[derive(Clone, Copy)]
struct CameraTrack {
    epoch: u64,
    resident: u64,
    time: f32,
    chatting: bool,
    lane: Lane,
    window: Option<Vec3>,
    player: Vec3,
    subject: Vec3,
}

#[derive(Clone, Copy)]
struct Lane {
    side: Vec3,
    perimeter: bool,
    offset: Option<f32>,
}

fn camera_lane(world: &Sandbox, at: worldgen::Point, axis: Vec3) -> Option<Lane> {
    use worldgen::{Point, storeys::FloorCellKind};
    let pair = [world.player(), at];
    let near = axis.cross(Vec3::Y);
    let step = |p: Point, v: Vec3| Point::new(p.x + v.x as i32, p.y + v.z as i32);
    for side in [near, -near] {
        if pair.into_iter().all(|p| {
            let off = step(p, side);
            world.is_walkable(off) && world.can_step_between(p, off)
        }) {
            return Some(Lane {
                side,
                perimeter: false,
                offset: None,
            });
        }
    }
    // A wall cell at the *outside* of the building still has room in
    // front of the lining. Allow the closer angle only on that side of a
    // continuous wall. Never put the lens through a divider or a door.
    let floor = world.active_interior()?.floor(world.player_level())?;
    for side in [near, -near] {
        if pair.into_iter().all(|p| {
            let off = step(p, side);
            floor.edge_between(p, off).is_none()
                && floor.cell(off) == Some(FloorCellKind::Wall)
                && floor.cell(step(off, side)).is_none()
                && floor.cell(step(off, axis)).is_some()
                && floor.cell(step(off, -axis)).is_some()
        }) {
            return Some(Lane {
                side,
                perimeter: true,
                offset: None,
            });
        }
    }
    None
}

#[derive(Clone, Copy)]
pub(super) struct Shot {
    pub eye: Vec3,
    pub look: Vec3,
    pub focus: Vec3,
    pub fov: f32,
    pub aperture: f32,
}

// Stay with the speaker through the last syllable. The reverse is a
// silent acknowledgement, and the original listener still owns the line.
// Both wrists share the loaf until the last frame of contact. Hold the
// two-shot for the withdrawal and cut as the receiver reopens their eyes.
pub(super) const TOUCH: f32 = 1.37;
pub(super) const RELEASE: f32 = 1.48;
const THANKS_CUT: f32 = 1.835;
const DECLINE_CUT: f32 = 1.55;
const RETURN_CUT: f32 = 2.66;
fn answer_cut(accepting: bool) -> f32 {
    if accepting { THANKS_CUT } else { DECLINE_CUT }
}
const SHOULDER_PROFILE: f32 = 0.57;

fn compose(t: f32, player: Vec3, face: Vec3, axis: Vec3, lane: Lane, accepting: bool) -> Shot {
    let side = lane.side;
    let center = player.midpoint(face);
    let push = smooth(t, 0.0, 1.52);
    if t < answer_cut(accepting) {
        // A waist-up two shot. Keep the contact point and both eyes together.
        let (distance, angle, fov) = if lane.perimeter {
            (
                1.005 - 0.046 * push,
                if accepting { 0.105 } else { 0.175 },
                56.5_f32,
            )
        } else {
            (
                1.40 - 0.095 * push,
                if accepting { 0.245 } else { 0.48 },
                44.5,
            )
        };
        // At rest the giver's chin projects short of the bystander.
        // Start a little farther around the same shoulder and follow
        // their lean. The arm extends less on a refusal.
        let angle = if lane.offset == Some(SHOULDER_PROFILE) {
            let settle = smooth(t, 0.15, 1.07);
            let held = if accepting { 0. } else { 0.045 };
            SHOULDER_PROFILE + 0.112 * (1. - settle) + held * settle
        } else {
            lane.offset.unwrap_or(angle)
        };
        // Rise just above the counter sightline as the loaf comes up.
        // Keep the perimeter station low under the box lintel.
        let lift = if lane.perimeter {
            0.
        } else {
            0.083 + 0.047 * push
        };
        let eye = center + side * distance - axis * angle + Vec3::Y * (lift - 0.102);
        let drop = if lane.perimeter { 0.152 } else { 0.202 };
        let look = center - Vec3::Y * (drop + 0.029 * push) + axis * 0.045;
        Shot {
            eye,
            look,
            focus: center - Vec3::Y * 0.14,
            fov: fov.to_radians(),
            // Keep the two profiles and their hands sharp, with less detail
            // competing for attention at the counter behind them.
            aperture: 2.45,
        }
    } else if !accepting && t >= RETURN_CUT {
        // The visitor finishes stowing the loaf outside the frame. Cut
        // across on the same side of the eyeline, leaving the far shoulder
        // below their mouth. A small push follows the last of the nod.
        let ease = smooth(t, RETURN_CUT, 3.42);
        let clearance = smooth(face.y - player.y, -0.025, 0.115);
        let eye = player
            + axis * (1.365 - 0.042 * ease)
            + side * (0.458 - 0.020 * ease + 0.115 * clearance)
            - Vec3::Y * (0.054 - 0.06 * clearance);
        let look = player + axis * (0.363 - 0.016 * ease)
            - side * 0.027
            - Vec3::Y * (0.132 - 0.019 * ease - 0.032 * clearance);
        Shot {
            eye,
            look,
            focus: player,
            fov: (32.7_f32 - 1.9 * ease).to_radians(),
            aperture: 2.35,
        }
    } else {
        // Stay on the same side of the eyeline through the cut. Leave room for
        // the gaze back to the giver. Focus follows the face, never the iris.
        let push = smooth(t, answer_cut(accepting), 3.42);
        // When declining, leave room under the eyeline for the open palm.
        let (lens, offset, drop) = if accepting {
            (22.5_f32, 0.345, 0.064)
        } else {
            (27.5, 0.369, 0.109)
        };
        // A taller giver's shoulder can cover the speaker's mouth while
        // both sets of eyes are still in frame. Move laterally and up.
        let clearance = smooth(player.y - face.y, 0.058, 0.178);
        let eye = face - axis * (1.32 - 0.053 * push)
            + side * (offset + clearance * 0.154)
            + Vec3::Y * (0.016 + 0.107 * clearance);
        let look = face - axis * (0.368 - 0.081 * clearance) - Vec3::Y * drop;
        Shot {
            eye,
            look,
            focus: face,
            fov: lens.to_radians(),
            aperture: 2.28,
        }
    }
}

// Compare a few stations once, before the first cut. Project bodies onto
// the line between the two speakers. A bystander behind the bread reads as
// a third hand at the handoff. Let a nearer shoulder cover them completely
// or give them a separate silhouette. Never hide a simulated resident.
fn pair_angle(people: impl Iterator<Item = (f32, f32)>, perimeter: bool, accepting: bool) -> f32 {
    let choices = match (perimeter, accepting) {
        (true, true) => [0.105, 0.443, -0.443, -0.17, 0.265],
        (true, false) => [0.175, 0.443, -0.443, 0.04, -0.205],
        (false, true) => [0.195, 0.492, -0.489, 0.04, -0.204],
        (false, false) => [0.48, 0.245, 0.558, -0.489, -0.14],
    };
    let distance = if perimeter { 0.96 } else { 1.31 };
    // Projection about the grid centres can leave a strip of another
    // person's hair directly under the giver's chin as they lean in.
    // Compare a slightly deeper profile too, using the same occlusion
    // checks. It's available only on the open side of a wide aisle.
    let profile = SHOULDER_PROFILE;
    let mut near_visitor = false;
    let mut foreground = false;
    let mut penalty = [0.0_f32; 6];
    for (side, along) in people {
        if side >= distance || side < -4. || !(-4.0..=5.).contains(&along) {
            continue;
        }
        near_visitor |= side == -1. && along == 0.;
        foreground |= side > 0. && along.abs() < 1.;
        let scale = distance / (distance - side);
        for (i, offset) in choices.into_iter().chain([profile]).enumerate() {
            let station = 0.5 - offset;
            let x = station + (along - station) * scale;
            let nearest = x.abs().min((x - 1.).abs());
            let gap = nearest - 0.132 - 0.13 * scale;
            let cost = if side >= 0. {
                // A shoulder can clear the projected gap but still be
                // close enough to fill a corner of the lens.
                let clearance = (station - along).hypot(distance - side);
                (0.145 - gap).max(0.48 - clearance)
            } else {
                // Protect the object and the palms beneath its edges
                // even when the background head fits between both faces.
                let hand_space = 0.251 + 0.217 * scale - (x - 0.5).abs();
                let blocked = (0.075 - gap).max(hand_space);
                let behind_shoulder = nearest + 0.155 * scale - 0.127;
                blocked.min(behind_shoulder)
            };
            penalty[i] = penalty[i].max(cost);
        }
    }
    let score = |i: usize| penalty[i] + i as f32 * 0.008;
    let best = (1..choices.len()).fold(0, |b, i| if score(i) < score(b) { i } else { b });
    if !perimeter
        && near_visitor
        && !foreground
        && choices[best] > 0.4
        && penalty[5] <= penalty[best] + 0.008
    {
        profile
    } else {
        choices[best]
    }
}

fn clasp_frame(t: f32, player: Vec3, subject: Vec3, axis: Vec3, lane: Lane) -> Shot {
    // Cut once, after the gaze returns. Keep both profiles and
    // hands together on the approach, then hold on the answer.
    let mut s = compose(
        if t < 1.85 {
            t * 0.821
        } else {
            THANKS_CUT + (t - 1.85)
        },
        player,
        subject,
        axis,
        lane,
        true,
    );
    if t < 1.85 {
        let dip = window(t, 0.11, 0.82, 1.34, 1.94);
        // On the resident's end of an open lane let the nearer head
        // cover the bystander even as it tips forward. A little height
        // keeps the two palms legible over the counter edge.
        if !lane.perimeter && lane.offset.is_some_and(|a| a < -0.4) {
            s.eye += axis * 0.133 + Vec3::Y * 0.085;
        }
        s.look.y -= 0.049 * dip;
        s.fov += 1.35_f32.to_radians();
        s.aperture = 3.25;
    } else {
        // The visitor is still leaning in here. Slip just past the
        // hairline so their temple cannot crowd the returning gaze.
        s.eye += lane.side * 0.078;
        s.fov -= 0.85_f32.to_radians();
        s.aperture = 2.45;
    }
    s
}

fn conversation_frame(player: Vec3, face: Vec3, axis: Vec3, lane: Lane) -> Shot {
    // A shoulder in soft focus anchors the near side of the frame. The
    // listener stays clear of the card on either side of the shop. Sit
    // just inside the two checked cells, even on the perimeter.
    let center = player.midpoint(face);
    let height = (player.y - face.y).clamp(-0.22, 0.28);
    // During an approach both actors may still be walking in from opposite
    // sides. A fixed distance behind the player then hides the listener.
    // Move around the shoulder *and forward* as their diagonal steepens,
    // keeping the lens on the open side even in the narrower wall lane.
    let across = (player - face).dot(lane.side).clamp(0., 1.4);
    let ahead = (face - player).dot(axis).max(0.65);
    let crossing = smooth(across / ahead, 0.15, 1.04);
    let back = 0.929 - 0.44 * crossing - (0.14 * across).min(0.18);
    let width = if lane.perimeter { 0.94 } else { 1.05 };
    let eye = center + lane.side * (0.425 + across * 1.18).min(width) - axis * back
        + Vec3::Y * (0.035 + height * 0.195);

    // Aim from the listener's eyes. Scale the horizontal lead by depth
    // so walking towards camera cannot pull the face under the card.
    let x = if lane.side.dot(axis.cross(Vec3::Y)) > 0. {
        0.539
    } else {
        0.255
    };
    let lead = (face - eye).cross(Vec3::Y) * ((0.5 - x) * 1.28);
    Shot {
        eye,
        look: face + lead - Vec3::Y * (0.093 + 0.44 * height),
        focus: face - Vec3::Y * 0.018,
        fov: 40_f32.to_radians(),
        aperture: 2.45,
    }
}

impl Framing {
    pub(crate) fn window_axis(&self) -> Option<Vec3> {
        self.track.and_then(|track| track.window)
    }
    pub(crate) fn side(&self) -> Option<Vec3> {
        self.track.map(|track| track.lane.side)
    }
    pub(crate) fn clear(&mut self) {
        self.track = None;
        self.shot = None;
    }

    pub(crate) fn track(&mut self, exp: &Expedition, b: Facing<'_>, player: Vec3, subject: Vec3) {
        if !b.active {
            self.clear();
            return;
        }
        let chatting = b.offer.is_none();
        let accepting = b.offer.is_none_or(Exchange::accepted);
        let home = exp.world.player();
        let delta = b.at.point;
        let axis = Vec3::new((delta.x - home.x) as f32, 0., (delta.y - home.y) as f32);
        if !player.is_finite() || !subject.is_finite() || axis.length_squared() != 1.0 {
            self.clear();
            return;
        }
        let (lane, light_axis, player, subject) = if let Some(track) = self.track
            && track.epoch == exp.view_restore_epoch
            && track.resident == b.id
            && track.chatting == chatting
            && b.elapsed >= track.time
        {
            let gain = 1.0 - (-6.4 * (b.elapsed - track.time)).exp();
            (
                track.lane,
                track.window,
                track.player.lerp(player, gain),
                track.subject.lerp(subject, gain),
            )
        } else {
            // No reversal of screen direction in the middle of the exchange.
            let Some(mut lane) = camera_lane(&exp.world, delta, axis) else {
                self.clear();
                return;
            };
            let onlookers = exp
                .world
                .observed_site_positions()
                .filter(|(id, _)| *id != b.id)
                .map(|(_, at)| {
                    let v = Vec3::new((at.x - home.x) as f32, 0., (at.y - home.y) as f32);
                    (v.dot(lane.side), v.dot(axis))
                });
            lane.offset = Some(pair_angle(onlookers, lane.perimeter, accepting));
            let window = exp.world.active_building_plan().and_then(|plan| {
                let f = exp
                    .world
                    .active_interior()?
                    .floor(exp.world.player_level())?;
                crate::assembly_view::interior_light::shop_window_axis(
                    plan,
                    f,
                    exp.world.seed(),
                    home,
                    delta,
                )
            });
            (lane, window, player, subject)
        };
        self.track = Some(CameraTrack {
            epoch: exp.view_restore_epoch,
            resident: b.id,
            time: b.elapsed,
            chatting,
            lane,
            window: light_axis,
            player,
            subject,
        });
        self.shot = Some(if let Some(t) = b.hand {
            clasp_frame(t, player, subject, axis, lane)
        } else if chatting {
            conversation_frame(player, subject, axis, lane)
        } else {
            compose(b.elapsed, player, subject, axis, lane, accepting)
        });
    }
}

#[derive(Component)]
pub(crate) struct ReplyCaption;

pub(crate) fn caption(mut commands: Commands, ink: Res<crate::hud::print::Print>) {
    use crate::hud::print::{self, IVORY, SUN};
    commands
        .spawn((
            ReplyCaption,
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                right: px(0),
                bottom: px(0),
                height: px(143),
                padding: UiRect::bottom(px(33)),
                align_items: AlignItems::FlexEnd,
                justify_content: JustifyContent::Center,
                display: Display::None,
                ..default()
            },
            print::shade(false),
            GlobalZIndex(22),
        ))
        .with_children(|row| {
            row.spawn((
                ReplyLine,
                Text::new(""),
                ink.title_font(16.),
                TextColor(SUN),
                TextLayout::justify(Justify::Center),
                print::shadow(),
                Node {
                    max_width: percent(76),
                    ..default()
                },
            ))
            .with_child((
                ReplyLine,
                TextSpan::new(""),
                ink.font(21.),
                TextColor(IVORY),
            ));
        });
}

#[derive(Component)]
pub(crate) struct ReplyLine;

pub(crate) fn sync_caption(
    hud: Res<crate::HudVisibility>,
    exp: Res<Expedition>,
    map: Option<Res<crate::region_map_ui::RegionMapState>>,
    mut wrapper: Query<&mut Node, With<ReplyCaption>>,
    mut names: Query<&mut Text, With<ReplyLine>>,
    mut lines: Query<&mut TextSpan, With<ReplyLine>>,
) {
    let Some(mut node) = wrapper.iter_mut().next() else {
        return;
    };
    let allowed = exp.is_archviz()
        && exp.desk_draft.is_none()
        && !crate::region_map_ui::is_open(map.as_deref());
    let response = exp
        .bread
        .beat
        .as_ref()
        .filter(|b| hud.0 != Visibility::Hidden && b.speaking())
        .map(|b| (b.name.as_str(), b.line()))
        .or_else(|| exp.visit.hand_caption());
    let Some((name, response)) = response.filter(|_| allowed) else {
        if node.display != Display::None {
            node.display = Display::None;
        }
        return;
    };
    if node.display != Display::Flex {
        node.display = Display::Flex;
    }
    if let Ok(mut speaker) = names.single_mut()
        && speaker.0.trim_end() != name
    {
        speaker.0.clear();
        speaker.0.push_str(name);
        speaker.0.push('\n');
    }
    if let Ok(mut line) = lines.single_mut()
        && line.0 != response
    {
        line.0.clear();
        line.0.push_str(response);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use worldgen::Point;
    fn reply_at(reply: MealReply, t: f32) -> Exchange {
        Exchange {
            id: 7,
            name: "Neighbor".into(),
            reply,
            at: StoreyPosition {
                point: Point::new(0, 0),
                level: 0,
            },
            elapsed: t,
            start_turn: 0.0,
            previous: None,
            tick: 1,
        }
    }

    #[test]
    fn only_the_same_person_in_the_same_place_can_continue_a_reply() {
        let mut chat = Conversation::default();
        let mut last = reply_at(MealReply::Accepted, CAN_REPEAT - 0.001);
        let at = last.at;
        chat.beat = Some(last.clone());
        assert!(chat.busy() && chat.continuing(7, at).is_none());
        last.elapsed = CAN_REPEAT;
        chat.beat = Some(last.clone());
        assert!(!chat.busy() && chat.continuing(7, at).is_some());
        assert!(chat.continuing(9, at).is_none());
        assert!(
            chat.continuing(7, StoreyPosition { level: 1, ..at })
                .is_none()
        );
        last.elapsed = DURATION;
        chat.beat = Some(last);
        assert!(chat.continuing(7, at).is_none());
    }

    #[test]
    fn repeated_offers_keep_the_release_and_the_eyeline_without_replaying_the_gift() {
        for last in [
            MealReply::Accepted,
            MealReply::Full,
            MealReply::AlreadyServed,
        ] {
            for t in [CAN_REPEAT, 2.83, 2.97, 3.13, 3.26, 3.54] {
                let old = reply_at(last, t);
                for next in [MealReply::Accepted, MealReply::Full] {
                    let mut b = reply_at(next, 0.);
                    b.previous = Some((last, t));
                    b.start_turn = old.body();
                    assert_eq!(b.eye_contact(b.body()), old.body());
                    assert!((old.present() - b.present()).abs() < 1e-6);
                    assert!((old.receive() - b.receive()).abs() < 1e-6);
                    for receiving in [true, false] {
                        assert!((old.grip(receiving) - b.grip(receiving)).abs() < 1e-6);
                    }
                    assert_eq!(b.foley(0.), None);
                    assert_eq!(b.relax_fingers(), 0.);
                    for i in 1..=72 {
                        b.elapsed = i as f32 / 60.;
                        let current = reply_at(next, b.elapsed);
                        if b.elapsed >= 0.32 {
                            assert_eq!(b.present(), current.present());
                            assert_eq!(b.grip(false), current.grip(false));
                        }
                        if b.elapsed >= 0.55 {
                            assert_eq!(b.lowering(), None);
                            assert_eq!(b.receive(), current.receive());
                            assert_eq!(b.grip(true), current.grip(true));
                        }
                        if b.elapsed >= 0.9 {
                            assert!(b.settling().is_none());
                        }
                        assert_eq!(b.foley(b.elapsed - 0.017), current.foley(b.elapsed - 0.017));
                    }
                }
            }
        }
    }

    #[test]
    fn the_menu_changes_only_on_an_actual_selection_or_answer() {
        let at = StoreyPosition {
            point: Point::new(-5, 7),
            level: 0,
        };
        let mut chat = Conversation::default();
        assert_eq!(chat.take_menu_target(), None);
        chat.select(at, 11);
        assert_eq!(chat.take_menu_target(), Some(11));
        assert_eq!(chat.take_menu_target(), None);
        assert_eq!(chat.focus, Some((at, 11)));
        chat.select(at, 11);
        chat.select(at, 25);
        assert_eq!(chat.take_menu_target(), Some(25));
    }

    #[test]
    fn the_greeting_keeps_the_residents_face_clear_through_the_last_step() {
        let axis = Vec3::Z;
        for side in [Vec3::NEG_X, Vec3::X] {
            let lane = Lane {
                side,
                perimeter: false,
                offset: None,
            };
            for step in [-0.08, 0., 0.12, 0.24] {
                let player = side * step + Vec3::Y * 1.704 + axis * 0.024;
                let other = axis * 0.967 + Vec3::Y * 1.634;
                let shot = conversation_frame(player, other, axis, lane);
                let lens = Transform::from_translation(shot.eye).looking_at(shot.look, Vec3::Y);
                let project = |eye: Vec3, radius: f32| {
                    let v = eye - shot.eye;
                    let depth = v.dot(*lens.forward());
                    let px = 0.5 / (depth * (0.5 * shot.fov).tan() * (16. / 9.));
                    (0.5 + v.dot(*lens.right()) * px, px * radius)
                };
                let (a, r) = project(player, 0.112);
                let (b, s) = project(other, 0.126);
                assert!((a - b).abs() > r + s + 0.025, "{a} {b}");
                assert!(b - s > 0.04 && b + s < 0.652);
                assert!(s > 0.053);
                assert!(shot.aperture <= 2.8);
                assert!(shot.focus.distance(other) < 0.03);
                assert!(shot.eye.dot(axis).abs() < 0.5);
                assert!(shot.eye.dot(lane.side) < 0.94);
            }
        }
    }

    #[test]
    fn opposing_steps_leave_the_listener_clear_of_the_foreground_and_actions() {
        let axis = Vec3::Z;
        for side in [Vec3::X, Vec3::NEG_X] {
            for perimeter in [true, false] {
                let lane = Lane {
                    side,
                    perimeter,
                    offset: None,
                };
                for height in [1.44, 1.78] {
                    for distance in [0.81, 0.90, 1., 1.05] {
                        for i in 0..=22 {
                            let slip = i as f32 * 0.05;
                            if slip.hypot(distance) > 1.46 {
                                continue;
                            }
                            let a = side * slip * 0.6 + Vec3::Y * 1.69 + axis * 0.04;
                            let b =
                                -side * slip * 0.4 + Vec3::Y * height + axis * (0.04 + distance);
                            let shot = conversation_frame(a, b, axis, lane);
                            let camera = Transform::from_translation(shot.eye)
                                .looking_at(shot.look, Vec3::Y);
                            let project = |p: Vec3, radius: f32| {
                                let v = p - shot.eye;
                                let z = v.dot(*camera.forward());
                                assert!(z > 0.19);
                                let k = 0.5 / (z * (0.5 * shot.fov).tan() * (16. / 9.));
                                (0.5 + v.dot(*camera.right()) * k, radius * k)
                            };
                            let (x, r) = project(a, 0.145);
                            let (y, s) = project(b, 0.134);
                            assert!(
                                (x - y).abs() > r + s + 0.025,
                                "step {slip} centres {x}, {y}"
                            );
                            assert!(y - s > 0.04 && y + s < 0.652 && s > 0.045);
                            assert!(
                                (shot.eye - a.midpoint(b)).dot(side)
                                    < if perimeter { 0.941 } else { 1.051 }
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn opening_reserves_room_for_the_actions_and_avoids_background_tangencies() {
        for narrow in [true, false] {
            let choice = pair_angle([(-1., 0.)].into_iter(), narrow, true);
            assert!(choice > 0.40);
            for axis in [Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z] {
                for side in [axis.cross(Vec3::Y), Vec3::Y.cross(axis)] {
                    for height in [1.44, 1.78] {
                        let marks = [Vec3::Y * 1.68, axis + Vec3::Y * height];
                        let lane = Lane {
                            side,
                            perimeter: narrow,
                            offset: Some(choice),
                        };
                        let shot = conversation_frame(marks[0], marks[1], axis, lane);
                        let cam =
                            Transform::from_translation(shot.eye).looking_at(shot.look, Vec3::Y);
                        for point in marks {
                            let p = point - shot.eye;
                            let depth = p.dot(*cam.forward());
                            let x = p.dot(*cam.right()) / ((shot.fov * 0.5).tan() * depth * 1.6);
                            assert!((-0.92..0.41).contains(&x), "x={x}");
                        }
                    }
                }
            }
        }
        assert!(pair_angle([(-2., 3.)].into_iter(), false, false) < 0.34);
    }

    #[test]
    fn a_lean_over_the_joined_hands_still_clears_the_background_shoulder() {
        // The nearer face has moved 90 mm inward. A sideways-facing
        // bystander's chest reaches about 180 mm towards the pair.
        for accept in [true, false] {
            let station = 0.5 - pair_angle([(-1., 1.)].into_iter(), false, accept);
            let projected = station + (0.82 - station) * 1.31 / 2.31;
            assert!(projected > 0.88 && station < 1.);
        }
    }

    #[test]
    fn clasp_stays_in_the_open_lane_above_the_forearms_through_the_lean() {
        for axis in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
            for side in [axis.cross(Vec3::Y), Vec3::Y.cross(axis)] {
                for height in [1.44, 1.64, 1.80] {
                    let lane = Lane {
                        side,
                        perimeter: false,
                        offset: Some(pair_angle([(-1., 1.)].into_iter(), false, true)),
                    };
                    for t in [0., 0.42, 0.84, 1.33, 1.55, 1.84] {
                        let a = Vec3::Y * 1.68 + axis * 0.05;
                        let b = Vec3::Y * height + axis * 0.91;
                        let hands = axis * 0.5 + side * 0.16 + Vec3::Y * (height.min(1.68) * 0.712);
                        let s = clasp_frame(t, a, b, axis, lane);
                        let transform =
                            Transform::from_translation(s.eye).looking_at(s.look, Vec3::Y);
                        let station = s.eye.dot(axis);
                        assert!((1.07..1.23).contains(&station));
                        assert!((1.30..=1.40).contains(&s.eye.dot(side)));
                        let edge =
                            station + (0.82 - station) * s.eye.dot(side) / (1. + s.eye.dot(side));
                        assert!(edge > 0.93);
                        for mark in [a, b, hands] {
                            let v = mark - s.eye;
                            let h = v.dot(*transform.forward()) * (s.fov * 0.5).tan();
                            let x = v.dot(*transform.right()) / (h * 1.6);
                            let y = v.dot(*transform.up()) / h;
                            assert!(
                                x.abs() < 0.80 && (-0.7..0.82).contains(&y),
                                "t={t} h={height} x={x} y={y}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_deeper_profile_requires_a_free_station_and_a_real_obstruction() {
        for accepting in [true, false] {
            for line in [
                vec![],
                vec![(-2., 0.)],
                vec![(-1., 0.), (1., 0.)],
                vec![(-1., 1.)],
            ] {
                assert!(pair_angle(line.into_iter(), false, accepting) < SHOULDER_PROFILE);
            }
            for axis in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
                for side in [axis.cross(Vec3::Y), Vec3::Y.cross(axis)] {
                    let lane = Lane {
                        side,
                        perimeter: false,
                        offset: Some(pair_angle([(-1., 0.)].into_iter(), false, accepting)),
                    };
                    for y in [1.44, 1.64, 1.8] {
                        for lean in [0., 0.062] {
                            let a = Vec3::Y * 1.68 + axis * lean;
                            let b = Vec3::Y * y + axis * (1. - lean);
                            assert_eq!(lane.offset, Some(SHOULDER_PROFILE));
                            let mut previous = None::<Vec3>;
                            for frame in 0..=36 {
                                let t = frame as f32 / 24.;
                                let shot = compose(t, a, b, axis, lane, accepting);
                                // Stay in the checked aisle cell, keep a
                                // profile and approach with no jump in aim.
                                let station = shot.eye.dot(axis);
                                let distance = shot.eye.dot(side);
                                assert!((-0.19..-0.06).contains(&station));
                                assert!((1.30..=1.41).contains(&distance));
                                assert!((station / distance).atan().abs().to_degrees() < 8.);
                                if let Some(eye) = previous {
                                    assert!(shot.eye.distance(eye) < 0.01);
                                }
                                previous = Some(shot.eye);
                                let cam = Transform::from_translation(shot.eye)
                                    .looking_at(shot.look, Vec3::Y);
                                let hands =
                                    axis * 0.5 + side * 0.14 + Vec3::Y * (y.min(1.68) * 0.71);
                                for p in [a, b, hands] {
                                    let v = p - shot.eye;
                                    let h = v.dot(*cam.forward()) * (shot.fov * 0.5).tan();
                                    assert!(v.dot(*cam.up()).abs() < 0.91 * h);
                                    assert!(v.dot(*cam.right()).abs() < 0.84 * 1.6 * h);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn either_end_of_the_counter_can_land_cleanly_behind_a_shoulder() {
        for perimeter in [true, false] {
            let d = if perimeter { 0.96 } else { 1.31 };
            for accepting in [true, false] {
                for along in [0., 1.] {
                    let offset = pair_angle([(-1., along)].into_iter(), perimeter, accepting);
                    let station = 0.5 - offset;
                    let x = station + (along - station) * d / (d + 1.);
                    assert!((x - along).abs() < 0.05 && (x - 0.5).abs() > 0.44);
                    if along == 0. && !perimeter {
                        // The base station covers the cheek by 2-4 cm
                        // before the moving shoulder correction.
                        assert!((-0.04..-0.02).contains(&x));
                        assert!((station / d).atan().abs().to_degrees() < 4.);
                    } else {
                        assert!((0.0..1.0).contains(&station));
                    }
                    let foreground = pair_angle([(1., along)].into_iter(), false, accepting);
                    assert!((0.5 - foreground - along).abs() > 0.28);
                    let lane = Lane {
                        side: Vec3::X,
                        perimeter,
                        offset: Some(offset),
                    };
                    for top in [1.44, 1.78] {
                        let eyes = [Vec3::Y * 1.68, Vec3::NEG_Z + Vec3::Y * top];
                        let hands = Vec3::new(0.14, top.min(1.68) * 0.71, -0.5);
                        let shot = compose(1.4, eyes[0], eyes[1], Vec3::NEG_Z, lane, accepting);
                        let cam =
                            Transform::from_translation(shot.eye).looking_at(shot.look, Vec3::Y);
                        for mark in [eyes[0], eyes[1], hands] {
                            let v = mark - shot.eye;
                            let half = v.dot(*cam.forward()) * (shot.fov * 0.5).tan();
                            assert!(v.dot(*cam.up()).abs() < 0.91 * half);
                            assert!(v.dot(*cam.right()).abs() < 0.84 * 1.6 * half);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_giver_clears_the_crust_before_we_cut_to_thanks() {
        let axis = Vec3::Z;
        let player = Vec3::Y * 1.68;
        let face = axis + player;
        let shot = |t| {
            compose(
                t,
                player,
                face,
                axis,
                Lane {
                    side: Vec3::X,
                    perimeter: false,
                    offset: None,
                },
                true,
            )
        };
        let held = reply_at(MealReply::Accepted, RELEASE);
        let free = reply_at(MealReply::Accepted, THANKS_CUT);
        assert_eq!((held.grip(false), held.grip(true)), (1., 1.));
        assert_eq!((free.grip(false), free.grip(true)), (0., 1.));
        assert_ne!(shot(RELEASE + 8. / 24.).focus, face);
        assert_eq!(shot(THANKS_CUT).focus, face);
        assert!(free.speaking());
    }

    #[test]
    fn camera_stays_on_one_side_and_keeps_the_eyes_in_frame() {
        for d in [Vec3::X, Vec3::Z, Vec3::NEG_Z, Vec3::NEG_X] {
            for side in [d.cross(Vec3::Y), Vec3::Y.cross(d)] {
                for height in [1.44, 1.60, 1.78] {
                    let face = d + Vec3::Y * height;
                    let player = Vec3::Y * 1.68;
                    for accepting in [true, false] {
                        for t in [0.3, 1.36, 1.56, 1.81, THANKS_CUT, 2.1, 2.205, 2.54, 3.25] {
                            let shot = compose(
                                t,
                                player,
                                face,
                                d,
                                Lane {
                                    side,
                                    perimeter: false,
                                    offset: None,
                                },
                                accepting,
                            );
                            let pose = Transform::from_translation(shot.eye)
                                .looking_at(shot.look, Vec3::Y);
                            assert!((shot.eye - face).dot(side) > 0.0);
                            let axis = *pose.forward();
                            let subject = if !accepting && t >= RETURN_CUT {
                                player
                            } else {
                                face
                            };
                            let depth =
                                crate::camera_lens::subject_depth(shot.eye, axis, subject).unwrap();
                            let view = (shot.fov * 0.5).tan() * depth;
                            let h = (subject - shot.eye).dot(*pose.up()) / view;
                            let x = (subject - shot.eye).dot(*pose.right()) / (view * 1.6);
                            assert!(h.abs() < 0.84 && x.abs() < 0.82, "h {h} x {x}");
                            if t >= answer_cut(accepting) {
                                assert_eq!(shot.focus, subject);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn beside_a_perimeter_wall_keep_the_pair_and_the_transfer_in_view() {
        for axis in [Vec3::X, Vec3::Z, Vec3::NEG_Z, Vec3::NEG_X] {
            for side in [axis.cross(Vec3::Y), Vec3::Y.cross(axis)] {
                for height in [1.44, 1.60, 1.78] {
                    let player = Vec3::Y * 1.68;
                    let subject = axis + Vec3::Y * height;
                    let hands = axis * 0.5
                        + Vec3::Y * (height.min(1.68) * 0.71)
                        + axis.cross(Vec3::Y) * 0.14;
                    for accept in [true, false] {
                        for t in [0., 1.43] {
                            let shot = compose(
                                t,
                                player,
                                subject,
                                axis,
                                Lane {
                                    side,
                                    perimeter: true,
                                    offset: None,
                                },
                                accept,
                            );
                            assert!((0.89..1.055).contains(&shot.eye.dot(side)));
                            let cam = Transform::from_translation(shot.eye)
                                .looking_at(shot.look, Vec3::Y);
                            for mark in [player, subject, hands] {
                                let p = mark - shot.eye;
                                let vertical = p.dot(*cam.forward()) * (shot.fov * 0.5).tan();
                                assert!(p.dot(*cam.right()).abs() < 1.6 * vertical * 0.88);
                                assert!(p.dot(*cam.up()).abs() < vertical * 0.91);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn foley_tracks_the_handoff_once_even_when_a_frame_is_repeated() {
        use crate::footfall_audio::Cue;
        for rate in [17., 24., 30., 60., 90.] {
            for reply in [
                MealReply::Accepted,
                MealReply::Full,
                MealReply::AlreadyServed,
            ] {
                let mut cues = Vec::new();
                for frame in 1..=(rate * DURATION) as u32 {
                    let t = frame as f32 / rate;
                    let b = reply_at(reply, t);
                    assert_eq!(b.foley(t), None);
                    if let Some(cue) = b.foley((frame - 1) as f32 / rate) {
                        cues.push(cue);
                    }
                }
                let end = if reply == MealReply::Accepted {
                    Cue::ShelfHandling
                } else {
                    Cue::BagRustle
                };
                assert_eq!(cues, [Cue::BagRustle, Cue::ClothRustle, end]);
            }
        }
        assert_eq!(reply_at(MealReply::Accepted, 2.65).foley(0.), None);
        assert_eq!(
            reply_at(MealReply::Full, 2.71).foley(0.),
            Some(Cue::BagRustle)
        );
    }

    #[test]
    fn response_is_bounded_and_does_not_hold_the_pose() {
        for reply in [
            MealReply::Accepted,
            MealReply::Full,
            MealReply::AlreadyServed,
        ] {
            for f in 0..=360 {
                let b = reply_at(reply, f as f32 * 0.01);
                for a in [b.present(), b.receive(), b.body()] {
                    assert!((0.0..=1.0).contains(&a));
                    if f == 0 || f >= 355 {
                        assert_eq!(a, 0.0);
                    }
                }
                let p = b.performance(true);
                assert!(p.head.abs().max_element() <= 0.25 && p.eyes.abs().max_element() <= 0.16);
            }
        }
    }

    #[test]
    fn the_finger_correction_is_confined_to_the_declining_hand() {
        for i in 0..=360 {
            let t = i as f32 * 0.01;
            assert_eq!(reply_at(MealReply::Accepted, t).relax_fingers(), 0.);
            for reply in [MealReply::Full, MealReply::AlreadyServed] {
                let weight = reply_at(reply, t).relax_fingers();
                assert!((0.0..=1.0).contains(&weight));
                if !(0.88..2.46).contains(&t) {
                    assert_eq!(weight, 0.);
                }
            }
        }
        let hold = reply_at(MealReply::Full, 1.45).relax_fingers();
        assert!(hold > 0.5 && hold < reply_at(MealReply::Full, 1.9).relax_fingers());
    }

    #[test]
    fn the_occupied_hand_stays_bound_through_the_return() {
        let full = reply_at(MealReply::Full, 2.65);
        let accepted = reply_at(MealReply::Accepted, 2.65);
        assert_eq!((full.present(), accepted.receive()), (1., 1.));
        assert_eq!((full.receive(), accepted.present()), (0., 0.));
    }

    #[test]
    fn the_receiver_checks_the_weight_and_the_line_ends_before_the_reverse() {
        for t in [1.26, TOUCH, RELEASE, RELEASE + 0.02] {
            let b = reply_at(MealReply::Accepted, t);
            assert!(b.glance(true) > 0.99 && b.glance(false) < 0.01);
            assert!(b.performance(true).head.y < -0.21);
        }
        assert_eq!(reply_at(MealReply::Accepted, 1.73).glance(true), 0.);
        assert_eq!(reply_at(MealReply::Full, RELEASE).weighing(), 0.);
        for reply in [MealReply::Full, MealReply::AlreadyServed] {
            assert!(reply_at(reply, 1.26).speaking());
            assert!(reply_at(reply, 2.60).speaking());
            assert!(!reply_at(reply, RETURN_CUT).speaking());
            assert!(!reply_at(reply, 3.01).speaking());
        }
        assert!(reply_at(MealReply::Accepted, 3.01).speaking());
    }

    #[test]
    fn refusal_shakes_the_head_and_acceptance_bows() {
        assert!(reply_at(MealReply::Full, 1.44).performance(true).head.x > 0.18);
        assert!(reply_at(MealReply::Full, 1.78).performance(true).head.x < -0.18);
        assert!(reply_at(MealReply::Accepted, 1.90).performance(true).head.y < -0.14);
        let contact = reply_at(MealReply::Accepted, 1.40);
        assert_eq!((contact.present(), contact.receive()), (1., 1.));
    }
}
