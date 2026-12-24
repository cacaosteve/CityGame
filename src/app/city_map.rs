//! Native City Map window: Win95 `DIALOG 0xf6` (`0x487240..0x489a00`) and
//! Mac `WIND 129` (`CODE 11 DrawMap 0x4600..0x577c`, `CODE 5 mapConte 0x2da4..0x305e`).

use super::FloatRect;
use crate::city::{CITY_HEIGHT, CITY_WIDTH, City};
use glam::Vec2;

/// Nine overlay categories shared by Win95 `0x4e9db8` (`STR 327..344`) and
/// Mac `[A5-0x1fd4]` (`ffffe02c`).
pub(super) const CITY_MAP_TAB_COUNT: usize = 9;
pub(super) const CITY_MAP_LISTBOX_ROWS: usize = 4;
pub(super) const MAC_CITY_MAP_BUTTON_COUNT: usize = 10;

pub(super) const CITY_MAP_TABS: [&[&str]; CITY_MAP_TAB_COUNT] = [
    &["Structures", "Zones"],
    &["Roads", "Rail", "Traffic"],
    &["Power"],
    &["Water Supply"],
    &["Density", "Rate of Growth"],
    &["Crime Rate", "Police Power", "Police Depts"],
    &["Pollution"],
    &["Land Value"],
    &["Fire Power", "Fire Depts", "Schools", "Colleges"],
];

pub(super) const CITY_MAP_TAB_SHORT_LABELS: [&str; CITY_MAP_TAB_COUNT] = [
    "Zone", "Tran", "Powr", "Watr", "Pop", "Polc", "Poll", "Valu", "Svc",
];

/// Win95 `DIALOG 0xf6` (`160x255` dialog units).
pub(super) const WIN95_CITY_MAP_CLIENT: (f32, f32) = (160.0, 255.0);
/// Mac `WIND 129` 2x large mode (`ffffb14d == 0`): 32px button bar + 256x256 map.
pub(super) const MAC_CITY_MAP_CLIENT: (f32, f32) = (288.0, 256.0);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct CityMapWindowState {
    /// Active category tab (`0..9`): Win95 `[this+0x280]`, Mac `fffff130`.
    pub(super) tab: usize,
    /// Per-category sub-mode index (`0..len`): Win95 `[this+0x284]`, Mac `fffff132[0..9]`.
    pub(super) sub_modes: [usize; CITY_MAP_TAB_COUNT],
    /// Live main-window overlay toggle: Win95 `[0x4e7624]` (`id=457`), Mac `ffffb14c` (button 9).
    pub(super) show_in_window: bool,
}

impl CityMapWindowState {
    pub(super) fn sub_mode(&self) -> usize {
        let tab = self.tab.min(CITY_MAP_TAB_COUNT - 1);
        self.sub_modes[tab].min(CITY_MAP_TABS[tab].len() - 1)
    }

    pub(super) fn mode_label(&self) -> &'static str {
        let tab = self.tab.min(CITY_MAP_TAB_COUNT - 1);
        CITY_MAP_TABS[tab][self.sub_mode()]
    }

    /// Win95 `0x489830` tab selection: resets sub-mode to 0 and clears `"Show City In Window"`.
    pub(super) fn select_win95_tab(&mut self, tab: usize) {
        if tab >= CITY_MAP_TAB_COUNT {
            return;
        }
        self.tab = tab;
        self.sub_modes[tab] = 0;
        self.show_in_window = false;
    }

    /// Win95 `id=449` listbox selection (`[this+0x284]`).
    pub(super) fn select_win95_sub_mode(&mut self, sub: usize) {
        let tab = self.tab.min(CITY_MAP_TAB_COUNT - 1);
        if sub < CITY_MAP_TABS[tab].len() {
            self.sub_modes[tab] = sub;
        }
    }

    /// Mac `CODE 5 mapConte` (`0x2e1a..0x2fe0`): buttons `0..=8` select category
    /// (preserving `fffff132[tab]`, or cycling sub-modes on repeat click); button `9`
    /// toggles `ffffb14c`.
    pub(super) fn click_mac_button(&mut self, button: usize) -> bool {
        if button == 9 {
            self.show_in_window = !self.show_in_window;
            return true;
        }
        if button >= CITY_MAP_TAB_COUNT {
            return false;
        }
        if self.tab == button {
            let len = CITY_MAP_TABS[button].len();
            if len > 1 {
                self.sub_modes[button] = (self.sub_modes[button] + 1) % len;
            }
        } else {
            self.tab = button;
        }
        true
    }

    /// Win95 `[0x4ca404]` / Mac `ffffe49a` overlay code written during `DrawMap` / `0x487960`.
    pub(super) fn overlay_code(&self) -> u16 {
        city_map_overlay_code(self.tab, self.sub_mode())
    }
}

