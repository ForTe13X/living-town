use super::*;

#[test]
fn stable_rows_and_fresh_confirmation_when_changing_a_commitment() {
    use SocialAction::*;
    use sandbox_world::inhabitants::bonds::{Friendship, Romance};
    let rows = |items: [SocialAction; 4]| Options {
        actions: items.map(|action| Choice {
            action,
            lock: None,
            reason: None,
            hard_violations: 0,
            environment_ml: 0,
            first_failed_axiom: None,
            score_ml: None,
        }),
        suggested: Some(3),
    };
    let mut c = Card {
        person: Neighbor {
            id: 1,
            noticed: true,
            at: StoreyPosition {
                point: worldgen::Point::new(7, -24),
                level: 1,
            },
        },
        book: Conversation {
            talk: rows([Chat, Bread, News, Goodbye]),
            friendship_options: rows([AskDay, Encourage, Confide, Advice]),
            romance_options: Some(rows([StepBack, Feelings, HoldHands, Partners])),
            friendship: Friendship::Friends,
            romance: Romance::Mutual,
            boundary_options: None,
            release_hands: false,
        },
        page: 0,
        row: 0,
        topics: Topics::default(),
        name: "Ada".into(),
        line: "Hello.".into(),
        elapsed: 0.,
        idle: 0.,
        stamp: None,
        reply: None,
        personal: None,
        armed: None,
        browsing: false,
    };
    assert_eq!(c.selected().action, Chat);
    // Previewing an idea changes only the focused row and its reason.
    use sandbox_world::inhabitants::bonds::Reason;
    for (i, score, why) in [(1, 880, Reason::Hungry), (0, 620, Reason::FirstMeeting)] {
        c.book.talk.actions[i].score_ml = Some(score);
        c.book.talk.actions[i].reason = Some(why);
    }
    c.book.talk.suggested = Some(1);
    assert_eq!(c.star(), Some(1));
    assert_eq!(ui::note(&c, false), ("Take a moment to catch up.", false));
    assert!(c.browse());
    assert_eq!(
        ui::note(&c, true),
        ("They look hungry. You have bread to share.", true)
    );
    assert_eq!((c.star(), c.selected().action), (Some(1), Bread));
    assert!(c.browse());
    assert_eq!((c.star(), c.selected().action), (Some(0), Chat));
    assert_eq!(
        ui::note(&c, true),
        ("A short chat can break the ice.", true)
    );
    assert!(c.personal.is_none() && c.reply.is_none());
    c.move_cursor(-1, true);
    assert!(!c.browsing);
    assert_eq!(c.selected().action, Feelings);
    c.move_cursor(-1, false);
    assert_eq!(c.selected().action, StepBack);
    assert!(!c.confirm(StepBack));
    assert!(!c.browse() && c.armed.is_some());
    c.elapsed = 0.20;
    assert!(!c.confirm(StepBack));
    c.move_cursor(-1, false);
    assert_eq!(c.selected().action, Partners);
    c.elapsed = 0.91;
    assert!(!c.confirm(Partners));
    c.elapsed += 5.;
    assert!(!c.confirm(Partners));
    c.elapsed += 0.67;
    assert!(c.confirm(Partners));
    assert!(c.armed.is_none());
    c.move_cursor(1, true);
    assert_eq!(c.selected().action, Chat);
    c.move_cursor(-1, true);
    c.move_cursor(-1, false);
    assert!(!c.confirm(StepBack));
    let restricted = Conversation {
        release_hands: true,
        romance_options: None,
        boundary_options: Some(rows([Chat, News, StepBack, Goodbye])),
        ..c.book
    };
    assert!(c.refresh_book(restricted));
    assert!(c.armed.is_none());
    assert_eq!((c.page, c.selected().action), (0, Chat));
    c.move_cursor(-1, true);
    assert_eq!((c.page, c.selected().action), (2, Chat));
    c.move_cursor(-1, false);
    c.move_cursor(-1, false);
    assert_eq!(c.selected().action, StepBack);
    assert!(!c.confirm(StepBack));
    c.elapsed += 0.5;
    assert!(c.confirm(StepBack));
    assert!(c.refresh_book(Conversation {
        romance: Romance::None,
        boundary_options: None,
        ..restricted
    }));
    assert_eq!((c.page, c.selected().action), (0, Chat));
    c.move_cursor(-1, true);
    assert_eq!(c.selected().action, AskDay);
    for a in &mut c.book.friendship_options.actions {
        a.lock = Some(sandbox_world::inhabitants::bonds::Lock::Done);
    }
    assert!(ui::note(&c, true).0.contains("LB / RB"));
    assert!(ui::note(&c, false).0.contains("← / →"));
    c.move_cursor(-1, true);
    assert_eq!(c.selected().action, Chat);
    let reply = |answer| PersonalReply {
        action: HoldHands,
        answer,
        words: "",
    };
    c.personal = Some((reply(Answer::Later), c.elapsed));
    assert!(c.hold().is_none());
    c.personal = Some((reply(Answer::Welcome), c.elapsed));
    assert!(!c.ready(0));
    c.elapsed += 2.95;
    assert!(c.hold().is_none() && c.ready(0));
}

#[test]
fn changing_focus_does_not_restart_a_departure_or_block_a_different_person() {
    let mut visit = Visit::default();
    visit.reaction(5, Reception::Dismissed { stepped_away: true });
    visit.advance_reactions(0.5);
    visit.reaction(
        5,
        Reception::Dismissed {
            stepped_away: false,
        },
    );
    assert_eq!(visit.departure(5), Some(0.5));
    assert!(visit.ignores(5));
    assert!(!visit.ignores(7));
    assert!(!visit.open());
    assert!(visit.listener().is_none());
    visit.reaction(7, Reception::Ignored);
    assert!(visit.departure(7).is_none());
    visit.advance_reactions(1.25);
    assert!(visit.departure(5).is_none());
    assert!(!visit.ignores(5));
    assert!(visit.ignores(7));
    visit.reaction(7, Reception::Greeted);
    assert!(!visit.ignores(7));
}

#[test]
fn a_call_stays_with_the_person_and_storey_shown_before_refresh() {
    let visitor = Neighbor {
        id: 301,
        at: StoreyPosition {
            point: worldgen::Point::new(7, -24),
            level: 1,
        },
        noticed: true,
    };
    let mut v = Visit {
        focus: Some(visitor),
        ..default()
    };
    let prior = v.prompted();
    assert_eq!(v.call_target(None), Some(visitor));
    let turning = Neighbor {
        noticed: false,
        ..visitor
    };
    v.focus = Some(turning);
    assert_eq!(v.call_target(prior), Some(turning));
    let replacement = Neighbor { id: 302, ..visitor };
    v.focus = Some(replacement);
    assert_eq!(v.call_target(prior), None);
    assert_eq!(v.call_target(v.prompted()), Some(replacement));
    v.focus = Some(Neighbor {
        at: StoreyPosition {
            level: 2,
            ..visitor.at
        },
        ..visitor
    });
    assert!(v.call_target(prior).is_none());
    v.focus = Some(Neighbor {
        at: StoreyPosition {
            point: worldgen::Point::new(8, -25),
            ..visitor.at
        },
        ..visitor
    });
    assert!(v.call_target(prior).is_none());
    v.focus = None;
    assert!(v.call_target(prior).is_none());
}
