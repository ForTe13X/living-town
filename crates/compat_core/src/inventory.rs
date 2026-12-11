use java_compat::numeric::{f2i, fmax};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub fn floating_point_correction(value: f32) -> f32 {
    let scaled = value * 100.0f32;
    let remainder = scaled - f2i(scaled) as f32;
    let corrected = if remainder >= 0.5f32 {
        scaled + 1.0
    } else {
        scaled
    };
    f2i(corrected) as f32 / 100.0f32
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct CapacityContext {
    pub capacity: i32,
    pub occupied: bool,
    pub vehicle: bool,
    pub containing: bool,
}

impl CapacityContext {
    pub fn get(&self) -> i32 {
        let capacity = if self.occupied {
            self.capacity / 4
        } else {
            self.capacity
        };
        capacity.min(if self.vehicle {
            1000
        } else if self.containing {
            50
        } else {
            100
        })
    }
}

/// `character` describes the container's parent, not the non-null trait source.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct CapacityTraits {
    pub actor_present: bool,
    pub character: bool,
    pub corpse: bool,
    pub floor: bool,
    pub organized: bool,
    pub disorganized: bool,
}

pub fn effective_capacity(context: CapacityContext, traits: CapacityTraits) -> i32 {
    let capacity = context.get();
    if traits.actor_present && !traits.character && !traits.corpse && !traits.floor {
        if traits.organized {
            return f2i(fmax(
                capacity as f32 * 1.3f32,
                capacity.wrapping_add(1) as f32,
            ));
        }
        if traits.disorganized {
            return f2i(fmax(capacity as f32 * 0.7f32, 1.0f32));
        }
    }
    capacity
}

