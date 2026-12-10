//! Which items sit in the bar's left, centre and right zones.

use super::item::Item;
use crate::config::settings::BarZones;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotKind {
    Item,
    Workspaces,
    Status,
    Dock,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub kind: SlotKind,
    /// Set for `SlotKind::Item` only.
    pub item: Option<Item>,
}

impl Slot {
    const fn item(item: Item) -> Slot {
        Slot { kind: SlotKind::Item, item: Some(item) }
    }

    const fn of(kind: SlotKind) -> Slot {
        Slot { kind, item: None }
    }
}

#[derive(Debug, Default)]
pub struct Zones {
    pub left: Vec<Slot>,
    pub center: Vec<Slot>,
    pub right: Vec<Slot>,
}

/// The items drawn together in the status pill.
pub const STATUS_MEMBERS: [Item; 3] = [Item::Network, Item::Bluetooth, Item::Volume];

/// The slot a config name stands for, as in `BAR_SLOTS`.
pub fn slot_named(name: &str) -> Option<Slot> {
    Some(match name {
        "logout" => Slot::item(Item::Logout),
        "workspaceInfo" => Slot::item(Item::WorkspaceInfo),
        "media" => Slot::item(Item::Media),
        "tray" => Slot::item(Item::Tray),
        "status" => Slot::of(SlotKind::Status),
        "workspaces" => Slot::of(SlotKind::Workspaces),
        "time" => Slot::item(Item::Time),
        "date" => Slot::item(Item::Date),
        "dock" => Slot::of(SlotKind::Dock),
        "resource" => Slot::item(Item::Resource),
        "brightness" => Slot::item(Item::Brightness),
        "battery" => Slot::item(Item::Battery),
        _ => return None,
    })
}

/// The name the settings show for a slot's config name.
pub fn slot_label(name: &str) -> &'static str {
    match name {
        "logout" => "Logout",
        "workspaceInfo" => "Window",
        "media" => "Media",
        "tray" => "Tray",
        "status" => "Status",
        "workspaces" => "Workspaces",
        "time" => "Time",
        "date" => "Date",
        "dock" => "Dock",
        "resource" => "Resource",
        "brightness" => "Brightness",
        "battery" => "Battery",
        _ => "?",
    }
}

impl Zones {
    pub fn from_config(names: &BarZones) -> Zones {
        let slots = |names: &Vec<String>| names.iter().filter_map(|n| slot_named(n)).collect();
        Zones { left: slots(&names[0]), center: slots(&names[1]), right: slots(&names[2]) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::settings::BAR_SLOTS;

    #[test]
    fn every_slot_has_a_name_and_label() {
        for name in BAR_SLOTS {
            assert!(slot_named(name).is_some() && slot_label(name) != "?", "{name}");
        }
    }
}
