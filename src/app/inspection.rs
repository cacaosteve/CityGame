//! Tile inspection, query titles, status text, and microsim formatting.
//!
//! Inspection retains its existing mayor-stat refresh, service probes, and dialog
//! routing. Transit simulation and shared passenger counters stay in the parent.

use super::power_water::{power_network_tile, water_consuming_tile};
use super::{
    BUS_DEPOT_BUILDING_ID, CityInfoDialog, PlacementSound, RAIL_STATION_BUILDING_ID, RciKind,
    SUBWAY_STATION_BUILDING_ID, TransitPassengerStats, ViewerState, base_building_pipe_present,
    building_internal_pipe_present, complete_building_count_for_city, format_number,
    is_abandoned_building, is_bridge_tile, is_highway_tile, is_power_tile, is_rail_tile,
    is_road_tile, is_tunnel_tile, raw_tax_rate_for_city, rci_building_kind,
    structural_internal_pipe_eligible, underground_building_pipe_overlay_tile,
    underground_render_tile, water_pipe_network_tile, xbld_tile_size,
};
use crate::city::{
    CITY_HEIGHT, CITY_WIDTH, City, MAX_SIM_TEXT_ENTRIES, MIN_SIM_TEXT_ENTRIES, MicrosimRecord,
    QUERY_SPECIFIC_MAYOR_STATS_OVERLAY,
};
use crate::engine_fidelity::EngineFidelity;
use glam::Vec2;

pub(super) fn query_tile_status_line(
    city: &City,
    x: usize,
    y: usize,
    prefer_underground: bool,
) -> String {
    query_tile_status_line_with_passengers(
        city,
        x,
        y,
        prefer_underground,
        TransitPassengerStats::default(),
        EngineFidelity::Win95,
    )
}

pub(super) fn query_tile_status_line_with_passengers(
    city: &City,
    x: usize,
    y: usize,
    _prefer_underground: bool,
    passengers: TransitPassengerStats,
    fidelity: EngineFidelity,
) -> String {
    let label = query_tile_label(city, x, y, fidelity);
    let mut line = format!(
        "{label} ({x},{y}){}{}",
        query_tile_water_status(city, x, y),
        query_tile_power_status(city, x, y)
    );
    if let Some(extra) = microsim_query_extra(city, x, y, fidelity) {
        line.push_str("  ");
        line.push_str(&extra);
    } else if let Some(extra) = transit_query_extra(city, city.building_at(x, y), passengers) {
        line.push_str("  ");
        line.push_str(&extra);
    }
    line
}

fn query_tile_water_status(city: &City, x: usize, y: usize) -> &'static str {
    let bits = city.tile_bits_at(x, y).unwrap_or_default();
    if bits.watered() {
        " water=on"
    } else if bits.piped() || water_pipe_network_tile(city, x, y) || water_consuming_tile(city, x, y)
    {
        " water=off"
    } else {
        ""
    }
}

fn query_tile_power_status(city: &City, x: usize, y: usize) -> &'static str {
    let bits = city.tile_bits_at(x, y).unwrap_or_default();
    if bits.powered() {
        " pwr=on"
    } else if bits.powerable() || power_network_tile(city, x, y) {
        " pwr=off"
    } else {
        ""
    }
}

/// ClubOpolis QueryGeneral bands (sc2kfix `GetLowHighScale`).
pub(super) fn query_metric_band(value: u8) -> &'static str {
    match value {
        0 => "None",
        1..=59 => "Low",
        60..=119 => "Medium",
        120..=179 => "High",
        _ => "Very High",
    }
}