/// Overlay code written to Win95 `[0x4ca404]` (`0x4879dd..0x487ad5`) and Mac `ffffe49a`
/// (`CODE 11 0x4610..0x477e`).
pub(super) fn city_map_overlay_code(tab: usize, sub: usize) -> u16 {
    match (tab, sub) {
        (1, 2) => 1,  // Traffic
        (2, 0) => 9,  // Power
        (3, 0) => 10, // Water Supply
        (4, 0) => 2,  // Density
        (4, 1) => 11, // Rate of Growth
        (5, 0) => 4,  // Crime Rate
        (5, 1) => 5,  // Police Power
        (6, 0) => 6,  // Pollution
        (7, 0) => 7,  // Land Value
        (8, 0) => 8,  // Fire Power
        _ => 0,
    }
}

/// Fit the native Win95 (`160x255`) or Mac (`288x256`) Map client inside `client`
/// while keeping the 128x128 city map square.
pub(super) fn city_map_client_rect(client: FloatRect, mac: bool) -> FloatRect {
    let (native_w, native_h) = if mac {
        MAC_CITY_MAP_CLIENT
    } else {
        WIN95_CITY_MAP_CLIENT
    };
    let scale = (client.w / native_w).min(client.h / native_h);
    let w = native_w * scale;
    let h = native_h * scale;
    FloatRect {
        x: client.x + (client.w - w) * 0.5,
        y: client.y + (client.h - h) * 0.5,
        w,
        h,
    }
}

fn map_units(area: FloatRect, native: (f32, f32), x: f32, y: f32, w: f32, h: f32) -> FloatRect {
    let sx = area.w / native.0;
    let sy = area.h / native.1;
    FloatRect {
        x: area.x + x * sx,
        y: area.y + y * sy,
        w: w * sx,
        h: h * sy,
    }
}

/// Square 128x128 tile-map canvas rect (`id=445` `(16,56,128,128)` on Win95,
/// `(32,0,256,256)` on Mac 2x).
pub(super) fn city_map_canvas_rect(client: FloatRect, mac: bool) -> FloatRect {
    let area = city_map_client_rect(client, mac);
    if mac {
        map_units(area, MAC_CITY_MAP_CLIENT, 32.0, 0.0, 256.0, 256.0)
    } else {
        map_units(area, WIN95_CITY_MAP_CLIENT, 16.0, 56.0, 128.0, 128.0)
    }
}

/// Win95 `DIALOG 0xf6` `SysTabControl32` (`id=448`, `(8, 0, 144, 230)`).
pub(super) fn win95_city_map_tab_frame_rect(client: FloatRect) -> FloatRect {
    let area = city_map_client_rect(client, false);
    map_units(area, WIN95_CITY_MAP_CLIENT, 8.0, 0.0, 144.0, 230.0)
}

/// Win95 9 category tabs wrapped across 2 rows inside the top of `id=448`
/// (`(8, 2, 144, 48)`: 5 tabs in row 0, 4 tabs in row 1).
pub(super) fn win95_city_map_tab_rect(client: FloatRect, tab: usize) -> FloatRect {
    let area = city_map_client_rect(client, false);
    let (row, col, count) = if tab < 5 {
        (0.0, tab as f32, 5.0)
    } else {
        (1.0, (tab - 5) as f32, 4.0)
    };
    let w = 144.0 / count;
    map_units(
        area,
        WIN95_CITY_MAP_CLIENT,
        8.0 + col * w,
        2.0 + row * 22.0,
        w,
        22.0,
    )
}

/// Win95 `id=449` sub-mode listbox `(40, 190, 80, 36)` and row rects (`0..4`).
pub(super) fn win95_city_map_listbox_rect(client: FloatRect) -> FloatRect {
    let area = city_map_client_rect(client, false);
    map_units(area, WIN95_CITY_MAP_CLIENT, 40.0, 190.0, 80.0, 36.0)
}

