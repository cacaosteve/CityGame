//! Shared geometry and hit-testing for modal and city-information dialogs.

use super::dialog_content::{
    MAC_INDUSTRY_BUTTONS, MAC_INDUSTRY_CLIENT, MAC_POPULATION_BUTTONS, MAC_POPULATION_CLIENT,
    WIN95_INDUSTRY_CLIENT,
};
use super::dialogs::{
    ARCOLOGY_CHOICES, ARCOLOGY_DIALOG_H, ARCOLOGY_DIALOG_W, ArcologyDialogAction,
    CITY_INFO_DIALOG_H, CITY_INFO_DIALOG_W, CITY_MAP_GRID, CityInfoDialog,
    MilitaryBaseDialogAction, POWER_PLANT_CHOICES, POWER_PLANT_DIALOG_H, POWER_PLANT_DIALOG_W,
    PowerPlantChoice, PowerPlantDialogAction, SignDialogAction,
};
use super::*;
use sdl3::rect::Rect;

impl ViewerState {
    fn movable_info_dialog(&self) -> Option<CityInfoDialog> {
        self.city_info_dialog.filter(|d| {
            matches!(
                d,
                CityInfoDialog::Map
                    | CityInfoDialog::Graphs
                    | CityInfoDialog::Population
                    | CityInfoDialog::Industry
                    | CityInfoDialog::Neighbors
                    | CityInfoDialog::Budget
            )
        })
    }

    pub(super) fn info_panel_transform(&self, size: (u32, u32)) -> Option<(FloatRect, Vec2, f32)> {
        let base = city_info_dialog_rect_for_engine(
            self.movable_info_dialog()?,
            size,
            self.engine_fidelity,
        );
        let scale = self.info_panel_scale.clamp(0.5, 2.0);
        let origin = self.info_panel_origin.unwrap_or(Vec2::new(base.x, base.y));
        let origin = Vec2::new(
            origin
                .x
                .clamp(0.0, (size.0 as f32 - base.w * scale).max(0.0)),
            origin
                .y
                .clamp(0.0, (size.1 as f32 - base.h * scale).max(0.0)),
        );
        Some((base, origin, scale))
    }

    /// Mouse motion while the City Industry window holds the capture (Win95
    /// `[this+0x44]`, Mac CODE 5 `indConte` StillDown loop).
    pub(in crate::app) fn drag_industry_window(&mut self, screen: Vec2, size: (u32, u32)) -> bool {
        if self.industry_window_drag_row.is_none()
            || self.city_info_dialog != Some(CityInfoDialog::Industry)
        {
            return false;
        }
        let point = self.info_panel_input_point(screen, size);
        let dialog =
            city_info_dialog_rect_for_engine(CityInfoDialog::Industry, size, self.engine_fidelity);
        let mac = !self.engine_fidelity.uses_win95();
        let (x, _) = industry_window_point(dialog, point, mac);
        self.industry_window_drag(x);
        true
    }

    pub(super) fn info_panel_input_point(&self, point: Vec2, size: (u32, u32)) -> Vec2 {
        if let Some((base, origin, scale)) = self.info_panel_transform(size) {
            (point - origin) / scale + Vec2::new(base.x, base.y)
        } else {
            point
        }
    }

    pub(super) fn begin_info_panel_drag(&mut self, point: Vec2, size: (u32, u32)) -> bool {
        let Some((base, origin, scale)) = self.info_panel_transform(size) else {
            return false;
        };
        let local = (point - origin) / scale;
        let resize = local.x >= base.w - 24.0
            && local.x <= base.w
            && local.y >= base.h - 24.0
            && local.y <= base.h;
        let title = local.x >= 0.0 && local.x < base.w - 120.0 && local.y >= 0.0 && local.y < 30.0;
        if !resize && !title {
            return false;
        }
        self.info_panel_drag = Some((resize, point, origin, scale));
        true
    }

    pub(super) fn drag_info_panel(&mut self, point: Vec2, size: (u32, u32)) -> bool {
        let Some((resize, start, origin, scale)) = self.info_panel_drag else {
            return false;
        };
        if resize {
            if let Some((base, _, _)) = self.info_panel_transform(size) {
                let delta = point - start;
                let by_width = delta.x / base.w;
                let by_height = delta.y / base.h;
                self.info_panel_scale = (scale + (by_width + by_height) * 0.5).clamp(
                    0.5,
                    (size.0 as f32 / base.w)
                        .min(size.1 as f32 / base.h)
                        .max(0.5)
                        .min(2.0),
                );
                self.info_panel_origin = Some(origin);
            }
        } else {
            self.info_panel_origin = Some(origin + point - start);
        }
        true
    }
}

pub(super) fn city_info_dialog_rect(window_size: (u32, u32)) -> FloatRect {
    let screen_w = window_size.0 as f32;
    let screen_h = window_size.1 as f32;
    let w = CITY_INFO_DIALOG_W.min((screen_w - 24.0).max(320.0));
    let h = CITY_INFO_DIALOG_H.min((screen_h - 24.0).max(320.0));
    FloatRect {
        x: ((screen_w - w) * 0.5).max(0.0),
        y: ((screen_h - h) * 0.5).max(0.0),
        w,
        h,
    }
}

pub(super) fn city_info_dialog_rect_for(
    dialog: CityInfoDialog,
    window_size: (u32, u32),
) -> FloatRect {
    city_info_dialog_rect_for_engine(dialog, window_size, EngineFidelity::Win95)
}

pub(super) fn city_info_dialog_rect_for_engine(
    dialog: CityInfoDialog,
    window_size: (u32, u32),
    fidelity: EngineFidelity,
) -> FloatRect {
    if let Some((_, types)) = bridge_dialog_offer(dialog) {
        return if fidelity.uses_win95() {
            win95_bridge_dialog_rect(window_size, types.len())
        } else {
            mac_bridge_dialog_rect(window_size, types.len())
        };
    }
    if dialog == CityInfoDialog::Ordinances {
        return if fidelity.uses_win95() {
            let w = 620.0_f32.min((window_size.0 as f32 - 24.0).max(310.0));
            let h = w * 240.0 / 300.0;
            FloatRect {
                x: (window_size.0 as f32 - w) * 0.5,
                y: ((window_size.1 as f32 - h) * 0.5).max(0.0),
                w,
                h,
            }
        } else {
            // Mac CODE 11 `Ordinanc` (`0x12ae..0x12dc`): 356x320 QuickDraw port.
            let scale = ((window_size.0 as f32 - 24.0) / 356.0)
                .min((window_size.1 as f32 - 24.0) / 320.0)
                .min(2.0)
                .max(1.0);
            let w = 356.0 * scale;
            let h = 320.0 * scale;
            FloatRect {
                x: (window_size.0 as f32 - w) * 0.5,
                y: ((window_size.1 as f32 - h) * 0.5).max(0.0),
                w,
                h,
            }
        };
    } else if matches!(dialog, CityInfoDialog::Newspaper(_)) {
        newspaper::page_rect(window_size)
    } else if dialog == CityInfoDialog::Budget {
        budget_window::page_rect_for_engine(window_size, fidelity)
    } else if matches!(
        dialog,
        CityInfoDialog::RoadBridge { .. }
            | CityInfoDialog::RailBridge { .. }
            | CityInfoDialog::PowerBridge { .. }
            | CityInfoDialog::HighwayWaterBridge { .. }
            | CityInfoDialog::StadiumTeam { .. }
    ) {
        let w = 620.0_f32.min(window_size.0 as f32 - 24.0).max(320.0);
        let h = 330.0_f32.min(window_size.1 as f32 - 24.0).max(260.0);
        FloatRect {
            x: (window_size.0 as f32 - w) * 0.5,
            y: (window_size.1 as f32 - h) * 0.5,
            w,
            h,
        }
    } else if let Some((_, bitmap, text)) =
        super::dialogs::win95_game_over_dialog(dialog).filter(|_| fidelity.uses_win95())
    {
        win95_game_over_dialog_rect(window_size, win95_game_over_layout(text, bitmap).client)
    } else if let Some((_, picture, lines)) = super::dialogs::mac_picture_dialog(dialog) {
        let (w, h) = mac_picture_dialog_base_size(lines, picture);
        responsive_picker_rect(window_size, w * MAC_PICKER_PX, h * MAC_PICKER_PX)
    } else if let Some(lines) = mac_yes_no_dialog_lines(dialog) {
        mac_yes_no_dialog_rect(window_size, &lines)
    } else if dialog == CityInfoDialog::FiscalCrisis {
        let w = 600.0_f32.min(window_size.0 as f32 - 24.0).max(200.0);
        let h = 260.0_f32.min(window_size.1 as f32 - 24.0).max(160.0);
        FloatRect {
            x: (window_size.0 as f32 - w) * 0.5,
            y: (window_size.1 as f32 - h) * 0.5,
            w,
            h,
        }
    } else {
        city_info_dialog_rect(window_size)
    }
}