pub(super) fn transit_query_extra(
    city: &City,
    building: u8,
    passengers: TransitPassengerStats,
) -> Option<String> {
    let (passengers_per_day, station_label, station_building) = match building {
        BUS_DEPOT_BUILDING_ID => (passengers.bus, "Bus Stations", BUS_DEPOT_BUILDING_ID),
        RAIL_STATION_BUILDING_ID => (passengers.rail, "Rail Stations", RAIL_STATION_BUILDING_ID),
        SUBWAY_STATION_BUILDING_ID => (
            passengers.subway,
            "Subway Stations",
            SUBWAY_STATION_BUILDING_ID,
        ),
        _ => return None,
    };
    let stations = transit_station_count(city, station_building);
    Some(format!(
        "Passengers/day: {}  {station_label}: {}",
        format_number(passengers_per_day),
        format_number(stations)
    ))
}

fn transit_station_count(city: &City, building: u8) -> u32 {
    let size = usize::from(xbld_tile_size(building).max(1));
    let complete = complete_building_count_for_city(city, building, size);
    if complete > 0 {
        return complete;
    }
    let mut tiles = 0_u32;
    for y in 0..CITY_HEIGHT {
        for x in 0..CITY_WIDTH {
            if city.building_at(x, y) == building {
                tiles = tiles.saturating_add(1);
            }
        }
    }
    tiles
}

/// ClubOpolis/manual-style microsim query fields for the status line.
pub(super) fn microsim_query_extra(
    city: &City,
    x: usize,
    y: usize,
    fidelity: EngineFidelity,
) -> Option<String> {
    let text = city.text_overlay_at(x, y)?;
    if !(MIN_SIM_TEXT_ENTRIES..=MAX_SIM_TEXT_ENTRIES).contains(&text) {
        return None;
    }
    let index = usize::from(text.saturating_sub(MIN_SIM_TEXT_ENTRIES));
    let record = city.microsim_at(index)?;
    if record.tile_id == 0 {
        return None;
    }
    let lines = microsim_query_lines(city, record, fidelity);
    (!lines.is_empty()).then(|| lines.join("  "))
}

/// Building class for the special query: PE byte table `0x4e7c9a`, identical
/// to Mac A5−`0x5996` (classes 0..25; Mac `0x102de` rejects ids below `0xc6`).
fn microsim_query_class(tile_id: u8) -> usize {
    match tile_id {
        198 | 199 => 21,
        200 => 20,
        201..=207 => 1,
        208 => 2,
        209 => 3,
        210 => 4,
        211 => 5,
        212 => 23,
        213 => 22,
        214 => 6,
        215 => 7,
        216 => 8,
        217 => 9,
        218 => 10,
        219 => 11,
        233 => 19,
        236 => 17,
        237 => 18,
        243 => 12,
        244 => 13,
        245 => 24,
        248 => 25,
        250 => 14,
        251..=254 => 15,
        255 => 16,
        _ => 0,
    }
}