pub type ObjectKey = u32;
pub type ContainerKey = u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ParentKind {
    #[default]
    None,
    Object,
    Character,
    Corpse,
    Mannequin,
    FeedingTrough,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub key: ObjectKey,
    pub id: i32,
    pub container: Option<ContainerKey>,
    pub uses: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UseConfig {
    pub disappear: bool,
    pub parent: ParentKind,
    pub hand_weapon: bool,
    pub replace_on_use: Option<String>,
    pub module: String,
    pub favorite: bool,
    pub model_index: i32,
    pub colors: [f32; 3],
    pub factory_success: bool,
    pub server: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Replacement {
    pub key: String,
    pub full_type: String,
    pub colors: [f32; 3],
    pub custom_color: bool,
    pub model_index: i32,
    pub favorite: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemUseState {
    pub uses: i32,
    pub owned: bool,
    pub container_items: Vec<String>,
    pub replacements: Vec<Replacement>,
    pub events: Vec<String>,
}

impl ItemUseState {
    pub fn new(uses: i32, owned: bool) -> Self {
        Self {
            uses,
            owned,
            container_items: if owned {
                vec!["original".into()]
            } else {
                vec![]
            },
            replacements: vec![],
            events: vec![],
        }
    }

    /// InventoryItem.Use(boolean,boolean,boolean), with the replacement factory
    /// and condition-state copy recorded as explicit controlled host boundaries.
    pub fn apply(&mut self, config: &UseConfig, force: bool, ignore_replace: bool, sync: bool) {
        self.events.clear();
        if !config.disappear && !force {
            return;
        }
        self.uses = self.uses.wrapping_sub(1);
        if let Some(replacement_type) = config
            .replace_on_use
            .as_ref()
            .filter(|_| !ignore_replace && !force && self.owned)
        {
            let full_type = if replacement_type.contains('.') {
                replacement_type.clone()
            } else {
                format!("{}.{}", config.module, replacement_type)
            };
            self.events.push(format!("factory:{full_type}"));
            if config.factory_success {
                let key = format!("replacement{}", self.replacements.len() + 1);
                self.container_items.push(key.clone());
                self.replacements.push(Replacement {
                    key: key.clone(),
                    full_type,
                    colors: config.colors,
                    custom_color: true,
                    model_index: config.model_index,
                    favorite: config.favorite,
                });
                self.events.push(format!("copy_condition:{key}:original"));
                if config.server && sync {
                    self.events.push(format!("send_add:{key}"));
                }
            }
        }
        if self.uses <= 0 {
            if !config.disappear {
                return;
            }
            if self.owned {
                if config.parent == ParentKind::Character && !config.hand_weapon {
                    self.events.push("remove_hands:original".into());
                }
                if let Some(index) = self
                    .container_items
                    .iter()
                    .position(|key| key == "original")
                {
                    self.container_items.remove(index);
                }
                if config.server && sync {
                    self.events.push("send_remove:original".into());
                }
                self.owned = false;
            }
        } else if sync {
            self.events.push("sync_fields:original".into());
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Container {
    pub key: ContainerKey,
    pub id: i32,
    pub parent: ParentKind,
    pub containing_item: Option<ObjectKey>,
    pub items: Vec<ObjectKey>,
    pub dirty: bool,
    pub draw_dirty: bool,
}

impl Default for Container {
    fn default() -> Self {
        Self {
            key: 0,
            id: -1,
            parent: ParentKind::None,
            containing_item: None,
            items: vec![],
            dirty: false,
            draw_dirty: false,
        }
    }
}

/// Records the exact order of selected engine calls. The host may dispatch real
/// callbacks; this projection records non-mutating callbacks only. Mutating Lua
/// callback implementations have to be admitted as separate fixtures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventoryEvent {
    pub kind: String,
    pub container: ContainerKey,
    pub item: Option<ObjectKey>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InventoryGraph {
    pub items: BTreeMap<ObjectKey, Item>,
    pub containers: BTreeMap<ContainerKey, Container>,
    pub current_cell: bool,
    pub events: Vec<InventoryEvent>,
}

impl InventoryGraph {
    fn event(&mut self, kind: &str, container: ContainerKey, item: Option<ObjectKey>) {
        self.events.push(InventoryEvent {
            kind: kind.to_owned(),
            container,
            item,
        });
    }

    /// ItemContainer.getCharacter searches at most sixteen containing-container
    /// levels and stops if it returns to the original container.
    pub fn character_owner(&self, container: ContainerKey) -> Result<Option<ContainerKey>, String> {
        let mut current = container;
        for _ in 0..16 {
            let entry = self.containers.get(&current).ok_or("unknown container")?;
            if entry.parent == ParentKind::Character {
                return Ok(Some(current));
            }
            let Some(key) = entry.containing_item else {
                break;
            };
            let item = self.items.get(&key).ok_or("unknown containing item")?;
            let Some(next) = item.container else { break };
            if next == container {
                break;
            }
            current = next;
        }
        Ok(None)
    }

    /// The cycle check compares item IDs along containing-item ancestry.
    pub fn chain_contains_id(&self, mut container: ContainerKey, id: i32) -> Result<bool, String> {
        if id == -1 {
            return Ok(false);
        }
        let mut visited = BTreeSet::new();
        loop {
            if !visited.insert(container) {
                return Ok(false);
            }
            let entry = self.containers.get(&container).ok_or("unknown container")?;
            if entry.id == id {
                return Ok(true);
            }
            let Some(key) = entry.containing_item else {
                return Ok(false);
            };
            let item = self.items.get(&key).ok_or("unknown containing item")?;
            if item.id == id {
                return Ok(true);
            }
            match item.container {
                Some(parent) => container = parent,
                None => return Ok(false),
            }
        }
    }

    /// Inspected AddItem(InventoryItem) path, with callbacks recorded. It does
    /// not enforce capacity, because the original overload does not either.
    pub fn add(
        &mut self,
        target: ContainerKey,
        key: Option<ObjectKey>,
    ) -> Result<Option<ObjectKey>, String> {
        let Some(key) = key else { return Ok(None) };
        let item_id = self.items.get(&key).ok_or("unknown item")?.id;
        if self.chain_contains_id(target, item_id)? {
            self.event("cycle_rejected", target, Some(key));
            return Ok(None);
        }
        let target_items = &self
            .containers
            .get(&target)
            .ok_or("unknown container")?
            .items;
        if let Some(existing) = target_items
            .iter()
            .find(|candidate| self.items[candidate].id == item_id)
            .copied()
        {
            self.event("duplicate_id", target, Some(key));
            return Ok(Some(existing));
        }
        let parent = self.containers[&target].parent;
        {
            let container = self.containers.get_mut(&target).unwrap();
            container.draw_dirty = true;
            if parent != ParentKind::None {
                container.dirty = true;
            }
        }
        if parent != ParentKind::None && parent != ParentKind::Character {
            self.event("dirty_slice", target, None);
        }
        if let Some(old) = self.items[&key].container {
            self.remove(old, Some(key))?;
        }
        self.items.get_mut(&key).unwrap().container = Some(target);
        self.containers.get_mut(&target).unwrap().items.push(key);
        if self.current_cell {
            self.event("process_item", target, Some(key));
        }
        if parent == ParentKind::FeedingTrough {
            self.event("food_added", target, None);
        }
        self.event("added_to_container", target, Some(key));
        if parent != ParentKind::None {
            self.event("hot_save", target, None);
        }
        Ok(Some(key))
    }

    /// Matches by object identity, and removes hands before searching the list.
    pub fn remove(
        &mut self,
        container: ContainerKey,
        key: Option<ObjectKey>,
    ) -> Result<bool, String> {
        let parent = self
            .containers
            .get(&container)
            .ok_or("unknown container")?
            .parent;
        if self.character_owner(container)?.is_some() {
            self.event("remove_hands", container, key);
        }
        let Some(key) = key else { return Ok(false) };
        let Some(index) = self.containers[&container]
            .items
            .iter()
            .position(|candidate| *candidate == key)
        else {
            return Ok(false);
        };
        self.event("before_remove", container, Some(key));
        self.containers
            .get_mut(&container)
            .unwrap()
            .items
            .remove(index);
        self.items.get_mut(&key).ok_or("unknown item")?.container = None;
        let entry = self.containers.get_mut(&container).unwrap();
        entry.draw_dirty = true;
        entry.dirty = true;
        match parent {
            ParentKind::Corpse => self.event("corpse_clothing", container, Some(key)),
            ParentKind::Mannequin => self.event("mannequin_clothing", container, Some(key)),
            ParentKind::FeedingTrough => self.event("food_removed", container, None),
            _ => {}
        }
        if parent != ParentKind::None {
            self.event("hot_save", container, None);
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_rounding_and_capacity_order() {
        assert_eq!(
            floating_point_correction(-1.236).to_bits(),
            (-1.23f32).to_bits()
        );
        assert_eq!(
            floating_point_correction(1.236).to_bits(),
            1.24f32.to_bits()
        );
        assert_eq!(
            CapacityContext {
                capacity: 1001,
                occupied: true,
                vehicle: true,
                containing: false
            }
            .get(),
            250
        );
        assert_eq!(
            CapacityContext {
                capacity: -9,
                occupied: true,
                ..Default::default()
            }
            .get(),
            -2
        );
    }

    #[test]
    fn identity_and_duplicate_id_are_different_rules() {
        let mut graph = InventoryGraph::default();
        graph.containers.insert(
            1,
            Container {
                key: 1,
                parent: ParentKind::Character,
                items: vec![1],
                ..Default::default()
            },
        );
        graph.containers.insert(
            2,
            Container {
                key: 2,
                parent: ParentKind::FeedingTrough,
                ..Default::default()
            },
        );
        graph.items.insert(
            1,
            Item {
                key: 1,
                id: 4,
                container: Some(1),
                uses: 1,
            },
        );
        graph.items.insert(
            2,
            Item {
                key: 2,
                id: 4,
                container: None,
                uses: 1,
            },
        );
        assert_eq!(graph.add(1, Some(2)).unwrap(), Some(1));
        assert!(!graph.remove(1, Some(2)).unwrap());
        graph.events.clear();
        graph.current_cell = true;
        graph.add(2, Some(1)).unwrap();
        let names: Vec<&str> = graph
            .events
            .iter()
            .map(|event| event.kind.as_str())
            .collect();
        assert_eq!(
            names,
            vec![
                "dirty_slice",
                "remove_hands",
                "before_remove",
                "hot_save",
                "process_item",
                "food_added",
                "added_to_container",
                "hot_save"
            ]
        );
        assert_eq!(graph.containers[&1].items, Vec::<u32>::new());
        assert_eq!(graph.containers[&2].items, vec![1]);
    }
}
