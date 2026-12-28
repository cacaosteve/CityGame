//! City-session creation, opening, saving, editor transitions, and menu state.
//!
//! Process RNG continuity, terrain setup, cache and traffic initialization, and
//! menu-command side-effect order are preserved. Runtime resource ownership,
//! native simulation workers, and traffic drawing remain in their existing modules.

use super::budget::{
    BUDGET_SERVICE_MISC_STRIDE, BUDGET_TOTAL_COUNT, budget_row_misc_offset_for_city,
};
use super::graph_history::{XGRP_CHUNK_NAME, XGRP_SAMPLES_PER_SERIES, XGRP_VALUES};
use super::mac_loop_scheduler::scenario_action::{
    mac_scenario_action_active, mac_scenario_action_supported,
};
use super::newspaper_state::default_pe_newspaper_tables;
use super::{
    AppCommand, CITY_MODE_DISASTER, CITY_MODE_EDIT_MAP, CITY_MODE_GAMEPLAY,
    CITY_OPTION_DISABLED_VALUE, CITY_OPTION_ENABLED_VALUE, CityInfoDialog, DEFAULT_WEATHER_HEAT,
    DEFAULT_WEATHER_HUMID, DEFAULT_WEATHER_TREND, DEFAULT_WEATHER_WIND, DisasterKind,
    EDIT_MAP_COAST_MISC_OFFSET, EDIT_MAP_RIVER_MISC_OFFSET, GraphScale, MISC_CITY_MODE_OFFSET,
    MISC_DIFFICULTY_OFFSET, MISC_HEAT_OFFSET, MISC_HUMID_OFFSET, MISC_NATIONAL_POPULATION_OFFSET,
    MISC_NATIONAL_TAX_OFFSET, MISC_NATIONAL_TREND_OFFSET, MISC_NATIONAL_VALUE_OFFSET,
    MISC_SPEED_OFFSET, MISC_WEATHER_TREND_OFFSET, MISC_WIND_OFFSET, MUSIC_MISC_OFFSET,
    NewspaperEdition, PeGrowthAggregate, PlacementSound, RATE_OF_GROWTH_NEUTRAL,
    SOUND_EFFECTS_MISC_OFFSET, SpriteCache, ViewerState, WIN95_GRAPH_DEFAULT_VISIBLE,
    Win95FileDialog, auto_budget_enabled_for_engine, auto_goto_enabled_for_engine,
    city_display_name, ensure_budget_misc_defaults_before_extension,
    ensure_default_city_options_for_engine, ensure_industry_misc_defaults_before_extension,
    game_clock_from_city, init_pe_process_crt, init_pe_process_lfsr, initialize_hard_start_bond,
    initialize_new_city_budget_rows, loaded_city_info_dialog_for_city, mac_loop_scheduler,
    music_enabled_for_engine, newspaper_extra_enabled_for_city,
    newspaper_subscription_enabled_for_city, no_disasters_enabled_for_engine,
    ordinance_flags_for_city, pe_idle_scheduler, pe_misc_mirror_storage_active,
    pe_rebuild_w_city_developed_tiles_46ab56, push_command, scenario_start_clock_for_city,
    set_auto_budget_enabled_for_engine, set_auto_goto_enabled_for_engine,
    set_city_newspaper_extra_enabled, set_city_newspaper_subscription_enabled,
    set_music_enabled_for_engine, set_no_disasters_enabled_for_engine,
    set_sound_effects_enabled_for_engine, sound_effects_enabled_for_engine, terrain_generation,
    title_screen,
};
use crate::asset_profile::{AppearancePreference, AssetProfile};
use crate::city::{
    AppMode, BLANK_MAP_BASE_HEIGHT, CITY_HEIGHT, CITY_TILES, CITY_WIDTH, City, CityDate,
    CityFileKind, TileBits,
};
use crate::data_map::CityDataMapMode;
use crate::engine_fidelity::EngineFidelity;
use crate::mac_random::{MacGameLcgRng, MacToolboxRng};
use crate::menu_model::MenuCheckState;
use crate::menubar::MenubarUi;
use crate::traffic::{GameSpeed, TrafficSystem};
use crate::ui::EditTool;
use crate::win95_overlay_sim::Win95OverlaySim;
use crate::win95_random::{Win95CrtRand, Win95GameRand, Win95Lfsr};
use crate::{mac_menu, paths, ui};
use anyhow::{Context, Result};
use glam::Vec2;
use sdl3::dialog::{DialogFileFilter, show_open_file_dialog, show_save_file_dialog};
use std::fs;
use std::path::{Path, PathBuf};

pub(super) const EDIT_MAP_GENERATION_SEED_STEP: u32 = 0x9E37_79B9;
const MAC_NEIGHBOR_SETUP_DRAWS: usize = 20;
/// CODE 7 export 236 shuffles five newspaper fields in twelve rounds.
fn shuffle_mac_newspaper_tables(rng: &mut MacToolboxRng) {
    // Two initial swaps precede the five pairs of indices in each round.
    for _ in 0..2 + 12 * 5 * 2 {
        rng.random_u16();
    }
}

pub(super) fn initialize_mac_title_newspaper(rng: &mut MacToolboxRng, tick: u32) {
    *rng = MacToolboxRng::new(i32::from(tick as i16) as u32);
    shuffle_mac_newspaper_tables(rng);
}

/// CODE 4 FUN_2d426 copies the opened Pascal filename into the city-name
/// global and caps it at 20 Mac Roman bytes.
fn set_mac_loaded_city_name(city: &mut City) {
    if city.kind == CityFileKind::MacCity {
        let filename = city
            .path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("Untitled");
        city.name = crate::city::mac_roman::decode(&crate::city::mac_roman::encode(filename, 20));
    }
}

pub(super) fn normalize_new_city_name(value: &str, win95: bool) -> String {
    if win95 {
        // The Win95 UI uses ANSI bytes; CNAM stores at most 31 of them.
        let bytes = crate::city::win1252::encode(value, 31);
        return if bytes.is_empty() {
            "New City".into()
        } else {
            crate::city::win1252::decode(&bytes)
        };
    }
    let mut name = String::new();
    for ch in value.chars() {
        if name.chars().count() >= 31 {
            break;
        }
        if ch.is_ascii_alphanumeric() || matches!(ch, ' ' | '-' | '\'') {
            name.push(ch);
        }
    }
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        "New City".to_string()
    } else {
        name
    }
}

pub(super) fn new_city_path_for_name(current: &Path, name: &str) -> PathBuf {
    let parent = current.parent().unwrap_or_else(|| Path::new("."));
    let stem = name
        .chars()
        .map(|ch| {
            if matches!(ch, ' ' | '/' | '\\' | ':') {
                '-'
            } else {
                ch
            }
        })
        .collect::<String>();
    let mut path = parent.join(format!("{stem}.SC2"));
    let mut suffix = 2u32;
    while path.exists() && path != current {
        path = parent.join(format!("{stem}-{suffix}.SC2"));
        suffix += 1;
    }
    path
}

/// Give a fresh scenario a separate save path in the source layout.
fn scenario_save_path(path: &Path, extension: &str) -> Result<PathBuf> {
    let directory = crate::asset_profile::cities_directory();
    std::fs::create_dir_all(&directory)?;
    let name = if extension == "sc2" {
        path.file_stem()
    } else {
        path.file_name()
    }
    .context("scenario file has no name")?
    .to_string_lossy();
    let mut save_path = directory.join(format!("{name}.{extension}"));
    let mut suffix = 2;
    while save_path.exists() {
        save_path = directory.join(format!("{name}-{suffix}.{extension}"));
        suffix += 1;
    }
    Ok(save_path)
}

fn prepare_mac_win_scenario(city: &mut City) -> Result<()> {
    if let Some(start) = city.mac_start_from_win_scenario()
        && mac_scenario_action_supported(start.action)
    {
        city.path = scenario_save_path(&city.path, "sc2")?;
        city.initialize_mac_scenario(start);
    }
    Ok(())
}

/// Publish an explicit editor/gameplay transition using the selected engine's
/// state owner. Mac CODE 2 export 75 (A5+0x27a) writes run-state 0/1 for
/// these actions; its separate state-2 arm is not inferred from PE disasters.
fn persist_app_mode_transition(city: &mut City, mode: AppMode, fidelity: EngineFidelity) {
    if fidelity == EngineFidelity::Mac68k {
        let run_state = match mode {
            AppMode::EditNewMap => CITY_MODE_EDIT_MAP,
            AppMode::CityView if mac_scenario_action_active(city) => CITY_MODE_DISASTER,
            AppMode::CityView => CITY_MODE_GAMEPLAY,
        };
        city.set_mac_state_misc_u32_at(MISC_CITY_MODE_OFFSET, run_state);
    } else {
        persist_pe_city_mode_misc(city, mode, fidelity);
    }
}

pub(super) fn persist_pe_city_mode_misc(city: &mut City, mode: AppMode, fidelity: EngineFidelity) {
    if !fidelity.uses_win95() {
        return;
    }
    let city_mode = pe_city_mode_misc_value(mode, city.has_active_disaster()) as u16;
    city.pe_w_city_mode = city_mode;
    if !pe_misc_mirror_storage_active(city, fidelity) {
        // Mac CODE 4 owns MISC +0x04 as its `ffffe0c4` run-state gate.
        return;
    }
    city.set_misc_u32_at(MISC_CITY_MODE_OFFSET, u32::from(city_mode));
}

fn pe_saved_city_open_mode(city: &City) -> u16 {
    // The SCDH loader reads the low WORD of MISC +4. The scenario
    // controller supplies mode 1 explicitly when it calls 0x406a50.
    if city.pe_scenario_active() {
        return CITY_MODE_GAMEPLAY as u16;
    }
    city.misc_u32_at(MISC_CITY_MODE_OFFSET)
        .unwrap_or(CITY_MODE_GAMEPLAY) as u16
}

pub(super) fn pe_city_mode_misc_value(mode: AppMode, disaster_active: bool) -> u32 {
    match mode {
        AppMode::EditNewMap => CITY_MODE_EDIT_MAP,
        AppMode::CityView if disaster_active => CITY_MODE_DISASTER,
        AppMode::CityView => CITY_MODE_GAMEPLAY,
    }
}

pub(super) fn sc2k_speed_misc_value(speed: GameSpeed) -> u32 {
    match speed {
        GameSpeed::Paused => 1,
        GameSpeed::Turtle => 2,
        GameSpeed::Llama => 3,
        GameSpeed::Cheetah => 4,
        GameSpeed::AfricanSwallow => 5,
    }
}

pub(super) fn game_speed_from_sc2k_misc(value: u32) -> Option<GameSpeed> {
    match value {
        1 => Some(GameSpeed::Paused),
        2 => Some(GameSpeed::Turtle),
        3 => Some(GameSpeed::Llama),
        4 => Some(GameSpeed::Cheetah),
        5 => Some(GameSpeed::AfricanSwallow),
        _ => None,
    }
}

/// The Win95 city-mode reset (`FUN_0040e250`, `0x40e3ea`) selects command 17.
pub(super) fn default_city_view_tool(engine_fidelity: EngineFidelity) -> EditTool {
    if engine_fidelity.uses_win95() {
        EditTool::Center
    } else {
        EditTool::Query
    }
}

fn game_speed_for_city(city: &City, engine_fidelity: EngineFidelity) -> GameSpeed {
    city.misc_u32_at(MISC_SPEED_OFFSET)
        .map(|value| {
            if city.kind == CityFileKind::MacCity {
                u32::from(value as u16)
            } else {
                value
            }
        })
        .and_then(game_speed_from_sc2k_misc)
        .map(|speed| {
            if engine_fidelity == EngineFidelity::Mac68k && speed == GameSpeed::AfricanSwallow {
                GameSpeed::Cheetah
            } else {
                speed
            }
        })
        .unwrap_or(GameSpeed::Paused)
}

pub(super) fn traffic_system_for_city(
    city: &City,
    engine_fidelity: EngineFidelity,
) -> TrafficSystem {
    let mut traffic = TrafficSystem::new(city);
    traffic.set_speed(game_speed_for_city(city, engine_fidelity));
    traffic
}

pub(super) fn speed_misc_value_for_city(
    city: &City,
    engine_fidelity: EngineFidelity,
    speed: GameSpeed,
) -> Option<u32> {
    if pe_misc_mirror_storage_active(city, engine_fidelity) {
        return Some(sc2k_speed_misc_value(speed));
    }

    // Mac CODE 4 saves a WORD in the low half of this shared MISC slot. A
    // Win95 engine over a Mac file can persist the four native selectors too,
    // but its fifth selector has no Mac-file representation.
    let speed = if engine_fidelity == EngineFidelity::Mac68k && speed == GameSpeed::AfricanSwallow {
        GameSpeed::Cheetah
    } else {
        speed
    };
    if city.kind == CityFileKind::MacCity
        && city.misc_u32_at(MISC_SPEED_OFFSET).is_some()
        && speed != GameSpeed::AfricanSwallow
    {
        return Some(sc2k_speed_misc_value(speed));
    }

    // A Mac engine can also run over a Win95-layout save; that file stores the
    // selector as a full DWORD and follows the ordinary MISC writer.
    if engine_fidelity == EngineFidelity::Mac68k && city.misc_u32_at(MISC_SPEED_OFFSET).is_some() {
        return Some(sc2k_speed_misc_value(speed));
    }

    None
}

