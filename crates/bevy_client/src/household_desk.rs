//! The current terminal's editable document. A draft belongs to the open editor;
//! committing it uses the same world action as a recorded visit.
use super::{Expedition, footfall_audio::Cue, label, sound};
use bevy::{input::keyboard::KeyboardInput, prelude::*};
use worldgen::furnishing::activity::ActivityKind;

pub(super) struct Draft {
    text: String,
    cursor: usize,
    selected: bool,
}

impl Draft {
    fn new(text: String) -> Self {
        Self {
            cursor: text.len(),
            text,
            selected: false,
        }
    }

    fn insert(&mut self, text: &str) {
        let occupied = if self.selected { 0 } else { self.text.len() };
        if occupied + text.len() > 512 {
            return;
        }
        if self.selected {
            self.text.clear();
            self.cursor = 0;
        }
        self.text.insert_str(self.cursor, text);
        self.cursor += text.len();
        self.selected = false;
    }

    fn previous(&self) -> usize {
        self.text[..self.cursor]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    fn next(&self) -> usize {
        self.cursor
            + self.text[self.cursor..]
                .chars()
                .next()
                .map_or(0, char::len_utf8)
    }

    fn edit(&mut self, event: &KeyboardInput, control: bool) {
        match event.key_code {
            KeyCode::KeyA if control => {
                self.selected = true;
                return;
            }
            KeyCode::Backspace | KeyCode::Delete if self.selected => {
                self.insert("");
            }
            KeyCode::Backspace => {
                let start = self.previous();
                self.text.drain(start..self.cursor);
                self.cursor = start;
            }
            KeyCode::Delete => {
                self.text.drain(self.cursor..self.next());
            }
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.text.len(),
            KeyCode::ArrowLeft => self.cursor = if self.selected { 0 } else { self.previous() },
            KeyCode::ArrowRight => {
                self.cursor = if self.selected {
                    self.text.len()
                } else {
                    self.next()
                }
            }
            KeyCode::Enter | KeyCode::NumpadEnter => self.insert("\n"),
            _ => {
                if !control
                    && let Some(text) = &event.text
                    && !text.chars().any(char::is_control)
                {
                    self.insert(text);
                }
                return;
            }
        }
        self.selected = false;
    }
}

pub(super) fn open(exp: &mut Expedition) -> bool {
    if let Some(session) = exp.world.player_home_activity()
        && session.kind == ActivityKind::Study
        && let Some(doc) = exp.world.home_document(session.fixture)
    {
        exp.desk_draft = Some(Draft::new(doc.text));
        return true;
    }
    false
}

impl Draft {
    pub(super) fn replace(&mut self, text: &str) {
        self.selected = true;
        self.insert(text);
    }
    pub(super) fn text(&self) -> &str {
        &self.text
    }
}

pub(super) fn commit(exp: &mut Expedition) -> bool {
    let Some(draft) = exp.desk_draft.take() else {
        return false;
    };
    if save(exp, &draft.text).is_some() {
        true
    } else {
        exp.desk_draft = Some(draft);
        false
    }
}

fn save(exp: &mut Expedition, text: &str) -> Option<u32> {
    let doc = exp.world.edit_home_document(text)?;
    exp.status = format!("Document saved at revision {}.", doc.revision);
    sound(exp, Cue::Typing);
    Some(doc.revision)
}

pub(super) fn handle(
    exp: &mut Expedition,
    keys: &ButtonInput<KeyCode>,
    events: &mut MessageReader<KeyboardInput>,
) -> bool {
    let enter = keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]);
    if exp.desk_draft.is_none() {
        events.clear();
        return enter && open(exp);
    }
    let control = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    if keys.just_pressed(KeyCode::Escape) {
        exp.desk_draft = None;
    } else if control && enter {
        commit(exp);
    } else if let Some(draft) = &mut exp.desk_draft {
        for event in events.read().filter(|e| e.state.is_pressed()) {
            draft.edit(event, control);
        }
    }
    events.clear();
    true
}

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct DeskHudSet;

#[derive(Component)]
struct Desktop;
#[derive(Component)]
struct DocumentText;

pub(super) fn install(app: &mut App) {
    app.add_systems(Startup, setup).add_systems(
        Update,
        display
            .in_set(crate::SimSet::Hud)
            .in_set(DeskHudSet)
            .after(crate::hud::update_hud)
            .run_if(crate::native_movie::fixed::gameplay_step),
    );
}

