//! Unified zero-allocation per-SKU interaction FX event bus (`#660` Track A).
//!
//! Emitted identically by both the active protagonist and autonomous NPCs across
//! retail, shelf, dining, clinic, restroom, apparel, and fixture interactions.
//! Marked `#[serde(skip)]` on `Sandbox` so `SLSAVE01` binary & JSON wire formats
//! stay 100% untouched.

#![warn(clippy::unwrap_used)]

use crate::agents::AgentId;
use crate::economy::SupplySkuFamily;
use crate::stock::ItemKind;
use worldgen::storeys::StoreyPosition;

/// Fixed ring capacity (`0` heap allocations; oldest events overwritten on overflow).
pub const INTERACTION_FX_RING_CAPACITY: usize = 128;

/// Canonical interaction verb driving matched client gesture, lazy hand prop,
/// spatial `48 kHz` foley cue, and pooled zero-VRAM procedural VFX.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InteractionVerb {
    Pickup,
    Purchase,
    Sell,
    ConsumeEat,
    ConsumeDrink,
    Cook,
    Wash,
    /// Successful use of a supplied, installed toilet. Source stays at the bowl.
    Flush,
    Treat,
    EquipUse,
    OfferHandoff,
    ReadFlip,
    WorkTool,
    ToggleLight,
}

/// Compact `Copy` runtime FX event (`0` heap allocations).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkuInteractionEvent {
    pub tick: u64,
    pub actor: AgentId,
    pub target_actor: Option<AgentId>,
    pub pos: StoreyPosition,
    pub verb: InteractionVerb,
    pub item: Option<ItemKind>,
    pub hs_family: Option<u8>,
    pub cents_delta: i32,
    /// The actor has already performed the service through a sustained
    /// action. Consumers may signal settlement without replaying the gesture.
    pub settled_service: bool,
}

impl SkuInteractionEvent {
    /// Construct an event for a concrete `ItemKind`, auto-populating its WCO HS family (`0..=57`).
    #[inline]
    pub const fn for_item(
        tick: u64,
        actor: AgentId,
        target_actor: Option<AgentId>,
        pos: StoreyPosition,
        verb: InteractionVerb,
        item: ItemKind,
        cents_delta: i32,
    ) -> Self {
        Self {
            tick,
            actor,
            target_actor,
            pos,
            verb,
            item: Some(item),
            hs_family: Some(SupplySkuFamily::from_item_kind(item).hs_family_id()),
            settled_service: false,
            cents_delta,
        }
    }

    /// Construct an event keyed directly by a WCO HS family (`0..=57`) without a concrete `ItemKind`.
    #[inline]
    pub const fn for_hs_family(
        tick: u64,
        actor: AgentId,
        target_actor: Option<AgentId>,
        pos: StoreyPosition,
        verb: InteractionVerb,
        hs_family: u8,
        cents_delta: i32,
    ) -> Self {
        Self {
            tick,
            actor,
            target_actor,
            pos,
            verb,
            item: None,
            hs_family: Some(hs_family),
            settled_service: false,
            cents_delta,
        }
    }

    /// Saturating conversion from `i64` integer-cent economy deltas to compact `i32`.
    #[inline]
    pub const fn clamp_cents(cents: i64) -> i32 {
        if cents > i32::MAX as i64 {
            i32::MAX
        } else if cents < i32::MIN as i64 {
            i32::MIN
        } else {
            cents as i32
        }
    }
}

/// Inline fixed-capacity 128-slot FIFO ring buffer (`0` heap allocations).
/// When full, `push` overwrites the oldest unread event in `O(1)`.
#[derive(Clone, Debug)]
pub struct InteractionFxRing {
    entries: [Option<SkuInteractionEvent>; INTERACTION_FX_RING_CAPACITY],
    head: u16,
    len: u16,
}

impl Default for InteractionFxRing {
    fn default() -> Self {
        Self::new()
    }
}

impl InteractionFxRing {
    pub const CAPACITY: usize = INTERACTION_FX_RING_CAPACITY;

    #[inline]
    pub const fn new() -> Self {
        Self {
            entries: [None; INTERACTION_FX_RING_CAPACITY],
            head: 0,
            len: 0,
        }
    }