pub(super) fn road_bridge_choice_rect(dialog: FloatRect, ordinal: usize) -> FloatRect {
    FloatRect {
        x: dialog.x + 34.0,
        y: dialog.y + 96.0 + ordinal as f32 * 58.0,
        w: dialog.w - 68.0,
        h: 46.0,
    }
}

pub(super) fn stadium_team_choice_rect(dialog: FloatRect, team: u8) -> FloatRect {
    FloatRect {
        x: dialog.x + 34.0,
        y: dialog.y + 54.0 + f32::from(team) * 38.0,
        w: dialog.w - 68.0,
        h: 32.0,
    }
}

pub(super) fn city_info_close_rect(dialog: FloatRect) -> FloatRect {
    FloatRect {
        x: dialog.x + dialog.w - 104.0,
        y: dialog.y + 10.0,
        w: 82.0,
        h: 30.0,
    }
}

pub(super) fn city_map_panel_rect_and_cell(dialog: FloatRect) -> (FloatRect, f32) {
    let cell = ((dialog.h - 100.0) / CITY_MAP_GRID as f32)
        .floor()
        .clamp(3.0, 11.0);
    let map_size = cell * CITY_MAP_GRID as f32;
    (
        FloatRect {
            x: dialog.x + 24.0,
            y: dialog.y + 64.0,
            w: map_size,
            h: map_size,
        },
        cell,
    )
}

pub(super) fn city_map_tile_for_point(point: Vec2, dialog: FloatRect) -> Option<(usize, usize)> {
    const TILE_BLOCK: usize = CITY_WIDTH / CITY_MAP_GRID;
    let (map, cell) = city_map_panel_rect_and_cell(dialog);
    if !point_in_float_rect(point, map) {
        return None;
    }
    let map_x = ((point.x - map.x) / cell).floor() as usize;
    let map_y = ((point.y - map.y) / cell).floor() as usize;
    let tile_x = (map_x.min(CITY_MAP_GRID - 1) * TILE_BLOCK + TILE_BLOCK / 2).min(CITY_WIDTH - 1);
    let tile_y = (map_y.min(CITY_MAP_GRID - 1) * TILE_BLOCK + TILE_BLOCK / 2).min(CITY_HEIGHT - 1);
    Some((tile_x, tile_y))
}

pub(super) fn city_map_cell_rect_for_tile(
    tile_x: usize,
    tile_y: usize,
    map: FloatRect,
    cell: f32,
) -> FloatRect {
    let map_x = (tile_x.min(CITY_WIDTH - 1) * CITY_MAP_GRID / CITY_WIDTH).min(CITY_MAP_GRID - 1);
    let map_y = (tile_y.min(CITY_HEIGHT - 1) * CITY_MAP_GRID / CITY_HEIGHT).min(CITY_MAP_GRID - 1);
    FloatRect {
        x: map.x + map_x as f32 * cell,
        y: map.y + map_y as f32 * cell,
        w: cell.max(1.0),
        h: cell.max(1.0),
    }
}

/// Dialog `0x80` client mapped into the CityGame info panel below the Close row.
pub(super) fn win95_population_client_rect(dialog: FloatRect) -> FloatRect {
    FloatRect {
        x: dialog.x + 24.0,
        y: dialog.y + 52.0,
        w: dialog.w - 48.0,
        h: dialog.h - 68.0,
    }
}

fn industry_window_scale(dialog: FloatRect, mac: bool) -> (FloatRect, f32, f32) {
    let client = win95_population_client_rect(dialog);
    let size = if mac {
        MAC_INDUSTRY_CLIENT
    } else {
        WIN95_INDUSTRY_CLIENT
    };
    (client, client.w / size.0, client.h / size.1)
}

/// Screen point to City Industry window pixels (truncated like a `POINT`).
pub(super) fn industry_window_point(dialog: FloatRect, screen: Vec2, mac: bool) -> (i32, i32) {
    let (client, sx, sy) = industry_window_scale(dialog, mac);
    (
        ((screen.x - client.x) / sx).floor() as i32,
        ((screen.y - client.y) / sy).floor() as i32,
    )
}

pub(super) fn industry_window_rect(
    dialog: FloatRect,
    (l, t, r, b): (i32, i32, i32, i32),
    mac: bool,
) -> FloatRect {
    let (client, sx, sy) = industry_window_scale(dialog, mac);
    FloatRect {
        x: client.x + l as f32 * sx,
        y: client.y + t as f32 * sy,
        w: (r - l) as f32 * sx,
        h: (b - t) as f32 * sy,
    }
}

/// Win95 dialog `0xa0` radio buttons 291..293 at DLU (7|59|114, 134, 40|46|40
/// x 10); Mac window buttons `ffffe2ea + 8*mode` (`MAC_INDUSTRY_BUTTONS`).
pub(super) fn industry_mode_rect(dialog: FloatRect, mode: u8, mac: bool) -> FloatRect {
    if mac {
        return industry_window_rect(dialog, MAC_INDUSTRY_BUTTONS[usize::from(mode.min(2))], true);
    }
    let (x, w) = [(7, 40), (59, 46), (114, 40)][usize::from(mode.min(2))];
    let px = |dlu: i32| (dlu as f32 * 1.5) as i32;
    let py = |dlu: i32| (dlu as f32 * 1.625) as i32;
    industry_window_rect(dialog, (px(x), py(134), px(x + w), py(144)), false)
}

/// Win95 dialog `0x80` radio buttons 252..254 at DLU (32/84/136, 124, 52x12)
/// of 197x138; Mac window `0x82` buttons at `MAC_POPULATION_BUTTONS` of 210x154.
pub(super) fn population_mode_rect(dialog: FloatRect, mode: u8, mac: bool) -> FloatRect {
    let client = win95_population_client_rect(dialog);
    if mac {
        let (l, t, r, b) = MAC_POPULATION_BUTTONS[usize::from(mode.min(2))];
        let sx = client.w / MAC_POPULATION_CLIENT.0;
        let sy = client.h / MAC_POPULATION_CLIENT.1;
        return FloatRect {
            x: client.x + l as f32 * sx,
            y: client.y + t as f32 * sy,
            w: (r - l) as f32 * sx,
            h: (b - t) as f32 * sy,
        };
    }
    FloatRect {
        x: client.x + (32.0 + 52.0 * f32::from(mode)) * client.w / 197.0,
        y: client.y + 124.0 * client.h / 138.0,
        w: 52.0 * client.w / 197.0,
        h: 12.0 * client.h / 138.0,
    }
}

/// Win95 dialog `0x98` / Mac window `0x82` pixels mapped into the info panel.
pub(super) fn graph_window_rect(
    dialog: FloatRect,
    (l, t, r, b): PixelRect,
    mac: bool,
) -> FloatRect {
    let client = win95_population_client_rect(dialog);
    let size = if mac {
        MAC_GRAPH_CLIENT
    } else {
        WIN95_GRAPH_CLIENT
    };
    let sx = client.w / size.0;
    let sy = client.h / size.1;
    FloatRect {
        x: client.x + l as f32 * sx,
        y: client.y + t as f32 * sy,
        w: (r - l) as f32 * sx,
        h: (b - t) as f32 * sy,
    }
}

pub(super) fn graph_series_checkbox_rect(dialog: FloatRect, series: usize, mac: bool) -> FloatRect {
    let rect = if mac {
        mac_graph_series_button(series)
    } else {
        win95_graph_checkbox(series)
    };
    graph_window_rect(dialog, rect, mac)
}

pub(super) fn graph_scale_rect(dialog: FloatRect, scale_index: usize, mac: bool) -> FloatRect {
    let rect = if mac {
        mac_graph_scale_button(scale_index)
    } else {
        win95_graph_scale_radio(scale_index)
    };
    graph_window_rect(dialog, rect, mac)
}

pub(super) fn budget_row_book_rect(dialog: FloatRect, index: usize) -> FloatRect {
    budget_window::win95_row_book_rect(dialog, index)
}

pub(super) fn budget_row_advice_rect(dialog: FloatRect, index: usize) -> FloatRect {
    budget_window::win95_row_advice_rect(dialog, index)
}

pub(super) fn budget_book_editor_rect(dialog: FloatRect, slot: usize, increase: bool) -> FloatRect {
    budget_window::win95_book_editor_rect(dialog, slot, increase)
}

pub(super) fn budget_advice_ok_rect(dialog: FloatRect) -> FloatRect {
    budget_window::advice_ok_rect(dialog)
}

pub(super) fn budget_book_ok_rect(dialog: FloatRect) -> FloatRect {
    budget_window::book_ok_rect(dialog)
}

pub(super) fn budget_show_bonds_rect(dialog: FloatRect) -> FloatRect {
    budget_window::show_bonds_rect(dialog)
}

pub(super) fn budget_bond_button_rect(dialog: FloatRect, issue: bool) -> FloatRect {
    budget_window::bond_rect(dialog, issue)
}

