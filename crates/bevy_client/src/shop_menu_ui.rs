//! The controller only opens this card on an explicit activation.
//! Keep the speaker on screen, with one visible focus and one way back.
use super::{Card, Expedition, Reception, SocialAction, loaves};
use bevy::prelude::*;
use sandbox_world::inhabitants::bonds::{Friendship, Lock, Reason, Romance};

pub(super) fn install(app: &mut App) {
    app.add_systems(Startup, setup)
        .add_systems(
            Update,
            sync.in_set(crate::SimSet::Hud)
                .after(crate::region_map_ui::RegionMapHudSet)
                .after(crate::hud::update_hud)
                .run_if(resource_exists::<Expedition>)
                .run_if(crate::native_movie::fixed::gameplay_step),
        )
        .add_systems(
            PostUpdate,
            pin_prompt
                .after(crate::character_cast::CharacterCastPostSet)
                .after(crate::hud::fit_hud)
                .before(bevy::ui::UiSystems::Layout)
                .run_if(resource_exists::<Expedition>)
                .run_if(resource_exists::<UiScale>)
                .run_if(crate::native_movie::fixed::gameplay_step),
        );
}

#[derive(Component)]
enum Panel {
    Actions,
    Hands,
    Prompt,
}

#[derive(Component)]
struct Row(usize);

#[derive(Component)]
struct Tab(usize);

#[derive(Component)]
struct ShoulderKey;

#[derive(Component)]
struct Tip(Option<usize>);

#[derive(Component)]
enum Label {
    Heading,
    Shoulder(bool),
    Category(usize),
    Note,
    Name,
    Speech,
    Option(usize),
    Detail(usize),
    PromptName,
    PromptText,
}

use crate::hud::{
    guide::{self, Legend},
    print::{self, DARK as INK, HAZE as MUTE, IVORY as PAPER, Mark, Print, SUN as AMBER},
};
#[derive(Component)]
struct Glyph(usize);

// Each diamond marks a relationship milestone. Touch is
// never a milestone. Changing pages chooses a separate history.
#[derive(Component)]
struct Milestone(u8);

fn path_style(
    page: usize,
    friendship: Friendship,
    romance: Romance,
    boundary: bool,
) -> (Color, Option<u8>) {
    match page {
        1 => (
            print::SEA,
            Some(match friendship {
                Friendship::New => 0,
                Friendship::Familiar => 1,
                Friendship::Friends => 2,
                Friendship::Close => 3,
            }),
        ),
        2 if !boundary && romance != Romance::FriendsOnly => (
            Color::srgb(1., 0.73, 0.67),
            Some(match romance {
                Romance::Interested => 1,
                Romance::Mutual => 2,
                Romance::Partners => 3,
                _ => 0,
            }),
        ),
        _ => (AMBER, None),
    }
}

#[test]
fn the_card_shows_only_the_chosen_history() {
    let marks = |page, romance, ended| path_style(page, Friendship::Friends, romance, ended).1;
    assert_eq!(marks(0, Romance::Partners, false), None);
    assert_eq!(marks(1, Romance::Partners, false), Some(2));
    assert_eq!(marks(2, Romance::None, false), Some(0));
    assert_eq!(marks(2, Romance::Mutual, false), Some(2));
    assert_eq!(marks(2, Romance::Partners, false), Some(3));
    assert_eq!(marks(2, Romance::Partners, true), None);
    assert_eq!(marks(2, Romance::FriendsOnly, false), None);
    assert_eq!(marks(1, Romance::FriendsOnly, false), Some(2));
}