/// Five lines per class: PE int table `0x4e7da0` (string id = entry + `0x384`,
/// −1 = none; US English, so the `aus`/`fre`/`ger` patches at `0x45022d..` do
/// not apply). Mac A5−`0x5896` holds the same text with column padding, except
/// class 12's `Approval Rating : %#2` (overridden in `microsim_query_lines`).
const MICROSIM_QUERY_TEMPLATES: [[&str; 5]; 26] = [
    ["", "", "", "", ""],
    [
        "Max. Output : #1 MWatts",
        "Running at #2% of Capacity",
        "Age(Max) : #0 yrs (50)",
        "",
        "",
    ],
    ["Employees : #1", "Built in : #2", "", "", ""],
    [
        "Beds : 1000",
        "Patients : #1",
        "Doctors : #2",
        "Grade : #G",
        "Annual Cost : $#3",
    ],
    [
        "Officers : #1",
        "Crimes Reported : #2",
        "Arrests : #3",
        "",
        "Annual Cost : $#0",
    ],
    [
        "Firefighters : #1",
        "Fire Engines : #2",
        "Response Time : #3 minutes",
        "",
        "Annual Cost : $#0",
    ],
    [
        "Capacity : 1500",
        "Students : #1",
        "Teachers : #2",
        "Grade : #G",
        "Annual Cost : $#3",
    ],
    [
        "Capacity : 25000",
        "Attendance : #1",
        "Local Team : #S",
        "#T",
        "Wins-Losses : #W",
    ],
    [
        "Capacity : 10000",
        "Inmates : #1",
        "Guards : #2",
        "Escapes : #0",
        "% of Capacity : #3",
    ],
    [
        "Capacity : 5000",
        "Attendance : #1",
        "Teachers : #2",
        "Grade : #G",
        "Annual Cost : $#3",
    ],
    [
        "Peruvian LLamas : #1",
        "Andean LLamas : #2",
        "Alpacas : #3",
        "Other Dromedaries : #0",
        "",
    ],
    [
        "Height : 65 feet",
        "Material : Bronze",
        "Built in : #1",
        "Pigeons perched : #2",
        "",
    ],
    [
        "Approval Rating : #2%",
        "Built in : #1",
        "Employees : #3",
        "Doorstops : #0",
        "",
    ],
    [
        "Capacity : 5,000 cubic feet/minute",
        "",
        "Untreated filth : #1,000 cubic feet",
        "Treated filth : #2,000 cubic feet",
        "",
    ],
    [
        "Running at #0% of Capacity",
        "salt/tons removed : #1",
        "Employees : #2",
        "",
        "",
    ],
    [
        "Design Capacity : #1000",
        "Residents : #2",
        "Built in : #3",
        "",
        "Conditions : #G",
    ],
    [
        "Weddings : #0",
        "Visitors : #1",
        "Llama Sightings : #2",
        "Complaints : #3",
        "Bungee Jumps : #0",
    ],
    [
        "Bus Stations : #1",
        "Buses : #2",
        "Passengers/day : #3",
        "(statistics are for",
        "citywide bus system)",
    ],
    [
        "Rail Stations : #1",
        "Passengers/day : #3",
        "",
        "(statistics are for",
        "citywide rail system)",
    ],
    [
        "Subway Stations : #1",
        "Passengers/day : #3",
        "",
        "(statistics are for",
        "citywide subway system)",
    ],
    [
        "Wind generators : #1",
        "Max. system Output : #2 MWatts",
        "",
        "(statistics are for citywide",
        "wind power system)",
    ],
    [
        "Hydro generators : #1",
        "Max. system Output : #2 MWatts",
        "",
        "(statistics are for citywide",
        "hydroelectric system)",
    ],
    [
        "Attendance : #1 (last year)",
        "Acres : #2 (citywide)",
        "Employees : #3",
        "(statistics are for",
        "citywide park system)",
    ],
    [
        "Attendance : #1 (last year)",
        "Exhibits : #2",
        "",
        "(statistics are total",
        "for all city museums)",
    ],
    [
        "Attendance : #1",
        "Books : #2",
        "Grade : #G",
        "(statistics are total",
        "for all city libraries)",
    ],
    [
        "Boats : #1",
        "",
        "",
        "(statistics are total",
        "for all city marinas)",
    ],
];

/// `#G` strings: PE `0x44d37e` locals / Mac A5−`0x564c`, indexed by XMIC `+1`.
const MICROSIM_QUERY_GRADES: [&str; 13] = [
    "F", "D-", "D", "D+", "C-", "C", "C+", "B-", "B", "B+", "A-", "A", "A+",
];

/// `#S` strings: PE string `0x312 + word(+4)` / Mac A5−`0x2a66` table.
const MICROSIM_QUERY_TEAMS: [&str; 5] = ["Football", "Baseball", "Soccer", "Cricket", "Rugby"];