pub(super) fn win95_city_map_listbox_row_rect(client: FloatRect, row: usize) -> FloatRect {
    let area = city_map_client_rect(client, false);
    map_units(
        area,
        WIN95_CITY_MAP_CLIENT,
        40.0,
        190.0 + row.min(3) as f32 * 9.0,
        80.0,
        9.0,
    )
}

/// Win95 `id=457` checkbox `(10, 240, 85, 10)` `"Show City In Window"`.
pub(super) fn win95_city_map_show_in_window_rect(client: FloatRect) -> FloatRect {
    let area = city_map_client_rect(client, false);
    map_units(area, WIN95_CITY_MAP_CLIENT, 10.0, 240.0, 85.0, 10.0)
}

/// Mac `CODE 5 mapConte` 2x button rects `e352[0..10]` (`(0, 26*i, 32, min(26*(i+1), 256))`).
pub(super) fn mac_city_map_button_rect(client: FloatRect, button: usize) -> FloatRect {
    let area = city_map_client_rect(client, true);
    let top = (button.min(9) as f32) * 26.0;
    let bottom = (top + 26.0).min(256.0);
    map_units(area, MAC_CITY_MAP_CLIENT, 0.0, top, 32.0, bottom - top)
}

/// Map a screen click inside the 128x128 canvas to tile `(x, y)` (`0..128`),
/// matching Win95 `0x487830` (`((px - left) << 7) / width`) and Mac `0x3004..0x304a`.
pub(super) fn city_map_tile_for_canvas_point(
    point: Vec2,
    client: FloatRect,
    mac: bool,
) -> Option<(usize, usize)> {
    let map = city_map_canvas_rect(client, mac);
    if point.x < map.x || point.x >= map.x + map.w || point.y < map.y || point.y >= map.y + map.h {
        return None;
    }
    let tile_x = (((point.x - map.x) / map.w) * CITY_WIDTH as f32).floor() as usize;
    let tile_y = (((point.y - map.y) / map.h) * CITY_HEIGHT as f32).floor() as usize;
    Some((tile_x.min(CITY_WIDTH - 1), tile_y.min(CITY_HEIGHT - 1)))
}

/// Exact `xbld` road/highway/bridge predicate from Win95 `0x488420` and Mac `0x4bf6`.
fn is_map_road(xbld: u8) -> bool {
    (0x1d..0x2c).contains(&xbld)
        || (0x3f..0x47).contains(&xbld)
        || matches!(xbld, 0x4b | 0x4c)
        || (0x5d..0x61).contains(&xbld)
        || (0x61..0x6c).contains(&xbld)
        || (0x49..0x51).contains(&xbld)
        || (0x51..0x5a).contains(&xbld)
}

/// Exact `xbld` rail/bridge predicate from Win95 `0x488580` and Mac `0x4d0c`.
fn is_map_rail(xbld: u8) -> bool {
    (0x2c..0x3f).contains(&xbld)
        || (0x45..0x49).contains(&xbld)
        || (0x6c..0x70).contains(&xbld)
        || matches!(xbld, 0x4d | 0x4e | 0x5a | 0x5b)
}

/// Exact `xbld` transit-white fallback predicate in Traffic (`0x488726..0x4887d5`).
fn is_map_traffic_white(xbld: u8) -> bool {
    (0x1d..0x2c).contains(&xbld)
        || (0x3f..0x47).contains(&xbld)
        || matches!(xbld, 0x4b | 0x4c)
        || (0x5d..0x61).contains(&xbld)
        || (0x2c..0x3f).contains(&xbld)
        || (0x45..0x49).contains(&xbld)
        || (0x6c..0x70).contains(&xbld)
        || matches!(xbld, 0x4d | 0x4e)
        || (0x61..0x6c).contains(&xbld)
        || (0x49..0x51).contains(&xbld)
}

/// Exact `xbld` power-line predicate from Win95 `0x4888f0` and Mac `0x4f68`.
fn is_map_power_line(xbld: u8) -> bool {
    (0x0e..0x1d).contains(&xbld) || matches!(xbld, 0x43 | 0x44 | 0x47 | 0x48 | 0x5c)
}