/// Win95 Ordinances (DIALOG 119, 300x240 units): scale from the dialog rect.
fn win95_ordinance_units(dialog: FloatRect, x: f32, y: f32, w: f32, h: f32) -> FloatRect {
    let (sx, sy) = (dialog.w / 300.0, dialog.h / 240.0);
    FloatRect {
        x: dialog.x + x * sx,
        y: dialog.y + y * sy,
        w: w * sx,
        h: h * sy,
    }
}

/// `(label x, checkbox x, cost x, y)` in dialog units for ordinance `index`
/// (ids `0x4e6b68`/`0x4e6af8`: groups of four stack in two columns).
fn win95_ordinance_slot(index: usize) -> (f32, f32, f32, f32) {
    let group = index / 4;
    let row = (index % 4) as f32;
    let (left, top) = match group {
        0 => (true, 16.0),
        1 => (false, 16.0),
        2 => (true, 84.0),
        3 => (false, 84.0),
        _ => (true, 151.0),
    };
    let y = top + 13.0 * row;
    if left {
        (13.0, 96.0, 113.0, y)
    } else {
        (164.0, 236.0, 254.0, y)
    }
}

/// Label plus checkbox: the area a click toggles.
pub(super) fn win95_ordinance_row_rect(dialog: FloatRect, index: usize) -> FloatRect {
    let (label_x, check_x, _, y) = win95_ordinance_slot(index);
    win95_ordinance_units(dialog, label_x, y, check_x + 8.0 - label_x, 10.0)
}

pub(super) fn win95_ordinance_checkbox_rect(dialog: FloatRect, index: usize) -> FloatRect {
    let (_, check_x, _, y) = win95_ordinance_slot(index);
    win95_ordinance_units(dialog, check_x, y, 8.0, 8.0)
}

pub(super) fn win95_ordinance_cost_rect(dialog: FloatRect, index: usize) -> FloatRect {
    let (_, _, cost_x, y) = win95_ordinance_slot(index);
    win95_ordinance_units(dialog, cost_x, y - 1.0, 33.0, 12.0)
}

pub(super) fn win95_ordinance_label_rect(dialog: FloatRect, index: usize) -> FloatRect {
    let (label_x, _, _, y) = win95_ordinance_slot(index);
    win95_ordinance_units(dialog, label_x, y, 80.0, 10.0)
}

/// Group frame `(x, y, w, h)` for group `0..5` (Finance, Safety & Health, Education,
/// Promotional, Other).
pub(super) fn win95_ordinance_group_frame(dialog: FloatRect, group: usize) -> FloatRect {
    let (x, y, w, h) = [
        (8.0, 4.0, 140.0, 65.0),
        (160.0, 4.0, 132.0, 65.0),
        (8.0, 72.0, 140.0, 65.0),
        (160.0, 72.0, 132.0, 68.0),
        (8.0, 140.0, 140.0, 65.0),
    ][group.min(4)];
    win95_ordinance_units(dialog, x, y, w, h)
}

/// Group subtotal edit (`0x4e6b48`) and its label, rows 156/169/182/195/208.
pub(super) fn win95_ordinance_group_total_rects(
    dialog: FloatRect,
    group: usize,
) -> (FloatRect, FloatRect) {
    let y = 156.0 + 13.0 * group.min(4) as f32;
    (
        win95_ordinance_units(dialog, 167.0, y, 56.0, 10.0),
        win95_ordinance_units(dialog, 234.0, y, 48.0, 12.0),
    )
}

pub(super) fn win95_ordinance_estimated_header_rect(dialog: FloatRect) -> FloatRect {
    win95_ordinance_units(dialog, 159.0, 144.0, 89.0, 7.0)
}

pub(super) fn win95_ordinance_ok_rect(dialog: FloatRect) -> FloatRect {
    win95_ordinance_units(dialog, 1.0, 226.0, 50.0, 14.0)
}

/// `(YTD label, YTD edit, Estimated label, Estimated edit)`.
pub(super) fn win95_ordinance_total_rects(dialog: FloatRect) -> [FloatRect; 4] {
    [
        win95_ordinance_units(dialog, 61.0, 226.0, 47.0, 11.0),
        win95_ordinance_units(dialog, 114.0, 224.0, 48.0, 12.0),
        win95_ordinance_units(dialog, 173.0, 225.0, 72.0, 11.0),
        win95_ordinance_units(dialog, 249.0, 224.0, 48.0, 12.0),
    ]
}

/// Mac CODE 11 `Ordinanc` (`0x12e2..0x154a`, 356x320 QuickDraw pixels):
/// scale native coordinates `(left, top, right, bottom)` into `dialog`.
fn mac_ordinance_pixels(
    dialog: FloatRect,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
) -> FloatRect {
    let (sx, sy) = (dialog.w / 356.0, dialog.h / 320.0);
    FloatRect {
        x: dialog.x + left * sx,
        y: dialog.y + top * sy,
        w: (right - left) * sx,
        h: (bottom - top) * sy,
    }
}

fn mac_ordinance_panel_coords(panel: usize) -> (f32, f32, f32, f32) {
    if panel < 6 {
        let left = (panel & 1) as f32 * 178.0;
        let top = (panel / 2) as f32 * 100.0;
        (left, top, left + 178.0, top + 100.0)
    } else {
        (100.0, 300.0, 356.0, 320.0)
    }
}

/// Seven raised bevel panels (`d5c4[0..=6]`): six 178x100 panels in a 2x3 grid
/// (5 ordinance groups + Summary) and the bottom-right totals bar `(100,300,356,320)`.
pub(super) fn mac_ordinance_panel_rect(dialog: FloatRect, panel: usize) -> FloatRect {
    let (l, t, r, b) = mac_ordinance_panel_coords(panel);
    mac_ordinance_pixels(dialog, l, t, r, b)
}

/// Five sunken white group title boxes (`d5c8[0..5]`).
pub(super) fn mac_ordinance_group_title_rect(dialog: FloatRect, group: usize) -> FloatRect {
    let (pl, pt, _, _) = mac_ordinance_panel_coords(group.min(4));
    mac_ordinance_pixels(dialog, pl + 6.0, pt + 7.0, pl + 112.0, pt + 20.0)
}

/// Twenty sunken white ordinance label boxes (`d5cc[0..20]`, opens help on click).
pub(super) fn mac_ordinance_label_rect(dialog: FloatRect, index: usize) -> FloatRect {
    let group = (index / 4).min(4);
    let row = (index % 4) as f32;
    let (pl, pt, pr, _) = mac_ordinance_panel_coords(group);
    let top = pt + 27.0 + 17.0 * row;
    mac_ordinance_pixels(dialog, pl + 6.0, top, pr - 67.0, top + 11.0)
}

/// Twenty 15x15 checkbox squares (`d5d0[0..20]`, toggles ordinance on click).
pub(super) fn mac_ordinance_checkbox_rect(dialog: FloatRect, index: usize) -> FloatRect {
    let group = (index / 4).min(4);
    let row = (index % 4) as f32;
    let (_, pt, pr, _) = mac_ordinance_panel_coords(group);
    let top = pt + 25.0 + 17.0 * row;
    mac_ordinance_pixels(dialog, pr - 63.0, top, pr - 48.0, top + 15.0)
}

/// Twenty sunken white cost boxes (`d5d4[0..20]`).
pub(super) fn mac_ordinance_cost_rect(dialog: FloatRect, index: usize) -> FloatRect {
    let group = (index / 4).min(4);
    let row = (index % 4) as f32;
    let (_, pt, pr, _) = mac_ordinance_panel_coords(group);
    let top = pt + 27.0 + 17.0 * row;
    mac_ordinance_pixels(dialog, pr - 44.0, top, pr - 6.0, top + 11.0)
}

/// Summary panel (`panel 5`) group label box (`d5cc[20..25]`) and total box (`d5d4[20..25]`).
pub(super) fn mac_ordinance_summary_rects(
    dialog: FloatRect,
    group: usize,
) -> (FloatRect, FloatRect) {
    let top = 215.0 + 16.0 * group.min(4) as f32;
    (
        mac_ordinance_pixels(dialog, 184.0, top, 289.0, top + 11.0),
        mac_ordinance_pixels(dialog, 293.0, top, 350.0, top + 11.0),
    )
}

/// Totals bar YTD (`d5d4[25]`) and EST (`d5d4[26]`) value boxes.
pub(super) fn mac_ordinance_ytd_rect(dialog: FloatRect) -> FloatRect {
    mac_ordinance_pixels(dialog, 173.0, 305.0, 226.0, 315.0)
}

pub(super) fn mac_ordinance_est_rect(dialog: FloatRect) -> FloatRect {
    mac_ordinance_pixels(dialog, 297.0, 305.0, 350.0, 315.0)
}

/// Bottom-left Done button (`d5d4[27]`, `(1, 301, 99, 319)`).
pub(super) fn mac_ordinance_done_rect(dialog: FloatRect) -> FloatRect {
    mac_ordinance_pixels(dialog, 1.0, 301.0, 99.0, 319.0)
}

