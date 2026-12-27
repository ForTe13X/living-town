use super::*;
/// Millimetres in the building's own (x,z) axes. The origin is the OBB centre.
/// Integer extents keep fit tests independent of the renderer and its floating origin.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FloorRect {
    pub min: [i32; 2],
    pub max: [i32; 2],
}

impl FloorRect {
    pub(super) fn centered([x, z]: Local, [w, d]: Local) -> Self {
        let min = [x - w / 2, z - d / 2];
        Self {
            min,
            max: [min[0] + w, min[1] + d],
        }
    }

    pub fn size(self) -> Local {
        [self.max[0] - self.min[0], self.max[1] - self.min[1]]
    }

    pub fn center(self) -> Local {
        [
            (self.max[0] + self.min[0]) / 2,
            (self.max[1] + self.min[1]) / 2,
        ]
    }

    pub fn contains(self, [x, z]: Local) -> bool {
        self.min[0] <= x && x <= self.max[0] && self.min[1] <= z && z <= self.max[1]
    }

    pub fn encloses(self, other: Self) -> bool {
        self.contains(other.min) && self.contains(other.max)
    }

    pub fn intersects(self, other: Self) -> bool {
        self.min[0] < other.max[0]
            && self.max[0] > other.min[0]
            && self.min[1] < other.max[1]
            && self.max[1] > other.min[1]
    }

    pub fn expanded(self, by: i32) -> Self {
        Self {
            min: self.min.map(|v| v - by),
            max: self.max.map(|v| v + by),
        }
    }

    /// Segment vs box, including touching. Test both box axes and the
    /// segment normal. A swept footstep can clip a jamb midway through.
    pub fn crosses(self, a: Local, b: Local) -> bool {
        if a[0].max(b[0]) < self.min[0]
            || a[0].min(b[0]) > self.max[0]
            || a[1].max(b[1]) < self.min[1]
            || a[1].min(b[1]) > self.max[1]
        {
            return false;
        }
        let axis = [i64::from(a[1] - b[1]), i64::from(b[0] - a[0])];
        let delta = |i: usize| i64::from(self.min[i] + self.max[i] - 2 * a[i]);
        let span = self.size();
        (axis[0] * delta(0) + axis[1] * delta(1)).abs()
            <= axis[0].abs() * i64::from(span[0]) + axis[1].abs() * i64::from(span[1])
    }
}

pub(super) fn local_point(b: &NonGridBuilding, p: Point) -> Local {
    let [x, z] = b.obb.center;
    let dx = f64::from(p.x) - x;
    let dz = f64::from(p.y) - z;
    let (s, c) = b.obb.angle_rad.sin_cos();
    [(dx * c + dz * s) * 1000., (dz * c - dx * s) * 1000.].map(|v| v.round() as i32)
}

pub(super) fn rotate([x, z]: Local, turn: u8) -> Local {
    match turn & 3 {
        0 => [x, z],
        1 => [z, -x],
        2 => [-x, -z],
        _ => [-z, x],
    }
}

pub(super) fn oriented_size(size: Local, turn: u8) -> Local {
    if turn & 1 == 0 {
        size
    } else {
        [size[1], size[0]]
    }
}

pub(super) fn dist2([x, z]: Local, [u, v]: Local) -> i64 {
    i64::from(x - u).pow(2) + i64::from(z - v).pow(2)
}