fn base_terrain_or_structure_index(
    city: &City,
    x: usize,
    y: usize,
    mac: bool,
    growth_quirk: bool,
) -> u8 {
    let xbld = city.building_at(x, y);
    if xbld != 0 {
        return if xbld < 6 {
            if mac { 0x25 } else { 0x35 }
        } else if xbld < 13 {
            if growth_quirk {
                if mac { 0x25 } else { 0x35 }
            } else if mac {
                0x33
            } else {
                0x43
            }
        } else if mac {
            0xff
        } else {
            0x00
        };
    }
    let xbit = city.tile_bits_at(x, y).map_or(0, |bits| bits.raw_bits());
    if (xbit & 0x04) != 0 {
        return if mac { 0x52 } else { 0x62 };
    }
    let alt = (city.altitude_at(x, y) & 0x1f).min(16);
    if mac {
        // Mac CODE 11 `0x4af0`: `0x74 - alt` (17 brown shades `0x74..=0x64`).
        0x74 - alt
    } else {
        // Win95 `0x4881ff`: `0x84 - ((alt * 3) / 4 + 4)` (13 shades `0x80..=0x74`).
        0x84_u8.wrapping_sub(((alt * 3) / 4) + 4)
    }
}

fn heat_index(level: u8, mac: bool) -> u8 {
    // Win95 `sub al, 0x65` (`0x9b + level`); Mac `0x8b + level` (1..=15).
    if mac {
        0x8b_u8.wrapping_add(level)
    } else {
        0x9b_u8.wrapping_add(level)
    }
}

fn white_index(mac: bool) -> u8 {
    if mac { 0x00 } else { 0xff }
}

fn yellow_index(mac: bool) -> u8 {
    if mac { 0x22 } else { 0x32 }
}

fn red_index(mac: bool) -> u8 {
    if mac { 0x0d } else { 0x1d }
}

fn green_index(mac: bool) -> u8 {
    if mac { 0x33 } else { 0x43 }
}

