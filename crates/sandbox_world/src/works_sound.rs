use crate::{
    Sandbox, WorldSource,
    acoustics_3d::{
        AcousticMaterial, FloorAcousticQuery, VenueAcousticClass, evaluate_floor_acoustics,
        material_from_step_surface, sample_floor_plan_enclosure,
    },
};
use worldgen::{
    RoomKind,
    regional::WorksTenantKind,
    storeys::{FloorCellKind, StoreyPosition},
};

impl Sandbox {
    /// Sample the fitted finish beneath the player, including the showroom's stockroom door.
    pub fn works_step_surface(&self) -> Option<&'static str> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        if self.player_level() != 0 {
            return None;
        }
        let p = self.player();
        if let Some(a) = region.works_tenant_at(p) {
            let tile = a.plan().resolved_storeys.as_ref()?.floor(0)?.cell(p)?;
            return Some(match (a.tenant.kind, tile) {
                (WorksTenantKind::Office, FloorCellKind::Room(RoomKind::Reading))
                    if a.tenant.fitted_office =>
                {
                    "Carpet"
                }
                (WorksTenantKind::Office, _) | (_, FloorCellKind::Room(RoomKind::Bath)) => {
                    "Ceramic"
                }
                (WorksTenantKind::Retail, FloorCellKind::Room(RoomKind::Retail))
                    if a.tenant.showroom_entry_tile(p) =>
                {
                    "Ceramic"
                }
                (WorksTenantKind::Retail, FloorCellKind::Room(RoomKind::Retail)) => "Carpet",
                (WorksTenantKind::Retail, FloorCellKind::Door) if p == a.tenant.door => "Carpet",
                _ => "Concrete",
            });
        }
        region.works_surface_at(p).map(|s| match s {
            worldgen::regional::WorksSurface::GravelShoulder => "Gravel",
            _ => "Concrete",
        })
    }

    pub fn works_inside_fraction(&self) -> Option<f32> {
        self.works_enclosure_at(StoreyPosition {
            point: self.player(),
            level: self.player_level(),
        })
    }

    /// Unified `acoustics_3d` floor enclosure, aperture, transmission, and RT60 query for
    /// an active industrial works tenant or yard surface at the player's position.
    pub fn works_acoustic_query(&self) -> Option<FloorAcousticQuery> {
        self.works_acoustic_query_at(StoreyPosition {
            point: self.player(),
            level: self.player_level(),
        })
    }

    pub(crate) fn works_acoustic_query_at(
        &self,
        pos: StoreyPosition,
    ) -> Option<FloorAcousticQuery> {
        let enclosure = self.works_enclosure_at(pos)?;
        let surface = if pos.point == self.player() && pos.level == self.player_level() {
            self.works_step_surface()
        } else {
            None
        };
        let material = material_from_step_surface(surface, AcousticMaterial::Stone);
        Some(evaluate_floor_acoustics(
            enclosure,
            VenueAcousticClass::Atelier,
            material,
        ))
    }

    pub(crate) fn works_enclosure_at(&self, pos: StoreyPosition) -> Option<f32> {
        let WorldSource::Region(region) = self.worldgen() else {
            return None;
        };
        if pos.level != 0 {
            return None;
        }
        let p = pos.point;
        if let Some(a) = region.works_tenant_at(p) {
            let floor = a.plan().resolved_storeys.as_ref()?.floor(0)?;
            let mesh = a
                .warehouse_layout()
                .map_or(&[][..], |fit| fit.partition.as_slice());
            let indoors =
                |q| match floor.cell(q) {
                    Some(FloorCellKind::Wall) => [(0, 1), (0, -1), (1, 0), (-1, 0)]
                        .into_iter()
                        .all(|(dx, dy)| {
                            floor
                                .cell(worldgen::Point::new(q.x + dx, q.y + dy))
                                .is_some()
                        }),
                    Some(_) => true,
                    None => false,
                };
            return Some(sample_floor_plan_enclosure(
                p,
                floor,
                |door_pos| self.door_open_at(door_pos),
                indoors,
                |a, b| mesh.binary_search(&[a.min(b), a.max(b)]).is_ok(),
            ));
        }
        region.works_surface_at(p).map(|_| 0.0)
    }
}