/// How many picker cards are shown, and whether the Mac or Win95 layout applies.
/// Both editions hide locked choices and pack the rest into the first cards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PickerCards {
    pub(super) mac: bool,
    pub(super) count: usize,
}

impl PickerCards {
    fn count(self) -> usize {
        self.count.max(1)
    }
}

/// Mac CODE 11 `0x4f4` lists the plants enabled in `[d404]`; Win95 `0x41d0b5`
/// shows the plants enabled in `[0x4e9e88]` and shrinks DIALOG 113 to
/// `ceil(N / 3)` rows.
pub(super) fn power_plant_dialog_rect(window_size: (u32, u32), cards: PickerCards) -> FloatRect {
    let (w, h) = power_plant_base_size(cards);
    responsive_picker_rect(window_size, w, h)
}

fn responsive_picker_rect(window_size: (u32, u32), base_w: f32, base_h: f32) -> FloatRect {
    let screen_w = window_size.0 as f32;
    let screen_h = window_size.1 as f32;
    let available_scale =
        ((screen_w - 24.0).max(1.0) / base_w).min((screen_h - 24.0).max(1.0) / base_h);
    let scale = available_scale.clamp(0.58, 1.16).min(available_scale);
    let w = base_w * scale;
    let h = base_h * scale;
    FloatRect {
        x: (screen_w - w) * 0.5,
        y: (screen_h - h) * 0.5,
        w,
        h,
    }
}

pub(super) fn power_plant_dialog_scale(dialog: FloatRect, cards: PickerCards) -> f32 {
    dialog.w / power_plant_base_size(cards).0
}

/// Mac `0x4f4`: `SetRect(0, 0, 120 * min(N, 3), 100 * ceil(N / 3) + 20)`.
/// Win95 `0x41d173`: the client keeps its width and becomes `ceil(N / 3)`
/// group-box heights (79 DU) plus the Cancel height (12 DU) tall.
fn power_plant_base_size(cards: PickerCards) -> (f32, f32) {
    let rows = cards.count().div_ceil(3) as f32;
    if cards.mac {
        (
            120.0 * cards.count().min(3) as f32 * MAC_PICKER_PX,
            (100.0 * rows + 20.0) * MAC_PICKER_PX,
        )
    } else {
        (
            POWER_PLANT_DIALOG_W,
            ((79.0 * rows + 12.0) * POWER_PLANT_DU).min(POWER_PLANT_DIALOG_H),
        )
    }
}

fn mac_picker_rect(
    u: f32,
    dialog: FloatRect,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
) -> FloatRect {
    FloatRect {
        x: dialog.x + left * u,
        y: dialog.y + top * u,
        w: (right - left) * u,
        h: (bottom - top) * u,
    }
}

/// Win95 DIALOG 113 (`Select Power Plant`, 200 x 245 DU): nine 59 x 54 owner-draw
/// cards in a 3 x 3 grid with an INFO button above each and Cancel at the top
/// right. One DU is 3.4 base pixels here.
const POWER_PLANT_DU: f32 = 3.4;
const POWER_PLANT_COLUMNS_DU: [f32; 3] = [3.0, 69.0, 134.0];
const POWER_PLANT_CARD_ROWS_DU: [f32; 3] = [34.0, 111.0, 188.0];
const POWER_PLANT_INFO_COLUMNS_DU: [f32; 3] = [19.0, 85.0, 149.0];
const POWER_PLANT_INFO_ROWS_DU: [f32; 3] = [18.0, 95.0, 172.0];

pub(super) fn power_plant_cancel_rect(dialog: FloatRect, cards: PickerCards) -> FloatRect {
    if cards.mac {
        let u = power_plant_dialog_scale(dialog, cards) * MAC_PICKER_PX;
        let w = 120.0 * cards.count().min(3) as f32;
        return mac_picker_rect(u, dialog, w - 70.0, 4.0, w - 10.0, 19.0);
    }
    let u = power_plant_dialog_scale(dialog, cards) * POWER_PLANT_DU;
    FloatRect {
        x: dialog.x + 166.0 * u,
        y: dialog.y + 1.0 * u,
        w: 31.0 * u,
        h: 12.0 * u,
    }
}

/// Mac card `i`: `(120c + 4, 100r + 39, 120c + 116, 100r + 116)`.
pub(super) fn power_plant_card_rect(
    dialog: FloatRect,
    index: usize,
    cards: PickerCards,
) -> FloatRect {
    if cards.mac {
        let u = power_plant_dialog_scale(dialog, cards) * MAC_PICKER_PX;
        let (left, top) = (120.0 * (index % 3) as f32, 100.0 * (index / 3) as f32);
        return mac_picker_rect(u, dialog, left + 4.0, top + 39.0, left + 116.0, top + 116.0);
    }
    let u = power_plant_dialog_scale(dialog, cards) * POWER_PLANT_DU;
    FloatRect {
        x: dialog.x + POWER_PLANT_COLUMNS_DU[index % 3] * u,
        y: dialog.y + POWER_PLANT_CARD_ROWS_DU[(index / 3).min(2)] * u,
        w: 59.0 * u,
        h: 54.0 * u,
    }
}

/// Mac INFO `i`: 40 x 15, centered over the card and ending 2 px above it.
pub(super) fn power_plant_info_rect(
    dialog: FloatRect,
    index: usize,
    cards: PickerCards,
) -> FloatRect {
    if cards.mac {
        let u = power_plant_dialog_scale(dialog, cards) * MAC_PICKER_PX;
        let (left, top) = (120.0 * (index % 3) as f32, 100.0 * (index / 3) as f32);
        return mac_picker_rect(u, dialog, left + 40.0, top + 22.0, left + 80.0, top + 37.0);
    }
    let u = power_plant_dialog_scale(dialog, cards) * POWER_PLANT_DU;
    FloatRect {
        x: dialog.x + POWER_PLANT_INFO_COLUMNS_DU[index % 3] * u,
        y: dialog.y + POWER_PLANT_INFO_ROWS_DU[(index / 3).min(2)] * u,
        w: 26.0 * u,
        h: 14.0 * u,
    }
}

/// Info text (WinHelp in the original) is shown centered over the dialog.
pub(super) fn power_plant_info_panel_rect(dialog: FloatRect, cards: PickerCards) -> FloatRect {
    let s = power_plant_dialog_scale(dialog, cards);
    let h = (132.0 * s).min(dialog.h);
    let inset = (68.0 * s).min(dialog.w * 0.05);
    FloatRect {
        x: dialog.x + inset,
        y: dialog.y + (dialog.h - h) * 0.5,
        w: dialog.w - 2.0 * inset,
        h,
    }
}

/// Mac CODE 11 `0xb38` and Win95 `0x47bcbb` both show only the first
/// `N` = unlocked-arcology cards and narrow the window to fit them.
pub(super) fn arcology_dialog_rect(window_size: (u32, u32), cards: PickerCards) -> FloatRect {
    let (w, h) = arcology_base_size(cards);
    responsive_picker_rect(window_size, w, h)
}

pub(super) fn arcology_dialog_scale(dialog: FloatRect, cards: PickerCards) -> f32 {
    dialog.w / arcology_base_size(cards).0
}

/// Mac: `100 * N` x 207. Win95 `0x47bd41`: the frame plus `N` quarters of the
/// 300 DU client.
fn arcology_base_size(cards: PickerCards) -> (f32, f32) {
    if cards.mac {
        (
            100.0 * cards.count() as f32 * MAC_PICKER_PX,
            MAC_ARCOLOGY_DIALOG_H * MAC_PICKER_PX,
        )
    } else {
        (
            ARCOLOGY_DIALOG_W * cards.count().min(4) as f32 / 4.0,
            ARCOLOGY_DIALOG_H,
        )
    }
}

/// Win95 DIALOG 151 (`Select Arcology`, 300 x 143 DU): four 72 x 109 cards in a
/// row, INFO (26 x 14) at the top of each, Cancel at the bottom. One DU is 3 base
/// pixels.
const ARCOLOGY_DU: f32 = 3.0;

/// Mac CODE 11 `0xb38`: a `100 * [d5c2]` x 207 window with 92 x 155 cards at
/// `(100i + 4, 48)`, INFO at `(100i + 24, 27, 100i + 76, 42)` and Cancel at
/// `(W - 70, 4, W - 10, 23)`. One Mac pixel is 2 base pixels.
pub(super) const MAC_PICKER_PX: f32 = 2.0;
const MAC_ARCOLOGY_DIALOG_H: f32 = 207.0;

/// Win95 `0x47bf34` re-centers Cancel horizontally in the narrowed window.
pub(super) fn arcology_cancel_rect(dialog: FloatRect, cards: PickerCards) -> FloatRect {
    if cards.mac {
        let u = arcology_dialog_scale(dialog, cards) * MAC_PICKER_PX;
        let w = 100.0 * cards.count() as f32;
        return mac_picker_rect(u, dialog, w - 70.0, 4.0, w - 10.0, 23.0);
    }
    let u = arcology_dialog_scale(dialog, cards) * ARCOLOGY_DU;
    FloatRect {
        x: dialog.x + (dialog.w - 50.0 * u) * 0.5,
        y: dialog.y + 127.0 * u,
        w: 50.0 * u,
        h: 14.0 * u,
    }
}

