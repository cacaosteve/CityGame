//! Tool cursor mapping, extracted cursor resources, and system-cursor fallback.
//!
//! Resource IDs, hotspots, active-cursor selection, and SDL cursor ownership retain
//! their existing behavior; the runtime still owns and replaces the cursor set.

use crate::ui::EditTool;
use anyhow::{Context, Result};
use sdl3::mouse::{Cursor, SystemCursor};
use sdl3::pixels::PixelFormat;
use sdl3::surface::Surface;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum GameCursor {
    Arrow,
    Center,
    Query,
    Bulldoze,
    Power,
    Road,
    Rail,
    ZoneResidential,
    ZoneCommercial,
    ZoneIndustrial,
    Education,
    WaterUtility,
    Services,
    Rewards,
    Ports,
    Parks,
    Signs,
    Dispatch,
    RaiseTerrain,
    LowerTerrain,
    StretchTerrain,
    LevelTerrain,
    Water,
    Stream,
    Trees,
    Forest,
    Pan,
    Help,
}

/// Held modifiers sampled by the cursor/title path. Mac `FUN_0003adfc` polls
/// Option (CODE 2 export 78), Shift (export 77), and key code `0x0b` (B,
/// export 79). The Win95 title path maps `option` to Ctrl and uses Shift;
/// PE cursor selection itself ignores these keys.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct HeldCursorKeys {
    pub(super) option: bool,
    pub(super) shift: bool,
    pub(super) b: bool,
}

impl GameCursor {
    const ALL: [Self; 28] = [
        Self::Arrow,
        Self::Center,
        Self::Query,
        Self::Bulldoze,
        Self::Power,
        Self::Road,
        Self::Rail,
        Self::ZoneResidential,
        Self::ZoneCommercial,
        Self::ZoneIndustrial,
        Self::Education,
        Self::WaterUtility,
        Self::Services,
        Self::Rewards,
        Self::Ports,
        Self::Parks,
        Self::Signs,
        Self::Dispatch,
        Self::RaiseTerrain,
        Self::LowerTerrain,
        Self::StretchTerrain,
        Self::LevelTerrain,
        Self::Water,
        Self::Stream,
        Self::Trees,
        Self::Forest,
        Self::Pan,
        Self::Help,
    ];

    pub(super) fn for_tool(tool: EditTool) -> Self {
        match tool {
            EditTool::Query => Self::Query,
            EditTool::Center => Self::Center,
            EditTool::Bulldoze => Self::Bulldoze,
            EditTool::RaiseTerrain => Self::RaiseTerrain,
            EditTool::LowerTerrain => Self::LowerTerrain,
            EditTool::StretchTerrain => Self::StretchTerrain,
            EditTool::LevelTerrain => Self::LevelTerrain,
            EditTool::SpreadTerrain => Self::LevelTerrain,
            EditTool::Water => Self::Water,
            EditTool::Stream => Self::Stream,
            EditTool::Trees => Self::Trees,
            EditTool::Forest => Self::Forest,
            EditTool::Road
            | EditTool::Highway
            | EditTool::Tunnel
            | EditTool::Onramp
            | EditTool::BusDepot => Self::Road,
            EditTool::Rail
            | EditTool::Subway
            | EditTool::RailDepot
            | EditTool::SubStation
            | EditTool::SubToRail => Self::Rail,
            EditTool::Power => Self::Power,
            EditTool::ZoneResidential | EditTool::ZoneResidentialDense => Self::ZoneResidential,
            EditTool::ZoneCommercial | EditTool::ZoneCommercialDense => Self::ZoneCommercial,
            EditTool::ZoneIndustrial | EditTool::ZoneIndustrialDense => Self::ZoneIndustrial,
            EditTool::DeZone => Self::Bulldoze,
            EditTool::Pipes
            | EditTool::WaterPump
            | EditTool::WaterTower
            | EditTool::WaterTreatment
            | EditTool::Desalinization => Self::WaterUtility,
            EditTool::Sign => Self::Signs,
            EditTool::Seaport | EditTool::Airport => Self::Ports,
            EditTool::DispatchPolice
            | EditTool::DispatchFirefighters
            | EditTool::DispatchMilitary => Self::Dispatch,
            EditTool::MayorHouse
            | EditTool::CityHall
            | EditTool::Statue
            | EditTool::BraunLlamaDome
            | EditTool::Arcologies
            | EditTool::ArcologyPlymouth
            | EditTool::ArcologyForest
            | EditTool::ArcologyDarco
            | EditTool::ArcologyLaunch => Self::Rewards,
            EditTool::SmallPark
            | EditTool::BigPark
            | EditTool::Zoo
            | EditTool::Stadium
            | EditTool::Marina => Self::Parks,
            EditTool::Police | EditTool::FireStation | EditTool::Hospital | EditTool::Prison => {
                Self::Services
            }
            EditTool::School | EditTool::College | EditTool::Library | EditTool::Museum => {
                Self::Education
            }
            EditTool::PowerPlant
            | EditTool::PowerPlantCoal
            | EditTool::PowerPlantHydro
            | EditTool::PowerPlantOil
            | EditTool::PowerPlantGas
            | EditTool::PowerPlantNuclear
            | EditTool::PowerPlantWind
            | EditTool::PowerPlantSolar
            | EditTool::PowerPlantMicrowave
            | EditTool::PowerPlantFusion => Self::Power,
        }
    }

