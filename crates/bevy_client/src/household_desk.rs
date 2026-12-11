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
        GlobalZIndex(8),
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
    exp: Res<Expedition>,
    mut panel: Single<&mut Visibility, With<Desktop>>,
    mut text: Single<&mut Text, With<DocumentText>>,
) {
    **panel = if exp.desk_draft.is_some() {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    if let Some(d) = &exp.desk_draft {
        let visible = if d.selected {
            format!("▸{}◂", d.text)
        } else {
            format!("{}│{}", &d.text[..d.cursor], &d.text[d.cursor..])
        };
        if text.0 != visible {
            text.0 = visible;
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
}
