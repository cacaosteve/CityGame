//! Win95 map shortcut menu: `WM_RBUTTONDOWN` handler `0x412780` pops up
//! MENU 243 (`0xf3`) at the click when the point maps to a tile.

use super::ViewerState;
use crate::city::AppMode;
use crate::renderer::UiSolid;
use crate::ui::{self, EditTool};
use glam::Vec2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MapShortcutItem {
    /// `0x80aa` → `0x412960`: scroll the clicked point to the view center.
    CenterMap,
    /// `0x80ab` → `0x412a00`: dispatcher with command 16 and no flags.
    QueryTile,
    /// `0x80ac` → `0x412900`: dispatcher with command 0, sub-mode 0.
    BulldozeTile,
}

const ITEMS: [(MapShortcutItem, &str); 3] = [
    (MapShortcutItem::CenterMap, "Center Map"),
    (MapShortcutItem::QueryTile, "Query Tile"),
    (MapShortcutItem::BulldozeTile, "Bulldoze Tile"),
];

const LABELS: [&str; 3] = [ITEMS[0].1, ITEMS[1].1, ITEMS[2].1];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct MapShortcutMenu {
    /// Saved click point (`0x4c7ac0`/`0x4c7ac4`) in backing pixels.
    pub(super) screen: Vec2,
    hover: Option<Vec2>,
}

impl ViewerState {
    pub(super) fn open_map_shortcut_menu(
        &mut self,
        screen: Vec2,
        window_size: (u32, u32),
        pixel_scale: f32,
    ) -> bool {
        if self.mode != AppMode::CityView || !self.engine_fidelity.uses_win95() {
            return false;
        }
        self.close_tool_menu();
        if self
            .tile_at_screen(screen, window_size, pixel_scale)
            .is_none()
        {
            return false;
        }
        self.map_shortcut_menu = Some(MapShortcutMenu {
            screen,
            hover: None,
        });
        true
    }

    pub(super) fn hover_map_shortcut_menu(&mut self, point: Vec2) -> bool {
        let Some(menu) = self.map_shortcut_menu.as_mut() else {
            return false;
        };
        menu.hover = Some(point);
        true
    }

    /// `0x412884` arms the one-shot view-press skip after `TrackPopupMenu`
    /// returns, however the menu closed.
    pub(super) fn close_map_shortcut_menu(&mut self) -> bool {
        let open = self.map_shortcut_menu.take().is_some();
        self.pe_skip_next_view_click |= open;
        open
    }

    pub(super) fn map_shortcut_item_at(
        &self,
        point: Vec2,
        window_size: (u32, u32),
        pixel_scale: f32,
    ) -> Option<MapShortcutItem> {
        let menu = self.map_shortcut_menu?;
        ui::shortcut_menu_item_at(point, menu.screen, &LABELS, window_size, pixel_scale)
            .map(|index| ITEMS[index].0)
    }

    /// A click while the menu is open selects an item or dismisses the menu.
    pub(super) fn click_map_shortcut_menu(
        &mut self,
        point: Vec2,
        window_size: (u32, u32),
        pixel_scale: f32,
    ) -> Option<MapShortcutItem> {
        let item = self.map_shortcut_item_at(point, window_size, pixel_scale);
        let menu = self.map_shortcut_menu?;
        self.close_map_shortcut_menu();
        let item = item?;
        self.run_map_shortcut_item(item, menu.screen, window_size, pixel_scale);
        Some(item)
    }

    fn run_map_shortcut_item(
        &mut self,
        item: MapShortcutItem,
        screen: Vec2,
        window_size: (u32, u32),
        pixel_scale: f32,
    ) {
        match item {
            MapShortcutItem::CenterMap => {
                self.pe_center_view_on_point(screen, window_size, pixel_scale);
                self.pe_skip_next_view_click = false;
            }
            MapShortcutItem::QueryTile => self.inspect_tile_at(screen, window_size, pixel_scale),
            MapShortcutItem::BulldozeTile => {
                if let Some((x, y)) = self.tile_at_screen(screen, window_size, pixel_scale) {
                    let selected = std::mem::replace(&mut self.tool, EditTool::Bulldoze);
                    self.apply_tool_at_tile_with_shift(x, y, false);
                    self.tool = selected;
                }
            }
        }
    }

    pub(super) fn push_map_shortcut_menu(
        &self,
        window_size: (u32, u32),
        pixel_scale: f32,
        solids: &mut Vec<UiSolid>,
    ) {
        let Some(menu) = self.map_shortcut_menu else {
            return;
        };
        let hovered = menu.hover.and_then(|hover| {
            ui::shortcut_menu_item_at(hover, menu.screen, &LABELS, window_size, pixel_scale)
        });
        ui::push_shortcut_menu(
            solids,
            menu.screen,
            &LABELS,
            hovered,
            window_size,
            pixel_scale,
            self.dark_appearance,
        );
    }
}