/// Exact 8-bit palette index written into the 128x128 City Map bitmap by Win95
/// `0x488170..0x4896a0` (`mac == false`) or Mac `CODE 11 0x4a7a..0x577c` (`mac == true`).
pub(super) fn city_map_tile_palette_index(
    city: &City,
    x: usize,
    y: usize,
    tab: usize,
    sub: usize,
    mac: bool,
) -> u8 {
    let xbld = city.building_at(x, y);
    let xbit = city.tile_bits_at(x, y).map_or(0, |bits| bits.raw_bits());
    match (tab, sub) {
        // (0, 0) Structures
        (0, 0) => base_terrain_or_structure_index(city, x, y, mac, false),
        // (0, 1) Zones
        (0, 1) => {
            let zone = city.zone_at(x, y).map_or(0, |z| z.zone_id());
            if zone != 0 {
                if mac {
                    [
                        0x00, 0x2b, 0x2b, 0x4c, 0x4c, 0x22, 0x22, 0xff, 0xff, 0xff, 0xff, 0xff,
                        0xff, 0xff, 0xff, 0xff,
                    ][zone as usize]
                } else {
                    [
                        0x00, 0x3b, 0x3b, 0x5c, 0x5c, 0x32, 0x32, 0x00, 0x00, 0x00, 0x00, 0x00,
                        0x00, 0x00, 0x00, 0x00,
                    ][zone as usize]
                }
            } else {
                base_terrain_or_structure_index(city, x, y, mac, false)
            }
        }
        // (1, 0) Roads
        (1, 0) => {
            if is_map_road(xbld) {
                white_index(mac)
            } else {
                base_terrain_or_structure_index(city, x, y, mac, false)
            }
        }
        // (1, 1) Rail
        (1, 1) => {
            if is_map_rail(xbld) {
                white_index(mac)
            } else {
                base_terrain_or_structure_index(city, x, y, mac, false)
            }
        }
        // (1, 2) Traffic
        (1, 2) => {
            let level = city.traffic_density_at(x, y).unwrap_or(0) >> 4;
            if level != 0 {
                heat_index(level, mac)
            } else if is_map_traffic_white(xbld) {
                white_index(mac)
            } else {
                base_terrain_or_structure_index(city, x, y, mac, false)
            }
        }
        // (2, 0) Power
        (2, 0) => {
            if is_map_power_line(xbld) {
                white_index(mac)
            } else if xbld != 0 && (xbit & 0x40) != 0 {
                yellow_index(mac)
            } else if xbld != 0 && (xbit & 0x80) != 0 {
                red_index(mac)
            } else {
                base_terrain_or_structure_index(city, x, y, mac, false)
            }
        }
        // (3, 0) Water Supply
        (3, 0) => {
            let xund = city.underground_at(x, y);
            if (0x10..0x24).contains(&xund) {
                white_index(mac)
            } else if (xbit & 0x10) != 0 {
                yellow_index(mac)
            } else if (xbit & 0x20) != 0 {
                red_index(mac)
            } else {
                base_terrain_or_structure_index(city, x, y, mac, false)
            }
        }
        // (4, 0) Density
        (4, 0) => {
            let level = city.population_density_at(x, y).unwrap_or(0) >> 4;
            if level != 0 {
                heat_index(level, mac)
            } else {
                base_terrain_or_structure_index(city, x, y, mac, false)
            }
        }
        // (4, 1) Rate of Growth
        (4, 1) => {
            let value = city.rate_of_growth_at(x, y).unwrap_or(0x80);
            if value <= 0x7c {
                red_index(mac)
            } else if value >= 0x83 {
                green_index(mac)
            } else {
                base_terrain_or_structure_index(city, x, y, mac, true)
            }
        }
        // (5, 0) Crime Rate
        (5, 0) => {
            let level = city.crime_density_at(x, y).unwrap_or(0) >> 4;
            if level != 0 {
                heat_index(level, mac)
            } else {
                base_terrain_or_structure_index(city, x, y, mac, false)
            }
        }
        // (5, 1) Police Power
        (5, 1) => {
            let level = city.police_coverage_at(x, y).unwrap_or(0) >> 4;
            if level != 0 {
                heat_index(level, mac)
            } else {
                base_terrain_or_structure_index(city, x, y, mac, false)
            }
        }
        // (5, 2) Police Depts
        (5, 2) => {
            if xbld == 0xd2 {
                white_index(mac)
            } else {
                base_terrain_or_structure_index(city, x, y, mac, false)
            }
        }
        // (6, 0) Pollution
        (6, 0) => {
            let level = city.pollution_density_at(x, y).unwrap_or(0) >> 4;
            if level != 0 {
                heat_index(level, mac)
            } else {
                base_terrain_or_structure_index(city, x, y, mac, false)
            }
        }
        // (7, 0) Land Value
        (7, 0) => {
            let level = city.land_value_at(x, y).unwrap_or(0) >> 4;
            if level != 0 {
                heat_index(level, mac)
            } else {
                base_terrain_or_structure_index(city, x, y, mac, false)
            }
        }
        // (8, 0) Fire Power
        (8, 0) => {
            let level = city.fire_coverage_at(x, y).unwrap_or(0) >> 4;
            if level != 0 {
                heat_index(level, mac)
            } else {
                base_terrain_or_structure_index(city, x, y, mac, false)
            }
        }
        // (8, 1) Fire Depts
        (8, 1) => {
            if xbld == 0xd3 {
                white_index(mac)
            } else {
                base_terrain_or_structure_index(city, x, y, mac, false)
            }
        }
        // (8, 2) Schools
        (8, 2) => {
            if xbld == 0xd6 {
                white_index(mac)
            } else {
                base_terrain_or_structure_index(city, x, y, mac, false)
            }
        }
        // (8, 3) Colleges
        (8, 3) => {
            if xbld == 0xd9 {
                white_index(mac)
            } else {
                base_terrain_or_structure_index(city, x, y, mac, false)
            }
        }
        _ => base_terrain_or_structure_index(city, x, y, mac, false),
    }
}

/// Exact RGB entries from Mac `pltt 0` (`Default Palette`), shifted by `+0x10`
/// (with black/white at `0x00`/`0xff`) for Win95.
const TERRAIN_RGB: [[u8; 3]; 17] = [
    [191, 183, 119], // 0x64
    [183, 171, 107], // 0x65
    [171, 159, 95],  // 0x66
    [163, 147, 83],  // 0x67
    [155, 135, 71],  // 0x68
    [143, 119, 59],  // 0x69
    [135, 107, 51],  // 0x6a
    [123, 95, 43],   // 0x6b
    [115, 83, 35],   // 0x6c
    [107, 71, 27],   // 0x6d
    [95, 59, 19],    // 0x6e
    [87, 51, 15],    // 0x6f
    [75, 39, 11],    // 0x70
    [67, 31, 7],     // 0x71
    [55, 23, 0],     // 0x72
    [47, 15, 0],     // 0x73
    [39, 11, 0],     // 0x74
];