/// Expands the special query's five stat lines (PE `0x44d360`, Mac CODE 3
/// `FUN_00010a6a`). `#0` is XMIC byte `+1`; `#1..#3` the words at `+2/+4/+6`,
/// printed with `%ld` / `NumToString` (no separators). `#G` grade, `#S` sport,
/// `#T` the XLAB name at word `+6`, `#W` `n-(40-n)` (blank when `n == 0`).
/// Unknown codes draw nothing. Empty lines are dropped.
pub(super) fn microsim_query_lines(
    city: &City,
    record: MicrosimRecord,
    fidelity: EngineFidelity,
) -> Vec<String> {
    let class = microsim_query_class(record.tile_id);
    let mut lines = Vec::new();
    for (index, template) in MICROSIM_QUERY_TEMPLATES[class].iter().enumerate() {
        let template = if class == 12 && index == 0 && !fidelity.uses_win95() {
            "Approval Rating : %#2"
        } else {
            template
        };
        let mut line = String::new();
        let mut chars = template.chars();
        while let Some(ch) = chars.next() {
            if ch != '#' {
                line.push(ch);
                continue;
            }
            match chars.next() {
                Some('0') => line.push_str(&record.stat0.to_string()),
                Some('1') => line.push_str(&record.stat1.to_string()),
                Some('2') => line.push_str(&record.stat2.to_string()),
                Some('3') => line.push_str(&record.stat3.to_string()),
                Some('G') => line.push_str(
                    MICROSIM_QUERY_GRADES
                        .get(usize::from(record.stat0))
                        .unwrap_or(&""),
                ),
                Some('S') => line.push_str(
                    MICROSIM_QUERY_TEAMS
                        .get(usize::from(record.stat2))
                        .unwrap_or(&""),
                ),
                Some('T') => line.push_str(
                    u8::try_from(record.stat3)
                        .ok()
                        .and_then(|id| city.label_at(id))
                        .unwrap_or("")
                        .trim(),
                ),
                Some('W') if record.stat0 != 0 => {
                    let wins = i32::from(record.stat0);
                    // PE `0x402888` masks to 16 bits; Mac export 145 is signed.
                    let losses = if fidelity.uses_win95() {
                        i32::from((40 - wins) as u16)
                    } else {
                        40 - wins
                    };
                    line.push_str(&format!("{wins}-{losses}"));
                }
                _ => {}
            }
        }
        let line = line.trim();
        if !line.is_empty() {
            lines.push(line.to_owned());
        }
    }
    lines
}

/// Win95 `QuerySpecificItem` (`0x44d209`): `XMIC[XTXT-51].tile_id` must be
/// non-zero, then the title is the C-string at `XLAB[XTXT]` (`0x4ca198+25*XTXT`).
/// Overlay `0x6f` refreshes mayor stats in `begin_tile_inspect`, not here.
pub(super) fn microsim_query_title(city: &City, x: usize, y: usize) -> Option<String> {
    let text = city.text_overlay_at(x, y)?;
    if !(MIN_SIM_TEXT_ENTRIES..=MAX_SIM_TEXT_ENTRIES).contains(&text) {
        return None;
    }
    let index = usize::from(text.saturating_sub(MIN_SIM_TEXT_ENTRIES));
    let record = city.microsim_at(index)?;
    if record.tile_id == 0 {
        return None;
    }
    let name = city.label_at(text)?.trim();
    if name.is_empty() {
        return None;
    }
    Some(name.to_owned())
}

/// Mac export 158 and Win95 `QuerySpecificItem` open the special-item path
/// when the clicked XTXT maps to a live XMIC record.
pub(super) fn microsim_query_record(city: &City, x: usize, y: usize) -> Option<MicrosimRecord> {
    let text = city.text_overlay_at(x, y)?;
    if !(MIN_SIM_TEXT_ENTRIES..=MAX_SIM_TEXT_ENTRIES).contains(&text) {
        return None;
    }
    city.microsim_at(usize::from(text - MIN_SIM_TEXT_ENTRIES))
        .filter(|record| record.tile_id != 0)
}

