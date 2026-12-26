//! What the player is carrying.

use bevy::prelude::*;
use std::collections::BTreeMap;

pub fn plugin(app: &mut App) {
    app.init_resource::<Inventory>();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Item {
    Wood,
}

impl Item {
    pub fn name(self) -> &'static str {
        match self {
            Self::Wood => "Wood",
        }
    }

    pub fn weight(self) -> f32 {
        match self {
            Self::Wood => 2.0,
        }
    }
}

#[derive(Resource, Default)]
pub struct Inventory {
    items: BTreeMap<Item, u32>,
}

impl Inventory {
    pub fn add(&mut self, item: Item, count: u32) {
        *self.items.entry(item).or_default() += count;
    }

    pub fn count(&self, item: Item) -> u32 {
        self.items.get(&item).copied().unwrap_or(0)
    }

    pub fn iter(&self) -> impl Iterator<Item = (Item, u32)> + '_ {
        self.items.iter().map(|(&item, &count)| (item, count))
    }

    pub fn weight(&self) -> f32 {
        self.iter().map(|(item, count)| item.weight() * count as f32).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_stack_and_add_weight() {
        let mut inventory = Inventory::default();
        assert_eq!(inventory.count(Item::Wood), 0);
        inventory.add(Item::Wood, 1);
        inventory.add(Item::Wood, 3);
        assert_eq!(inventory.count(Item::Wood), 4);
        assert_eq!(inventory.iter().count(), 1);
        assert_eq!(inventory.weight(), 8.0);
    }
}
