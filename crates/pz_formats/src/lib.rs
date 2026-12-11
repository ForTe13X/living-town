//! Version-specific codecs, separate from the game's complete save formats.

pub mod doors;
pub mod rooms;
pub mod strings;

use serde_json::Value;

/// Evaluate observations for the supported save components.
pub fn evaluate_vector(family: &str, input: &Value) -> Result<Value, String> {
    match family {
        "door_state" | "door_object_tail" | "plain_door_prefix" => doors::evaluate(family, input),
        _ => strings::evaluate(family, input),
    }
}