/// Sounds requested by the special Query dialog's paint handler (`0x427720`):
/// byte table `0x42799c` / jump table `0x427954` keyed by `tile_id - 0xc6`.
/// Arcologies follow `0x20e` with the XMIC `+1` mood check (`0x4278d7..0x42791e`).
pub(super) fn pe_query_specific_item_sounds(record: MicrosimRecord) -> Vec<PlacementSound> {
    use PlacementSound::*;
    match record.tile_id {
        0xc6..=0xcf => vec![PowerLine],
        0xd0 | 0xd5 | 0xd7 | 0xdb | 0xf3 | 0xff => vec![Cheers],
        0xd1 | 0xd2 => vec![Police],
        0xd3 => vec![FireTruck],
        0xd6 | 0xd9 => vec![School],
        0xd8 => vec![Prison],
        0xda => vec![Monster],
        0xec => vec![Horns],
        0xed => vec![Train],
        0xf8 => vec![Flood],
        0xfb..=0xfe => {
            let mut sounds = vec![ArcologyQuery];
            if record.stat0 > 9 {
                sounds.push(Cheers);
            }
            if record.stat0 < 4 {
                sounds.push(Riot);
            }
            sounds
        }
        _ => Vec::new(),
    }
}

pub(super) fn query_tile_label(
    city: &City,
    x: usize,
    y: usize,
    fidelity: EngineFidelity,
) -> String {
    // Win95 `QuerySpecificItem` (`0x44d24e`): title is XLAB[XTXT] when the
    // overlay maps to a live XMIC row (tile_id != 0). Empty labels fall through
    // to the QueryGeneral name.
    if let Some(label) = microsim_query_title(city, x, y) {
        return label;
    }
    query_general_title(city, x, y, fidelity).to_owned()
}

/// Win95 strings `0x252..=0x2f2` (QueryGeneral index `i` → string `0x251 + i`).
const QUERY_GENERAL_TITLES: [&str; 161] = [
    "Rubble",
    "Radioactive Waste",
    "Trees",
    "Park",
    "Power Lines",
    "Road",
    "Railway",
    "Tunnel Entrance",
    "Road",
    "Railway",
    "Highway",
    "Suspension Bridge",
    "Bridge",
    "Power Lines",
    "Highway Entrance",
    "Highway",
    "Highway Bridge",
    "Subway to Rail",
    "Lower-class homes",
    "Middle-class homes",
    "Luxury Homes",
    "Gas Station",
    "Bed & Breakfast Inn",
    "Convience Store",
    "Gas Station",
    "Small office building",
    "Office building",
    "Warehouse",
    "Cassidy's Toy Store",
    "Warehouse",
    "Chemical Storage",
    "Warehouse",
    "Industrial substation",
    "Construction",
    "Construction",
    "Abandoned building",
    "Abandoned building",
    "Cheap apartments",
    "Apartments",
    "Apartments",
    "Nice Apartments",
    "Nice Apartments",
    "Condominium",
    "Condominium",
    "Condominium",
    "Shopping center",
    "Grocery story",
    "Office building",
    "Resort hotel",
    "Office building",
    "Office / Retail",
    "Office building",
    "Office building",
    "Office building",
    "Office building",
    "Warehouse",
    "Chemical processing",
    "Factory",
    "Factory",
    "Factory",
    "Factory",
    "Factory",
    "Factory",
    "Construction",
    "Construction",
    "Construction",
    "Construction",
    "Abandoned building",
    "Abandoned building",
    "Abandoned building",
    "Abandoned building",
    "Large apartment building",
    "Large apartment building",
    "Condominium",
    "Condominium",
    "Office park",
    "Office tower",
    "Mini-mall",
    "Theatre Square",
    "Drive-in theater",
    "Office tower",
    "Office tower",
    "Parking lot",
    "Historic office building",
    "Corporate headquarters",
    "Chemical processing",
    "Large factory",
    "Industrial thingamajig",
    "Factory",
    "Large warehouse",
    "Warehouse",
    "Construction",
    "Construction",
    "Abandoned building",
    "Abandoned building",
    "Hydroelectric power",
    "Hydroelectric power",
    "Wind power",
    "Natural gas power plant",
    "Oil power plant",
    "Nuclear power plant",
    "Solar power plant",
    "Microwave power plant",
    "Fusion power plant",
    "Coal power plant",
    "City Hall",
    "Hospital",
    "Police station",
    "Fire station",
    "Museum",
    "Park",
    "School",
    "Stadium",
    "Prison",
    "College",
    "Zoo",
    "Statue",
    "Water pump",
    "Runway",
    "Runway",
    "Pier",
    "Crane",
    "Control tower",
    "Control tower",
    "Warehouse",
    "Building",
    "Buiding",
    "Tarmac",
    "F-15b",
    "Hanger",
    "Subway Station",
    "Radar",
    "Water tower",
    "Bus station",
    "Rail station",
    "Parking lot",
    "Parking lot",
    "Loading bay",
    "Top Secret",
    "Cargo yard",
    "man",
    "Water treatment plant",
    "Library",
    "Hangar",
    "Church",
    "Marina",
    "Missile silo",
    "Desalinization plant",
    "Plymoth Archology",
    "Forest Arcology",
    "Darco Arcology",
    "Lanch Archology",
    "Braun Llama-dome",
    "Subway entrance",
    "Subway entrance",
    "Subway entrance",
    "Subway entrance",
    "Clear terrain",
    "Fresh water",
    "Salt water",
    "First Light (Capt. J. Scirica)",
];