    #[inline]
    pub const fn len(&self) -> usize {
        self.len as usize
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub fn clear(&mut self) {
        self.head = 0;
        self.len = 0;
        self.entries = [None; INTERACTION_FX_RING_CAPACITY];
    }

    /// Push one `SkuInteractionEvent` in `O(1)` with zero heap allocations.
    /// Overwrites the oldest unread slot if already at `CAPACITY`.
    #[inline]
    pub fn push(&mut self, event: SkuInteractionEvent) {
        let cap = Self::CAPACITY;
        let head = usize::from(self.head) % cap;
        let len = usize::from(self.len);
        if len < cap {
            let tail = (head + len) % cap;
            self.entries[tail] = Some(event);
            self.len = (len + 1) as u16;
        } else {
            self.entries[head] = Some(event);
            self.head = ((head + 1) % cap) as u16;
        }
    }

    /// Drain all queued events in chronological FIFO order with zero allocations.
    #[inline]
    pub fn drain(&mut self) -> InteractionFxDrain<'_> {
        InteractionFxDrain { ring: self }
    }
}

/// Zero-allocation chronological draining iterator over [`InteractionFxRing`].
pub struct InteractionFxDrain<'a> {
    ring: &'a mut InteractionFxRing,
}

impl Iterator for InteractionFxDrain<'_> {
    type Item = SkuInteractionEvent;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.ring.len == 0 {
            return None;
        }
        let cap = InteractionFxRing::CAPACITY;
        let idx = usize::from(self.ring.head) % cap;
        let item = self.ring.entries[idx].take();
        self.ring.head = ((idx + 1) % cap) as u16;
        self.ring.len = self.ring.len.saturating_sub(1);
        item
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let rem = self.ring.len();
        (rem, Some(rem))
    }
}

impl ExactSizeIterator for InteractionFxDrain<'_> {}

impl Drop for InteractionFxDrain<'_> {
    fn drop(&mut self) {
        while self.next().is_some() {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commonsense::traits::ALL_ITEMS;
    use worldgen::Point;

    #[test]
    fn ring_caps_at_128_overwriting_oldest_and_drains_in_fifo_order() {
        let mut ring = InteractionFxRing::new();
        assert!(ring.is_empty());
        let pos = StoreyPosition {
            point: Point::new(10, 20),
            level: 0,
        };
        for tick in 0..160u64 {
            ring.push(SkuInteractionEvent::for_item(
                tick,
                AgentId((tick % 5) as u32),
                None,
                pos,
                InteractionVerb::Purchase,
                ItemKind::Bread,
                -180,
            ));
        }
        assert_eq!(ring.len(), INTERACTION_FX_RING_CAPACITY);
        let drained: Vec<_> = ring.drain().collect();
        assert_eq!(drained.len(), INTERACTION_FX_RING_CAPACITY);
        assert_eq!(drained[0].tick, 32);
        assert_eq!(drained[INTERACTION_FX_RING_CAPACITY - 1].tick, 159);
        assert!(ring.is_empty());
    }

    #[test]
    fn drain_clears_unread_events_on_early_drop_and_supports_protagonist_npc_parity() {
        let mut ring = InteractionFxRing::new();
        let pos = StoreyPosition {
            point: Point::new(4, 8),
            level: 1,
        };
        let ev_protag = SkuInteractionEvent::for_item(
            10,
            AgentId(0),
            Some(AgentId(7)),
            pos,
            InteractionVerb::Purchase,
            ItemKind::CraftSoda,
            -260,
        );
        let ev_npc = SkuInteractionEvent::for_item(
            11,
            AgentId(7),
            Some(AgentId(0)),
            pos,
            InteractionVerb::Purchase,
            ItemKind::CraftSoda,
            -260,
        );
        ring.push(ev_protag);
        ring.push(ev_npc);
        {
            let mut it = ring.drain();
            assert_eq!(it.next(), Some(ev_protag));
            // Drop iterator early before reading second event.
        }
        assert!(ring.is_empty());
    }

    #[test]
    fn all_87_items_produce_valid_hs_family_under_58() {
        let pos = StoreyPosition {
            point: Point::new(0, 0),
            level: 0,
        };
        for item in ALL_ITEMS {
            let ev = SkuInteractionEvent::for_item(
                1,
                AgentId(0),
                None,
                pos,
                InteractionVerb::Pickup,
                item,
                0,
            );
            let hs = ev.hs_family.expect("hs_family populated");
            assert!(
                hs < 58,
                "item {item:?} mapped to out-of-range HS family {hs}"
            );
        }
    }
}
