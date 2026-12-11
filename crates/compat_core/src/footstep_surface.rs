//! Two independent surface parameters for an audible footfall.
//! The caller supplies the last tagged non-inventory tile object with properties.

#[derive(Clone, Copy, Debug)]
pub struct Listener {
    pub is_self: bool,
    pub deaf: bool,
    pub z: f32,
}

fn storey(z: f32) -> i32 {
    let whole = z as i32;
    if z < whole as f32 {
        whole.wrapping_sub(1)
    } else {
        whole
    }
}

pub fn listener_below(count: i32, actor_z: f32, slots: &[Option<Listener>]) -> bool {
    count == 1
        && slots
            .iter()
            .flatten()
            .find(|p| !p.is_self && !p.deaf)
            .is_some_and(|p| storey(p.z) < storey(actor_z))
}

pub fn base_material(
    listener_below: bool,
    snow: bool,
    has_stair: bool,
    last_material: Option<&str>,
) -> &'static str {
    if listener_below {
        return "Upstairs";
    }
    if snow {
        return "Snow";
    }
    const MATERIALS: [&str; 13] = [
        "Upstairs",
        "BrokenGlass",
        "Concrete",
        "Grass",
        "Gravel",
        "Puddle",
        "Snow",
        "Wood",
        "Carpet",
        "Dirt",
        "Sand",
        "Ceramic",
        "Metal",
    ];
    MATERIALS
        .into_iter()
        .find(|&material| Some(material) == last_material)
        .unwrap_or(if has_stair { "Wood" } else { "Concrete" })
}

pub fn overlay_material<'a>(
    broken_glass: bool,
    tilesets: impl IntoIterator<Item = &'a str>,
    puddles: f32,
) -> &'static str {
    if broken_glass {
        return "BrokenGlass";
    }
    for tileset in tilesets {
        match tileset {
            "d_trash_1" | "trash_01" => return "Garbage",
            "d_floorleaves_1" => return "Leaves",
            _ => {}
        }
    }
    if puddles > 0.5 {
        "PuddleDeep"
    } else if puddles > 0.1 {
        "PuddleShallow"
    } else {
        "None"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_take_priority_and_water_thresholds_are_open() {
        assert_eq!(base_material(true, true, true, Some("Metal")), "Upstairs");
        assert_eq!(base_material(false, true, true, Some("Metal")), "Snow");
        assert_eq!(base_material(false, false, true, Some("Metal")), "Metal");
        assert_eq!(base_material(false, false, true, Some("unknown")), "Wood");
        assert_eq!(
            overlay_material(true, ["d_floorleaves_1"], 0.6),
            "BrokenGlass"
        );
        assert_eq!(
            overlay_material(false, ["d_floorleaves_1", "trash_01"], 0.6),
            "Leaves"
        );
        assert_eq!(
            overlay_material(false, ["trash_01", "d_floorleaves_1"], 0.6),
            "Garbage"
        );
        assert_eq!(overlay_material(false, [], 0.5), "PuddleShallow");
        assert_eq!(overlay_material(false, [], 0.1), "None");
        assert_eq!(overlay_material(false, [], f32::NAN), "None");
    }
}
