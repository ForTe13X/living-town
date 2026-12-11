//! One property collection fits the two separate sleep surfaces and their shared reading light.
use super::lodging::Asset;
use super::*;

pub(super) struct Models {
    pub frame: [Asset; 2],
    made: [Asset; 2],
    used: [[Asset; 2]; 2],
    pub case: [Asset; 2],
    pub table: [Asset; 2],
    pub lamp: [Asset; 2],
}
impl Models {
    pub(super) fn load(server: &AssetServer) -> Self {
        let set = |name: &str| {
            std::array::from_fn(|i| {
                server.load(
                    GltfAssetLabel::Scene(i).from_asset(format!("kits/models/twin-{name}.glb")),
                )
            })
        };
        Self {
            frame: set("frame"),
            made: set("made"),
            used: [set("used"), set("used-left")],
            case: set("nightstand"),
            table: set("writing-table"),
            lamp: set("reading-lamp"),
        }
    }

    pub(super) fn covers(
        &self,
        dye: usize,
        bed: &worldgen::furnishing::lodging::GuestBed,
    ) -> [Asset; 2] {
        let (dx, dz) = SIDES[usize::from(bed.facing)];
        let left = (bed.approach.x - bed.head.x) * (-dz) + (bed.approach.y - bed.head.y) * dx < 0;
        [
            self.made[dye].clone(),
            self.used[usize::from(left)][dye].clone(),
        ]
    }
}
