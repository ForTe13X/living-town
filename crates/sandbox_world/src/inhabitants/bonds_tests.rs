use super::*;
use crate::relations::RichRelationMap;

fn established() -> Context {
    let mut map = RichRelationMap::default();
    let relationship = Some(*map.record_interaction(0, 1, RoleBond::Acquaintance, 42, 41, 37));
    Context {
        pair: Pair {
            player: 0,
            actor: AgentId(1),
            id: 1,
            relationship,
            tick: 500,
            personal: None,
            needs: NeedsPacked {
                hunger: 36,
                ..Default::default()
            },
            stance: Activity::Waiting,
            available: true,
            has_bread: true,
            wants_bread: true,
            free_hands: true,
            adults: true,
            related: false,
            has_news: true,
            topics: Topics::default(),
        },
        scene: EvalInput {
            action_is_stationary: true,
            venue_open_now: true,
            ..Default::default()
        },
        meal: EvalInput {
            action: "EatMeal",
            action_class: ActionClass::ConsumeMeal,
            action_is_stationary: true,
            object_or_media: default_diagram().item_traits(ItemKind::Bread),
            ..Default::default()
        },
    }
}

#[test]
fn suggestions_cycle_in_score_order_with_stable_ties_and_unscored_choices_skipped() {
    let mut c = established();
    let mut rows = c.menu().talk;
    assert_eq!(rows.next_idea(None), Some(1));
    assert_eq!(rows.next_idea(Some(1)), Some(2));
    assert_eq!(rows.next_idea(Some(2)), Some(0));
    assert_eq!(rows.next_idea(Some(0)), Some(1));
    // A bad starting index must return to a valid recommendation.
    assert_eq!(rows.next_idea(Some(usize::MAX)), Some(1));
    for slot in &mut rows.actions[..3] {
        slot.score_ml = Some(700);
    }
    assert_eq!(rows.next_idea(None), Some(0));
    assert_eq!(rows.next_idea(Some(0)), Some(1));
    assert_eq!(rows.next_idea(Some(1)), Some(2));
    rows.actions[0].hard_violations = 1;
    rows.actions[2].lock = Some(Lock::Done);
    assert_eq!(rows.next_idea(Some(1)), Some(1));
    c.pair.personal = Some(Bond {
        romance: Romance::Mutual,
        ..Default::default()
    });
    let r = c.menu().romance_options.unwrap();
    assert_eq!(r.next_idea(None), Some(3));
    assert_eq!(r.next_idea(Some(3)), Some(3));
    c.pair.personal.as_mut().unwrap().romance = Romance::Partners;
    let r = c.menu().romance_options.unwrap();
    assert_eq!(r.actions[2].lock, None);
    assert_eq!(r.next_idea(None), None);
}

#[test]
fn a_small_appetite_does_not_suggest_a_second_helping() {
    let mut c = established();
    for hunger in [10, 11, 29] {
        c.pair.needs.hunger = hunger;
        let page = c.menu().talk;
        assert!(page.actions[1].lock.is_none());
        assert_eq!(page.actions[1].score_ml, None);
        assert_eq!(page.suggested, Some(2));
    }
    c.pair.needs.hunger = 30;
    assert_eq!(c.menu().talk.actions[1].reason, Some(Reason::Hungry));
}

#[test]
fn only_feasible_actions_compete_and_the_rows_stay_fixed() {
    let mut c = established();
    let normal = c.menu();
    assert_eq!(normal.talk.suggested, Some(1));
    assert_eq!(normal.talk.actions[1].reason, Some(Reason::Hungry));
    c.pair.wants_bread = false;
    let full = c.menu();
    assert_eq!(full.talk.suggested, Some(2));
    assert_eq!(full.talk.actions[1].lock, None);
    assert_eq!(
        normal.talk.actions.map(|a| a.action),
        full.talk.actions.map(|a| a.action)
    );
    c.pair.has_bread = false;
    assert_eq!(c.menu().talk.actions[1].lock, Some(Lock::Empty));
    c.pair.needs.stress = 76;
    assert_eq!(c.menu().talk.suggested, Some(3));
    c.scene.actor_moving = true;
    let moving = c.menu();
    assert!(moving.talk.actions[0].hard_violations > 0);
    assert_eq!(moving.talk.actions[0].lock, Some(Lock::NotHere));
    assert_eq!(moving.talk.actions[3].lock, None);
    assert_eq!(moving.talk.suggested, None);
    assert!(moving.friendship_options.suggested.is_none());
    c.scene.actor_moving = false;
    c.scene.actor_riding = true;
    assert_eq!(
        c.menu().friendship_options.actions[0].lock,
        Some(Lock::NotHere)
    );
}