/// QueryGeneral debug tail (Win95 `0x428f98..0x429087`, Mac export 156
/// `0x14c3c..0x14cae`): `X=` x `  Y=` y, `flip` when XBIT bit 1 is set, then
/// `  Txt=` and the raw XTXT byte.
pub(super) fn query_debug_coordinate_line(city: &City, x: usize, y: usize) -> String {
    let flip = city
        .tile_bits_at(x, y)
        .is_some_and(|bits| bits.raw_bits() & 2 != 0);
    format!(
        "X={x}  Y={y}{}  Txt={}",
        if flip { "flip" } else { "" },
        city.text_overlay_at(x, y).unwrap_or(0)
    )
}

/// QueryGeneral title index (Win95 `0x428062..0x428172`, Mac export 156
/// `0x14562..0x14642`). Both bucket XBLD < `0x7c` through the same 22-byte
/// table (PE `0x4e6fa0`, Mac A5-`0x530e`) and map higher IDs to `XBLD - 0x66`.
pub(super) fn query_general_title_index(city: &City, x: usize, y: usize) -> usize {
    const BUCKETS: [u8; 22] = [
        1, 5, 6, 13, 14, 29, 44, 63, 67, 71, 73, 81, 86, 92, 93, 97, 106, 108, 112, 116, 120, 124,
    ];
    let building = city.building_at(x, y);
    let index = if building < 0x7c {
        BUCKETS
            .iter()
            .position(|&bound| bound > building)
            .unwrap_or(BUCKETS.len())
    } else {
        usize::from(building - 0x66)
    };
    if index != 0 {
        return index;
    }
    let Some(bits) = city.tile_bits_at(x, y).filter(|bits| bits.water_tile()) else {
        return 0x9e;
    };
    let water = if bits.salt_water() { 0xa0 } else { 0x9f };
    let ship = city
        .text_overlay_at(x, y)
        .filter(|marker| (0xc9..0xf1).contains(marker))
        .and_then(|marker| {
            city.traffic_overlays()?
                .get(usize::from(marker - 0xc9))
                .map(|record| record.kind == crate::win95_overlay::XTHG_SAILBOAT)
        })
        .unwrap_or(false);
    if ship { 0xa1 } else { water }
}