fn setup(mut cmd: Commands) {
    cmd.spawn((
        Desktop,
        Node {
            position_type: PositionType::Absolute,
            left: percent(6),
            top: percent(8),
            width: px(490),
            padding: UiRect::all(px(18)),
            flex_direction: FlexDirection::Column,
            row_gap: px(10),
            ..default()
        },
        GlobalZIndex(crate::hud::layers::Z_HOUSEHOLD_DESK),
        Visibility::Hidden,
        BackgroundColor(Color::srgb(0.055, 0.10, 0.095)),
    ))
    .with_children(|panel| {
        panel.spawn(label(
            "Household document",
            19.,
            Color::srgb(0.93, 0.91, 0.83),
        ));
        panel.spawn((DocumentText, label("", 17., Color::srgb(0.80, 0.93, 0.81))));
        panel.spawn(label(
            "Ctrl + Enter to save   ·   Esc to discard changes",
            14.,
            Color::srgb(0.68, 0.74, 0.70),
        ));
    });
}

fn display(
    exp: Option<Res<Expedition>>,
    hud: Option<Res<crate::HudVisibility>>,
    hud_layout: Option<Res<crate::hud::HudLayout>>,
    mut panels: Query<(&mut Visibility, &mut Node), With<Desktop>>,
    mut texts: Query<&mut Text, With<DocumentText>>,
) {
    let hud_hidden = hud.as_deref().is_some_and(|h| h.0 == Visibility::Hidden);
    let draft = exp.as_deref().and_then(|e| e.desk_draft.as_ref());
    let desired = if draft.is_some() && !hud_hidden {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for (mut panel, mut node) in &mut panels {
        panel.set_if_neq(desired);
        if let Some(layout) = hud_layout.as_deref() {
            let safe_x = layout.safe_column_ui[0];
            let safe_w = layout.safe_column_ui[2];
            let desired_width = px(490.0_f32.min((safe_w - 36.0).max(320.0)));
            let desired_left = px(safe_x + (safe_w * 0.06).max(18.0));
            if node.width != desired_width {
                node.width = desired_width;
            }
            if node.left != desired_left {
                node.left = desired_left;
            }
        }
    }
    if desired == Visibility::Visible
        && let Some(d) = draft
    {
        let visible = if d.selected {
            format!("▸{}◂", d.text)
        } else {
            format!("{}│{}", &d.text[..d.cursor], &d.text[d.cursor..])
        };
        for mut text in &mut texts {
            if text.0 != visible {
                text.0.clone_from(&visible);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edited_multibyte_text_keeps_utf8_boundaries_and_the_storage_limit() {
        let mut d = Draft::new("陶器".into());
        assert_eq!(d.previous(), 3);
        d.cursor = d.previous();
        d.insert("é");
        assert_eq!(d.text, "陶é器");
        assert_eq!(d.next(), 8);
        d.selected = true;
        d.insert(&"x".repeat(513));
        assert_eq!(d.text, "陶é器");
        d.insert("日誌");
        assert_eq!((d.text.as_str(), d.cursor), ("日誌", 6));
    }

    #[test]
    fn desk_overlay_handles_missing_entities_safely_and_honors_f2_visibility() {
        // Without setup entities or Expedition, display must be a safe no-op (no Single<> panic).
        let mut empty_app = App::new();
        empty_app.add_systems(Update, display);
        empty_app.update();

        let mut app = App::new();
        let mut exp = Expedition::test_instance(sandbox_world::Sandbox::new(42));
        exp.desk_draft = Some(Draft::new("Ledger note".into()));
        app.insert_resource(exp)
            .insert_resource(crate::HudVisibility(Visibility::Inherited))
            .init_resource::<crate::hud::HudLayout>()
            .add_systems(Startup, setup)
            .add_systems(Update, display);
        app.update();

        let (vis, z, body) = {
            let world = app.world_mut();
            let (v, z) = {
                let mut pq = world.query_filtered::<(&Visibility, &GlobalZIndex), With<Desktop>>();
                let (v, z) = pq.single(world).expect("Desktop entity");
                (*v, z.0)
            };
            let body = {
                let mut tq = world.query_filtered::<&Text, With<DocumentText>>();
                tq.single(world).expect("DocumentText entity").0.clone()
            };
            (v, z, body)
        };
        assert_eq!(vis, Visibility::Visible);
        assert_eq!(z, crate::hud::layers::Z_HOUSEHOLD_DESK);
        assert_eq!(body, "Ledger note│");

        // Pressing F2 hides the household desk overlay even while a draft is open.
        app.world_mut().resource_mut::<crate::HudVisibility>().0 = Visibility::Hidden;
        app.update();
        let hidden_vis = {
            let world = app.world_mut();
            let mut pq = world.query_filtered::<&Visibility, With<Desktop>>();
            *pq.single(world).expect("Desktop entity")
        };
        assert_eq!(hidden_vis, Visibility::Hidden);

        // Restoring F2 brings the draft editor back cleanly.
        app.world_mut().resource_mut::<crate::HudVisibility>().0 = Visibility::Inherited;
        app.update();
        let restored_vis = {
            let world = app.world_mut();
            let mut pq = world.query_filtered::<&Visibility, With<Desktop>>();
            *pq.single(world).expect("Desktop entity")
        };
        assert_eq!(restored_vis, Visibility::Visible);
    }
}