pub(super) fn persist_speed_misc_value_to_city(city: &mut City, value: u32) {
    if city.kind == CityFileKind::MacCity {
        city.set_mac_state_misc_low_word_at(MISC_SPEED_OFFSET, value as u16);
    } else {
        city.set_misc_u32_at(MISC_SPEED_OFFSET, value);
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct AppCommandStateEffect {
    pub(super) update_title: bool,
    pub(super) sync_renderer_to_window: bool,
    pub(super) sync_palette_stacking: bool,
    pub(super) log_traffic_stats: bool,
    pub(super) placement_sound: Option<PlacementSound>,
    pub(super) disaster_log: Option<(DisasterKind, bool)>,
    pub(super) auto_goto_tile: Option<(usize, usize)>,
}

/// SDL holds the real window handle; wgpu keeps an immutable borrow for the surface lifetime.
pub(super) fn set_window_title(video: &sdl3::VideoSubsystem, window_id: u32, title: &str) {
    unsafe {
        if let Ok(mut window) = video.window_from_id(window_id) {
            window.set_title(title).ok();
        }
    }
}

pub(super) fn save_city_dialog(
    window: &sdl3::video::Window,
    kind: CityFileKind,
    city_name: &str,
    win95: bool,
    track_win95: bool,
) -> bool {
    save_city_dialog_with_completion(window, kind, city_name, win95, false, track_win95)
}

pub(super) fn save_city_dialog_before_close(
    window: &sdl3::video::Window,
    kind: CityFileKind,
    city_name: &str,
) -> bool {
    save_city_dialog_with_completion(window, kind, city_name, true, true, false)
}

fn save_dialog_default_filename(kind: CityFileKind, city_name: &str, win95: bool) -> String {
    if win95 {
        // The PE seeds its Save As field from the city name plus ".sc2".
        // Replace path separators and Windows-invalid filename characters so
        // a loaded name cannot turn the suggested file into a different path.
        let name: String = city_name
            .chars()
            .map(|ch| {
                if ch.is_control()
                    || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
                {
                    '_'
                } else {
                    ch
                }
            })
            .collect();
        let name = name.trim_end_matches([' ', '.']);
        return format!("{}.sc2", if name.is_empty() { "Untitled" } else { name });
    }
    let extension = if kind == CityFileKind::MacCity {
        "city"
    } else {
        "sc2"
    };
    format!("Untitled.{extension}")
}

fn win95_save_dialog_path(mut path: PathBuf) -> PathBuf {
    // OPENFILENAME.lpstrDefExt is "sc2" in the PE. Native Windows may have
    // already supplied it, while another host picker can return no extension.
    if path.file_name().is_some() && path.extension().is_none() {
        path.as_mut_os_string().push(".sc2");
    }
    path
}

#[cfg(test)]
mod save_dialog_name_tests {
    use super::*;

    #[test]
    fn win95_save_as_uses_city_name_and_sc2_for_both_city_layouts() {
        for kind in [
            CityFileKind::WinSc2,
            CityFileKind::WinScenario,
            CityFileKind::MacCity,
        ] {
            assert_eq!(
                save_dialog_default_filename(kind, "Café City", true),
                "Café City.sc2"
            );
            assert_eq!(
                save_dialog_default_filename(kind, "bad/name:city", true),
                "bad_name_city.sc2"
            );
            assert_eq!(
                save_dialog_default_filename(kind, "...", true),
                "Untitled.sc2"
            );
        }
        assert_eq!(
            save_dialog_default_filename(CityFileKind::MacCity, "Café City", false),
            "Untitled.city"
        );
    }

    #[test]
    fn win95_save_picker_adds_default_extension_only_when_missing() {
        assert_eq!(
            win95_save_dialog_path("/tmp/cities/My City".into()),
            PathBuf::from("/tmp/cities/My City.sc2")
        );
        assert_eq!(
            win95_save_dialog_path("/tmp/a.b/My City".into()),
            PathBuf::from("/tmp/a.b/My City.sc2")
        );
        assert_eq!(
            win95_save_dialog_path("/tmp/cities/My City.SC2".into()),
            PathBuf::from("/tmp/cities/My City.SC2")
        );
        assert_eq!(
            win95_save_dialog_path("/tmp/cities/My City.other".into()),
            PathBuf::from("/tmp/cities/My City.other")
        );
    }

    #[test]
    fn win95_extensionless_save_as_writes_reopenable_sc2() {
        let root =
            std::env::temp_dir().join(format!("citygame-save-extension-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let city = City::new_blank(root.join("old.sc2"), "Old").unwrap();
        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Win95;
        let target = win95_save_dialog_path(root.join("New City"));
        state.save_city_as(&target, (640, 480), 1.0).unwrap();
        assert_eq!(target, root.join("New City.sc2"));
        assert_eq!(City::load(&target).unwrap().name, "New City");
        assert!(!root.join("New City").exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}

fn save_city_dialog_with_completion(
    window: &sdl3::video::Window,
    kind: CityFileKind,
    city_name: &str,
    win95: bool,
    close_after_save: bool,
    track_win95: bool,
) -> bool {
    let extension = if !win95 && kind == CityFileKind::MacCity {
        "city"
    } else {
        "sc2"
    };
    let filters = [DialogFileFilter {
        name: "CityGame City",
        pattern: extension,
    }];
    // Tablets: SDL routes this to the platform document picker; default into Cities/.
    let default_path =
        paths::default_open_dialog_dir().join(save_dialog_default_filename(kind, city_name, win95));
    if let Err(error) = show_save_file_dialog(
        &filters,
        Some(default_path),
        window,
        Box::new(move |result, _filter| match result {
            Ok(paths) => {
                let path = paths.into_iter().next().map(|path| {
                    if win95 {
                        win95_save_dialog_path(path)
                    } else {
                        path
                    }
                });
                if close_after_save {
                    push_command(AppCommand::CloseSaveDialogResult(path));
                } else if track_win95 {
                    push_command(AppCommand::Win95FileDialogResult(
                        Win95FileDialog::SaveAs,
                        path,
                    ));
                } else if let Some(path) = path {
                    push_command(AppCommand::SaveToPath(path));
                }
            }
            Err(error) => {
                log::error!("save dialog error: {error}");
                if close_after_save {
                    push_command(AppCommand::CloseSaveDialogResult(None));
                } else if track_win95 {
                    push_command(AppCommand::Win95FileDialogResult(
                        Win95FileDialog::SaveAs,
                        None,
                    ));
                }
            }
        }),
    ) {
        log::error!("failed to open save dialog: {error}");
        return false;
    }
    true
}

#[cfg(target_os = "ios")]
pub(super) fn open_city_dialog(window: &sdl3::video::Window, _track_win95: bool) -> bool {
    crate::ios_documents::open_city(window, false, false);
    false
}

#[cfg(not(target_os = "ios"))]
pub(super) fn open_city_dialog(window: &sdl3::video::Window, track_win95: bool) -> bool {
    let filters = [
        DialogFileFilter {
            name: "CityGame City (.sc2)",
            pattern: "sc2",
        },
        DialogFileFilter {
            name: "Scenario (.scn)",
            pattern: "scn",
        },
        DialogFileFilter {
            name: "All Files",
            pattern: "*",
        },
    ];

    // On Android/iOS SDL shows the system document picker; start dir is best-effort.
    let default_path = paths::default_open_dialog_dir();
    if let Err(error) = show_open_file_dialog(
        &filters,
        Some(default_path),
        false,
        window,
        Box::new(move |result, _filter| match result {
            Ok(paths) => {
                let path = paths.into_iter().next();
                if track_win95 {
                    push_command(AppCommand::Win95FileDialogResult(
                        Win95FileDialog::City,
                        path,
                    ));
                } else if let Some(path) = path {
                    push_command(AppCommand::OpenConfirmedCityPath(path));
                }
            }
            Err(error) => {
                log::error!("file dialog error: {error}");
                if track_win95 {
                    push_command(AppCommand::Win95FileDialogResult(
                        Win95FileDialog::City,
                        None,
                    ));
                }
            }
        }),
    ) {
        log::error!("failed to open file dialog: {error}");
        return false;
    }
    true
}

#[cfg(target_os = "ios")]
pub(super) fn open_title_city_dialog(window: &sdl3::video::Window) {
    crate::ios_documents::open_city(window, true, false);
}

#[cfg(not(target_os = "ios"))]
pub(super) fn open_title_city_dialog(window: &sdl3::video::Window) {
    let filters = [
        DialogFileFilter {
            name: "CityGame City (.sc2)",
            pattern: "sc2",
        },
        DialogFileFilter {
            name: "Scenario (.scn)",
            pattern: "scn",
        },
        DialogFileFilter {
            name: "All Files",
            pattern: "*",
        },
    ];
    if let Err(error) = show_open_file_dialog(
        &filters,
        Some(paths::default_open_dialog_dir()),
        false,
        window,
        Box::new(|result, _filter| match result {
            Ok(paths) => {
                if let Some(path) = paths.into_iter().next() {
                    push_command(AppCommand::OpenTitleDialogPath(path));
                }
            }
            Err(error) => log::error!("file dialog error: {error}"),
        }),
    ) {
        log::error!("failed to open city dialog from title: {error}");
    }
}

#[cfg(target_os = "ios")]
pub(super) fn open_scenario_dialog(
    window: &sdl3::video::Window,
    _profile: &AssetProfile,
    _track_win95: bool,
) -> bool {
    crate::ios_documents::open_city(window, false, true);
    false
}

#[cfg(not(target_os = "ios"))]
pub(super) fn open_scenario_dialog(
    window: &sdl3::video::Window,
    profile: &AssetProfile,
    track_win95: bool,
) -> bool {
    let filters = [
        DialogFileFilter {
            name: "Scenario (.scn)",
            pattern: "scn",
        },
        DialogFileFilter {
            name: "All Files",
            pattern: "*",
        },
    ];

    let default_path = scenario_dialog_start_dir(profile);
    if let Err(error) = show_open_file_dialog(
        &filters,
        Some(default_path),
        false,
        window,
        Box::new(move |result, _filter| match result {
            Ok(paths) => {
                let path = paths.into_iter().next();
                if track_win95 {
                    push_command(AppCommand::Win95FileDialogResult(
                        Win95FileDialog::Scenario,
                        path,
                    ));
                } else if let Some(path) = path {
                    push_command(AppCommand::OpenScenarioPath(path));
                }
            }
            Err(error) => {
                log::error!("scenario dialog error: {error}");
                if track_win95 {
                    push_command(AppCommand::Win95FileDialogResult(
                        Win95FileDialog::Scenario,
                        None,
                    ));
                }
            }
        }),
    ) {
        log::error!("failed to open scenario dialog: {error}");
        return false;
    }
    true
}

#[cfg(target_os = "ios")]
pub(super) fn open_title_scenario_dialog(window: &sdl3::video::Window, _profile: &AssetProfile) {
    crate::ios_documents::open_city(window, true, true);
}

#[cfg(not(target_os = "ios"))]
pub(super) fn open_title_scenario_dialog(window: &sdl3::video::Window, profile: &AssetProfile) {
    let filters = [
        DialogFileFilter {
            name: "Scenario (.scn)",
            pattern: "scn",
        },
        DialogFileFilter {
            name: "All Files",
            pattern: "*",
        },
    ];
    if let Err(error) = show_open_file_dialog(
        &filters,
        Some(scenario_dialog_start_dir(profile)),
        false,
        window,
        Box::new(|result, _filter| match result {
            Ok(paths) => {
                if let Some(path) = paths.into_iter().next() {
                    push_command(AppCommand::OpenTitleScenarioPath(path));
                }
            }
            Err(error) => log::error!("scenario dialog error: {error}"),
        }),
    ) {
        log::error!("failed to open scenario dialog from title: {error}");
    }
}

pub(super) fn scenario_dialog_start_dir(profile: &AssetProfile) -> PathBuf {
    let mut candidates = Vec::new();
    for pack in profile.imported_packs() {
        candidates.extend([
            pack.root.join("catalog/scenarios"),
            pack.root.join("SCENARIO"),
            pack.root.join("scenarios"),
        ]);
    }
    if let Some(root) = profile.original_root() {
        candidates.extend([
            root.join("catalog/scenarios"),
            root.join("SCENARIO"),
            root.join("scenarios"),
        ]);
    }

    let configured_root = paths::default_open_dialog_dir();
    candidates.extend([
        configured_root.join("SCENARIO"),
        configured_root.join("scenarios"),
        configured_root.clone(),
    ]);

    candidates
        .into_iter()
        .find(|path| path.is_dir())
        .unwrap_or(configured_root)
}

pub(super) fn apply_new_city_title_selections(
    city: &mut City,
    starting_funds: Option<i32>,
    starting_year: Option<u16>,
    difficulty: Option<u16>,
) {
    if let Some(funds) = starting_funds {
        city.set_city_funds(funds);
    }
    if let Some(year) = starting_year {
        city.set_saved_date(CityDate { year, month: 1 });
    }
    if let Some(year) = starting_year.or_else(|| city.saved_date().map(|date| date.year)) {
        city.initialize_new_city_founding_year(year);
    }
    if let Some(difficulty) = difficulty {
        if city.kind == CityFileKind::MacCity {
            // Mac CODE 4 owns this same MISC slot as a signed WORD. Write it
            // through the Mac state path so title selections initialize the
            // native value without treating it as a PE-only cache field.
            city.set_mac_state_misc_u32_at(MISC_DIFFICULTY_OFFSET, u32::from(difficulty));
        } else {
            city.set_misc_u32_at(MISC_DIFFICULTY_OFFSET, u32::from(difficulty));
        }
    }
}

pub(super) fn initialize_original_new_city_national_misc(city: &mut City) {
    if city.kind == CityFileKind::MacCity {
        return;
    }
    initialize_pe_charter_national_values(city);
    // PE new-city @ `0x40e173`: ocean=0, river=1 (BSS `0x4c94c0`/`0x4cb3f8`).
    city.pe_init_ocean_river_new_city_40e173();
    city.set_misc_u32_at(MISC_HEAT_OFFSET, DEFAULT_WEATHER_HEAT);
    city.set_misc_u32_at(MISC_WIND_OFFSET, DEFAULT_WEATHER_WIND);
    city.set_misc_u32_at(MISC_HUMID_OFFSET, DEFAULT_WEATHER_HUMID);
    city.set_misc_u32_at(MISC_WEATHER_TREND_OFFSET, DEFAULT_WEATHER_TREND);
}

pub(super) fn initialize_pe_charter_national_values(city: &mut City) {
    let start_year = city.saved_date().map(|date| date.year).unwrap_or(1900);
    let national_population = match start_year {
        1900 => 10_000,
        1950 => 25_000,
        2000 => 60_000,
        2050 => 150_000,
        _ => 10_000,
    };
    city.set_misc_u32_at(MISC_NATIONAL_POPULATION_OFFSET, national_population);
    city.set_misc_u32_at(
        MISC_NATIONAL_VALUE_OFFSET,
        national_population.saturating_mul(3) / 10,
    );
    // PE new-city @ `0x42e547`: `wNationalTax` = 3.
    city.set_misc_u32_at(MISC_NATIONAL_TAX_OFFSET, 3);
    // PE @ `0x42e562`: `wNationalTrend = wCityDifficulty - 1`.
    city.set_misc_u32_at(
        MISC_NATIONAL_TREND_OFFSET,
        u32::from(city.pe_w_city_difficulty).saturating_sub(1),
    );
}

pub(super) fn initialize_pe_new_city_national_graph(city: &mut City) {
    // PE new-city setup at 0x42e572/0x42e583 writes the newest graph
    // samples through rows 13 and 14 after selecting the starting year.
    let mut history = city.chunk_u32_values(XGRP_CHUNK_NAME, 0, XGRP_VALUES);
    history.resize(XGRP_VALUES, 0);
    history[13 * XGRP_SAMPLES_PER_SERIES] = 3;
    history[14 * XGRP_SAMPLES_PER_SERIES] = city
        .misc_u32_at(MISC_NATIONAL_POPULATION_OFFSET)
        .unwrap_or(0);
    city.set_chunk_u32_values(XGRP_CHUNK_NAME, 0, &history);
}

pub(super) fn initialize_mac_fidelity_new_city_industry_rows(
    city: &mut City,
    engine_fidelity: EngineFidelity,
) {
    if engine_fidelity.uses_win95() || city.kind == CityFileKind::MacCity {
        return;
    }
    // The current Mac-fidelity New City fallback is still a Win-format blank
    // city, so the Win95 extension seeder above is correctly disabled. Both
    // native reset paths nevertheless establish these shared rows as 0/7/0.
    // Seed that recovered input without treating a Mac-layout vector as PE
    // industry state.
    ensure_industry_misc_defaults_before_extension(city);
}

pub(super) fn initialize_new_city_microsim_planes(city: &mut City, fidelity: EngineFidelity) {
    let empty_map = vec![0; CITY_TILES];
    if fidelity.uses_win95() {
        // The PE allocates and clears these planes during new-city setup,
        // before the first density pass or founding newspaper.
        city.sync_land_value_from_slice(&empty_map);
        city.sync_crime_density_from_slice(&empty_map);
        city.sync_pollution_density_from_slice(&empty_map);
    }
    city.sync_population_density_from_slice(&empty_map);
    city.sync_police_coverage_from_slice(&empty_map);
    city.sync_fire_coverage_from_slice(&empty_map);
    let neutral_growth = vec![RATE_OF_GROWTH_NEUTRAL; CITY_TILES];
    city.sync_rate_of_growth_from_slice(&neutral_growth);
}

pub(super) fn edit_map_slider_percent(value: u8) -> u8 {
    (((u16::from(value.min(ui::EDIT_MAP_SLIDER_MAX)) * 100) + 23)
        / u16::from(ui::EDIT_MAP_SLIDER_MAX)) as u8
}

impl ViewerState {
    pub(super) fn sync_menu_appearance(&mut self, preference: AppearancePreference) {
        self.menu_checks.appearance = preference;
    }

    pub(super) fn window_title_base(&self) -> String {
        let city_name = city_display_name(&self.city);
        format!(
            "CityGame — {city_name} — {} — ${}{}",
            self.game_clock.month_year_label(),
            super::format_signed_number(self.city.city_funds()),
            if self.mode == AppMode::EditNewMap {
                " — Edit Map"
            } else {
                ""
            }
        )
    }

    pub(super) fn load_default() -> Result<Self> {
        Self::load_default_from_path(paths::default_city_path())
    }

    pub(super) fn load_default_from_path(path: PathBuf) -> Result<Self> {
        Self::load_default_from_path_with_process_rng(path, None, None, None, None)
    }

    pub(super) fn load_default_from_path_with_process_rng(
        path: PathBuf,
        process_crt: Option<Win95CrtRand>,
        process_game_rand: Option<Win95GameRand>,
        process_lfsr: Option<Win95Lfsr>,
        startup_newspaper: Option<crate::city::PeNewspaperTables>,
    ) -> Result<Self> {
        let mut city = City::load(&path)?;
        let engine_fidelity = EngineFidelity::from_env();
        if engine_fidelity.uses_win95() {
            city.prepare_pe_fidelity_from_saved_city();
            // City-open scan 0x434b70 initializes the day-2 developed-tile WORD.
            pe_rebuild_w_city_developed_tiles_46ab56(&mut city);
            city.hydrate_pe_attitude_scores_from_xgrp();
            city.recompute_graph_maxima_on_load(false);
        } else {
            set_mac_loaded_city_name(&mut city);
            city.prepare_mac_fidelity_from_saved_city();
            city.recompute_graph_maxima_on_load(true);
            prepare_mac_win_scenario(&mut city)?;
        }
        city.set_pe_scenario_active(false);
        let game_clock = game_clock_from_city(&city);
        let pe_process_crt = process_crt.unwrap_or_else(|| init_pe_process_crt(&city, game_clock));
        let pe_bootstrap_map = startup_newspaper.is_some();
        let pe_open_mode = pe_saved_city_open_mode(&city);
        let pe_map_editor = engine_fidelity.uses_win95()
            && !pe_bootstrap_map
            && pe_open_mode == CITY_MODE_EDIT_MAP as u16;
        if engine_fidelity.uses_win95() {
            if let Some(tables) = startup_newspaper {
                // The bootstrap map is a placeholder for the title-screen choice.
                city.install_pe_newspaper_tables(tables);
            } else if !city.adopt_saved_pe_newspaper_tables() {
                city.install_pe_newspaper_tables(default_pe_newspaper_tables());
            }
        }
        ensure_default_city_options_for_engine(&mut city, engine_fidelity);
        let pe_process_game_rand =
            process_game_rand.unwrap_or_else(|| Win95GameRand::new(Win95GameRand::DEFAULT_STATE));
        let pe_process_lfsr =
            process_lfsr.unwrap_or_else(|| init_pe_process_lfsr(&city, game_clock));
        // Mac CODE 15 selects its startup SONG with one bound-5 draw from the
        // process-owned CODE 13 game LCG before city gameplay. Preserve that
        // stream advance even when CityGame supplies replacement music.
        let mac_game_rng = if engine_fidelity.uses_win95() {
            MacGameLcgRng::new(MacGameLcgRng::INITIAL_STATE)
        } else {
            MacGameLcgRng::after_startup_playlist_choice()
        };
        if engine_fidelity.uses_win95() || !mac_scenario_action_active(&city) {
            city.clear_legacy_dispatch_actor_proxies();
        }
        log::info!(
            "loaded city {} from {} (traffic on by default, T toggle{}, compass={}, camera_rotation={}, saved_rotation={}, saved_view={:?})",
            city.name,
            path.display(),
            if city.has_traffic_density_map() {
                ", XTRF density"
            } else {
                ", no XTRF — heuristic placement"
            },
            city.rotation(),
            city.rotation(),
            city.saved_rotation(),
            city.saved_view(),
        );
        let mut win95_overlay_sim = Win95OverlaySim::new();
        win95_overlay_sim.reset_for_city(&city);
        let auto_goto_enabled = auto_goto_enabled_for_engine(&city, engine_fidelity);
        let sound_effects_enabled = sound_effects_enabled_for_engine(&city, engine_fidelity);
        let music_enabled = music_enabled_for_engine(&city, engine_fidelity);
        let no_disasters_enabled = no_disasters_enabled_for_engine(&city, engine_fidelity);
        let mut state = Self {
            city: city.clone(),
            camera: Vec2::ZERO,
            zoom: 2.0,
            viewport_pixel_scale: 1.0,
            camera_rotation: city.rotation(),
            show_grid: pe_map_editor,
            show_zone_overlay: false,
            show_traffic: !pe_map_editor,
            data_map_mode: CityDataMapMode::City,
            show_buildings: true,
            show_signs: true,
            show_infrastructure: true,
            show_zones: true,
            show_underground: false,
            modifiers: sdl3::keyboard::Mod::empty(),
            auto_goto_enabled,
            pending_disaster_auto_goto: None,
            pending_disaster_start_sound: None,
            pending_disaster_start_siren: false,
            pending_disaster_extra_sounds: Vec::new(),
            earthquake_shake_remaining: 0,
            pe_disaster_duration: 0,
            pe_hurricane_wind_remaining: 0,
            sound_effects_enabled,
            pe_app_active: false,
            pe_modifier_tool_restore: None,
            pe_palette_shows_center: false,
            map_shortcut_menu: None,
            pe_skip_next_view_click: false,
            pe_scrollbar_press: None,
            pe_cheat_matcher: Default::default(),
            music_enabled,
            no_disasters_enabled,
            balloon_help_enabled: false,
            balloon_help_line: None,
            anim_time: 0.0,
            traffic_redraw_epoch: 0,
            traffic_redraw_accumulator: 0.0,
            pending_traffic_redraw: false,
            pe_idle_scheduler: pe_idle_scheduler::PeIdleScheduler::default(),
            mac_loop_scheduler: mac_loop_scheduler::MacLoopScheduler::default(),
            traffic: traffic_system_for_city(&city, engine_fidelity),
            win95_overlay_sim,
            pe_process_crt,
            pe_document_tick_word: None,
            pe_new_city_reserved_labels: None,
            pe_registered_mayor_name: "Mayor McSim".into(),
            pe_newspaper_data: None,
            pe_newspaper_paint: None,
            pe_newspaper_paint_attempted: false,
            pe_newspaper_article: None,
            pe_joke_dialog: None,
            pe_about: Default::default(),
            mac_newspaper: super::newspaper_state::MacPaperRuntime::default(),
            mac_system_font: None,
            mac_picker_font: None,
            picker_help: Default::default(),
            bridge_info: None,
            pending_win95_message: None,
            queued_win95_messages: Vec::new(),
            pending_win95_tunnel_quote: None,
            mac_neighbor_link_sounds: Vec::new(),
            status_title_cursor: None,
            status_title_keys: Default::default(),
            mac_process_rng: MacToolboxRng::new(MacToolboxRng::QUICKDRAW_INIT_GRAF_SEED),
            mac_app_lfsr: crate::mac_random::MacAppLfsrRng::new(
                crate::mac_random::MacAppLfsrRng::startup_seed(
                    ((sdl3::timer::ticks() as u128 * 60) / 1000) as u32,
                ),
            ),
            mac_kind2_sound_deadline: 0,
            mac_game_rng,
            mac_music: super::title_flow::MacMusicSelector::default(),
            pe_process_game_rand,
            edit_map_height_hold: None,
            mac_option_center_tile: None,
            pe_raise_xter_ui_byte: 0,
            pe_raise_ui_tool_id: 0,
            pe_raise_ui_tile_x: 0,
            pe_raise_ui_tile_y: 0,
            pe_raise_ui_press_y_byte: 0,
            pe_raise_ui_byte6: 0,
            pe_raise_ui_byte7: 0,
            pe_raise_ui_byte8: 0,
            pe_raise_ui_byte9: 0,
            pe_spread_tool4_ui_timer: 0,
            pe_spread_prev_tile_x: 0,
            pe_spread_prev_tile_y: 0,
            pe_stretch_hold_ui_refresh_count: 0,
            pe_stretch_hold_cursor_id: 0,
            pe_stretch_hold_cursor_arg: 0,
            pe_stretch_hold_ui_wait_4012c1_count: 0,
            pe_lower_hold_ui_refresh_count: 0,
            pe_level_hold_ui_wait_4012c1_count: 0,
            pe_spread_hold_ui_refresh_count: 0,
            pe_spread_hold_cursor_id: 0,
            mac_bulldozer_hold: false,
            mac_bulldozer_marker_tile: None,
            pe_spread_hold_cursor_arg: 0,
            pe_spread_ui_cursor_4519e0_count: 0,
            pe_spread_ui_cursor_4519e0_last_arg: 0,
            pe_spread_ui_wait_4012c1_count: 0,
            pe_lower_hold_blit_count: 0,
            pe_process_lfsr,
            engine_fidelity,
            game_clock,
            zone_growth_enabled: false,
            zone_growth_uses_allowlist: true,
            zone_growth_allowed_tiles: vec![false; CITY_TILES],
            trip_served_tiles: vec![false; CITY_TILES],
            bypass_growth_trip_gate: false,
            pe_growth_aggregate: if engine_fidelity.uses_win95() {
                PeGrowthAggregate::from_saved_city(&city)
            } else {
                PeGrowthAggregate::default()
            },
            trip_bus_passengers: 0,
            trip_rail_passengers: 0,
            trip_subway_passengers: 0,
            scenario_start_clock: scenario_start_clock_for_city(&city, game_clock),
            announced_scenario_outcome: None,
            announced_bankruptcy: false,
            bankruptcy_dialog_pending: false,
            game_over_leaves_city: false,
            win95_game_over_elapsed: std::time::Duration::ZERO,
            win95_dispatch_refusal_shown: [false; 3],
            edit_map_generation_seed: MacToolboxRng::DEFAULT_SEED,
            edit_map_sliders: ui::EditMapSliderValues::default(),
            edit_map_slider_drag: None,
            mode: if pe_map_editor {
                AppMode::EditNewMap
            } else {
                AppMode::CityView
            },
            tool: if pe_map_editor {
                EditTool::RaiseTerrain
            } else {
                default_city_view_tool(engine_fidelity)
            },
            open_tool_menu: None,
            mac_power_menu_hover: None,
            mac_power_menu_origin: None,
            hover_tile: None,
            zone_drag: None,
            network_drag: None,
            underground_drag: None,
            highway_drag: None,
            terrain_drag: None,
            edit_map_stretch_drag: None,
            edit_map_level_drag: None,
            nature_drag: None,
            power_plant_dialog: None,
            arcology_dialog: None,
            budget_book_open: None,
            win95_ordinance_touched: 0,
            sign_dialog: None,
            win95_new_city_setup: None,
            military_base_dialog: None,
            city_info_dialog: None,
            help_return_dialog: None,
            picture_return_dialog: None,
            help_context_selector: None,
            win95_help_find_query: String::new(),
            pending_newspaper_music: None,
            status_panel_origin: None,
            status_panel_grab: None,
            info_panel_origin: None,
            info_panel_scale: 1.0,
            info_panel_drag: None,
            founding_newspaper_pending: false,
            pe_founding_mode_transition_pending: false,
            graph_series_visible: WIN95_GRAPH_DEFAULT_VISIBLE,
            city_map_window: super::CityMapWindowState::default(),
            graph_scale: GraphScale::Year1,
            population_window_mode: 0,
            industry_window_mode: 0,
            industry_window_drag_row: None,
            option_key_down: false,
            query_line: String::new(),
            query_is_inspect: false,
            query_debug_key_down: false,
            query_shows_debug_coordinates: false,
            query_status_pinned: false,
            sprite_cache: SpriteCache::new(),
            palette_press: None,
            menu_checks: MenuCheckState::default(),
            dark_appearance: false,
            menubar: MenubarUi::new(),
        };
        if !state.engine_fidelity.uses_win95() {
            persist_app_mode_transition(&mut state.city, state.mode, state.engine_fidelity);
        } else if state.city.kind == CityFileKind::MacCity {
            // Initialize PE runtime state without writing it back into Mac MISC.
            persist_pe_city_mode_misc(&mut state.city, state.mode, state.engine_fidelity);
        }
        mac_menu::set_game_speed(state.traffic.speed());
        state.menu_checks.speed = state.traffic.speed();
        state.rebuild_services_after_city_open();
        if pe_bootstrap_map {
            // Service state on the placeholder is local to its preview.
            state.pe_process_crt = pe_process_crt;
        } else {
            state.prepare_pe_disaster_on_city_open(pe_open_mode);
        }
        state.city.mark_all_dirty();
        state.refresh_status_line();
        Ok(state)
    }

    pub(super) fn edit_map_option_enabled(&self, offset: usize) -> bool {
        if self.city.kind == CityFileKind::MacCity {
            if self.engine_fidelity.uses_win95() {
                return false;
            }
            return self
                .city
                .mac_state_misc_u32_at(offset)
                .is_some_and(|value| value as u8 != 0);
        }
        self.city
            .misc_u32_at(offset)
            .unwrap_or(CITY_OPTION_DISABLED_VALUE)
            != 0
    }

    pub(super) fn toggle_edit_map_option(&mut self, offset: usize) {
        if self.city.kind == CityFileKind::MacCity {
            if self.engine_fidelity.uses_win95() {
                return;
            }
            let next = if self.edit_map_option_enabled(offset) {
                0
            } else {
                CITY_OPTION_ENABLED_VALUE
            };
            self.city.set_mac_state_misc_u32_at(offset, next);
            return;
        }
        let next = if self.edit_map_option_enabled(offset) {
            CITY_OPTION_DISABLED_VALUE
        } else {
            CITY_OPTION_ENABLED_VALUE
        };
        ensure_budget_misc_defaults_before_extension(&mut self.city);
        self.city.set_misc_u32_at(offset, next);
    }

    pub(super) fn edit_map_slider_values(&self) -> Option<ui::EditMapSliderValues> {
        (self.mode == AppMode::EditNewMap).then_some(self.edit_map_sliders)
    }

    pub(super) fn set_edit_map_slider(&mut self, slider: ui::EditMapSlider, value: u8) {
        self.edit_map_sliders.set(slider, value);
        self.query_is_inspect = false;
        self.query_line = format!(
            "{:3}% {}",
            edit_map_slider_percent(self.edit_map_sliders.value(slider)),
            slider.label()
        );
    }

    pub(super) fn generate_edit_map(&mut self) {
        self.edit_map_generation_seed = self
            .edit_map_generation_seed
            .wrapping_add(EDIT_MAP_GENERATION_SEED_STEP);
        self.generate_edit_map_with_seed(self.edit_map_generation_seed);
    }

    pub(super) fn generate_edit_map_with_seed(&mut self, seed: u32) {
        self.cancel_edit_map_level_drag();
        self.cancel_edit_map_height_hold();
        let coast_enabled = self.edit_map_option_enabled(EDIT_MAP_COAST_MISC_OFFSET);
        let river_enabled = self.edit_map_option_enabled(EDIT_MAP_RIVER_MISC_OFFSET);
        let slider_values = self.edit_map_sliders;
        let hills_setting = usize::from(slider_values.hills.min(ui::EDIT_MAP_SLIDER_MAX));
        let water_setting = usize::from(slider_values.water.min(ui::EDIT_MAP_SLIDER_MAX));
        let trees_setting = usize::from(slider_values.trees.min(ui::EDIT_MAP_SLIDER_MAX));
        if self.engine_fidelity.uses_win95() {
            let microsim_backing: Vec<_> = (0..crate::city::MICROSIM_COUNT)
                .map(|index| self.city.microsim_at(index).unwrap_or_default())
                .collect();
            let overlay_backing = self.city.traffic_overlays().unwrap_or_default().to_vec();
            terrain_generation::generate_win95(
                &mut self.city,
                slider_values,
                coast_enabled,
                river_enabled,
                &mut self.pe_process_crt,
                &mut self.pe_process_game_rand,
            );
            self.city.restore_pe_microsim_backing(microsim_backing);
            self.city.restore_pe_overlay_backing(&overlay_backing);
            self.queue_disaster_extra_sounds(PlacementSound::TerrainGenerated, 1);
        } else {
            let (terrain, altm, tile_bits, buildings, selected_water_height) =
                terrain_generation::generate_with_rng(
                    &mut self.mac_process_rng,
                    coast_enabled,
                    river_enabled,
                    slider_values,
                    &mut self.mac_game_rng,
                );
            self.city
                .replace_edit_map_canvas_with_buildings(terrain, altm, buildings);
            self.city
                .set_mac_selected_water_height(selected_water_height);
            for (index, bits) in tile_bits.into_iter().enumerate() {
                let x = index / CITY_HEIGHT;
                let y = index % CITY_HEIGHT;
                self.city.set_tile_bits(x, y, TileBits::new(bits));
            }
        }
        self.traffic = traffic_system_for_city(&self.city, self.engine_fidelity);
        self.win95_overlay_sim.reset_for_city(&self.city);
        self.reset_traffic_redraw_phase();
        self.invalidate_sprite_cache();
        self.query_is_inspect = false;
        self.query_line = "Map generated".to_owned();
        log::info!(
            "Edit Map: generated terrain (coast={}, river={}, hills={}, water={}, trees={}, seed=0x{seed:08x})",
            coast_enabled,
            river_enabled,
            hills_setting,
            water_setting,
            trees_setting
        );
    }

    pub(super) fn apply_state_app_command(
        &mut self,
        command: &AppCommand,
    ) -> Option<AppCommandStateEffect> {
        let mut effect = AppCommandStateEffect::default();
        if self.mac_loop_scheduler.notice.is_some() {
            return Some(effect);
        }
        match command {
            AppCommand::ToggleGrid => self.show_grid = !self.show_grid,
            AppCommand::ToggleZoneOverlay => {
                self.show_zone_overlay = !self.show_zone_overlay;
            }
            AppCommand::ToggleTraffic => {
                self.show_traffic = !self.show_traffic;
                self.invalidate_sprite_cache();
                effect.log_traffic_stats = true;
            }
            AppCommand::SetDataMapMode(mode) => {
                self.set_data_map_mode(*mode);
                effect.update_title = true;
            }
            AppCommand::ToggleUnderground => self.toggle_underground_view(),
            AppCommand::OpenCityInfo(dialog) => {
                if *dialog == CityInfoDialog::Newspaper(NewspaperEdition::Courier)
                    && self.engine_fidelity == EngineFidelity::Mac68k
                    && self.mode == AppMode::CityView
                {
                    // CODE 2 calls the native poll from the manual newspaper
                    // menu. The CityGame newspaper preference controls its UI.
                    self.city
                        .mac_poll_for_newspaper(|| self.mac_process_rng.random_u16());
                    if !self.city.mac_newspaper_suppressed() {
                        self.open_city_info_dialog(CityInfoDialog::Newspaper(
                            NewspaperEdition::MacStandard,
                        ));
                    }
                } else {
                    self.open_city_info_dialog(*dialog);
                }
                effect.update_title = true;
            }
            AppCommand::OpenWin95HelpSearch => {
                if self.engine_fidelity.uses_win95() {
                    if self.city_info_dialog != Some(CityInfoDialog::Help) {
                        self.open_city_info_dialog(CityInfoDialog::Help);
                    }
                    self.help_context_selector =
                        Some(super::win95_help::show_finder(self.help_context_selector));
                    self.win95_help_find_query.clear();
                }
                effect.update_title = true;
            }
            AppCommand::PeDebug(index) => {
                self.run_pe_debug_command(*index);
                effect.update_title = true;
            }
            AppCommand::OpenPeAbout => self.open_pe_about_dialog(),
            AppCommand::OpenMacPaper(page) => {
                if self.engine_fidelity == EngineFidelity::Mac68k
                    && self.mode == AppMode::CityView
                    && !self
                        .city_info_dialog
                        .is_some_and(|dialog| dialog.holds_mac_simulation())
                {
                    let level = self.city.mac_state_misc_u32_at(0x20).unwrap_or(0) as u16 as i16;
                    if level >= 0 && usize::from(*page) <= usize::from(level.min(5) as u16) {
                        self.city.set_mac_state_misc_u32_at(
                            super::MISC_NEWSPAPER_CHOICE_OFFSET,
                            u32::from(*page),
                        );
                        self.refresh_mac_newspaper_menu();
                        self.city
                            .mac_poll_for_newspaper(|| self.mac_process_rng.random_u16());
                        if !self.city.mac_newspaper_suppressed() {
                            self.open_city_info_dialog(CityInfoDialog::Newspaper(
                                NewspaperEdition::MacStandard,
                            ));
                        }
                        effect.update_title = true;
                    }
                } else if self.engine_fidelity.uses_win95()
                    && self.city.kind != CityFileKind::MacCity
                    && u32::from(*page) <= super::newspaper_max_choice_for_city(&self.city)
                {
                    // Win95 `0x40faf0` (`0x8019 + i`): store slot `i` in
                    // `[0x4ca808]`, then run the newspaper dialog.
                    super::set_city_newspaper_choice(&mut self.city, u32::from(*page));
                    self.refresh_mac_newspaper_menu();
                    self.open_city_info_dialog(CityInfoDialog::Newspaper(
                        NewspaperEdition::Courier,
                    ));
                    effect.update_title = true;
                }
            }
            AppCommand::SetSpeed(speed) => {
                // The native modal disables the parent speed commands.
                if self.pe_dialog_owns_input()
                    || self.mac_loop_scheduler.january_budget_review_pending
                {
                    return Some(effect);
                }
                let speed = if self.engine_fidelity == EngineFidelity::Mac68k
                    && *speed == GameSpeed::AfricanSwallow
                {
                    // Mac CODE 4 persists a four-choice selector (Pause through
                    // Cheetah). CityGame's fifth speed has no native Mac value.
                    GameSpeed::Cheetah
                } else {
                    *speed
                };
                self.traffic.set_speed(speed);
                if let Some(value) =
                    speed_misc_value_for_city(&self.city, self.engine_fidelity, speed)
                {
                    persist_speed_misc_value_to_city(&mut self.city, value);
                }
                self.reset_traffic_redraw_phase();
                self.menu_checks.speed = speed;
                mac_menu::set_game_speed(speed);
                self.invalidate_sprite_cache();
                self.query_is_inspect = false;
                self.refresh_status_line();
                effect.update_title = true;
                effect.sync_renderer_to_window = true;
                effect.sync_palette_stacking = true;
            }
            AppCommand::ToggleAutoBudget => {
                self.toggle_auto_budget();
                effect.update_title = true;
            }
            AppCommand::ToggleAutoGoto => {
                self.toggle_auto_goto();
                effect.update_title = true;
            }
            AppCommand::ToggleSoundEffects => {
                self.toggle_sound_effects();
                effect.update_title = true;
            }
            AppCommand::ToggleMusic => {
                self.toggle_music();
                effect.update_title = true;
            }
            AppCommand::ToggleNoDisasters => {
                self.toggle_no_disasters();
                effect.update_title = true;
            }
            AppCommand::ToggleNewspaperSubscription => {
                self.toggle_newspaper_subscription();
                effect.update_title = true;
            }
            AppCommand::ToggleNewspaperExtra => {
                self.toggle_newspaper_extra();
                effect.update_title = true;
            }
            AppCommand::ToggleBalloonHelp => {
                self.toggle_balloon_help();
                effect.update_title = true;
            }
            AppCommand::StartDisaster(kind) if self.engine_fidelity.uses_win95() => {
                // Sound, Auto-Goto and the start follow from the idle admit.
                effect.disaster_log = Some((*kind, self.queue_pe_menu_disaster(*kind)));
            }
            AppCommand::StartDisaster(kind) => {
                let target = self.disaster_target_tile();
                let started = self.start_disaster_at(*kind, target);
                effect.disaster_log = Some((*kind, started));
            }
            AppCommand::SetTool(tool) => {
                self.set_tool_and_log(*tool);
                effect.update_title = true;
            }
            AppCommand::RotateView(delta) => self.rotate_view(*delta),
            _ => return None,
        }
        Some(effect)
    }

    pub(super) fn sync_edit_map_menu(&mut self) {
        self.menu_checks.edit_map = self.mode == AppMode::EditNewMap;
        self.menu_checks.data_map_mode = self.data_map_mode;
        self.menu_checks.show_underground = self.show_underground;
        self.menu_checks.auto_budget =
            auto_budget_enabled_for_engine(&self.city, self.engine_fidelity);
        self.menu_checks.auto_goto = self.auto_goto_enabled;
        self.menu_checks.sound_effects = self.sound_effects_enabled;
        self.menu_checks.music = self.music_enabled;
        self.menu_checks.no_disasters = self.no_disasters_enabled;
        self.menu_checks.mac_fidelity = self.engine_fidelity == EngineFidelity::Mac68k;
        self.menu_checks.mac_city_active = self.mode == AppMode::CityView;
        self.menu_checks.newspaper_subscription = if self.engine_fidelity.uses_win95() {
            newspaper_subscription_enabled_for_city(&self.city)
        } else {
            self.city.mac_newspaper_subscription_enabled()
        };
        self.menu_checks.newspaper_extra = if self.engine_fidelity.uses_win95() {
            newspaper_extra_enabled_for_city(&self.city)
        } else {
            self.city.mac_newspaper_extra_enabled()
        };
        self.menu_checks.balloon_help = self.balloon_help_enabled;
        self.menu_checks.speed = self.traffic.speed();
        self.refresh_mac_newspaper_menu();
        mac_menu::set_edit_map_mode(self.menu_checks.edit_map);
        mac_menu::set_data_map_mode(self.menu_checks.data_map_mode);
        mac_menu::set_underground_view(self.menu_checks.show_underground);
        mac_menu::set_auto_budget(
            self.menu_checks
                .item_checked(crate::menu_model::CMD_TOGGLE_AUTO_BUDGET),
        );
        mac_menu::set_auto_goto(
            self.menu_checks
                .item_checked(crate::menu_model::CMD_TOGGLE_AUTO_GOTO),
        );
        mac_menu::set_sound_effects(self.menu_checks.sound_effects);
        mac_menu::set_music(self.menu_checks.music);
        mac_menu::set_no_disasters(
            self.menu_checks.no_disasters,
            self.menu_checks
                .item_enabled(crate::menu_model::CMD_START_FIRE),
        );
        mac_menu::set_newspaper_subscription(self.menu_checks.newspaper_subscription);
        mac_menu::set_newspaper_extra(self.menu_checks.newspaper_extra);
        mac_menu::set_balloon_help(self.menu_checks.balloon_help);
    }

    pub(super) fn refresh_mac_newspaper_menu(&mut self) {
        let is_mac = self.engine_fidelity == EngineFidelity::Mac68k;
        let pe_list = self.engine_fidelity.uses_win95() && self.city.kind != CityFileKind::MacCity;
        let (level, names, selected) = if is_mac {
            (
                self.city.mac_state_misc_u32_at(0x20).unwrap_or(0) as u16 as i16,
                std::array::from_fn(|i| {
                    self.city
                        .mac_state_misc_u32_at(super::MISC_NEWSPAPER_LIST_OFFSET + i * 20)
                        .unwrap_or(0) as u8
                }),
                self.city
                    .mac_state_misc_u32_at(super::MISC_NEWSPAPER_CHOICE_OFFSET)
                    .unwrap_or(0) as u8,
            )
        } else if pe_list {
            // Win95 `0x406dd7..0x406ef8`: `min([0x4cb010], 5) + 1` slots named
            // through record byte 0 at `[0x4cad24]`, checking slot `[0x4ca808]`.
            let papers = self.city.pe_newspaper_tables().map(|tables| tables.papers);
            (
                self.city.pe_w_city_progression as i16,
                std::array::from_fn(|i| {
                    papers
                        .as_ref()
                        .and_then(|papers| papers.get(i * 5))
                        .map_or(0xff, |&byte| byte as u8)
                }),
                self.city
                    .misc_u32_at(super::MISC_NEWSPAPER_CHOICE_OFFSET)
                    .unwrap_or(0) as u8,
            )
        } else {
            (-1, [0; 6], 0)
        };
        let count = if (is_mac || pe_list) && level >= 0 {
            (level.min(5) + 1) as u8
        } else {
            0
        };
        if (
            self.menu_checks.mac_newspaper,
            self.menu_checks.pe_paper_list,
            self.menu_checks.mac_paper_count,
            self.menu_checks.mac_paper_names,
            self.menu_checks.mac_paper_selected,
        ) != (is_mac, pe_list, count, names, selected)
        {
            self.menu_checks.mac_newspaper = is_mac;
            self.menu_checks.pe_paper_list = pe_list;
            self.menu_checks.mac_paper_count = count;
            self.menu_checks.mac_paper_names = names;
            self.menu_checks.mac_paper_selected = selected;
            mac_menu::set_newspaper_papers(is_mac, is_mac || pe_list, names, count, selected);
        }
    }

    pub(super) fn sync_menu_graphics_preference(&mut self, prefer_replacement: bool) {
        self.menu_checks.prefer_replacement_graphics = prefer_replacement;
        mac_menu::set_graphics_preference(prefer_replacement);
    }

    pub(super) fn sync_menu_citygame_overrides(
        &mut self,
        effects: bool,
        music: bool,
        city_music: bool,
        toolbar: bool,
    ) {
        self.menu_checks.citygame_effects = effects;
        self.menu_checks.citygame_music = music;
        self.menu_checks.citygame_city_music = city_music;
        self.menu_checks.citygame_toolbar = toolbar;
        mac_menu::set_citygame_overrides(effects, music, city_music, toolbar);
    }

    pub(super) fn sync_menu_citygame_newspaper(&mut self, enabled: bool) {
        self.menu_checks.citygame_newspaper = enabled;
        mac_menu::set_citygame_newspaper(enabled);
        if !enabled && matches!(&self.city_info_dialog, Some(CityInfoDialog::Newspaper(_))) {
            self.close_city_info_dialog();
        }
    }

    pub(super) fn toggle_auto_budget(&mut self) {
        let next = !auto_budget_enabled_for_engine(&self.city, self.engine_fidelity);
        let changed =
            set_auto_budget_enabled_for_engine(&mut self.city, self.engine_fidelity, next);
        if changed {
            // PE 0x4101a0 toggles only the option/profile. It does not rescale
            // service funding, rebuild currents or accrue another month.
            self.sync_edit_map_menu();
            self.refresh_status_line();
            self.city.mark_all_dirty();
        }
    }

    pub(super) fn toggle_auto_goto(&mut self) {
        self.auto_goto_enabled = !self.auto_goto_enabled;
        set_auto_goto_enabled_for_engine(
            &mut self.city,
            self.engine_fidelity,
            self.auto_goto_enabled,
        );
        self.sync_edit_map_menu();
        self.refresh_status_line();
    }

    pub(super) fn toggle_sound_effects(&mut self) {
        self.sound_effects_enabled = !self.sound_effects_enabled;
        set_sound_effects_enabled_for_engine(
            &mut self.city,
            self.engine_fidelity,
            self.sound_effects_enabled,
        );
        self.sync_edit_map_menu();
        self.refresh_status_line();
    }

    pub(super) fn toggle_music(&mut self) {
        self.music_enabled = !self.music_enabled;
        set_music_enabled_for_engine(&mut self.city, self.engine_fidelity, self.music_enabled);
        self.sync_edit_map_menu();
        self.refresh_status_line();
    }

    pub(super) fn toggle_no_disasters(&mut self) {
        self.no_disasters_enabled = !self.no_disasters_enabled;
        // This is a shared saved option: Mac CODE 4 stores it at slot 1024,
        // MISC +0x1000, and the PE layout uses the same option word.
        set_no_disasters_enabled_for_engine(
            &mut self.city,
            self.engine_fidelity,
            self.no_disasters_enabled,
        );
        self.sync_edit_map_menu();
        self.refresh_status_line();
    }

    pub(super) fn toggle_newspaper_subscription(&mut self) {
        if !self.engine_fidelity.uses_win95() {
            self.city.toggle_mac_newspaper_subscription();
            self.sync_edit_map_menu();
            self.refresh_status_line();
            return;
        }
        if self.city.kind == CityFileKind::MacCity {
            return;
        }
        let next = !newspaper_subscription_enabled_for_city(&self.city);
        if set_city_newspaper_subscription_enabled(&mut self.city, next) {
            self.sync_edit_map_menu();
            self.refresh_status_line();
            self.city.mark_all_dirty();
        }
    }

    pub(super) fn toggle_newspaper_extra(&mut self) {
        if !self.engine_fidelity.uses_win95() {
            self.city.toggle_mac_newspaper_extra();
            self.sync_edit_map_menu();
            self.refresh_status_line();
            return;
        }
        let next = !newspaper_extra_enabled_for_city(&self.city);
        if set_city_newspaper_extra_enabled(&mut self.city, next) {
            self.sync_edit_map_menu();
            self.refresh_status_line();
            self.city.mark_all_dirty();
        }
    }

    pub(super) fn toggle_balloon_help(&mut self) {
        self.balloon_help_enabled = !self.balloon_help_enabled;
        if !self.balloon_help_enabled {
            self.balloon_help_line = None;
        }
        self.sync_edit_map_menu();
        self.refresh_status_line();
    }

    pub(super) fn set_palette_balloon_help(&mut self, label: Option<&'static str>) -> bool {
        let next = if self.balloon_help_enabled {
            label
        } else {
            None
        };
        if self.balloon_help_line == next {
            return false;
        }
        self.balloon_help_line = next;
        true
    }

    pub(super) fn reset_zone_growth_for_city(&mut self) {
        // Win95's recovered monthly growth lattice scans every map tile; the
        // native executable has no player-session allowlist. Keep Mac's
        // synthetic/incomplete growth path disabled until its native caller
        // and whole-month behavior are implemented.
        self.zone_growth_enabled = self.engine_fidelity.uses_win95();
        self.pe_growth_aggregate = if self.zone_growth_enabled {
            PeGrowthAggregate::from_saved_city(&self.city)
        } else {
            PeGrowthAggregate::default()
        };
        self.zone_growth_uses_allowlist = !self.engine_fidelity.uses_win95();
        if self.zone_growth_allowed_tiles.len() == CITY_TILES {
            self.zone_growth_allowed_tiles.fill(false);
        } else {
            self.zone_growth_allowed_tiles = vec![false; CITY_TILES];
        }
    }

    pub(super) fn update_window_title(&self, video: &sdl3::VideoSubsystem, window_id: u32) {
        set_window_title(video, window_id, &self.window_title_base());
    }

    pub(super) fn new_city(&mut self) -> Result<()> {
        self.new_city_with_setup(None, None, None, true)?;
        if self.engine_fidelity.uses_win95() {
            self.city
                .pe_reseed_neighbor_fame_ranks_42e585(&mut self.pe_process_crt);
        }
        Ok(())
    }

    pub(super) fn new_city_from_title(
        &mut self,
        city_name: String,
        starting_funds: i32,
        starting_year: u16,
        difficulty: u16,
        generation_seed: u32,
        start_flow: title_screen::NewCityStartFlow,
    ) -> Result<()> {
        let editing_win95 = self.engine_fidelity.uses_win95()
            && start_flow == title_screen::NewCityStartFlow::GenerateAndEdit;
        let (city_name, starting_funds, starting_year, difficulty) = if editing_win95 {
            ("New City".to_owned(), 20_000, 1900, 1)
        } else {
            (city_name, starting_funds, starting_year, difficulty)
        };
        self.new_city_with_setup(
            Some(starting_funds),
            Some(starting_year),
            Some(difficulty),
            start_flow == title_screen::NewCityStartFlow::GenerateAndPlay,
        )?;
        let city_name = normalize_new_city_name(&city_name, self.engine_fidelity.uses_win95());
        self.city.name.clone_from(&city_name);
        self.city.path = new_city_path_for_name(&self.city.path, &city_name);
        let pe_generated_city = self.engine_fidelity.uses_win95()
            && start_flow == title_screen::NewCityStartFlow::GenerateAndPlay;
        if pe_generated_city {
            // PE `FUN_0040E250` seeds the four neighboring economies during
            // map reset, before `FUN_00410950` consumes the terrain CRT stream.
            self.city
                .pe_initialize_new_city_neighbors_40e250(&mut self.pe_process_crt);
        }
        self.apply_new_city_start_flow(start_flow, generation_seed);
        if pe_generated_city {
            // PE `FUN_0042E460` reseeds invention/fame ranks after terrain setup.
            self.city
                .pe_reseed_neighbor_fame_ranks_42e585(&mut self.pe_process_crt);
        }
        self.finish_new_city_start();
        Ok(())
    }

    fn finish_new_city_start(&mut self) {
        let pe_founding_transition = self.founding_newspaper_pending
            && self.mode == AppMode::CityView
            && self.engine_fidelity.uses_win95();
        if self.founding_newspaper_pending
            && self.mode == AppMode::CityView
            && self.engine_fidelity == EngineFidelity::Mac68k
        {
            // CODE 11 runs after terrain generation and after the founding year
            // is selected. The editor can remain in mode zero before this.
            let starting_year = self.city.saved_date().map(|date| date.year).unwrap_or(1900);
            self.city
                .mac_reseed_technology_dates_00041564(starting_year, &mut self.mac_process_rng);
            if self
                .city
                .mac_state_misc_u32_at(EDIT_MAP_COAST_MISC_OFFSET)
                .is_some_and(|value| value as u8 != 0)
            {
                self.city.mac_clear_coastal_neighbor();
            }
        }
        self.maybe_show_founding_newspaper();
        if pe_founding_transition {
            self.pe_founding_mode_transition_pending = true;
            if self.city_info_dialog != Some(CityInfoDialog::Newspaper(NewspaperEdition::Founding))
            {
                self.finish_pe_founding_mode_transition();
            }
        }
    }

    pub(super) fn finish_pe_founding_mode_transition(&mut self) {
        if std::mem::take(&mut self.pe_founding_mode_transition_pending) {
            // PE 0x42e2f0 enters mode 1 after the founding modal returns;
            // its controller calls the condition/disaster chooser at 0x406be9.
            self.prepare_pe_disaster_on_city_open(CITY_MODE_GAMEPLAY as u16);
        }
    }

    pub(super) fn apply_new_city_start_flow(
        &mut self,
        start_flow: title_screen::NewCityStartFlow,
        generation_seed: u32,
    ) {
        ensure_budget_misc_defaults_before_extension(&mut self.city);
        // PE fresh-city defaults at 0x40e160 pass ocean=0, river=1 to the
        // initial terrain generator. Edit-map and Mac flows keep their own
        // previously established defaults.
        let coast = if self.engine_fidelity.uses_win95()
            && start_flow == title_screen::NewCityStartFlow::GenerateAndPlay
        {
            CITY_OPTION_DISABLED_VALUE
        } else {
            CITY_OPTION_ENABLED_VALUE
        };
        self.city.set_misc_u32_at(EDIT_MAP_COAST_MISC_OFFSET, coast);
        self.city
            .set_misc_u32_at(EDIT_MAP_RIVER_MISC_OFFSET, CITY_OPTION_ENABLED_VALUE);
        self.edit_map_generation_seed = generation_seed;
        self.generate_edit_map_with_seed(generation_seed);
        // Both original engines reset XPOP/XPLC/XFIR to zero and XROG to 0x7f.
        // Replacing the terrain canvas clears optional microsim planes, so restore
        // those native reset values after generation.
        initialize_new_city_microsim_planes(&mut self.city, self.engine_fidelity);
        if start_flow == title_screen::NewCityStartFlow::GenerateAndPlay {
            self.mode = AppMode::CityView;
            persist_app_mode_transition(&mut self.city, self.mode, self.engine_fidelity);
            self.tool = default_city_view_tool(self.engine_fidelity);
            self.show_grid = false;
            self.show_traffic = true;
            self.show_zone_overlay = false;
            self.show_underground = false;
            self.data_map_mode = CityDataMapMode::City;
            self.sync_edit_map_menu();
        }
    }

    pub(super) fn new_city_with_setup(
        &mut self,
        starting_funds: Option<i32>,
        starting_year: Option<u16>,
        difficulty: Option<u16>,
        seed_new_city_budget_rows: bool,
    ) -> Result<()> {
        let configured_path = paths::default_city_path();
        let path = configured_path
            .parent()
            .filter(|parent| parent.is_dir())
            .map(|parent| parent.join("Untitled.SC2"))
            .unwrap_or_else(|| crate::asset_profile::cities_directory().join("Untitled.SC2"));
        fs::create_dir_all(path.parent().context("new city path has no parent")?)
            .with_context(|| format!("creating city directory for {}", path.display()))?;
        self.cancel_edit_map_level_drag();
        self.cancel_edit_map_height_hold();
        self.close_other_modal_dialogs();
        self.pe_founding_mode_transition_pending = false;
        self.close_city_info_dialog();
        self.query_is_inspect = false;
        self.query_status_pinned = false;
        self.query_line.clear();
        let mut city = City::new_blank(&path, "Untitled")?;
        city.inherit_mac_newspaper_state(&self.city);
        city.set_pe_mayor_approval(self.city.pe_mayor_approval());
        if self.engine_fidelity.uses_win95() {
            if self.city.kind.is_win95() {
                city.inherit_pe_new_city_label_backing(&self.city);
            }
            let microsim_backing: Vec<_> = (0..crate::city::MICROSIM_COUNT)
                .map(|index| self.city.microsim_at(index).unwrap_or_default())
                .collect();
            city.restore_pe_microsim_backing(microsim_backing);
            if let Some(overlays) = self.city.traffic_overlays() {
                city.reset_pe_new_city_overlay_backing(overlays);
            }
            if self.city.kind.is_win95() {
                // The PE allocates its row book once; new-city reset only
                // changes five fields per row, retaining the rest in memory.
                for row in 0..BUDGET_TOTAL_COUNT {
                    let Some(source) = budget_row_misc_offset_for_city(&self.city, row, 0) else {
                        continue;
                    };
                    let Some(destination) = budget_row_misc_offset_for_city(&city, row, 0) else {
                        continue;
                    };
                    let values = self
                        .city
                        .budget_misc_u32_values(source, BUDGET_SERVICE_MISC_STRIDE);
                    city.set_budget_misc_u32_values(destination, &values);
                }
            }
            // Mode 12 skips the utilization reset and keeps the process value.
            city.set_pe_power_used_percent(self.city.pe_power_used_percent());
            // The PE keeps sound and music in the document across new-city
            // reset; the MISC slots are populated from that live document on save.
            for (offset, enabled) in [
                (SOUND_EFFECTS_MISC_OFFSET, self.sound_effects_enabled),
                (MUSIC_MISC_OFFSET, self.music_enabled),
            ] {
                let value = pe_misc_mirror_storage_active(&self.city, self.engine_fidelity)
                    .then(|| self.city.misc_u32_at(offset))
                    .flatten()
                    .filter(|value| (*value != 0) == enabled)
                    .unwrap_or(u32::from(enabled));
                city.set_misc_u32_at(offset, value);
            }
            city.install_pe_newspaper_tables(
                self.city
                    .pe_newspaper_tables()
                    .unwrap_or_else(default_pe_newspaper_tables),
            );
        }
        self.city = city;
        self.mac_loop_scheduler.january_budget_review_pending = false;
        self.mac_loop_scheduler.january_budget_review_started_at = None;
        self.mac_loop_scheduler.notice = None;
        // A new city resets its compass. Reset the camera with it: inheriting the
        // previous city's camera would rotate positions but leave wire art and
        // picking/placement orientation on the new city's zero compass.
        self.camera_rotation = self.city.rotation();
        self.mac_kind2_sound_deadline = 0;
        if !self.engine_fidelity.uses_win95() {
            self.city.prepare_mac_fidelity_from_saved_city();
            self.city.initialize_mac_fidelity_blank_xbld_census();
            self.city.reset_mac_graph_maxima_for_new_city();
        }
        self.founding_newspaper_pending = true;
        if seed_new_city_budget_rows {
            initialize_new_city_budget_rows(&mut self.city, self.engine_fidelity);
            if self.engine_fidelity.uses_win95() {
                // PE 0x40e3f3..0x40e43e clears utilization in the normal
                // new-city reset; the edit-map reset takes the other branch.
                self.city.set_pe_power_used_percent(0);
            }
        }
        apply_new_city_title_selections(&mut self.city, starting_funds, starting_year, difficulty);
        if self.engine_fidelity.uses_win95() {
            self.city.apply_default_new_city_technology_schedule();
        }
        ensure_default_city_options_for_engine(&mut self.city, self.engine_fidelity);
        initialize_mac_fidelity_new_city_industry_rows(&mut self.city, self.engine_fidelity);
        initialize_original_new_city_national_misc(&mut self.city);
        if self.engine_fidelity.uses_win95() {
            initialize_pe_new_city_national_graph(&mut self.city);
        }
        initialize_new_city_microsim_planes(&mut self.city, self.engine_fidelity);
        if self.engine_fidelity.uses_win95() {
            self.city.initialize_pe_new_city_microsims();
            // PE 0x44cc50 copies the registration profile's MAYOR NAME,
            // falling back to "Mayor McSim", into the reserved XLAB row 0.
            self.city
                .set_label(0, self.pe_registered_mayor_name.clone());
            if let Some(labels) = &self.pe_new_city_reserved_labels {
                for (index, label) in labels.iter().enumerate() {
                    self.city.set_label(251 + index as u8, label.clone());
                }
            }
        } else {
            self.game_clock = game_clock_from_city(&self.city);
            self.city.initialize_mac_new_city_microsims();
            self.city
                .mac_initialize_new_city_neighbors(&mut self.mac_process_rng);
            // CODE 7 export 236 initializes the original newspaper tables.
            shuffle_mac_newspaper_tables(&mut self.mac_process_rng);
        }
        initialize_hard_start_bond(&mut self.city, self.engine_fidelity);
        self.auto_goto_enabled = auto_goto_enabled_for_engine(&self.city, self.engine_fidelity);
        self.pending_disaster_auto_goto = None;
        self.pending_disaster_start_sound = None;
        self.pending_disaster_start_siren = false;
        self.pending_disaster_extra_sounds.clear();
        self.pending_newspaper_music = None;
        self.mac_loop_scheduler.cancel_mac_earthquake_prelude();
        self.earthquake_shake_remaining = 0;
        self.pe_disaster_duration = 0;
        self.pe_hurricane_wind_remaining = 0;
        self.sound_effects_enabled =
            sound_effects_enabled_for_engine(&self.city, self.engine_fidelity);
        self.music_enabled = music_enabled_for_engine(&self.city, self.engine_fidelity);
        self.no_disasters_enabled =
            no_disasters_enabled_for_engine(&self.city, self.engine_fidelity);
        self.reset_zone_growth_for_city();
        self.balloon_help_enabled = false;
        self.balloon_help_line = None;
        self.traffic = traffic_system_for_city(&self.city, self.engine_fidelity);
        self.reset_traffic_redraw_phase();
        self.win95_overlay_sim.reset_for_city(&self.city);
        self.edit_map_generation_seed = MacToolboxRng::DEFAULT_SEED;
        self.edit_map_sliders = ui::EditMapSliderValues::default();
        self.edit_map_slider_drag = None;
        self.mode = AppMode::EditNewMap;
        persist_app_mode_transition(&mut self.city, self.mode, self.engine_fidelity);
        self.tool = EditTool::RaiseTerrain;
        self.show_grid = true;
        self.show_traffic = false;
        self.show_zone_overlay = false;
        self.show_underground = false;
        self.data_map_mode = CityDataMapMode::City;
        self.sync_edit_map_menu();
        self.invalidate_sprite_cache();
        self.city.mark_all_dirty();
        log::info!(
            "Edit Map: generated terrain canvas (base height {BLANK_MAP_BASE_HEIGHT}). \
             Shift+= raise, Shift+- lower, B water, drag to sculpt. \
             Load an existing .sc2 via File → Load City for a built city."
        );
        Ok(())
    }

    pub(super) fn toggle_edit_mode(&mut self, video: &sdl3::VideoSubsystem, window_id: u32) {
        if self.engine_fidelity.uses_win95() && self.mode == AppMode::CityView {
            if let Err(error) = self.new_win95_edit_map_from_city() {
                log::error!("Edit New Map failed: {error:#}");
            } else {
                self.update_window_title(video, window_id);
            }
            return;
        }
        self.cancel_edit_map_level_drag();
        self.cancel_edit_map_height_hold();
        self.prepare_founding_edit_map_exit();
        self.mode = match self.mode {
            AppMode::CityView => {
                self.tool = EditTool::RaiseTerrain;
                self.show_grid = true;
                self.show_traffic = false;
                self.show_zone_overlay = false;
                self.show_underground = false;
                self.data_map_mode = CityDataMapMode::City;
                self.reset_traffic_redraw_phase();
                log::info!(
                    "Edit Map: terrain only. Shift+= raise, Shift+- lower, B bulldoze. Drag to paint."
                );
                AppMode::EditNewMap
            }
            AppMode::EditNewMap => {
                self.tool = default_city_view_tool(self.engine_fidelity);
                self.show_traffic = true;
                self.show_underground = false;
                self.reset_traffic_redraw_phase();
                self.refresh_status_line();
                log::info!(
                    "City View: buildings visible. R road, B bulldoze, right-drag to paint."
                );
                AppMode::CityView
            }
        };
        persist_app_mode_transition(&mut self.city, self.mode, self.engine_fidelity);
        self.update_window_title(video, window_id);
        self.sync_edit_map_menu();
        self.finish_new_city_start();
        log::info!("mode: {:?}", self.mode);
    }

    pub(super) fn new_win95_edit_map_from_city(&mut self) -> Result<()> {
        // On repeat entry the PE controller's one-shot generation flag is
        // clear. 0x40e250 retains XTER/ALTM and tree IDs 6..12, clears
        // structures and underground, and masks XBIT to its water bits.
        let ocean = self.city.pe_dw_city_has_ocean();
        let river = self.city.pe_dw_city_has_river();
        let old_microsims: Vec<_> = (0..crate::city::MICROSIM_COUNT)
            .map(|index| self.city.microsim_at(index).unwrap_or_default())
            .collect();
        let old_overlays = self.city.traffic_overlays().unwrap_or_default().to_vec();
        let newspaper_extra = pe_misc_mirror_storage_active(&self.city, self.engine_fidelity)
            .then(|| {
                self.city
                    .misc_u32_at(super::city_options::MISC_NEWSPAPER_EXTRA_OFFSET)
            })
            .flatten();
        let mut terrain = Vec::with_capacity(CITY_TILES);
        let mut altm = Vec::with_capacity(CITY_TILES);
        let mut buildings = Vec::with_capacity(CITY_TILES);
        let mut bits = Vec::with_capacity(CITY_TILES);
        for x in 0..CITY_WIDTH {
            for y in 0..CITY_HEIGHT {
                terrain.push(self.city.terrain_at(x, y));
                altm.push(self.city.altm_at(x, y));
                let building = self.city.building_at(x, y);
                buildings.push(if (6..=12).contains(&building) {
                    building
                } else {
                    0
                });
                bits.push(self.city.tile_bits_at(x, y).map_or(0, |b| b.raw_bits() & 5));
            }
        }
        self.new_city_with_setup(None, None, None, false)?;
        self.city.set_misc_u32_at(EDIT_MAP_COAST_MISC_OFFSET, ocean);
        self.city.set_misc_u32_at(EDIT_MAP_RIVER_MISC_OFFSET, river);
        if let Some(value) = newspaper_extra {
            self.city
                .set_misc_u32_at(super::city_options::MISC_NEWSPAPER_EXTRA_OFFSET, value);
        }
        self.city
            .replace_edit_map_canvas_with_buildings(terrain, altm, buildings);
        for (index, value) in bits.into_iter().enumerate() {
            self.city.set_tile_bits(
                index / CITY_HEIGHT,
                index % CITY_HEIGHT,
                TileBits::new(value),
            );
        }
        initialize_new_city_microsim_planes(&mut self.city, self.engine_fidelity);
        self.city.restore_pe_microsim_backing(old_microsims);
        self.city.reset_pe_new_city_overlay_backing(&old_overlays);
        self.city.initialize_pe_new_city_microsims();
        Ok(())
    }

    pub(super) fn finish_edit_map_state(&mut self) {
        self.cancel_edit_map_level_drag();
        self.cancel_edit_map_height_hold();
        self.prepare_founding_edit_map_exit();
        self.finish_edit_map_after_charter();
    }

    pub(super) fn finish_edit_map_after_charter(&mut self) {
        self.mode = AppMode::CityView;
        persist_app_mode_transition(&mut self.city, self.mode, self.engine_fidelity);
        self.tool = default_city_view_tool(self.engine_fidelity);
        self.show_traffic = true;
        self.show_underground = false;
        self.reset_traffic_redraw_phase();
        self.refresh_status_line();
        self.sync_edit_map_menu();
        self.finish_new_city_start();
        log::info!("City View: buildings visible.");
    }

    pub(super) fn prepare_founding_edit_map_exit(&mut self) {
        if self.engine_fidelity.uses_win95()
            && self.mode == AppMode::EditNewMap
            && self.founding_newspaper_pending
        {
            // PE 0x42e250 runs the budget initializer when Done leaves the
            // new-map editor, before the new-city naming dialog appears.
            // Mode 0x0b also initializes the four neighbor economies in
            // 0x40e575..0x40e68f using the shared process CRT stream.
            self.city
                .pe_initialize_new_city_neighbors_40e250(&mut self.pe_process_crt);
            initialize_new_city_budget_rows(&mut self.city, self.engine_fidelity);
        }
    }

    pub(super) fn finish_edit_map(&mut self, video: &sdl3::VideoSubsystem, window_id: u32) {
        self.finish_edit_map_state();
        self.update_window_title(video, window_id);
    }

    /// Win95's Save City appends `.sc2` to an opened `.scn` path. Keep
    /// the loaded scenario and its runtime state intact while adopting the
    /// new city path only after a successful write.
    pub(super) fn save_current_city(
        &mut self,
        window_size: (u32, u32),
        pixel_scale: f32,
    ) -> Result<()> {
        let mut path = self.city.path.clone();
        if self.engine_fidelity.uses_win95()
            && self.city.kind == CityFileKind::WinScenario
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("scn"))
        {
            let mut name = path.as_os_str().to_os_string();
            name.push(".sc2");
            path = name.into();
        }
        self.save_city(&path, window_size, pixel_scale)
    }

    pub(super) fn save_city(
        &mut self,
        path: &Path,
        window_size: (u32, u32),
        pixel_scale: f32,
    ) -> Result<()> {
        // Calendar routing owns the city traffic map. The runtime buffer is
        // only authoritative for heuristic traffic when there is no map.
        if !self.city.has_traffic_density_map() {
            self.city
                .sync_traffic_from_slice(self.traffic.congestion_slice());
        }
        if self.engine_fidelity.uses_win95() {
            if let Some(value) =
                speed_misc_value_for_city(&self.city, self.engine_fidelity, self.traffic.speed())
            {
                persist_speed_misc_value_to_city(&mut self.city, value);
            }
            self.pe_growth_aggregate.write_saved(&mut self.city);
        }
        if self.engine_fidelity.uses_win95()
            && self.city.kind.is_win95()
            && self.camera_rotation != 0
        {
            let view = self.saved_pe_view_for_window(window_size, pixel_scale);
            let mut snapshot = self.city.clone();
            snapshot.pe_rotate_save_snapshot(self.camera_rotation);
            if let Some(view) = view {
                snapshot.set_saved_view(view);
            }
            snapshot.save_pe_city(path)?;
            self.city.adopt_pe_rotated_save(path.to_path_buf());
        } else if self.engine_fidelity.uses_win95() {
            self.persist_saved_pe_view(window_size, pixel_scale);
            self.city.save_pe_city(path)?;
        } else {
            if let Some((target, mode)) = self.saved_mac_view_for_window(window_size, pixel_scale) {
                self.city.set_mac_state_misc_u32_at(0x1010, target);
                self.city.set_mac_state_misc_u32_at(0x1014, mode);
            }
            self.city.save(path)?;
        }
        self.update_mac_name_after_save();
        Ok(())
    }

    /// The PE's Save As uses the chosen filename stem as the city name.
    pub(super) fn save_city_as(
        &mut self,
        path: &Path,
        window_size: (u32, u32),
        pixel_scale: f32,
    ) -> Result<()> {
        let previous_name = self.city.name.clone();
        if self.engine_fidelity.uses_win95()
            && let Some(stem) = path.file_stem().and_then(|value| value.to_str())
        {
            self.city.name = normalize_new_city_name(stem, true);
        }
        if let Err(error) = self.save_city(path, window_size, pixel_scale) {
            self.city.name = previous_name;
            return Err(error);
        }
        Ok(())
    }

    /// CODE 4 commits the chosen Mac filename to the active city name only
    /// after a successful save. Provider-based saves call this on completion.
    pub(super) fn update_mac_name_after_save(&mut self) {
        if !self.engine_fidelity.uses_win95() && self.city.kind == CityFileKind::MacCity {
            set_mac_loaded_city_name(&mut self.city);
            self.refresh_status_line();
        }
    }

    /// Serialize a snapshot for a provider without changing the active city's
    /// path, modified flag, or dirty render tiles if the user later cancels.
    #[cfg(any(target_os = "ios", test))]
    pub(super) fn city_save_snapshot(&self, window_size: (u32, u32), pixel_scale: f32) -> City {
        let mut snapshot = self.city.clone();
        if self.engine_fidelity.uses_win95() {
            if let Some(value) =
                speed_misc_value_for_city(&snapshot, self.engine_fidelity, self.traffic.speed())
            {
                persist_speed_misc_value_to_city(&mut snapshot, value);
            }
            self.pe_growth_aggregate.write_saved(&mut snapshot);
        }
        if !snapshot.has_traffic_density_map() {
            snapshot.sync_traffic_from_slice(self.traffic.congestion_slice());
        }
        if self.engine_fidelity.uses_win95()
            && snapshot.kind.is_win95()
            && self.camera_rotation != 0
        {
            snapshot.pe_rotate_save_snapshot(self.camera_rotation);
        }
        if self.engine_fidelity.uses_win95() {
            snapshot.persist_pe_tile_census_for_save();
        }
        if self.engine_fidelity.uses_win95() {
            if let Some(view) = self.saved_pe_view_for_window(window_size, pixel_scale) {
                snapshot.set_saved_view(view);
            }
        } else if let Some((target, mode)) =
            self.saved_mac_view_for_window(window_size, pixel_scale)
        {
            snapshot.set_mac_state_misc_u32_at(0x1010, target);
            snapshot.set_mac_state_misc_u32_at(0x1014, mode);
        }
        snapshot
    }

    pub(super) fn load_city(
        &mut self,
        path: &Path,
        window_size: (u32, u32),
        pixel_scale: f32,
    ) -> Result<()> {
        let city = City::load(path).with_context(|| format!("loading city {}", path.display()))?;
        self.load_city_session(city, window_size, pixel_scale, false)
    }

    pub(super) fn load_confirmed_classic_cty(
        &mut self,
        path: &Path,
        window_size: (u32, u32),
        pixel_scale: f32,
    ) -> Result<()> {
        anyhow::ensure!(
            self.engine_fidelity.uses_win95(),
            "Classic CTY import requires Win95 fidelity"
        );
        let city = super::classic_cty_import::load_classic_cty(
            path,
            &mut self.pe_process_crt,
            &mut self.pe_process_game_rand,
        )
        .with_context(|| format!("importing Classic CTY {}", path.display()))?;
        self.load_city_session(city, window_size, pixel_scale, false)
    }

    pub(super) fn load_win_scenario(
        &mut self,
        path: &Path,
        window_size: (u32, u32),
        pixel_scale: f32,
    ) -> Result<()> {
        let city =
            City::load(path).with_context(|| format!("loading scenario {}", path.display()))?;
        self.load_city_session(city, window_size, pixel_scale, true)
    }

    pub(super) fn load_mac_scenario(
        &mut self,
        path: &Path,
        window_size: (u32, u32),
        pixel_scale: f32,
    ) -> Result<()> {
        anyhow::ensure!(
            !self.engine_fidelity.uses_win95(),
            "Mac fidelity is required"
        );
        let scenario = crate::mac_scenario::MacScenario::read(path)
            .context("missing or unsupported Mac scenario resource fork")?;
        anyhow::ensure!(
            mac_scenario_action_supported(scenario.start.action),
            "Mac scenario opening action {:#x} is not implemented",
            scenario.start.action
        );
        let mut city = City::load(path)?;
        anyhow::ensure!(city.kind == CityFileKind::MacCity, "expected Mac city data");
        city.initialize_mac_scenario(scenario.start);

        city.path = scenario_save_path(path, "city")?;
        self.load_city_session(city, window_size, pixel_scale, false)?;
        self.mac_loop_scheduler
            .load_scenario_point(scenario.start.action, scenario.start.point);
        Ok(())
    }

    fn prepare_pe_disaster_on_city_open(&mut self, open_mode: u16) {
        if !self.engine_fidelity.uses_win95() || open_mode != CITY_MODE_GAMEPLAY as u16 {
            return;
        }
        if self.city.pe_scenario_active() {
            if !self.queue_loaded_pe_scenario_disaster() {
                return;
            }
        } else {
            // Ordinary MISC restores the selector only. The process Point starts
            // at (0, 0) and survives the pre-open reset at 0x40e160.
            self.pe_idle_scheduler
                .pending_disaster_point
                .get_or_insert((0, 0));
        }
        // The mode-1 controller calls this after the service rebuild. Idle
        // still owns admission of any queued disaster.
        self.maybe_queue_pe_monthly_condition_newspaper_story();
        self.queue_pe_monthly_disaster_if_due();
    }

    fn load_city_session(
        &mut self,
        mut city: City,
        window_size: (u32, u32),
        pixel_scale: f32,
        scenario_open: bool,
    ) -> Result<()> {
        if self.engine_fidelity.uses_win95() {
            city.prepare_pe_fidelity_from_saved_city();
            city.inherit_pe_graph_calendar_words(&self.city);
            // The Win95 engine owns this count regardless of the saved-city layout.
            pe_rebuild_w_city_developed_tiles_46ab56(&mut city);
            city.hydrate_pe_attitude_scores_from_xgrp();
            city.recompute_graph_maxima_on_load(false);
            city.set_pe_mayor_approval(self.city.pe_mayor_approval());
            if !city.adopt_saved_pe_newspaper_tables() {
                city.install_pe_newspaper_tables(
                    self.city
                        .pe_newspaper_tables()
                        .unwrap_or_else(default_pe_newspaper_tables),
                );
            }
        } else {
            set_mac_loaded_city_name(&mut city);
            city.prepare_mac_fidelity_from_saved_city();
            city.recompute_graph_maxima_on_load(true);
            prepare_mac_win_scenario(&mut city)?;
            city.inherit_mac_newspaper_state(&self.city);
            // The SCDH open clears the previous city through CODE 3 export
            // 143. Its neighbor setup takes 20 QuickDraw words and the CODE 7
            // newspaper reset takes 122. Loaded MISC replaces the reset rows.
            for _ in 0..MAC_NEIGHBOR_SETUP_DRAWS {
                self.mac_process_rng.random_u16();
            }
            shuffle_mac_newspaper_tables(&mut self.mac_process_rng);
        }
        city.set_pe_scenario_active(self.engine_fidelity.uses_win95() && scenario_open);
        let game_clock = game_clock_from_city(&city);
        // The Win95 CRT `rand()` state is per-thread process state, initialized
        // by the first city view after the title choice. Later city opens do not
        // restart that stream; city-derived initialization here would rewind it.
        let pe_process_crt = if self.engine_fidelity.uses_win95() {
            let mut crt = self.pe_process_crt;
            // The ordinary and scenario open controllers run the neighbor
            // reset before reading the saved MISC rows.
            City::pe_sample_city_reset_neighbors_40e250(&mut crt);
            crt
        } else {
            init_pe_process_crt(&city, game_clock)
        };
        ensure_default_city_options_for_engine(&mut city, self.engine_fidelity);
        // PE Game_Random reads/writes process-global state at `0x4CDB7C`, which
        // is absent from city saves. No city-open reset has been established;
        // preserve the live stream instead of inventing one from the new city.
        let pe_process_lfsr = if self.engine_fidelity.uses_win95() {
            self.pe_process_lfsr
        } else {
            init_pe_process_lfsr(&city, game_clock)
        };
        if self.engine_fidelity.uses_win95() {
            // PE File → Open `FUN_004300E0` rebuilds tech unlocks at `0x430236`
            // after loading the saved city. The UI cache is process state, so
            // restore it from this city's technology-year schedule each open.
            let _ = city.pe_rebuild_tech_unlock_mask_46a0be(ordinance_flags_for_city(&city));
        }
        // Mac export 201's app-owned A5-8 stream is not city state; leave
        // `mac_game_rng` untouched across an ordinary city open as well.
        if self.engine_fidelity.uses_win95() || !mac_scenario_action_active(&city) {
            city.clear_legacy_dispatch_actor_proxies();
        }
        log::info!(
            "loaded city {} from {}{} (compass={}, camera_rotation={}, saved_rotation={}, saved_view={:?})",
            city.name,
            city.path.display(),
            if city.has_traffic_density_map() {
                " (XTRF traffic density)"
            } else {
                " (no XTRF — heuristic traffic)"
            },
            city.rotation(),
            city.rotation(),
            city.saved_rotation(),
            city.saved_view(),
        );
        self.close_tool_menu();
        self.close_modal_dialogs();
        self.cancel_edit_map_level_drag();
        self.cancel_edit_map_height_hold();
        self.cancel_pe_suspended_city_work();
        self.city = city.clone();
        let pe_open_mode = pe_saved_city_open_mode(&city);
        let mac_map_editor = self.engine_fidelity == EngineFidelity::Mac68k
            && city.mac_state_misc_u32_at(MISC_CITY_MODE_OFFSET) == Some(CITY_MODE_EDIT_MAP);
        let map_editor = mac_map_editor
            || (self.engine_fidelity.uses_win95() && pe_open_mode == CITY_MODE_EDIT_MAP as u16);
        self.founding_newspaper_pending = mac_map_editor;
        self.mac_loop_scheduler.pending_action_point = None;
        self.mac_loop_scheduler.january_budget_review_pending = false;
        self.mac_loop_scheduler.january_budget_review_started_at = None;
        self.mac_loop_scheduler.notice = None;
        self.mac_loop_scheduler.set_viewport_size(window_size);
        self.auto_goto_enabled = auto_goto_enabled_for_engine(&city, self.engine_fidelity);
        self.pending_disaster_auto_goto = None;
        self.pending_disaster_start_sound = None;
        self.pending_disaster_start_siren = false;
        self.pending_disaster_extra_sounds.clear();
        self.pending_newspaper_music = None;
        self.mac_loop_scheduler.cancel_mac_earthquake_prelude();
        self.earthquake_shake_remaining = 0;
        self.pe_disaster_duration = 0;
        self.pe_hurricane_wind_remaining = 0;
        self.sound_effects_enabled = sound_effects_enabled_for_engine(&city, self.engine_fidelity);
        self.music_enabled = music_enabled_for_engine(&city, self.engine_fidelity);
        self.no_disasters_enabled = no_disasters_enabled_for_engine(&city, self.engine_fidelity);
        self.reset_zone_growth_for_city();
        self.balloon_help_enabled = false;
        self.balloon_help_line = None;
        self.camera_rotation = city.rotation();
        self.traffic = traffic_system_for_city(&city, self.engine_fidelity);
        self.reset_traffic_redraw_phase();
        self.win95_overlay_sim.reset_for_city(&city);
        self.game_clock = game_clock;
        self.pe_process_crt = pe_process_crt;
        self.pe_process_lfsr = pe_process_lfsr;
        self.bypass_growth_trip_gate = false;
        self.scenario_start_clock = scenario_start_clock_for_city(&city, self.game_clock);
        self.announced_scenario_outcome = None;
        self.announced_bankruptcy = false;
        self.bankruptcy_dialog_pending = false;
        self.game_over_leaves_city = false;
        self.query_is_inspect = false;
        self.mode = if map_editor {
            AppMode::EditNewMap
        } else {
            AppMode::CityView
        };
        persist_app_mode_transition(&mut self.city, self.mode, self.engine_fidelity);
        self.tool = if map_editor {
            EditTool::RaiseTerrain
        } else {
            default_city_view_tool(self.engine_fidelity)
        };
        self.show_traffic = !map_editor;
        if map_editor {
            self.show_grid = true;
        }
        self.show_underground = false;
        self.city_info_dialog = if self.engine_fidelity.uses_win95() && !city.pe_scenario_active() {
            None
        } else {
            loaded_city_info_dialog_for_city(&city)
        };
        self.rebuild_services_after_city_open();
        if self.engine_fidelity == EngineFidelity::Mac68k && self.mode == AppMode::CityView {
            // CODE 4's document-open path invokes CODE 7 export 231 once
            // with the restored city's age, difficulty and disaster option.
            self.run_mac_disaster_chooser();
        }
        self.prepare_pe_disaster_on_city_open(pe_open_mode);
        self.refresh_status_line();
        self.sync_edit_map_menu();
        mac_menu::set_game_speed(self.traffic.speed());
        self.invalidate_sprite_cache();
        self.city.mark_all_dirty();
        self.fit_map(window_size, pixel_scale);
        self.restore_saved_city_view(window_size, pixel_scale);
        Ok(())
    }
}

#[cfg(test)]
mod classic_cty_confirmation_tests {
    use super::*;

    #[test]
    fn classic_city_open_requires_the_explicitly_confirmed_loader() {
        let path = std::env::temp_dir().join(format!(
            "citygame-classic-cty-session-{}.cty",
            std::process::id()
        ));
        std::fs::write(
            &path,
            vec![0; crate::city::classic_cty::CLASSIC_CTY_FILE_LEN],
        )
        .unwrap();

        let original = City::new_blank("/tmp/classic-cty-original.sc2", "Original").unwrap();
        let mut state = crate::app::tests::test_state(original);
        state.engine_fidelity = EngineFidelity::Win95;
        assert!(state.load_city(&path, (800, 600), 1.0).is_err());
        assert_eq!(state.city.name, "Original");

        state
            .load_confirmed_classic_cty(&path, (800, 600), 1.0)
            .unwrap();
        assert_eq!(state.city.name, path.file_stem().unwrap().to_str().unwrap());
        assert_eq!(
            state.city.saved_date(),
            Some(crate::city::CityDate {
                year: 1900,
                month: 1
            })
        );
        let _ = std::fs::remove_file(path);
    }
}