/// QueryGeneral title: Win95 `pTileNames[pic]` override (null without a
/// loaded tile-name set) else string `0x251 + index`; Mac STR# 2000 entry `index`.
pub(super) fn query_general_title(
    city: &City,
    x: usize,
    y: usize,
    fidelity: EngineFidelity,
) -> &'static str {
    let index = query_general_title_index(city, x, y);
    if !fidelity.uses_win95() {
        // Mac STR# 2000 entries that differ from the PE strings.
        let mac = match index {
            2 => "Radioactive waste",
            8 => "Tunnel entrance",
            12 => "Suspension bridge",
            15 => "Highway entrance",
            17 => "Highway bridge",
            21 => "Luxury homes",
            22 | 25 => "Gas station",
            24 => "Convenience store",
            31 => "Chemical storage",
            41 | 42 => "Nice apartments",
            47 => "Grocery store",
            103 => "Microwave power receiver",
            127 => "Building",
            131 => "Subway station",
            139 => "Top secret",
            147 => "Missle silo",
            149 => "Plymouth Arcology",
            152 => "Launch Arcology",
            0xa1 => "First Light (capt.J.Scirica)",
            _ => "",
        };
        if !mac.is_empty() {
            return mac;
        }
    }
    QUERY_GENERAL_TITLES[index - 1]
}

pub(super) fn surface_building_query_label(building: u8) -> Option<&'static str> {
    if building == 0 {
        return None;
    }
    if let Some(kind) = rci_building_kind(building) {
        return Some(match kind {
            RciKind::Residential => "Residential Building",
            RciKind::Commercial => "Commercial Building",
            RciKind::Industrial => "Industrial Building",
        });
    }
    if is_abandoned_building(building) {
        return Some("Abandoned Building");
    }
    if is_power_tile(building) {
        return Some("Power Lines");
    }
    if is_bridge_tile(building) {
        return Some("Bridge");
    }
    if is_tunnel_tile(building) {
        return Some("Tunnel");
    }
    if is_road_tile(building) {
        return Some("Road");
    }
    if is_rail_tile(building) {
        return Some("Rail");
    }
    if is_highway_tile(building) {
        return Some("Highway");
    }

    Some(match building {
        6 => "Trees",
        13 => "Small Park",
        198 => "Hydro Electric",
        200 => "Wind Power",
        201 => "Gas Power",
        202 => "Oil Power",
        203 => "Nuclear Power",
        204 => "Solar Power",
        205 => "Microwave Power",
        206 => "Fusion Power",
        207 => "Coal Power",
        208 => "City Hall",
        209 => "Hospital",
        210 => "Police",
        211 => "Fire Station",
        212 => "Museum",
        213 => "Big Park",
        214 => "School",
        215 => "Stadium",
        216 => "Prison",
        217 => "College",
        218 => "Zoo",
        219 => "Statue",
        220 => "Water Pump",
        221 => "Runway",
        222 => "Runway Intersection",
        223 => "Seaport Pier",
        224 => "Crane",
        225 => "Control Tower",
        226 => "Military Control Tower",
        227 => "Warehouse",
        228 | 229 => "Airport Building",
        230 => "Tarmac",
        231 => "F-15b",
        232 => "Military Hangar",
        233 => "Subway Station",
        234 => "Radar",
        235 => "Water Tower",
        236 => "Bus Depot",
        237 => "Rail Depot",
        238 => "Parking Lot",
        239 => "Military Parking Lot",
        240 => "Loading Bay",
        241 => "Top Secret",
        242 => "Cargo Yard",
        243 => "Mayor's House",
        244 => "Water Treatment",
        245 => "Library",
        246 => "Big Hangar",
        247 => "Church",
        248 => "Marina",
        249 => "Missile Silo",
        250 => "Desalinization",
        251 => "Plymouth Arco",
        252 => "Forest Arco",
        253 => "Darco",
        254 => "Launch Arco",
        255 => "Braun Llama Dome",
        _ => return None,
    })
}

impl ViewerState {
    pub(super) fn tile_inspect_status_line(&self, x: usize, y: usize) -> String {
        query_tile_status_line_with_passengers(
            &self.city,
            x,
            y,
            self.show_underground,
            self.transit_passenger_stats(),
            self.engine_fidelity,
        )
    }