pub(super) fn arcology_card_rect(dialog: FloatRect, index: usize, cards: PickerCards) -> FloatRect {
    if cards.mac {
        let u = arcology_dialog_scale(dialog, cards) * MAC_PICKER_PX;
        let left = 100.0 * index as f32;
        return mac_picker_rect(u, dialog, left + 4.0, 48.0, left + 96.0, 203.0);
    }
    let u = arcology_dialog_scale(dialog, cards) * ARCOLOGY_DU;
    FloatRect {
        x: dialog.x + (2.0 + 75.0 * (index % 4) as f32) * u,
        y: dialog.y + 15.0 * u,
        w: 72.0 * u,
        h: 109.0 * u,
    }
}

pub(super) fn arcology_info_rect(dialog: FloatRect, index: usize, cards: PickerCards) -> FloatRect {
    if cards.mac {
        let u = arcology_dialog_scale(dialog, cards) * MAC_PICKER_PX;
        let left = 100.0 * index as f32;
        return mac_picker_rect(u, dialog, left + 24.0, 27.0, left + 76.0, 42.0);
    }
    let u = arcology_dialog_scale(dialog, cards) * ARCOLOGY_DU;
    FloatRect {
        x: dialog.x + (23.0 + 75.0 * (index % 4) as f32) * u,
        y: dialog.y,
        w: 26.0 * u,
        h: 14.0 * u,
    }
}

pub(super) fn arcology_info_panel_rect(dialog: FloatRect, cards: PickerCards) -> FloatRect {
    let s = arcology_dialog_scale(dialog, cards);
    let h = (154.0 * s).min(dialog.h);
    let inset = (52.0 * s).min(dialog.w * 0.05);
    FloatRect {
        x: dialog.x + inset,
        y: dialog.y + (dialog.h - h) * 0.5,
        w: dialog.w - 2.0 * inset,
        h,
    }
}

/// The DIALOG 153 types a bridge chooser offers (Win95 `0x45b7f0(span, mask)`
/// fills its slots in bit order) and the span its costs are multiplied by.
pub(super) fn bridge_dialog_offer(dialog: CityInfoDialog) -> Option<(usize, Vec<u8>)> {
    match dialog {
        CityInfoDialog::RoadBridge {
            span_count,
            selector_mask,
            ..
        } => Some((span_count, pe_road_bridge_selectors(selector_mask))),
        CityInfoDialog::RailBridge { span_count, .. } => Some((span_count, vec![1])),
        CityInfoDialog::PowerBridge { span_count, .. } => Some((span_count, vec![0])),
        CityInfoDialog::HighwayWaterBridge { candidate } => Some((
            candidate.span_count,
            pe_highway_water_selectors_45c1e0(candidate.selector_mask),
        )),
        _ => None,
    }
}

/// Win95 DIALOG 153 (`Select Bridge`, 232 x 277 DU): seven 72 x 85 group
/// boxes, three per row, each with Info (17 x 14) and a 52 x 11 name button,
/// and Cancel at the client origin. `0x4263c0` fills the first `N` slots and
/// sizes the window to `N` group widths plus 0x22 px (the full width once
/// `N >= 3`) by `ceil(N / 3)` group heights plus 0x40 px; with 8 pt dialog
/// units and the Win95 frame that leaves a `72N + 19` x `85 rows + 25` DU
/// client under an 11 DU caption. One DU is 3 base pixels.
const BRIDGE_DU: f32 = 3.0;
const BRIDGE_CAPTION_DU: f32 = 11.0;
const BRIDGE_GROUPS_DU: [(f32, f32); 7] = [
    (3.0, 12.0),
    (80.0, 12.0),
    (157.0, 12.0),
    (3.0, 100.0),
    (80.0, 100.0),
    (157.0, 100.0),
    (3.0, 187.0),
];
const BRIDGE_INFO_DU: [(f32, f32); 7] = [
    (32.0, 20.0),
    (109.0, 20.0),
    (185.0, 20.0),
    (32.0, 108.0),
    (109.0, 108.0),
    (185.0, 108.0),
    (31.0, 195.0),
];

fn win95_bridge_base_size(count: usize) -> (f32, f32) {
    let count = count.clamp(1, 7);
    let w = if count < 3 {
        72.0 * count as f32 + 19.0
    } else {
        232.0
    };
    let h = 85.0 * count.div_ceil(3) as f32 + 25.0 + BRIDGE_CAPTION_DU;
    (w * BRIDGE_DU, h * BRIDGE_DU)
}

pub(super) fn win95_bridge_dialog_rect(window_size: (u32, u32), count: usize) -> FloatRect {
    let (w, h) = win95_bridge_base_size(count);
    responsive_picker_rect(window_size, w, h)
}

pub(super) fn win95_bridge_dialog_scale(dialog: FloatRect, count: usize) -> f32 {
    dialog.w / win95_bridge_base_size(count).0
}

/// A client-area rectangle in DIALOG 153 units.
fn win95_bridge_units(
    dialog: FloatRect,
    count: usize,
    (x, y): (f32, f32),
    (w, h): (f32, f32),
) -> FloatRect {
    let u = win95_bridge_dialog_scale(dialog, count) * BRIDGE_DU;
    FloatRect {
        x: dialog.x + x * u,
        y: dialog.y + (BRIDGE_CAPTION_DU + y) * u,
        w: w * u,
        h: h * u,
    }
}

pub(super) fn win95_bridge_cancel_rect(dialog: FloatRect, count: usize) -> FloatRect {
    win95_bridge_units(dialog, count, (0.0, 0.0), (30.0, 14.0))
}

pub(super) fn win95_bridge_group_rect(dialog: FloatRect, count: usize, slot: usize) -> FloatRect {
    win95_bridge_units(dialog, count, BRIDGE_GROUPS_DU[slot.min(6)], (72.0, 85.0))
}

pub(super) fn win95_bridge_info_rect(dialog: FloatRect, count: usize, slot: usize) -> FloatRect {
    win95_bridge_units(dialog, count, BRIDGE_INFO_DU[slot.min(6)], (17.0, 14.0))
}

pub(super) fn win95_bridge_choose_rect(dialog: FloatRect, count: usize, slot: usize) -> FloatRect {
    let (x, y) = BRIDGE_GROUPS_DU[slot.min(6)];
    win95_bridge_units(dialog, count, (x + 12.0, y + 71.0), (52.0, 11.0))
}

/// Native-pixel point inside a group's preview bitmap (8 pt DU are 1.5 x
/// 1.625 px).
pub(super) fn win95_bridge_group_point(
    dialog: FloatRect,
    count: usize,
    slot: usize,
    (x, y): (f32, f32),
) -> Vec2 {
    let group = win95_bridge_group_rect(dialog, count, slot);
    let u = win95_bridge_dialog_scale(dialog, count) * BRIDGE_DU;
    Vec2::new(group.x + x / 1.5 * u, group.y + y / 1.625 * u)
}

pub(super) fn win95_bridge_info_panel_rect(dialog: FloatRect, count: usize) -> FloatRect {
    let caption = BRIDGE_CAPTION_DU * win95_bridge_dialog_scale(dialog, count) * BRIDGE_DU;
    FloatRect {
        x: dialog.x,
        y: dialog.y + caption,
        w: dialog.w,
        h: dialog.h - caption,
    }
}

pub(super) enum BridgeHit {
    Cancel,
    Info(u8),
    Choose(u8),
}

/// Only Cancel, Info and the name buttons are controls; the cards are inert.
pub(super) fn bridge_dialog_hit_test(
    screen: Vec2,
    dialog: FloatRect,
    types: &[u8],
    mac: bool,
) -> Option<BridgeHit> {
    let count = types.len();
    let cancel = if mac {
        mac_bridge_cancel_rect(dialog, count)
    } else {
        win95_bridge_cancel_rect(dialog, count)
    };
    if point_in_float_rect(screen, cancel) {
        return Some(BridgeHit::Cancel);
    }
    types.iter().enumerate().find_map(|(slot, &bridge_type)| {
        let (info, choose) = if mac {
            (
                mac_bridge_info_rect(dialog, count, slot),
                mac_bridge_choose_rect(dialog, count, slot, bridge_type),
            )
        } else {
            (
                win95_bridge_info_rect(dialog, count, slot),
                win95_bridge_choose_rect(dialog, count, slot),
            )
        };
        if point_in_float_rect(screen, info) {
            Some(BridgeHit::Info(bridge_type))
        } else if point_in_float_rect(screen, choose) {
            Some(BridgeHit::Choose(bridge_type))
        } else {
            None
        }
    })
}