    /// City-mode cursors are per toolbar command, not per sub-tool: Win95
    /// `0x422276..0x422471` and Mac table A5 `-0x3170` give the Bulldozer's
    /// terrain and De-zone sub-tools cursor 2 and Landscape cursor 3, except
    /// that Win95 gives a nonzero Landscape sub-tool (Water) `0x10`
    /// (`0x4222a3`). The map editor (`0x47dea5..`, Mac A5 `-0x314c`) keeps
    /// one cursor per tool.
    pub(super) fn for_city_tool(tool: EditTool, win95: bool) -> Self {
        match tool {
            EditTool::RaiseTerrain
            | EditTool::LowerTerrain
            | EditTool::StretchTerrain
            | EditTool::LevelTerrain
            | EditTool::SpreadTerrain => Self::Bulldoze,
            EditTool::Water | EditTool::Stream if win95 => Self::Water,
            EditTool::Water | EditTool::Stream | EditTool::Forest => Self::Trees,
            _ => Self::for_tool(tool),
        }
    }

    pub(super) fn resource_id(self) -> u16 {
        match self {
            Self::Arrow => 1000,
            // Win95 cursor slot `0xb` (`0x422565`); slots >= 2 load `base + slot`
            // (`0x4255a0`).
            Self::Center => 1011,
            Self::Query => 1023,
            Self::Bulldoze => 1002,
            Self::Power => 1008,
            Self::Road => 1021,
            Self::Rail => 1022,
            Self::ZoneResidential => 1004,
            Self::ZoneCommercial => 1005,
            Self::ZoneIndustrial => 1006,
            Self::Education => 1007,
            Self::WaterUtility => 1019,
            Self::Services => 1020,
            Self::Rewards => 1024,
            Self::Ports => 1025,
            Self::Parks => 1026,
            Self::Signs => 1027,
            Self::Dispatch => 1028,
            Self::RaiseTerrain => 1012,
            Self::LowerTerrain => 1013,
            Self::StretchTerrain => 1014,
            Self::LevelTerrain => 1015,
            Self::Water => 1016,
            Self::Stream => 1017,
            Self::Trees => 1003,
            Self::Forest => 1018,
            Self::Pan => 1010,
            Self::Help => 1029,
        }
    }

    fn fallback_system(self) -> SystemCursor {
        match self {
            Self::Arrow | Self::Help => SystemCursor::Arrow,
            Self::Query => SystemCursor::Hand,
            Self::Pan => SystemCursor::SizeAll,
            _ => SystemCursor::Crosshair,
        }
    }
}

#[derive(Default)]
pub(super) struct GameCursors {
    cursors: Vec<(GameCursor, Cursor)>,
    active: Option<GameCursor>,
}

impl GameCursors {
    /// Cursors are optional decoration, never a prerequisite for playing.
    pub(super) fn for_assets(asset_root: &Path) -> Self {
        // Touch backends can reject both color and system cursor creation.
        // Let iPadOS/Android own any attached pointer's appearance.
        if cfg!(any(target_os = "ios", target_os = "android")) {
            return Self::default();
        }
        Self::load(asset_root).unwrap_or_else(|error| {
            log::warn!("could not load imported cursors: {error:#}; trying system cursors");
            Self::fallback()
        })
    }

    pub(super) fn load(asset_root: &Path) -> Result<Self> {
        let hotspots = load_cursor_hotspots(asset_root)?;
        let mut cursors = Vec::with_capacity(GameCursor::ALL.len());
        for kind in GameCursor::ALL {
            let resource_id = kind.resource_id();
            let hotspot = cursor_hotspot(&hotspots, resource_id);
            let cursor = load_resource_cursor(asset_root, resource_id, hotspot)
                .with_context(|| format!("load CURS_{resource_id:05}"))?;
            cursors.push((kind, cursor));
        }
        Ok(Self {
            cursors,
            active: None,
        })
    }