fn setup(mut commands: Commands, ink: Res<Print>) {
    commands
        .spawn((
            Panel::Actions,
            Node {
                position_type: PositionType::Absolute,
                top: percent(50.),
                right: percent(3.05),
                width: px(388),
                max_width: percent(40.),
                padding: UiRect::axes(px(17), px(18)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(12)),
                row_gap: px(6),
                flex_direction: FlexDirection::Column,
                display: Display::None,
                ..default()
            },
            UiTransform::from_translation(Val2::new(px(0), percent(-50.))),
            crate::hud::PanelTransition::new(false),
            print::panel(),
            BorderColor::all(print::RULE),
            crate::hud::card_shadow(),
            GlobalZIndex(crate::hud::layers::Z_SHOP_MENU),
        ))
        .with_children(|p| {
            p.spawn(Node {
                align_items: AlignItems::Center,
                column_gap: px(9),
                margin: UiRect::bottom(px(2)),
                ..default()
            })
            .with_children(|r| {
                for index in 0..3 {
                    r.spawn((
                        Milestone(index),
                        Node {
                            width: px(7),
                            height: px(7),
                            flex_shrink: 0.,
                            border: UiRect::all(px(1.)),
                            ..default()
                        },
                        UiTransform::from_rotation(Rot2::degrees(45.)),
                        BorderColor::all(AMBER),
                        BackgroundColor(AMBER),
                    ));
                }
                r.spawn((Label::Heading, ink.label("", 11.5, AMBER)));
                r.spawn(print::rule(print::RULE));
            });
            p.spawn((Label::Name, ink.title("", 23., PAPER)));
            p.spawn((
                Label::Speech,
                ink.label("", 15., MUTE),
                Node {
                    min_height: px(39),
                    margin: UiRect::bottom(px(6)),
                    ..default()
                },
            ));
            p.spawn(Node {
                align_items: AlignItems::Center,
                column_gap: px(5),
                margin: UiRect::bottom(px(5)),
                ..default()
            })
            .with_children(|tabs| {
                let key = |tabs: &mut ChildSpawnerCommands, left| {
                    tabs.spawn((
                        ShoulderKey,
                        Node {
                            min_width: px(crate::hud::MIN_TOUCH_TARGET_PX),
                            min_height: px(crate::hud::MIN_TOUCH_TARGET_PX),
                            height: px(crate::hud::MIN_TOUCH_TARGET_PX),
                            border: UiRect::all(px(1)),
                            border_radius: BorderRadius::all(px(6)),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BorderColor::all(print::RULE),
                        crate::hud::focus_ring(false),
                    ))
                    .with_child((Label::Shoulder(left), ink.label("", 12., PAPER)));
                };
                key(tabs, true);
                for (i, tab) in ["Talk", "Friendship", "Romance"].into_iter().enumerate() {
                    tabs.spawn((
                        Tab(i),
                        Node {
                            min_width: px(crate::hud::MIN_TOUCH_TARGET_PX),
                            min_height: px(crate::hud::MIN_TOUCH_TARGET_PX),
                            flex_grow: 1.,
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            border: UiRect::bottom(px(2)),
                            padding: UiRect::axes(px(6), px(10)),
                            ..default()
                        },
                        BorderColor::all(print::RULE),
                        crate::hud::focus_ring(i == 0),
                    ))
                    .with_child((Label::Category(i), ink.label(tab, 13., MUTE)));
                }
                key(tabs, false);
            });
            for (i, mark) in [Mark::Speak, Mark::Bread, Mark::Paper, Mark::Leave]
                .into_iter()
                .enumerate()
            {
                p.spawn((
                    Row(i),
                    Node {
                        min_width: px(crate::hud::MIN_TOUCH_TARGET_PX),
                        min_height: px(crate::hud::MIN_TOUCH_TARGET_PX),
                        align_items: AlignItems::Center,
                        column_gap: px(11),
                        padding: UiRect::axes(px(11), px(8)),
                        border_radius: BorderRadius::all(px(6)),
                        ..default()
                    },
                    BackgroundColor(Color::NONE),
                    crate::hud::focus_ring(i == 0),
                ))
                .with_children(|r| {
                    r.spawn((Glyph(i), ink.mark(mark, 21., AMBER)));
                    r.spawn((
                        Label::Option(i),
                        ink.label("", 15., PAPER),
                        Node {
                            flex_grow: 1.,
                            ..default()
                        },
                    ));
                    if i == 1 {
                        r.spawn((Label::Detail(i), ink.label("", 12.5, MUTE)));
                    }
                    r.spawn((Tip(Some(i)), ink.mark(Mark::Star, 15., print::SEA)));
                });
            }
            p.spawn(Node {
                align_items: AlignItems::Center,
                min_height: px(36),
                column_gap: px(6),
                ..default()
            })
            .with_children(|p| {
                p.spawn((Tip(None), ink.mark(Mark::Star, 15., print::SEA)));
                p.spawn((
                    Label::Note,
                    ink.label("", 12.8, print::SEA),
                    Node {
                        flex_shrink: 1.,
                        ..default()
                    },
                ));
            });
            p.spawn((
                Node {
                    height: px(1),
                    margin: UiRect::bottom(px(6)),
                    ..default()
                },
                BackgroundColor(print::RULE),
            ));
            guide::legend(p, &ink, Legend::Card);
        });
    // During contact retain a single way to withdraw. The same keycap
    // legend also serves the map view, which keeps its full dialogue card.
    commands
        .spawn((
            Panel::Hands,
            Node {
                position_type: PositionType::Absolute,
                right: percent(3.05),
                bottom: px(33),
                padding: UiRect::axes(px(12), px(8)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(7)),
                display: Display::None,
                ..default()
            },
            crate::hud::PanelTransition::new(false),
            print::panel(),
            BorderColor::all(print::RULE),
            GlobalZIndex(crate::hud::layers::Z_SHOP_MENU),
        ))
        .with_children(|p| guide::legend(p, &ink, Legend::Card));
    commands
        .spawn((
            Panel::Prompt,
            Node {
                position_type: PositionType::Absolute,
                right: percent(2.),
                bottom: percent(14.),
                max_width: percent(38.),
                padding: UiRect::axes(px(10), px(5)),
                border: UiRect::all(px(1)),
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(px(7)),
                flex_direction: FlexDirection::Column,
                row_gap: px(1),
                display: Display::None,
                ..default()
            },
            crate::hud::PanelTransition::new(false),
            print::panel(),
            BorderColor::all(print::RULE),
            GlobalZIndex(crate::hud::layers::Z_SHOP_PROMPT),
        ))
        .with_children(|p| {
            p.spawn((
                Pin,
                Node {
                    position_type: PositionType::Absolute,
                    width: px(8),
                    height: px(8),
                    ..default()
                },
                BackgroundColor(AMBER),
                UiTransform::from_rotation(Rot2::degrees(45.)),
            ));
            p.spawn((Label::PromptName, ink.title("", 16., PAPER)));
            p.spawn((Label::PromptText, ink.label("", 13., AMBER)));
        });
}

// Project the current root, including its render interpolation. The world
// cell can be up to a full stride ahead. The menu itself remains screen-fixed.
#[derive(Component)]
struct Pin;

#[derive(PartialEq, Debug, Clone, Copy)]
struct Anchor {
    center: Vec2,
    above: bool,
    tip: f32,
}

fn anchor(size: Vec2, eyes: Vec2, crown: Vec2, width: f32) -> Option<Anchor> {
    if !size.is_finite()
        || !eyes.is_finite()
        || !crown.is_finite()
        || size.x < 420.
        || size.y < 320.
        || !(12.0..size.x - 12.).contains(&eyes.x)
        || !(0.0..size.y).contains(&eyes.y)
    {
        return None;
    }
    // Lift over the crown if there is space under the clock. At the near
    // edge of a room, tuck the tag below the chin instead. Leave the bottom
    // status strip and the left-hand location indicator clear.
    let half = width * 0.5;
    let x = eyes.x.clamp(half + 10., size.x - half - 10.);
    // Leave room for the location title and clock at the top corners.
    let reserved = if x - half < 362. { 96. } else { 84. };
    let base = crown.y - 14.;
    // Keep the tag above a walking person's head through the top of
    // the stride. The small inset absorbs vertical motion of the crown.
    let above = base >= reserved + 39.;
    let y = if above {
        base.clamp(reserved + 47., size.y - 84.)
    } else {
        let drop = (eyes.y - crown.y).abs().max(35.);
        (eyes.y + drop + 20.).clamp(reserved + 13., size.y - 152.)
    };
    Some(Anchor {
        center: Vec2::new(x.round(), y.round()),
        above,
        tip: (eyes.x - x + half).round().clamp(7., width - 7.),
    })
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn pin_prompt(
    exp: Res<Expedition>,
    scale: Res<UiScale>,
    hud_layout: Option<Res<crate::hud::HudLayout>>,
    cameras: Query<(&Camera, &Transform), (With<IsDefaultUiCamera>, With<Camera3d>)>,
    residents: Query<(
        &crate::character_cast::LivingResidentActorRoot,
        &crate::character_cast::SimCastActor,
        &Transform,
        &Visibility,
    )>,
    mut panels: Query<
        (&Panel, &mut Node, &mut UiTransform),
        (Without<Pin>, Without<crate::gameplay::Ledger>),
    >,
    mut pins: Query<&mut Node, (With<Pin>, Without<crate::gameplay::Ledger>)>,
    mut ledger: Query<&mut Node, With<crate::gameplay::Ledger>>,
) {
    let project_person = |id: u64| {
        if !exp.is_archviz() {
            return None;
        }
        let (camera, pose) = cameras.single().ok()?;
        let (_, actor, root, _) = residents
            .iter()
            .find(|(tag, _, _, vis)| tag.0 == id && **vis != Visibility::Hidden)?;
        let scale = scale.0;
        if !scale.is_finite() || scale <= 0. {
            return None;
        }
        let eye = crate::character_cast::acting_eye_position(actor, &GlobalTransform::from(*root));
        let camera_pose = GlobalTransform::from(*pose);
        let project = |p| {
            camera
                .world_to_viewport(&camera_pose, p)
                .ok()
                .map(|v| v / scale)
        };
        Some((
            camera.logical_target_size()? / scale,
            project(eye)?,
            project(eye + Vec3::Y * 0.134)?,
        ))
    };
    if let Ok(mut bag) = ledger.single_mut()
        && bag.display != Display::None
    {
        // Pull the inventory across only when the person actually moves
        // to the opposite side. Use hysteresis around the frame centre.
        let target = exp.bread.partner(&exp.world).or_else(|| exp.visit.target());
        let x = target
            .and_then(project_person)
            .and_then(|(size, eye, _)| (size.x > 0.).then_some(eye.x / size.x));
        let left = bag_on_left(x, bag.left != Val::Auto)
            && !exp.visit.details
            && crate::shop_encounter::in_shop(&exp);
        let edge = hud_layout
            .as_deref()
            .map_or(24.0, |l| l.safe_column_ui[0] + 24.0);
        let (l, r) = if left {
            (px(edge), Val::Auto)
        } else {
            (Val::Auto, px(edge))
        };
        if bag.left != l || bag.right != r {
            bag.left = l;
            bag.right = r;
        }
    }
    let Some((_, mut node, mut tf)) = panels
        .iter_mut()
        .find(|(p, n, _)| matches!(p, Panel::Prompt) && n.display != Display::None)
    else {
        return;
    };
    let Ok(mut pin) = pins.single_mut() else {
        return;
    };
    let at = exp
        .visit
        .target()
        .and_then(project_person)
        .and_then(|(size, eyes, crown)| {
            let width = if exp.visit.feedback.is_some() {
                236.
            } else {
                201.
            };
            anchor(size, eyes, crown, width).map(|a| (a, width))
        });
    let mut next = node.clone();
    let mut tip = pin.clone();
    let translation;
    if let Some((a, width)) = at {
        next.width = px(width);
        next.max_width = Val::Auto;
        next.top = px(a.center.y);
        next.left = px(a.center.x);
        next.right = Val::Auto;
        next.bottom = Val::Auto;
        translation = UiTransform::from_translation(Val2::new(
            percent(-50.),
            percent(if a.above { -100. } else { 0. }),
        ));
        tip.display = Display::Flex;
        tip.left = px(a.tip - 5.);
        tip.top = if a.above { Val::Auto } else { px(-5.) };
        tip.bottom = if a.above { px(-5.) } else { Val::Auto };
    } else {
        // Overhead, offscreen or still loading. Do not point to a stranger.
        next.width = Val::Auto;
        next.max_width = percent(50.);
        next.top = Val::Auto;
        next.left = percent(50.);
        next.right = Val::Auto;
        next.bottom = percent(11.5);
        translation = UiTransform::from_translation(Val2::new(percent(-50.), px(0)));
        tip.display = Display::None;
    }
    tf.set_if_neq(translation);
    node.set_if_neq(next);
    pin.set_if_neq(tip);
}

fn bag_on_left(eye: Option<f32>, was_left: bool) -> bool {
    eye.is_some_and(|x| x > if was_left { 0.43 } else { 0.57 })
}

#[test]
fn inventory_clears_the_listener_without_oscillating_on_a_turn() {
    assert!(bag_on_left(Some(0.71), false));
    for x in [0.46, 0.50, 0.55] {
        assert!(bag_on_left(Some(x), true));
        assert!(!bag_on_left(Some(x), false));
    }
    assert!(!bag_on_left(Some(0.22), true));
    assert!(!bag_on_left(None, true));
}

#[test]
fn name_tracks_the_person_and_keeps_the_tip_on_target_at_screen_edges() {
    let size = Vec2::new(1152., 648.);
    for x in [20., 155., 681., 1130.] {
        let eyes = Vec2::new(x, 219.);
        let tag = anchor(size, eyes, eyes - Vec2::Y * 42., 224.).unwrap();
        assert!(tag.above && tag.center.y <= 163.);
        assert!((tag.center.x - 112. + tag.tip - x).abs() <= 1.);
        assert!((122.0..=1030.).contains(&tag.center.x));
    }
    for crown_y in [138., 144., 150., 158., 165.] {
        let crown = Vec2::new(699., crown_y);
        let tag = anchor(size, crown + Vec2::Y * 34., crown, 224.).unwrap();
        assert!(tag.above && tag.center.y <= crown_y - 6. && tag.center.y >= 131.);
    }
    let near = anchor(size, Vec2::new(512., 105.), Vec2::new(512., 30.), 224.).unwrap();
    assert!(!near.above && near.center.y >= 180.);
    assert!(anchor(size, Vec2::NEG_X, Vec2::ZERO, 224.).is_none());
    assert!(anchor(size, Vec2::NAN, Vec2::ZERO, 224.).is_none());
}

fn heading(c: &Card) -> &'static str {
    match c.page {
        1 => match c.book.friendship {
            Friendship::New => "FRIENDSHIP   /   JUST MET",
            Friendship::Familiar => "FRIENDSHIP   /   ACQUAINTANCES",
            Friendship::Friends => "FRIENDSHIP   /   FRIENDS",
            Friendship::Close => "FRIENDSHIP   /   CLOSE FRIENDS",
        },
        2 if c.book.boundary_options.is_some() => "PERSONAL BOUNDARIES",
        2 => match c.book.romance {
            Romance::Interested => "ROMANCE   /   A SPARK",
            Romance::Mutual => "ROMANCE   /   MUTUAL FEELINGS",
            Romance::Partners => "ROMANCE   /   PARTNERS",
            _ => "ROMANCE   /   GETTING TO KNOW YOU",
        },
        _ if c.book.romance == Romance::FriendsOnly => "IN CONVERSATION   /   JUST FRIENDS",
        _ => "IN CONVERSATION",
    }
}

fn option_line(action: SocialAction) -> (&'static str, Mark) {
    use SocialAction::*;
    match action {
        Chat => ("Chat for a moment", Mark::Speak),
        Bread => ("Offer bread", Mark::Bread),
        News => ("Ask for local news", Mark::Paper),
        Goodbye => ("Say goodbye", Mark::Leave),
        AskDay => ("Ask about their day", Mark::Day),
        Encourage => ("Offer encouragement", Mark::Pair),
        Confide => ("Confide in them", Mark::Speak),
        Advice => ("Ask for advice", Mark::Paper),
        Flirt => ("Flirt a little", Mark::Heart),
        Feelings => ("Share your feelings", Mark::Speak),
        HoldHands => ("Ask to hold hands", Mark::Pair),
        Partners => ("Ask to be partners", Mark::Union),
        StepBack => ("End the romance", Mark::Leave),
    }
}

fn explain(why: Lock) -> &'static str {
    match why {
        Lock::Done => "You've already done this.",
        Lock::Empty => "Buy a loaf to offer one.",
        Lock::NotHere => "This isn't a good place for that.",
        Lock::TalkFirst => "Chat a little first.",
        Lock::MeetAgain => "Get to know each other over a few visits.",
        Lock::EarnTrust => "Build trust by talking on other visits.",
        Lock::Later => "Give them a little time.",
        Lock::AdultsOnly | Lock::FriendsOnly => "Keep it friendly.",
        Lock::FreeHands => "Wait until you both have a hand free.",
        Lock::AtWork => "Wait until they're off duty.",
        Lock::AskDay => "Start by asking about their day.",
        Lock::Encourage => "Offer encouragement to grow closer.",
        Lock::Confide => "Confide in each other first.",
        Lock::Flirt => "Ask about their interest first.",
        Lock::Feelings => "You both need to share your feelings first.",
    }
}

