//! Record the real shutter and cart at a warehouse's signed receiving address.
use super::{Position, Value, json};
use crate::{Expedition, interact};
use sandbox_world::{ActionResult, WorldSource};
use serde::Deserialize;
use worldgen::Point;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Freight {
    Idle,
    Loaded,
    Receiving,
    Returning,
}

impl Freight {
    fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Loaded => "loaded",
            Self::Receiving => "receiving",
            Self::Returning => "returning",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Watch {
    anchor: Point,
    open: bool,
    freight: Option<Freight>,
    cart_at: Option<Point>,
    control: Option<Point>,
}

impl Watch {
    pub(super) fn uses_control(self) -> bool {
        self.control.is_some()
    }

    pub(super) fn valid_at(self, player: Position) -> bool {
        player.level == 0
            && self.anchor.in_bounds()
            && self.cart_at.is_none_or(|p| p.in_bounds())
            && (self.cart_at.is_none() || self.freight != Some(Freight::Idle))
            && self.control.is_none_or(|p| {
                p.in_bounds()
                    && p.x
                        .abs_diff(player.point.x)
                        .saturating_add(p.y.abs_diff(player.point.y))
                        == 1
            })
    }

    pub(super) fn sample(self, exp: &mut Expedition, sent: &mut bool) -> Option<(bool, Value)> {
        let (bay, rack, primary) = {
            let WorldSource::Region(region) = exp.world.worldgen() else {
                return None;
            };
            let address = region.works_tenant_at(self.anchor)?;
            let selected = address
                .receiving_routes()
                .find(|route| route.bay.is_some_and(|bay| bay.anchor == self.anchor))?;
            (
                *selected.bay?,
                selected.receiver,
                address.loading_bay()?.anchor,
            )
        };
        if !*sent
            && self.control.is_some_and(|control| {
                bay.control == Some(control)
                    && exp.world.works_loading_control_in_reach() == Some(control)
            })
            && exp.world.door_open(bay.anchor) != self.open
        {
            *sent = matches!(
                interact(exp, self.control?),
                ActionResult::DoorOpened | ActionResult::DoorClosed
            );
        }
        let open = exp.world.door_open(bay.anchor);
        let cart = exp
            .world
            .works_freight_carts()
            .into_iter()
            .find(|cart| cart.bay == Some(bay.anchor));
        let phase = cart.as_ref().map_or(Freight::Idle, |cart| {
            if cart.at_receiving {
                Freight::Receiving
            } else if cart.quantity == 0 {
                Freight::Returning
            } else {
                Freight::Loaded
            }
        });
        let at_expected_cell = self.cart_at.is_none_or(|p| {
            cart.as_ref().is_some_and(|c| {
                (c.position[0] - p.x as f32)
                    .abs()
                    .max((c.position[1] - p.y as f32).abs())
                    <= 0.5
            })
        });
        let matched = open == self.open
            && self.freight.is_none_or(|expected| phase == expected)
            && at_expected_cell
            && (self.control.is_none() || *sent);
        Some((
            matched,
            json!({
                "anchor": bay.anchor, "rack": rack, "open": open,
                "primary": primary, "primary_open": exp.world.door_open(primary),
                "freight": phase.name(), "control": bay.control, "control_used": *sent,
                "cart": cart.map(|cart| json!({
                    "position":cart.position,"boards":cart.quantity,"departed":cart.departed,
                    "porter":cart.porter_name,"origin":cart.origin
                }))
            }),
        ))
    }
}