#[test]
fn the_recipient_matters_and_a_soft_bonus_cannot_buy_a_hard_exception() {
    let mut c = established();
    let best = c.menu().talk;
    assert_eq!(best.suggested, Some(1));
    let first = best.actions[1];
    assert!(first.score_ml.is_some());
    c.meal.weather_precipitating = true;
    let wet = c.menu().talk;
    assert_eq!(wet.suggested, Some(2));
    assert_eq!(first.environment_ml - wet.actions[1].environment_ml, 800);
    c.meal.weather_precipitating = false;
    c.meal.space.0 |= crate::commonsense::SpaceTraits::SANITARY_HAZARD;
    c.pair.needs.hunger = 96;
    let unsafe_meal = c.menu().talk;
    assert_eq!(unsafe_meal.suggested, Some(2));
    assert_eq!(unsafe_meal.actions[1].lock, Some(Lock::NotHere));
    assert!(unsafe_meal.actions[1].first_failed_axiom.is_some());
    assert_eq!(unsafe_meal.actions[1].score_ml, None);
    assert_eq!(unsafe_meal.actions[2].hard_violations, 0);
}

#[test]
fn a_friends_only_answer_stays_after_a_reload_and_relation_eviction() {
    use SocialAction::*;
    let mut c = established();
    c.pair.id = (1..4096)
        .find(|&id| {
            c.pair.id = id;
            c.pair.reply(Flirt).answer == Answer::FriendsOnly
        })
        .unwrap();
    let response = c.pair.reply(Flirt);
    assert_eq!(c.pair.access(Flirt), None);
    assert_eq!(response.answer, Answer::FriendsOnly);
    let mut b = Bond {
        friendship: Friendship::Friends,
        ..Default::default()
    };
    assert_eq!(b.respond(response, c.pair.tick), None);
    let encoded = serde_json::to_vec(&b).unwrap();
    c.pair.personal = Some(serde_json::from_slice(&encoded).unwrap());
    c.pair.tick += 2 * CONVERSATION_TICKS;
    let old = c.pair.relationship.take();
    assert!(c.menu().romance_options.is_none());
    assert_eq!(c.pair.access(Flirt), Some(Lock::FriendsOnly));
    assert_eq!(c.pair.access(Confide), Some(Lock::TalkFirst));
    c.pair.relationship = old;
    assert_eq!(c.menu().friendship, Friendship::Friends);
    assert_eq!(c.pair.access(Confide), None);
    assert!(c.menu().romance_options.is_none());
    assert_eq!(c.pair.access(StepBack), Some(Lock::Done));
    assert_eq!(c.pair.access(Flirt), Some(Lock::FriendsOnly));
}

#[test]
fn a_changed_role_or_missing_adult_record_allows_only_a_neutral_exit() {
    use SocialAction::*;
    for romance in [Romance::Interested, Romance::Mutual, Romance::Partners] {
        for (adults, related) in [(false, false), (true, true)] {
            let mut c = established();
            assert!(c.menu().boundary_options.is_none());
            c.pair.adults = adults;
            c.pair.related = related;
            assert!(c.menu().boundary_options.is_none());
            c.pair.personal = Some(Bond {
                friendship: Friendship::Close,
                romance,
                last_request: c.pair.tick,
                ..Default::default()
            });
            let menu = c.menu();
            assert!(menu.release_hands && menu.romance_options.is_none());
            assert_eq!(
                menu.talk.actions.map(|a| a.action),
                [Chat, Bread, News, Goodbye]
            );
            let page = menu.boundary_options.expect("prior bond still has an exit");
            assert_eq!(
                page.actions.map(|a| a.action),
                [Chat, News, StepBack, Goodbye]
            );
            assert!(page.suggested.is_none() && page.next_idea(None).is_none());
            assert!(page.actions[2].lock.is_none());
            for request in [Flirt, Feelings, HoldHands, Partners] {
                assert!(c.choice(request).lock.is_some());
            }
            let reply = c.pair.reply(StepBack);
            assert_eq!(reply.answer, Answer::Welcome);
            assert_eq!(
                c.pair
                    .personal
                    .as_mut()
                    .unwrap()
                    .respond(reply, c.pair.tick),
                None
            );
            let after = c.menu();
            assert!(after.boundary_options.is_none() && after.romance_options.is_none());
            assert_eq!(after.friendship, Friendship::Close);
            assert_eq!(after.romance, Romance::None);
        }
    }
}