pub(super) fn note(c: &Card, pad: bool) -> (&'static str, bool) {
    if c.hold().is_some() {
        return ("You can let go at any time.", false);
    }
    if c.armed.is_some() {
        return ("Select again to confirm or move to cancel.", false);
    }
    let selected = c.selected();
    if let Some(why) = selected.lock {
        if why != Lock::Done {
            return (explain(why), false);
        }
        if c.options().actions.iter().all(|a| a.lock.is_some()) {
            return (
                if pad {
                    "All caught up. LB / RB to change topic."
                } else {
                    "All caught up. ← / → to change topic."
                },
                false,
            );
        }
        return (
            match selected.action {
                SocialAction::AskDay => "You know each other a little better.",
                SocialAction::Encourage => "You're friends now.",
                SocialAction::Confide => "You're close friends.",
                SocialAction::Feelings => "You both feel the same way.",
                SocialAction::Partners => "You're already partners.",
                SocialAction::Chat => "You've had a chance to catch up.",
                SocialAction::News => "That's all the news for now.",
                _ => explain(Lock::Done),
            },
            false,
        );
    }
    // The star can stay on a different row. Only explain the action
    // the player is about to take, including when browsing with Ideas.
    let Some(why) = selected.reason.filter(|_| c.star() == Some(c.row)) else {
        return (
            match selected.action {
                SocialAction::Chat => "Take a moment to catch up.",
                SocialAction::News => "Find out what's happening nearby.",
                SocialAction::Bread => "Offer one loaf from your bag.",
                SocialAction::Goodbye => "Let them get back to their day.",
                SocialAction::StepBack => "Your friendship will stay as it is.",
                SocialAction::HoldHands => "Ask first. Either of you can let go.",
                _ => "Give them time to answer.",
            },
            false,
        );
    };
    use Reason::*;
    (
        match why {
            FirstMeeting => "A short chat can break the ice.",
            Hungry => "They look hungry. You have bread to share.",
            HasNews => "They may have news to share.",
            Busy => "They seem busy. Give them some space.",
            Familiar => "A little conversation could go a long way.",
            Friend => "A close friend may have useful advice.",
            Trust => "You know each other well enough to open up.",
            Support => "A kind word might help.",
            Interest => "You know each other well enough to ask.",
            Mutual => "You've flirted. See how they feel.",
            Partners => "You've both spoken about your feelings.",
        },
        true,
    )
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync(
    exp: Res<Expedition>,
    time: Option<Res<Time>>,
    accessibility: Option<Res<crate::hud::AccessibilitySettings>>,
    hud: Res<crate::HudVisibility>,
    bag: Option<Res<crate::gameplay::InventoryPanel>>,
    ink: Res<Print>,
    mut icons: Query<(&Glyph, &mut ImageNode)>,
    mut tips: Query<(&Tip, &mut ImageNode), Without<Glyph>>,
    mut tabs: Query<
        (&Tab, &mut BorderColor, &mut Node, &mut Outline),
        (Without<Panel>, Without<Row>, Without<Milestone>),
    >,
    mut panels: Query<
        (
            &Panel,
            &mut Node,
            &mut crate::hud::PanelTransition,
            &mut UiTransform,
        ),
        (Without<Tab>, Without<Row>, Without<Milestone>),
    >,
    mut rows: Query<
        (&Row, &mut BackgroundColor, &mut Outline),
        (Without<Panel>, Without<Tab>, Without<Milestone>),
    >,
    mut history: Query<
        (
            &Milestone,
            &mut Node,
            &mut BorderColor,
            &mut BackgroundColor,
        ),
        (Without<Panel>, Without<Row>, Without<Tab>),
    >,
    mut labels: Query<(&Label, &mut Text, &mut TextColor)>,
    mut previous: Local<Option<(u64, String)>>,
    mut count: Local<Option<(u32, String)>>,
) {
    let v = &exp.visit;
    let show = exp.bread.beat.is_none()
        && exp
            .shelf_reach
            .as_ref()
            .is_none_or(|r| r.presentation(&exp.world).is_none());
    let card = v.card.as_ref().filter(|_| show);
    let prompt = show
        && (v.feedback.is_some() || !bag.is_some_and(|s| s.open))
        && !v.details
        && card.is_none()
        && (hud.0 != Visibility::Hidden || v.rebuffed())
        && (v.focus.is_some() || v.feedback.is_some());
    let dt = time.as_deref().map_or(0.0, Time::delta_secs);
    let reduce_motion = accessibility.as_deref().is_some_and(|a| a.reduce_motion);
    for (p, mut node, mut transition, mut tf) in &mut panels {
        let on = match p {
            Panel::Actions => card.is_some() && (!exp.is_archviz() || v.hold().is_none()),
            Panel::Hands => card.is_some() && exp.is_archviz() && v.hold().is_some(),
            Panel::Prompt => prompt,
        };
        let display = if on { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
        let eased = transition.advance(on, dt, reduce_motion);
        let offset = if reduce_motion {
            0.0
        } else {
            (1.0 - eased) * 8.0
        };
        match p {
            Panel::Actions => {
                tf.set_if_neq(UiTransform::from_translation(Val2::new(
                    px(offset),
                    percent(-50.),
                )));
            }
            Panel::Hands => {
                tf.set_if_neq(UiTransform::from_translation(Val2::new(px(0), px(offset))));
            }
            Panel::Prompt => {}
        }
    }
    let pad = v.controls.gamepad;
    if exp.is_archviz() && v.hold().is_some() {
        return;
    }
    if let Some(c) = card {
        let bread = loaves(&exp.world);
        if count.as_ref().is_none_or(|(n, _)| *n != bread) {
            *count = Some((
                bread,
                if bread == 0 {
                    "Empty".to_owned()
                } else {
                    format!("{bread} in bag")
                },
            ));
        }
        let (accent, steps) = path_style(
            c.page,
            c.book.friendship,
            c.book.romance,
            c.book.boundary_options.is_some(),
        );
        for (Milestone(index), mut node, mut border, mut fill) in &mut history {
            let visible = *index == 0 || steps.is_some();
            let display = if visible {
                Display::Flex
            } else {
                Display::None
            };
            if node.display != display {
                node.display = display;
            }
            let done = steps.is_none_or(|n| *index < n);
            border.set_if_neq(BorderColor::all(accent));
            fill.set_if_neq(BackgroundColor(if done { accent } else { Color::NONE }));
        }
        let (hint, suggesting) = note(c, pad);
        let options = c.options();
        let disabled = |i| !c.ready(i);
        for (Tip(row), mut image) in &mut tips {
            let color = match row {
                Some(i) if c.star() == Some(*i) && c.hold().is_none() && c.armed.is_none() => {
                    if *i == c.row { INK } else { print::SEA }
                }
                None if suggesting => print::SEA,
                None => MUTE,
                _ => Color::NONE,
            };
            if image.color != color {
                image.color = color;
            }
            let symbol = ink.symbol(if row.is_some() || suggesting {
                Mark::Star
            } else if c.selected().lock == Some(Lock::Done) {
                Mark::Check
            } else if c.selected().lock.is_some() {
                Mark::Lock
            } else {
                Mark::Speak
            });
            if image.image != *symbol {
                image.image = symbol.clone();
            }
        }
        for (Tab(i), mut border, mut node, mut outline) in &mut tabs {
            let value = if *i < c.page_count() {
                Display::Flex
            } else {
                Display::None
            };
            if node.display != value {
                node.display = value;
            }
            let active_tab = c.page == *i;
            border.set_if_neq(BorderColor::all(if active_tab {
                accent
            } else {
                print::RULE
            }));
            outline.set_if_neq(crate::hud::focus_ring(active_tab));
        }
        for (Glyph(i), mut image) in &mut icons {
            let choice = options.actions[*i];
            let symbol = ink.symbol(match choice.lock {
                Some(Lock::Done) => Mark::Check,
                Some(Lock::Empty) | None => option_line(choice.action).1,
                Some(_) => Mark::Lock,
            });
            if image.image != *symbol {
                image.image = symbol.clone();
            }
            let color = if *i == c.row {
                INK
            } else if disabled(*i) {
                MUTE
            } else {
                accent
            };
            if image.color != color {
                image.color = color
            }
        }
        for (Row(i), mut bg, mut outline) in &mut rows {
            let chosen = c.row == *i;
            bg.set_if_neq(BackgroundColor(if chosen {
                if disabled(*i) {
                    MUTE
                } else {
                    Color::srgb(1., 0.823, 0.56)
                }
            } else {
                if disabled(*i) {
                    Color::srgba(0.05, 0.07, 0.07, 0.26)
                } else {
                    Color::srgba(0.53, 0.65, 0.58, 0.14)
                }
            }));
            outline.set_if_neq(crate::hud::focus_ring(chosen));
        }
        for (label, mut text, mut color) in &mut labels {
            let value = match label {
                Label::Name => c.name.as_str(),
                Label::Heading => {
                    color.set_if_neq(TextColor(accent));
                    heading(c)
                }
                Label::Speech => c.speech(),
                Label::Category(i) => {
                    color.set_if_neq(TextColor(if *i == c.page { accent } else { MUTE }));
                    if *i != 2 {
                        continue;
                    }
                    if c.book.boundary_options.is_some() {
                        "Boundaries"
                    } else {
                        "Romance"
                    }
                }
                Label::Shoulder(left) => match (left, pad) {
                    (true, true) => "LB",
                    (false, true) => "RB",
                    (true, false) => "←",
                    (false, false) => "→",
                },
                Label::Note => {
                    color.set_if_neq(TextColor(if suggesting { print::SEA } else { MUTE }));
                    hint
                }

                Label::Detail(i) => {
                    color.set_if_neq(TextColor(if *i == c.row { INK } else { MUTE }));
                    if options.actions[*i].action == SocialAction::Bread {
                        count.as_ref().map_or("", |(_, s)| s.as_str())
                    } else {
                        ""
                    }
                }
                Label::Option(i) => {
                    color.set_if_neq(TextColor(if *i == c.row {
                        INK
                    } else if disabled(*i) {
                        MUTE
                    } else {
                        PAPER
                    }));
                    if c.book.boundary_options.is_some()
                        && options.actions[*i].action == SocialAction::StepBack
                    {
                        "End past commitment"
                    } else {
                        option_line(options.actions[*i].action).0
                    }
                }
                _ => continue,
            };
            if text.0 != value {
                text.0 = value.into();
            }
        }
    } else if prompt {
        let (name, line) = if let Some(r) = v.feedback.as_ref() {
            let s = match r.answer {
                Reception::Greeted if pad => "Hello.    A   Talk",
                Reception::Greeted => "Hello.    Enter to talk",
                Reception::Ignored => "No response.",
                Reception::Dismissed { stepped_away: true } => "Steps away.",
                Reception::Dismissed {
                    stepped_away: false,
                } => "Not now.",
            };
            (r.name.as_str(), s)
        } else if let Some(n) = v.focus {
            if previous.as_ref().is_none_or(|(id, _)| *id != n.id) {
                *previous = Some((n.id, exp.world.resident_name(n.id)));
            }
            let s = if pad { "A   Talk" } else { "Enter   Talk" };
            let Some((_, name)) = previous.as_ref() else {
                return;
            };
            (name.as_str(), s)
        } else {
            return;
        };
        for (label, mut text, _) in &mut labels {
            let value = match label {
                Label::PromptName => name,
                Label::PromptText => line,
                _ => continue,
            };
            if text.0 != value {
                text.0 = value.into();
            }
        }
    }
}

#[cfg(test)]
mod hit_target_tests {
    use super::*;

    #[test]
    fn shop_menu_controls_meet_44px_hit_targets_and_have_focus_rings() {
        let mut app = App::new();
        app.init_resource::<Print>().add_systems(Startup, setup);
        app.update();

        let val_px = |v: Val| match v {
            Val::Px(p) => p,
            _ => 0.0,
        };
        let world = app.world_mut();
        let mut shoulders = 0;
        for (node, _outline) in world
            .query_filtered::<(&Node, &Outline), With<ShoulderKey>>()
            .iter(world)
        {
            assert!(val_px(node.min_width) >= crate::hud::MIN_TOUCH_TARGET_PX);
            assert!(val_px(node.min_height) >= crate::hud::MIN_TOUCH_TARGET_PX);
            assert!(val_px(node.height) >= crate::hud::MIN_TOUCH_TARGET_PX);
            shoulders += 1;
        }
        assert_eq!(shoulders, 2);

        let mut tabs = 0;
        for (node, _outline) in world
            .query_filtered::<(&Node, &Outline), With<Tab>>()
            .iter(world)
        {
            assert!(val_px(node.min_width) >= crate::hud::MIN_TOUCH_TARGET_PX);
            assert!(val_px(node.min_height) >= crate::hud::MIN_TOUCH_TARGET_PX);
            tabs += 1;
        }
        assert_eq!(tabs, 3);

        let mut rows = 0;
        for (node, _outline) in world
            .query_filtered::<(&Node, &Outline), With<Row>>()
            .iter(world)
        {
            assert!(val_px(node.min_width) >= crate::hud::MIN_TOUCH_TARGET_PX);
            assert!(val_px(node.min_height) >= crate::hud::MIN_TOUCH_TARGET_PX);
            rows += 1;
        }
        assert_eq!(rows, 4);
    }
}