const HEAT_RGB: [[u8; 3]; 15] = [
    [215, 215, 215], // level 1
    [199, 199, 199], // level 2
    [187, 187, 187], // level 3
    [171, 171, 171], // level 4
    [159, 159, 159], // level 5
    [143, 143, 143], // level 6
    [131, 131, 131], // level 7
    [115, 115, 115], // level 8
    [103, 103, 103], // level 9
    [87, 87, 87],    // level 10
    [75, 75, 75],    // level 11
    [59, 59, 59],    // level 12
    [47, 47, 47],    // level 13
    [31, 31, 31],    // level 14
    [19, 19, 19],    // level 15
];

pub(super) fn city_map_palette_rgba(index: u8, mac: bool) -> [f32; 4] {
    let mac_index = if mac {
        index
    } else if index == 0x00 {
        0xff
    } else if index == 0xff {
        0x00
    } else {
        index.wrapping_sub(0x10)
    };
    let [r, g, b] = match mac_index {
        0x00 => [255, 255, 255],
        0x0d => [227, 0, 0],
        0x22 => [211, 207, 59],
        0x25 => [151, 131, 19],
        0x2b => [163, 255, 0],
        0x33 => [0, 239, 0],
        0x4c => [127, 131, 255],
        0x52 => [0, 0, 239],
        0x64..=0x74 => TERRAIN_RGB[(mac_index - 0x64) as usize],
        0x8c..=0x9a => HEAT_RGB[(mac_index - 0x8c) as usize],
        0xff => [0, 0, 0],
        _ => [0, 0, 0],
    };
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
}