/// Mac CODE 13 `0xae(span, mask)`, shared by the road, rail, power and
/// highway choosers: a `100 * min(N, 3)` x `115 * ceil(N / 3) + 24` window of
/// 100 x 115 cells, three per row below a 24 px title band.
const MAC_BRIDGE_CELL: (f32, f32) = (100.0, 115.0);
const MAC_BRIDGE_TOP: f32 = 24.0;
/// The Mac's Cancel button is labelled "None" (STRS `0x175a`).
pub(super) const MAC_BRIDGE_CANCEL_LABEL: &str = "None";

fn mac_bridge_base_w(count: usize) -> f32 {
    MAC_BRIDGE_CELL.0 * count.clamp(1, 3) as f32
}

fn mac_bridge_base_size(count: usize) -> (f32, f32) {
    let rows = count.clamp(1, 7).div_ceil(3) as f32;
    (
        mac_bridge_base_w(count) * MAC_PICKER_PX,
        (MAC_BRIDGE_CELL.1 * rows + MAC_BRIDGE_TOP) * MAC_PICKER_PX,
    )
}

pub(super) fn mac_bridge_dialog_rect(window_size: (u32, u32), count: usize) -> FloatRect {
    let (w, h) = mac_bridge_base_size(count);
    responsive_picker_rect(window_size, w, h)
}

/// Base pixels per Mac pixel.
pub(super) fn mac_bridge_unit(dialog: FloatRect, count: usize) -> f32 {
    dialog.w / mac_bridge_base_size(count).0 * MAC_PICKER_PX
}

/// Mac-pixel width of a Geneva 9 label, approximated by the pixel font.
pub(super) fn mac_bridge_text_width(text: &str) -> f32 {
    ui::pixel_text_width(text, 1.0)
}

pub(super) fn mac_bridge_cell_rect(dialog: FloatRect, count: usize, slot: usize) -> FloatRect {
    let (left, top) = mac_bridge_cell_origin(slot);
    mac_picker_rect(
        mac_bridge_unit(dialog, count),
        dialog,
        left,
        top,
        left + MAC_BRIDGE_CELL.0,
        top + MAC_BRIDGE_CELL.1,
    )
}

fn mac_bridge_cell_origin(slot: usize) -> (f32, f32) {
    (
        MAC_BRIDGE_CELL.0 * (slot % 3) as f32,
        MAC_BRIDGE_CELL.1 * (slot / 3) as f32 + MAC_BRIDGE_TOP,
    )
}

/// A button `StringWidth + 6` wide, centred in the cell between `top` and
/// `bottom` (Mac pixels from the cell's top).
fn mac_bridge_centred_button(
    dialog: FloatRect,
    count: usize,
    slot: usize,
    label: &str,
    (top, bottom): (f32, f32),
) -> FloatRect {
    let (left, cell_top) = mac_bridge_cell_origin(slot);
    let w = mac_bridge_text_width(label) + 6.0;
    let x = ((2.0 * left + MAC_BRIDGE_CELL.0 - w) / 2.0).trunc();
    mac_picker_rect(
        mac_bridge_unit(dialog, count),
        dialog,
        x,
        cell_top + top,
        x + w,
        cell_top + bottom,
    )
}

/// `SetRect(d4, top + 10, d4 + w, top + 25)` for "Info".
pub(super) fn mac_bridge_info_rect(dialog: FloatRect, count: usize, slot: usize) -> FloatRect {
    mac_bridge_centred_button(dialog, count, slot, "Info", (10.0, 25.0))
}

/// `SetRect(d4, bottom - 25, d4 + w, bottom - 10)` for the type's name.
pub(super) fn mac_bridge_choose_rect(
    dialog: FloatRect,
    count: usize,
    slot: usize,
    bridge_type: u8,
) -> FloatRect {
    let name = super::dialog_content::PE_BRIDGE_TYPE_NAMES[usize::from(bridge_type).min(6)];
    let h = MAC_BRIDGE_CELL.1;
    mac_bridge_centred_button(dialog, count, slot, name, (h - 25.0, h - 10.0))
}

/// `SetRect(right - 14 - StringWidth("None"), 8, right - 8, 23)`, the
/// default button.
pub(super) fn mac_bridge_cancel_rect(dialog: FloatRect, count: usize) -> FloatRect {
    let w = mac_bridge_base_w(count);
    mac_picker_rect(
        mac_bridge_unit(dialog, count),
        dialog,
        w - 14.0 - mac_bridge_text_width(MAC_BRIDGE_CANCEL_LABEL),
        8.0,
        w - 8.0,
        23.0,
    )
}

/// A point in Mac pixels from the cell's top-left corner.
pub(super) fn mac_bridge_cell_point(
    dialog: FloatRect,
    count: usize,
    slot: usize,
    (x, y): (f32, f32),
) -> Vec2 {
    let cell = mac_bridge_cell_rect(dialog, count, slot);
    let u = mac_bridge_unit(dialog, count);
    Vec2::new(cell.x + x * u, cell.y + y * u)
}

/// Mac CODE 2 `0xf10` ("YesNoDialog"): Chicago 12 lines in a plainDBox
/// `max(132, widest) + 20` wide and `15n + 43` tall. Line `i` is centred on
/// baseline `15(i + 1) + 7`; Yes (default) and No are 50 x 20 buttons centred
/// on the quarter points, 10 px above the bottom.
pub(super) fn mac_yes_no_dialog_lines(dialog: CityInfoDialog) -> Option<[String; 2]> {
    match dialog {
        CityInfoDialog::TunnelQuote { cost, .. } => Some(underground::mac_tunnel_quote_lines(cost)),
        CityInfoDialog::MacNeighborLink(link) => Some(link.lines()),
        CityInfoDialog::MacBondOffer {
            issue: true,
            rate_percent,
        } => Some([
            format!("Current Rates are {rate_percent}%"),
            "Do You Want to Issue the Bond?".to_owned(),
        ]),
        CityInfoDialog::MacBondOffer {
            issue: false,
            rate_percent,
        } => Some([
            format!("Oldest Bond Rate is {rate_percent}%"),
            "Do You Want to Repay the Bond?".to_owned(),
        ]),
        _ => None,
    }
}

pub(super) fn mac_yes_no_text_width(line: &str) -> f32 {
    ui::pixel_text_width(line, 1.75).ceil()
}

fn mac_yes_no_base_size(lines: &[String]) -> (f32, f32) {
    let widest = lines
        .iter()
        .map(|line| mac_yes_no_text_width(line))
        .fold(132.0, f32::max);
    (widest + 20.0, 15.0 * lines.len() as f32 + 43.0)
}

pub(super) fn mac_yes_no_dialog_rect(window_size: (u32, u32), lines: &[String]) -> FloatRect {
    let (w, h) = mac_yes_no_base_size(lines);
    responsive_picker_rect(window_size, w * MAC_PICKER_PX, h * MAC_PICKER_PX)
}

/// Base pixels per Mac pixel.
pub(super) fn mac_yes_no_unit(dialog: FloatRect, lines: &[String]) -> f32 {
    dialog.w / mac_yes_no_base_size(lines).0
}

/// `SetRect(w * k / 4 - 25, h - 30, w * k / 4 + 25, h - 10)`, k = 1 for Yes
/// and 3 for No.
pub(super) fn mac_yes_no_button_rect(dialog: FloatRect, lines: &[String], yes: bool) -> FloatRect {
    let (w, h) = mac_yes_no_base_size(lines);
    let centre = ((if yes { 1.0 } else { 3.0 }) * w / 4.0).trunc();
    mac_picker_rect(
        mac_yes_no_unit(dialog, lines),
        dialog,
        centre - 25.0,
        h - 30.0,
        centre + 25.0,
        h - 10.0,
    )
}

/// The left end of line `index` on its baseline, in screen pixels.
pub(super) fn mac_yes_no_line_origin(dialog: FloatRect, lines: &[String], index: usize) -> Vec2 {
    let (w, _) = mac_yes_no_base_size(lines);
    let u = mac_yes_no_unit(dialog, lines);
    let x = ((w - mac_yes_no_text_width(&lines[index])) / 2.0).trunc();
    Vec2::new(
        dialog.x + x * u,
        dialog.y + (15.0 * (index + 1) as f32 + 7.0) * u,
    )
}

/// CODE 2 `0x1412`: `max(widest + 20, picture w + 20)` x `15n + 20 + picture
/// h`; lines on the YesNoDialog baselines and the picture centred with its top
/// at `15n + 10`.
pub(super) fn mac_picture_dialog_base_size(lines: &[&str], (pw, ph): (f32, f32)) -> (f32, f32) {
    let widest = lines
        .iter()
        .map(|line| mac_yes_no_text_width(line))
        .fold(0.0, f32::max);
    (
        (widest + 20.0).max(pw + 20.0),
        15.0 * lines.len() as f32 + 20.0 + ph,
    )
}