#[test]
fn previous_milestones_and_a_longer_refusal_survive_stepping_back() {
    use SocialAction::*;
    let mut b = Bond {
        friendship: Friendship::Close,
        ..Default::default()
    };
    let welcome = |action| PersonalReply {
        action,
        answer: Answer::Welcome,
        words: "yes",
    };
    let t = CONVERSATION_TICKS;
    assert!(b.respond(welcome(Flirt), t).is_some());
    assert!(b.respond(welcome(Feelings), 2 * t).is_some());
    assert!(
        b.respond(
            PersonalReply {
                answer: Answer::Later,
                ..welcome(HoldHands)
            },
            3 * t
        )
        .is_none()
    );
    assert_eq!(b.respond(welcome(StepBack), 3 * t + 1), None);
    assert_eq!(b.remaining(3 * t + 1), 2 * t - 1);
    assert_eq!(
        (b.romance, b.friendship),
        (Romance::None, Friendship::Close)
    );
    let saved = serde_json::to_vec(&b).unwrap();
    let mut b: Bond = serde_json::from_slice(&saved).unwrap();
    assert_eq!(b.respond(welcome(Flirt), 5 * t), None);
    assert_eq!(b.respond(welcome(Feelings), 6 * t), None);
    assert_eq!(b.romance, Romance::Mutual);
    assert!(b.respond(welcome(Partners), 7 * t).is_some());
    assert_eq!(b.respond(welcome(StepBack), 7 * t), None);
    for (step, action) in [Flirt, Feelings, Partners].into_iter().enumerate() {
        assert_eq!(b.respond(welcome(action), (8 + step as u64) * t), None);
    }
    assert_eq!(
        (b.romance, b.friendship),
        (Romance::Partners, Friendship::Close)
    );
}

#[test]
fn high_scores_never_replace_milestones_eligibility_or_a_fresh_answer() {
    use SocialAction::*;
    let mut c = established();
    assert_eq!(c.pair.access(Confide), Some(Lock::Encourage));
    assert_eq!(c.pair.access(Feelings), Some(Lock::Flirt));
    assert_eq!(c.pair.access(HoldHands), Some(Lock::Feelings));
    c.pair.personal = Some(Bond {
        friendship: Friendship::Close,
        ..Default::default()
    });
    assert_eq!(c.pair.access(Advice), None);
    assert_eq!(c.pair.access(Partners), Some(Lock::Feelings));
    c.pair.adults = false;
    assert!(c.menu().romance_options.is_none());
    assert_eq!(c.pair.access(Flirt), Some(Lock::AdultsOnly));
    assert_eq!(c.pair.access(Advice), None);
    c.pair.adults = true;
    c.pair.related = true;
    assert_eq!(c.pair.access(Flirt), Some(Lock::FriendsOnly));
    c.pair.related = false;
    c.pair.stance = Activity::Working;
    assert_eq!(c.pair.access(Flirt), Some(Lock::AtWork));
    c.pair.stance = Activity::Waiting;
    c.pair.personal = Some(Bond {
        romance: Romance::Mutual,
        ..Default::default()
    });
    assert_eq!(c.pair.access(Advice), Some(Lock::Confide));
    assert_eq!(c.pair.access(HoldHands), None);
    assert_eq!(c.choice(HoldHands).reason, None);
    // A request cooldown and an active refusal have different effects.
    // An answer cannot keep either person in place after conditions change.
    c.pair.personal.as_mut().unwrap().last_request = c.pair.tick;
    assert_eq!(c.pair.access(HoldHands), Some(Lock::Later));
    assert!(!c.menu().release_hands);
    c.pair.available = false;
    assert!(c.menu().release_hands);
    c.pair.available = true;
    c.pair.needs.stress = 67;
    assert_eq!(c.pair.reply(HoldHands).answer, Answer::Later);
    assert!(c.menu().release_hands);
    c.pair.free_hands = false;
    assert_eq!(c.pair.access(HoldHands), Some(Lock::FreeHands));
    c.pair.personal.as_mut().unwrap().last_request = c.pair.tick;
    assert_eq!(c.pair.access(Partners), Some(Lock::Later));
    assert_eq!(c.pair.access(StepBack), None);
    c.pair.personal.as_mut().unwrap().romance = Romance::FriendsOnly;
    c.pair.tick += 500;
    assert_eq!(c.pair.access(Flirt), Some(Lock::FriendsOnly));
    assert!(c.menu().romance_options.is_none());
    assert_eq!(c.pair.access(AskDay), None);
}