    fn fallback() -> Self {
        Self::fallback_with(|kind| Cursor::from_system(kind.fallback_system()))
    }

    fn fallback_with<E: std::fmt::Display>(
        mut create: impl FnMut(GameCursor) -> std::result::Result<Cursor, E>,
    ) -> Self {
        let mut cursors = Vec::with_capacity(GameCursor::ALL.len());
        for kind in GameCursor::ALL {
            match create(kind) {
                Ok(cursor) => cursors.push((kind, cursor)),
                Err(error) => log::debug!("system cursor {kind:?} unavailable: {error}"),
            }
        }
        if cursors.is_empty() {
            log::info!("native mouse cursors unavailable; continuing without custom cursors");
        }
        Self {
            cursors,
            active: None,
        }
    }

    pub(super) fn set(&mut self, kind: GameCursor) {
        if self.active == Some(kind) {
            return;
        }
        if let Some((_, cursor)) = self
            .cursors
            .iter()
            .find(|(cursor_kind, _)| *cursor_kind == kind)
            .or_else(|| {
                self.cursors
                    .iter()
                    .find(|(cursor_kind, _)| *cursor_kind == GameCursor::Arrow)
            })
        {
            cursor.set();
        }
        self.active = Some(kind);
    }
}

fn load_resource_cursor(
    asset_root: &Path,
    resource_id: u16,
    hotspot: (i32, i32),
) -> Result<Cursor> {
    let path = asset_root
        .join("cursors")
        .join(format!("CURS_{resource_id:05}.png"));
    let image = image::open(&path)
        .with_context(|| format!("open cursor image {}", path.display()))?
        .into_rgba8();
    let (width, height) = image.dimensions();
    let mut pixels = image.into_raw();
    let surface = Surface::from_data(
        pixels.as_mut_slice(),
        width,
        height,
        width.saturating_mul(4),
        PixelFormat::RGBA32,
    )
    .map_err(|err| anyhow::anyhow!("create cursor surface {}: {err}", path.display()))?;
    Cursor::from_surface(&surface, hotspot.0, hotspot.1)
        .map_err(|err| anyhow::anyhow!("create cursor from {}: {err}", path.display()))
}

fn load_cursor_hotspots(asset_root: &Path) -> Result<Vec<(u16, i32, i32)>> {
    let path = asset_root.join("cursors").join("cursor_hotspots.csv");
    let text = fs::read_to_string(&path)
        .with_context(|| format!("read cursor hotspots {}", path.display()))?;
    let mut hotspots = Vec::new();
    for line in text.lines().skip(1) {
        let mut parts = line.split(',');
        let Some(file) = parts.next() else {
            continue;
        };
        let Some(resource_id) = cursor_resource_id_from_filename(file) else {
            continue;
        };
        let hot_x = parts.next().and_then(|part| part.parse().ok()).unwrap_or(0);
        let hot_y = parts.next().and_then(|part| part.parse().ok()).unwrap_or(0);
        hotspots.push((resource_id, hot_x, hot_y));
    }
    Ok(hotspots)
}

fn cursor_resource_id_from_filename(file: &str) -> Option<u16> {
    file.strip_prefix("CURS_")?
        .strip_suffix(".png")?
        .parse()
        .ok()
}

fn cursor_hotspot(hotspots: &[(u16, i32, i32)], resource_id: u16) -> (i32, i32) {
    hotspots
        .iter()
        .find_map(|&(id, x, y)| (id == resource_id).then_some((x, y)))
        .unwrap_or((0, 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_system_cursors_do_not_abort_game_startup() {
        let mut requested = Vec::new();
        let mut cursors = GameCursors::fallback_with(|kind| {
            requested.push(kind);
            Err::<Cursor, _>("CreateSystemCursor is not currently supported")
        });
        assert_eq!(requested, GameCursor::ALL);
        assert!(cursors.cursors.is_empty());
        for tool in [EditTool::Power, EditTool::Road, EditTool::Query] {
            let kind = GameCursor::for_tool(tool);
            cursors.set(kind);
            assert_eq!(cursors.active, Some(kind));
        }
    }

    #[test]
    fn center_tool_uses_the_win95_cursor_slot_0xb_resource() {
        assert_eq!(GameCursor::for_tool(EditTool::Center), GameCursor::Center);
        assert_eq!(GameCursor::Center.resource_id(), 1000 + 0xb);
    }
}