/// The picture's screen rectangle in a [`mac_picture_dialog_base_size`]
/// window drawn at `dialog`.
pub(super) fn mac_picture_dialog_picture_rect(
    dialog: FloatRect,
    lines: &[&str],
    picture: (f32, f32),
) -> FloatRect {
    let (w, _) = mac_picture_dialog_base_size(lines, picture);
    let u = dialog.w / w;
    let left = ((w - picture.0) / 2.0).trunc();
    let top = 15.0 * lines.len() as f32 + 10.0;
    mac_picker_rect(u, dialog, left, top, left + picture.0, top + picture.1)
}

/// The left end of line `index` on its baseline, in screen pixels.
pub(super) fn mac_picture_dialog_line_origin(
    dialog: FloatRect,
    lines: &[&str],
    picture: (f32, f32),
    index: usize,
) -> Vec2 {
    let (w, _) = mac_picture_dialog_base_size(lines, picture);
    let u = dialog.w / w;
    let x = ((w - mac_yes_no_text_width(lines[index])) / 2.0).trunc();
    Vec2::new(
        dialog.x + x * u,
        dialog.y + (15.0 * (index + 1) as f32 + 7.0) * u,
    )
}

/// PE DIALOG 163 after `0x429b90` lays it out, in native client pixels
/// (`(left, top, right, bottom)`).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Win95GameOverLayout {
    pub(super) client: (i32, i32),
    pub(super) picture: (i32, i32, i32, i32),
    pub(super) text_frame: (i32, i32, i32, i32),
    pub(super) text: (i32, i32, i32, i32),
    pub(super) ok: (i32, i32, i32, i32),
    pub(super) lines: Vec<String>,
}

/// The DC's default System font: 16 px lines; widths approximated by the
/// pixel font.
const WIN95_SYSTEM_FONT_LINE: i32 = 16;

pub(super) fn win95_system_font_width(text: &str) -> i32 {
    ui::pixel_text_width(text, 1.75).ceil() as i32
}

/// `DrawText(.., DT_CALCRECT | DT_WORDBREAK | DT_CENTER)`: explicit breaks,
/// then greedy word wrapping at `width`.
pub(super) fn win95_word_break(text: &str, width: i32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.trim_end_matches(['\r', '\n']).split("\r\n") {
        let mut current = String::new();
        for word in paragraph.split(' ') {
            let candidate = if current.is_empty() {
                word.to_owned()
            } else {
                format!("{current} {word}")
            };
            if !current.is_empty() && win95_system_font_width(&candidate) > width {
                lines.push(std::mem::replace(&mut current, word.to_owned()));
            } else {
                current = candidate;
            }
        }
        lines.push(current);
    }
    lines
}

/// `0x429b90` with MS Sans Serif 8 dialog units (6 x 13 base): the picture
/// frame (control 328, origin (8, 8)) takes the bitmap size; the text frame
/// (control 152, template width 145) is re-measured, placed one left margin
/// right of the picture with 5 px padding, and the shorter block is centred
/// on the other's height; OK (24 x 23) is centred one top margin below the
/// picture; the client is `picture left + frame right` by `max(OK bottom,
/// frame bottom) + min(picture top, frame top)`.
pub(super) fn win95_game_over_layout(text: &str, bitmap: (f32, f32)) -> Win95GameOverLayout {
    const TEXT_TEMPLATE_W: i32 = 312 - 167;
    const OK: (i32, i32) = (24, 23);
    let (bw, bh) = (bitmap.0 as i32, bitmap.1 as i32);
    let lines = win95_word_break(text, TEXT_TEMPLATE_W);
    let tw = lines
        .iter()
        .map(|line| win95_system_font_width(line))
        .max()
        .unwrap_or(0);
    let th = WIN95_SYSTEM_FONT_LINE * lines.len() as i32;
    let mut picture = (8, 8, 8 + bw, 8 + bh);
    let left = picture.0 + picture.2;
    let mut text = (left, 8, left + tw, 8 + th);
    let mut frame = (text.0, text.1, text.2 + 10, text.3 + 10);
    text = (text.0 + 5, text.1 + 5, text.2 + 5, text.3 + 5);
    let d = (picture.3 - picture.1 - (frame.3 - frame.1)) / 2;
    if d > 0 {
        frame.1 += d;
        frame.3 += d;
        text.1 += d;
        text.3 += d;
    } else {
        picture.1 -= d;
        picture.3 -= d;
    }
    let ok_left = picture.0 + ((picture.2 - picture.0) / 2 - OK.0 / 2);
    let ok_top = picture.1 + picture.3;
    let ok = (ok_left, ok_top, ok_left + OK.0, ok_top + OK.1);
    let client = (
        picture.0 + frame.2,
        ok.3.max(frame.3) + picture.1.min(frame.1),
    );
    Win95GameOverLayout {
        client,
        picture,
        text_frame: frame,
        text,
        ok,
        lines,
    }
}

/// CityGame draws Win95 dialogs at twice their native pixels.
pub(super) fn win95_game_over_dialog_rect(
    window_size: (u32, u32),
    client: (i32, i32),
) -> FloatRect {
    responsive_picker_rect(window_size, client.0 as f32 * 2.0, client.1 as f32 * 2.0)
}

pub(super) fn win95_game_over_rect(
    dialog: FloatRect,
    client: (i32, i32),
    (left, top, right, bottom): (i32, i32, i32, i32),
) -> FloatRect {
    let u = dialog.w / client.0 as f32;
    mac_picker_rect(
        u,
        dialog,
        left as f32,
        top as f32,
        right as f32,
        bottom as f32,
    )
}

pub(super) fn sign_dialog_rect(window_size: (u32, u32)) -> FloatRect {
    let w = 360.0;
    let h = 150.0;
    FloatRect {
        x: (window_size.0 as f32 - w) * 0.5,
        y: (window_size.1 as f32 - h) * 0.5,
        w,
        h,
    }
}

/// Keep the soft keyboard up while the sign dialog is open (tablets / touch devices).
pub(super) fn sync_sign_text_input(
    video: &sdl3::VideoSubsystem,
    window: &sdl3::video::Window,
    sign_open: bool,
    window_size: (u32, u32),
) {
    let text = video.text_input();
    if sign_open {
        let field = sign_dialog_field_rect(sign_dialog_rect(window_size));
        let rect = Rect::new(
            field.x.round() as i32,
            field.y.round() as i32,
            field.w.round().max(1.0) as u32,
            field.h.round().max(1.0) as u32,
        );
        text.set_rect(window, rect, 0);
        if !text.is_active(window) {
            text.start(window);
            if text.has_screen_keyboard_support() {
                log::debug!("screen keyboard support present; text input started for sign dialog");
            }
        }
    } else if text.is_active(window) {
        text.stop(window);
    }
}

pub(super) fn sign_dialog_field_rect(dialog: FloatRect) -> FloatRect {
    FloatRect {
        x: dialog.x + 28.0,
        y: dialog.y + 48.0,
        w: dialog.w - 56.0,
        h: 34.0,
    }
}

/// Win95 `Enter Sign Text` (DIALOG 162, 185x58 units): OK, Cancel and Delete are
/// 32x11 buttons at x 28, 76 and 124, y 41. The edit box is (4,15,176,12).
fn win95_sign_button(dialog: FloatRect, x_units: f32) -> FloatRect {
    let sx = dialog.w / 185.0;
    let sy = dialog.h / 58.0;
    FloatRect {
        x: dialog.x + x_units * sx,
        y: dialog.y + 41.0 * sy,
        w: 32.0 * sx,
        h: 11.0 * sy,
    }
}

pub(super) fn sign_dialog_ok_rect(dialog: FloatRect, win95: bool) -> FloatRect {
    if win95 {
        return win95_sign_button(dialog, 28.0);
    }
    FloatRect {
        x: dialog.x + dialog.w - 176.0,
        y: dialog.y + dialog.h - 44.0,
        w: 68.0,
        h: 28.0,
    }
}

pub(super) fn sign_dialog_cancel_rect(dialog: FloatRect, win95: bool) -> FloatRect {
    if win95 {
        return win95_sign_button(dialog, 76.0);
    }
    FloatRect {
        x: dialog.x + dialog.w - 96.0,
        y: dialog.y + dialog.h - 44.0,
        w: 76.0,
        h: 28.0,
    }
}

pub(super) fn sign_dialog_delete_rect(dialog: FloatRect) -> FloatRect {
    win95_sign_button(dialog, 124.0)
}

/// Win95 `Pick a Team and Name It` (DIALOG 190, 143x78 units): edit (46,6,93,12),
/// list (46,23,93,30), Done (62,60,22,14).
pub(super) fn win95_team_dialog_rect(window_size: (u32, u32)) -> FloatRect {
    let w = 360.0;
    let h = w * 78.0 / 143.0;
    FloatRect {
        x: (window_size.0 as f32 - w) * 0.5,
        y: (window_size.1 as f32 - h) * 0.5,
        w,
        h,
    }
}

