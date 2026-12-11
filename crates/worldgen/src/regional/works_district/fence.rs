use super::*;

impl WorksAtlas {
    /// Only a frontage with road on its outward face and room for both returns gets a gate.
    pub(super) fn fence_road_front(
        &mut self,
        world: &RegionalWorld,
        mill: IndustrialSite,
        district: &WorksDistrict,
        index: usize,
    ) {
        let [dx, dy] = mill.forward;
        let tangent = [dy, -dx];
        let at = |u: i32, v: i32| {
            Point::new(
                mill.access.x + u * dy + v * dx,
                mill.access.y - u * dx + v * dy,
            )
        };
        let lateral = |p: Point| (p.x - mill.access.x) * dy - (p.y - mill.access.y) * dx;
        let outer = mill.half_width() + 2;
        let mut bounds = [-outer, outer];
        for t in &district.tenants {
            let edge = lateral(t.tenant.service_door());
            bounds[0] = bounds[0].min(edge - 2);
            bounds[1] = bounds[1].max(edge + 2);
        }
        let band = |u: i32| -> Option<Vec<Point>> {
            let mut strip = Vec::new();
            for v in (-7..=5).rev() {
                let p = at(u, v);
                if world.tile(p).terrain == Terrain::Road && mill.tile(p).is_none() {
                    // The atlas and stitched raster can disagree by one curb cell.
                    // Continue across existing roadway to confirm a classified link.
                    let joined = (0..=4)
                        .map(|n| at(u, v - n))
                        .take_while(|&q| world.tile(q).terrain == Terrain::Road)
                        .any(|q| world.stitched.as_ref().is_some_and(|roads| roads.covers(q)));
                    return (joined && !strip.is_empty()).then_some(strip);
                }
                if self
                    .chunks
                    .get(&p.chunk())
                    .is_some_and(|c| c.floors.contains_key(&p) || c.surfaces.contains_key(&p))
                {
                    return None;
                }
                match world.industry.at(p) {
                    Some((site, IndustryTile::Drive))
                        if site.id == mill.id && (-4..=5).contains(&u) => {}
                    Some(_) => return None,
                    None => {
                        bare(world, p)?;
                    }
                }
                strip.push(p);
            }
            None
        };
        // Ten consecutive open cells connect the real drive to the arterial.
        let Some(mouth) = (-4..=5).map(band).collect::<Option<Vec<_>>>() else {
            return;
        };
        let mut shoulders = Vec::new();
        for (start, end, step) in [(-5, bounds[0], -1), (6, bounds[1], 1)] {
            let mut strips = Vec::new();
            let mut u = start;
            while (u - end) * step <= 0 {
                let Some(column) = band(u) else {
                    break;
                };
                strips.push(column);
                u += step;
            }
            if strips.len() < 4 {
                return;
            }
            shoulders.extend(strips);
        }
        for strip in shoulders {
            let cell = strip[0];
            self.chunks
                .entry(cell.chunk())
                .or_default()
                .fences
                .insert(cell, tangent);
            for p in strip {
                self.chunks
                    .entry(p.chunk())
                    .or_default()
                    .surfaces
                    .insert(p, (index, WorksSurface::GravelShoulder));
            }
        }
        for p in mouth.into_iter().flatten() {
            if mill.tile(p).is_none() {
                self.chunks
                    .entry(p.chunk())
                    .or_default()
                    .surfaces
                    .insert(p, (index, WorksSurface::ServiceLane));
            }
        }
    }
}