/// Viewport diamond corners in 128x128 map space from Win95 `0x487d90` and
/// Mac `CODE 11 0x4966`.
pub(super) fn city_map_viewport_diamond(
    center: (i32, i32),
    viewport_px: (u32, u32),
    zoom_shift: u32,
) -> [(i32, i32); 4] {
    let w = ((viewport_px.0 as i32) / 8) >> zoom_shift.min(2);
    let h = ((viewport_px.1 as i32) / 4) >> zoom_shift.min(2);
    let x0 = center.0 - (w + h) / 2;
    let y0 = center.1 + (h - w) / 2;
    [
        (x0, y0),
        (x0 + w, y0 + w),
        (x0 + w + h, y0 + w - h),
        (x0 + h, y0 - h),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city::{CITY_TILES, TileBits};

    #[test]
    fn win95_and_mac_city_map_state_match_binary_tab_and_button_semantics() {
        let mut win = CityMapWindowState::default();
        assert_eq!(win.tab, 0);
        assert_eq!(win.sub_mode(), 0);
        assert_eq!(win.mode_label(), "Structures");
        assert_eq!(win.overlay_code(), 0);

        // Win95 `0x489830`: selecting a new tab resets sub-mode to 0 and clears show_in_window.
        win.select_win95_sub_mode(1);
        win.show_in_window = true;
        assert_eq!(win.mode_label(), "Zones");
        win.select_win95_tab(8);
        assert_eq!(win.tab, 8);
        assert_eq!(win.sub_mode(), 0);
        assert_eq!(win.mode_label(), "Fire Power");
        assert_eq!(win.overlay_code(), 8);
        assert!(!win.show_in_window);

        // Out-of-range sub-mode click is ignored.
        win.select_win95_sub_mode(3);
        assert_eq!(win.mode_label(), "Colleges");
        win.select_win95_tab(2);
        win.select_win95_sub_mode(2);
        assert_eq!(win.sub_mode(), 0);
        assert_eq!(win.mode_label(), "Power");
        assert_eq!(win.overlay_code(), 9);

        // Mac `CODE 5 mapConte`: per-category sub-mode persists across tab switches; repeat click cycles.
        let mut mac = CityMapWindowState::default();
        assert!(mac.click_mac_button(0));
        assert_eq!(mac.mode_label(), "Zones");
        assert!(mac.click_mac_button(9));
        assert!(mac.show_in_window);
        assert!(mac.click_mac_button(1));
        assert_eq!(mac.mode_label(), "Roads");
        assert!(mac.show_in_window); // Mac switching category keeps ffffb14c intact.
        assert!(mac.click_mac_button(1));
        assert_eq!(mac.mode_label(), "Rail");
        assert!(mac.click_mac_button(1));
        assert_eq!(mac.mode_label(), "Traffic");
        assert_eq!(mac.overlay_code(), 1);
        // Switching back to tab 0 restores persisted sub-mode 1 ("Zones").
        assert!(mac.click_mac_button(0));
        assert_eq!(mac.mode_label(), "Zones");
    }

    #[test]
    fn city_map_overlay_codes_match_win95_and_mac_tables() {
        let expected = [
            (0, 0, 0),  // Structures
            (0, 1, 0),  // Zones
            (1, 0, 0),  // Roads
            (1, 1, 0),  // Rail
            (1, 2, 1),  // Traffic
            (2, 0, 9),  // Power
            (3, 0, 10), // Water Supply
            (4, 0, 2),  // Density
            (4, 1, 11), // Rate of Growth
            (5, 0, 4),  // Crime Rate
            (5, 1, 5),  // Police Power
            (5, 2, 0),  // Police Depts
            (6, 0, 6),  // Pollution
            (7, 0, 7),  // Land Value
            (8, 0, 8),  // Fire Power
            (8, 1, 0),  // Fire Depts
            (8, 2, 0),  // Schools
            (8, 3, 0),  // Colleges
        ];
        for (tab, sub, code) in expected {
            assert_eq!(city_map_overlay_code(tab, sub), code, "tab={tab} sub={sub}");
        }
    }

    #[test]
    fn city_map_palette_indices_match_all_18_modes_for_win95_and_mac() {
        let mut city = City::new_blank("/tmp/sc2000-map-modes.sc2", "MapModes").expect("blank");

        // Terrain altitude ramp: alt 5 -> Mac 0x74 - 5 = 0x6f; Win95 0x84 - ((5*3)/4 + 4) = 0x7d.
        city.set_altitude(10, 10, 5, 0);
        assert_eq!(city_map_tile_palette_index(&city, 10, 10, 0, 0, true), 0x6f);
        assert_eq!(
            city_map_tile_palette_index(&city, 10, 10, 0, 0, false),
            0x7d
        );

        // Water tile -> Mac 0x52, Win95 0x62.
        city.set_tile_bits(11, 10, TileBits::new(0x04));
        assert_eq!(city_map_tile_palette_index(&city, 11, 10, 0, 0, true), 0x52);
        assert_eq!(
            city_map_tile_palette_index(&city, 11, 10, 0, 0, false),
            0x62
        );

        // Trees (xbld 6..=12): green in normal modes, ochre in Rate of Growth (`0x488e34` / `0x52c8`).
        city.set_building(12, 10, 8);
        assert_eq!(city_map_tile_palette_index(&city, 12, 10, 0, 0, true), 0x33);
        assert_eq!(
            city_map_tile_palette_index(&city, 12, 10, 0, 0, false),
            0x43
        );
        assert_eq!(city_map_tile_palette_index(&city, 12, 10, 4, 1, true), 0x25);
        assert_eq!(
            city_map_tile_palette_index(&city, 12, 10, 4, 1, false),
            0x35
        );

        // Zones table (0, 1): R=1..2 green, C=3..4 blue, I=5..6 yellow, Military/Airport/Seaport=7..9 black.
        for (zone, mac_idx, win_idx) in [
            (1u8, 0x2bu8, 0x3bu8),
            (3, 0x4c, 0x5c),
            (5, 0x22, 0x32),
            (8, 0xff, 0x00),
        ] {
            city.set_zone(13, 10, zone);
            assert_eq!(
                city_map_tile_palette_index(&city, 13, 10, 0, 1, true),
                mac_idx
            );
            assert_eq!(
                city_map_tile_palette_index(&city, 13, 10, 0, 1, false),
                win_idx
            );
        }

        // Rail (1, 1): xbld 44..59 -> white.
        city.set_building(14, 10, 45);
        assert_eq!(city_map_tile_palette_index(&city, 14, 10, 1, 1, true), 0x00);
        assert_eq!(
            city_map_tile_palette_index(&city, 14, 10, 1, 1, false),
            0xff
        );

        // Power (2, 0): power line white, powered building yellow (bit 6), conductive unpowered red (bit 7).
        city.set_building(15, 10, 14);
        assert_eq!(city_map_tile_palette_index(&city, 15, 10, 2, 0, true), 0x00);
        city.set_building(16, 10, 120);
        city.set_tile_bits(16, 10, TileBits::new(0x40));
        assert_eq!(city_map_tile_palette_index(&city, 16, 10, 2, 0, true), 0x22);
        assert_eq!(
            city_map_tile_palette_index(&city, 16, 10, 2, 0, false),
            0x32
        );
        city.set_tile_bits(16, 10, TileBits::new(0x80));
        assert_eq!(city_map_tile_palette_index(&city, 16, 10, 2, 0, true), 0x0d);
        assert_eq!(
            city_map_tile_palette_index(&city, 16, 10, 2, 0, false),
            0x1d
        );

        // Water Supply (3, 0): pipe xund 0x10..0x24 white, watered bit 4 yellow, dry pipe/tile bit 5 red.
        city.set_underground(17, 10, 0x10);
        assert_eq!(city_map_tile_palette_index(&city, 17, 10, 3, 0, true), 0x00);
        city.set_underground(18, 10, 0);
        city.set_tile_bits(18, 10, TileBits::new(0x10));
        assert_eq!(city_map_tile_palette_index(&city, 18, 10, 3, 0, true), 0x22);
        city.set_tile_bits(18, 10, TileBits::new(0x20));
        assert_eq!(city_map_tile_palette_index(&city, 18, 10, 3, 0, true), 0x0d);

        // Rate of Growth (4, 1): <= 0x7c red, >= 0x83 green.
        city.sync_rate_of_growth_from_slice(&vec![0x7c; CITY_TILES]);
        assert_eq!(city_map_tile_palette_index(&city, 20, 20, 4, 1, true), 0x0d);
        city.sync_rate_of_growth_from_slice(&vec![0x83; CITY_TILES]);
        assert_eq!(city_map_tile_palette_index(&city, 20, 20, 4, 1, true), 0x33);

        // Heat ramp modes: Traffic (1,2), Density (4,0), Crime (5,0), Police Power (5,1),
        // Pollution (6,0), Land Value (7,0), Fire Power (8,0).
        // Level = value >> 4 (1..=15) -> Mac 0x8b + level, Win95 0x9b + level.
        city.set_traffic_density(24, 24, 0x50);
        assert_eq!(city_map_tile_palette_index(&city, 24, 24, 1, 2, true), 0x90);
        assert_eq!(
            city_map_tile_palette_index(&city, 24, 24, 1, 2, false),
            0xa0
        );
        city.sync_population_density_from_slice(&vec![0x30; CITY_TILES]);
        assert_eq!(city_map_tile_palette_index(&city, 24, 24, 4, 0, true), 0x8e);
        city.sync_crime_density_from_slice(&vec![0x70; CITY_TILES]);
        assert_eq!(city_map_tile_palette_index(&city, 24, 24, 5, 0, true), 0x92);
        city.sync_police_coverage_from_slice(&vec![0x20; CITY_TILES]);
        assert_eq!(city_map_tile_palette_index(&city, 24, 24, 5, 1, true), 0x8d);
        city.sync_pollution_density_from_slice(&vec![0xf0; CITY_TILES]);
        assert_eq!(city_map_tile_palette_index(&city, 24, 24, 6, 0, true), 0x9a);
        city.sync_land_value_from_slice(&vec![0x40; CITY_TILES]);
        assert_eq!(city_map_tile_palette_index(&city, 24, 24, 7, 0, true), 0x8f);
        city.sync_fire_coverage_from_slice(&vec![0x60; CITY_TILES]);
        assert_eq!(city_map_tile_palette_index(&city, 24, 24, 8, 0, true), 0x91);

        // Facility modes: Police (0xd2), Fire (0xd3), School (0xd6), College (0xd9).
        for (tab, sub, bld) in [(5, 2, 0xd2u8), (8, 1, 0xd3), (8, 2, 0xd6), (8, 3, 0xd9)] {
            city.set_building(30, 30, bld);
            assert_eq!(
                city_map_tile_palette_index(&city, 30, 30, tab, sub, true),
                0x00
            );
            assert_eq!(
                city_map_tile_palette_index(&city, 30, 30, tab, sub, false),
                0xff
            );
        }
    }

    #[test]
    fn city_map_viewport_diamond_matches_win95_487d90_and_mac_4966() {
        // 640x480 viewport at zoom 0 centered on (64, 64):
        // w = 640 / 8 = 80, h = 480 / 4 = 120, x0 = 64 - 100 = -36, y0 = 64 + 20 = 84.
        assert_eq!(
            city_map_viewport_diamond((64, 64), (640, 480), 0),
            [(-36, 84), (44, 164), (164, 44), (84, -36)]
        );
        // At zoom 2: w = 20, h = 30, x0 = 64 - 25 = 39, y0 = 64 + 5 = 69.
        assert_eq!(
            city_map_viewport_diamond((64, 64), (640, 480), 2),
            [(39, 69), (59, 89), (89, 59), (69, 39)]
        );
    }
}