    pub(super) fn inspect_tile_at(
        &mut self,
        screen: Vec2,
        window_size: (u32, u32),
        pixel_scale: f32,
    ) {
        let Some((x, y)) = self.tile_at_screen(screen, window_size, pixel_scale) else {
            self.query_line = "No tile".to_string();
            self.query_is_inspect = true;
            self.close_city_info_dialog();
            log::info!("inspect: no tile under cursor");
            return;
        };
        self.begin_tile_inspect(x, y);
    }

    pub(super) fn begin_tile_inspect(&mut self, x: usize, y: usize) {
        // Win95 `QuerySpecificItem` (`0x44d1fe`): overlay 0x6f re-runs the mayor
        // poll/countdown walker before the dialog is filled. First mayor is
        // typically overlay 61; 111 is XMIC index 60.
        let mut parade = false;
        if self.engine_fidelity.uses_win95()
            && self.city.text_overlay_at(x, y) == Some(QUERY_SPECIFIC_MAYOR_STATS_OVERLAY)
        {
            let tax_rate = raw_tax_rate_for_city(&self.city, 0);
            parade = self
                .city
                .recalculate_mayors_house_stats(tax_rate, &mut self.pe_process_crt);
        }
        // Mac CODE 3 export 158 (slot 16 for overlay 0x33..0xc8) plays the
        // same sound switch before its rename window.
        let specific = microsim_query_record(&self.city, x, y);
        if let Some(record) = specific {
            for sound in pe_query_specific_item_sounds(record) {
                self.queue_disaster_extra_sounds(sound, 1);
            }
        }
        let building = self.city.building_at(x, y);
        let water_status = query_tile_water_status(&self.city, x, y);
        let power_status = query_tile_power_status(&self.city, x, y);
        self.query_is_inspect = true;
        self.query_shows_debug_coordinates = self.query_debug_key_down && specific.is_none();
        self.query_line = self.tile_inspect_status_line(x, y);
        let dialog = if self.engine_fidelity == EngineFidelity::Mac68k && specific.is_some() {
            CityInfoDialog::MacMicrosimQuery { x, y }
        } else {
            CityInfoDialog::Query { x, y }
        };
        self.open_city_info_dialog(dialog);
        // Always keep Query open after inspect (toolbar dialogs toggle; Query refreshes).
        self.city_info_dialog = Some(dialog);
        if specific.is_some()
            && let Some(text_id) = self.city.text_overlay_at(x, y)
        {
            self.open_building_name_dialog(text_id);
        }
        if parade {
            self.open_parade_picture();
        }
        log::info!(
            "inspect tile ({x}, {y}) xter=0x{:02x} xbld=0x{:02x} xund=0x{:02x} altm land={} water={} struct={} xzon=0x{:02x} xbit=0x{:02x}{water_status}{power_status} building_pipe_present={} structural_pipe_eligible={} base_pipe_present={} water_network={} render={:?} overlay={:?} compass={} camera_rotation={}",
            self.city.terrain_at(x, y),
            building,
            self.city.underground_at(x, y),
            self.city.altitude_at(x, y),
            self.city.water_height_at(x, y),
            self.city.structure_elevation_at(x, y),
            self.city
                .zone_at(x, y)
                .map(|zone| zone.raw_bits())
                .unwrap_or(0),
            self.city
                .tile_bits_at(x, y)
                .map(|bits| bits.raw_bits())
                .unwrap_or(0),
            building_internal_pipe_present(&self.city, x, y),
            structural_internal_pipe_eligible(&self.city, x, y),
            base_building_pipe_present(&self.city, x, y),
            water_pipe_network_tile(&self.city, x, y),
            underground_render_tile(&self.city, x, y, self.city.rotation()),
            underground_building_pipe_overlay_tile(&self.city, x, y, self.city.rotation()),
            self.city.rotation(),
            self.camera_rotation
        );
    }
}