fn win95_team_units(dialog: FloatRect, x: f32, y: f32, w: f32, h: f32) -> FloatRect {
    let sx = dialog.w / 143.0;
    let sy = dialog.h / 78.0;
    FloatRect {
        x: dialog.x + x * sx,
        y: dialog.y + y * sy,
        w: w * sx,
        h: h * sy,
    }
}

pub(super) fn win95_team_edit_rect(dialog: FloatRect) -> FloatRect {
    win95_team_units(dialog, 46.0, 6.0, 93.0, 12.0)
}

pub(super) fn win95_team_list_rect(dialog: FloatRect) -> FloatRect {
    win95_team_units(dialog, 46.0, 23.0, 93.0, 30.0)
}

pub(super) fn win95_team_done_rect(dialog: FloatRect) -> FloatRect {
    win95_team_units(dialog, 62.0, 60.0, 22.0, 14.0)
}

/// Row `row` of the five-row list area (rows are packed so all sports fit).
pub(super) fn win95_team_row_rect(dialog: FloatRect, row: usize) -> FloatRect {
    let list = win95_team_list_rect(dialog);
    let h = list.h / 5.0;
    FloatRect {
        x: list.x,
        y: list.y + h * row as f32,
        w: list.w,
        h,
    }
}

pub(super) fn win95_team_dialog_hit_test(
    screen: Vec2,
    window_size: (u32, u32),
    listed: u16,
) -> Option<SignDialogAction> {
    let dialog = win95_team_dialog_rect(window_size);
    if !point_in_float_rect(screen, dialog) {
        return None;
    }
    if point_in_float_rect(screen, win95_team_done_rect(dialog)) {
        return Some(SignDialogAction::Commit);
    }
    (0..5u8)
        .filter(|sport| listed & (1 << sport) != 0)
        .enumerate()
        .find(|(row, _)| point_in_float_rect(screen, win95_team_row_rect(dialog, *row)))
        .map(|(_, sport)| SignDialogAction::PickTeam(sport))
}

/// Mac CODE 14 `0x15d2` passes template `ffffb9ba` to YesNoDialog
/// (jump-table `0x242`).
pub(super) const MAC_MILITARY_OFFER_LINES: [&str; 4] = [
    "Your nation's military is interested in building",
    "a base on your cities soil.  This could mean extra",
    "revenues.  It could also raise new problems.",
    "Do you grant land to the military?",
];

/// PE `0x4142cb`: `AfxMessageBox(0xf0, MB_YESNO)`.
pub(super) const PE_MILITARY_OFFER_TEXT: &str = "Your Nation's Military is Interested in Building a Base on Your City's Soil.  This Could Mean Extra Revenues.  It Could Also Raise New Problems. Do You Grant Land to the Military?";

pub(super) fn mac_military_offer_lines() -> Vec<String> {
    MAC_MILITARY_OFFER_LINES
        .iter()
        .map(|line| (*line).to_owned())
        .collect()
}

/// Native pixels of the Win95 Yes/No message box: System-font text wrapped at
/// 400 px under an 18 px caption, then 75 x 23 Yes and No buttons 6 px apart,
/// centred, with 12 px margins. Returns (client size, text lines).
pub(super) fn win95_military_offer_layout() -> ((f32, f32), Vec<String>) {
    let lines = win95_word_break(PE_MILITARY_OFFER_TEXT, 400);
    let tw = lines
        .iter()
        .map(|line| win95_system_font_width(line))
        .max()
        .unwrap_or(0) as f32;
    let th = 16.0 * lines.len() as f32;
    let w = (tw + 24.0).max(2.0 * 75.0 + 6.0 + 24.0);
    ((w, 18.0 + 12.0 + th + 12.0 + 23.0 + 12.0), lines)
}

pub(super) fn military_base_dialog_rect(
    window_size: (u32, u32),
    fidelity: EngineFidelity,
) -> FloatRect {
    if fidelity.uses_win95() {
        let ((w, h), _) = win95_military_offer_layout();
        responsive_picker_rect(window_size, w * 2.0, h * 2.0)
    } else {
        mac_yes_no_dialog_rect(window_size, &mac_military_offer_lines())
    }
}

pub(super) fn military_base_button_rect(
    dialog: FloatRect,
    fidelity: EngineFidelity,
    yes: bool,
) -> FloatRect {
    if fidelity.uses_win95() {
        let ((w, h), _) = win95_military_offer_layout();
        let u = dialog.w / w;
        let left = ((w - (2.0 * 75.0 + 6.0)) / 2.0).trunc() + if yes { 0.0 } else { 81.0 };
        FloatRect {
            x: dialog.x + left * u,
            y: dialog.y + (h - 12.0 - 23.0) * u,
            w: 75.0 * u,
            h: 23.0 * u,
        }
    } else {
        mac_yes_no_button_rect(dialog, &mac_military_offer_lines(), yes)
    }
}

pub(super) fn military_base_dialog_hit_test(
    screen: Vec2,
    window_size: (u32, u32),
    fidelity: EngineFidelity,
) -> Option<MilitaryBaseDialogAction> {
    let dialog = military_base_dialog_rect(window_size, fidelity);
    if point_in_float_rect(screen, military_base_button_rect(dialog, fidelity, true)) {
        Some(MilitaryBaseDialogAction::Accept)
    } else if point_in_float_rect(screen, military_base_button_rect(dialog, fidelity, false)) {
        Some(MilitaryBaseDialogAction::Decline)
    } else {
        None
    }
}

pub(super) fn sign_dialog_hit_test(
    screen: Vec2,
    window_size: (u32, u32),
    win95: bool,
) -> Option<SignDialogAction> {
    let dialog = sign_dialog_rect(window_size);
    if !point_in_float_rect(screen, dialog) {
        return None;
    }
    if point_in_float_rect(screen, sign_dialog_ok_rect(dialog, win95)) {
        Some(SignDialogAction::Commit)
    } else if point_in_float_rect(screen, sign_dialog_cancel_rect(dialog, win95)) {
        Some(SignDialogAction::Cancel)
    } else if win95 && point_in_float_rect(screen, sign_dialog_delete_rect(dialog)) {
        Some(SignDialogAction::Delete)
    } else {
        None
    }
}

/// `slots` lists the `POWER_PLANT_CHOICES` index shown in each card.
pub(super) fn power_plant_dialog_hit_test(
    screen: Vec2,
    window_size: (u32, u32),
    slots: &[usize],
    mac: bool,
) -> Option<PowerPlantDialogAction> {
    let cards = PickerCards {
        mac,
        count: slots.len(),
    };
    let dialog = power_plant_dialog_rect(window_size, cards);
    if !point_in_power_plant_dialog(screen, window_size, cards) {
        return None;
    }
    if point_in_float_rect(screen, power_plant_cancel_rect(dialog, cards)) {
        return Some(PowerPlantDialogAction::Cancel);
    }
    for (slot, choice) in power_plant_slot_choices(slots) {
        if point_in_float_rect(screen, power_plant_info_rect(dialog, slot, cards)) {
            return Some(PowerPlantDialogAction::Info(choice.tool));
        }
        if point_in_float_rect(screen, power_plant_card_rect(dialog, slot, cards)) {
            return Some(PowerPlantDialogAction::Select(choice.tool));
        }
    }
    None
}

pub(super) fn power_plant_slot_choices(
    slots: &[usize],
) -> impl Iterator<Item = (usize, &'static PowerPlantChoice)> + '_ {
    slots
        .iter()
        .enumerate()
        .filter_map(|(slot, &choice)| POWER_PLANT_CHOICES.get(choice).map(|c| (slot, c)))
}

pub(super) fn point_in_power_plant_dialog(
    screen: Vec2,
    window_size: (u32, u32),
    cards: PickerCards,
) -> bool {
    point_in_float_rect(screen, power_plant_dialog_rect(window_size, cards))
}

pub(super) fn arcology_dialog_hit_test(
    screen: Vec2,
    window_size: (u32, u32),
    cards: PickerCards,
) -> Option<ArcologyDialogAction> {
    let dialog = arcology_dialog_rect(window_size, cards);
    if !point_in_arcology_dialog(screen, window_size, cards) {
        return None;
    }
    if point_in_float_rect(screen, arcology_cancel_rect(dialog, cards)) {
        return Some(ArcologyDialogAction::Cancel);
    }
    for (index, choice) in ARCOLOGY_CHOICES.iter().enumerate().take(cards.count) {
        if point_in_float_rect(screen, arcology_info_rect(dialog, index, cards)) {
            return Some(ArcologyDialogAction::Info(choice.tool));
        }
        if point_in_float_rect(screen, arcology_card_rect(dialog, index, cards)) {
            return Some(ArcologyDialogAction::Select(choice.tool));
        }
    }
    None
}

pub(super) fn point_in_arcology_dialog(
    screen: Vec2,
    window_size: (u32, u32),
    cards: PickerCards,
) -> bool {
    point_in_float_rect(screen, arcology_dialog_rect(window_size, cards))
}
