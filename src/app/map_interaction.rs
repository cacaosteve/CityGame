//! Map painting, drag application, and gesture transitions through existing tools.
//!
//! Mouse and touch share tool workers while their callers retain input flags,
//! modal/palette routing, and panning behavior. Tool/mode/shift gates, drag order,
//! placement sounds, neighbor confirmations, and held-tool cleanup are preserved.

use super::nature_tools::play_nature_placement_sound;
use super::network::{
    network_kind_for_tool, network_placement_sound, show_highway_neighbor_link_confirmation,
    show_rail_neighbor_link_confirmation, show_road_neighbor_link_confirmation,
};
use super::tool_controller::one_click_placement_sound;
use super::underground::{underground_kind_for_tool, underground_placement_sound};
use super::{
    PlacementSound, ViewerState, play_placement_sound, zone_id_for_tool, zone_placement_sound,
};
use crate::city::AppMode;
use crate::touch_input::MapTouchAction;
use crate::ui::EditTool;
use glam::Vec2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MapInteractionFeedback {
    UpdateTitle,
    StartSignInput,
    PlaySound(PlacementSound),
    /// Win95 `AfxMessageBox` refusal (string resources `0x107`/`0x108`).
    ShowMessage(&'static str),
}

/// Win95 `AfxMessageBox` (MB_OK) for the executable's string resources.
pub(super) fn show_win95_message(window: &sdl3::video::Window, text: &str) {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let _ = sdl3::messagebox::show_simple_message_box(
        sdl3::messagebox::MessageBoxFlag::INFORMATION,
        "SimCity 2000",
        text,
        window,
    );
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let _ = (window, text);
}

/// Win95 `MessageBox(MB_YESNO)`; true for IDYES.
pub(super) fn ask_win95_yes_no(window: &sdl3::video::Window, text: &str) -> bool {
    use sdl3::messagebox::{
        ButtonData, ClickedButton, MessageBoxButtonFlag, MessageBoxFlag, show_message_box,
    };
    let buttons = [
        ButtonData {
            flags: MessageBoxButtonFlag::RETURNKEY_DEFAULT,
            button_id: 6,
            text: "Yes",
        },
        ButtonData {
            flags: MessageBoxButtonFlag::ESCAPEKEY_DEFAULT,
            button_id: 7,
            text: "No",
        },
    ];
    match show_message_box(
        MessageBoxFlag::empty(),
        &buttons,
        "SimCity 2000",
        text,
        window,
        None,
    ) {
        Ok(ClickedButton::CustomButton(button)) => button.button_id == 6,
        Ok(ClickedButton::CloseButton) => false,
        Err(error) => {
            log::warn!("could not show Win95 Yes/No prompt: {error}");
            false
        }
    }
}

fn apply_map_feedback(
    state: &ViewerState,
    effect: MapInteractionFeedback,
    video: &sdl3::VideoSubsystem,
    window: &sdl3::video::Window,
    sound: Option<&crate::audio::SoundPlayer>,
) {
    match effect {
        MapInteractionFeedback::UpdateTitle => state.update_window_title(video, window.id()),
        MapInteractionFeedback::StartSignInput => video.text_input().start(window),
        MapInteractionFeedback::PlaySound(effect) => {
            play_placement_sound(state.sound_effects_player(sound), effect);
        }
        MapInteractionFeedback::ShowMessage(text) => show_win95_message(window, text),
    }
}

pub(super) fn apply_map_touch_action(
    action: MapTouchAction,
    state: &mut ViewerState,
    painting: &mut bool,
    paint_tile: &mut Option<(usize, usize)>,
    dragging: &mut bool,
    shift_down: bool,
    video: &sdl3::VideoSubsystem,
    window: &sdl3::video::Window,
    sound: Option<&crate::audio::SoundPlayer>,
    window_size: (u32, u32),
    pixel_scale: f32,
) {
    match action {
        MapTouchAction::ToolTap { screen } | MapTouchAction::BeginPaint { screen } => {
            let mut next_painting = false;
            let mut next_tile = None;
            handle_map_left_pointer_down(
                state,
                screen,
                window_size,
                pixel_scale,
                &mut next_painting,
                &mut next_tile,
                shift_down,
                false,
                false,
                video,
                window,
                sound,
            );
            *painting = next_painting;
            *paint_tile = next_tile;
            *dragging = false;
        }
        MapTouchAction::PaintMove { screen } => {
            update_map_paint_pointer_motion(
                state,
                screen,
                window_size,
                pixel_scale,
                *painting,
                paint_tile,
                shift_down,
                video,
                window,
            );
        }
        MapTouchAction::EndPaint => {
            if *painting {
                finish_map_left_pointer_up(state, paint_tile, shift_down, video, window, sound);
            }
            *painting = false;
            *dragging = false;
        }
        MapTouchAction::Pan { delta } => {
            if !*painting {
                state.camera += delta;
            }
        }
        MapTouchAction::Pinch { factor, anchor } => {
            if *painting {
                finish_map_left_pointer_up(state, paint_tile, shift_down, video, window, sound);
                *painting = false;
            }
            state.zoom_by_at(factor, anchor, window_size, pixel_scale);
            *dragging = false;
        }
    }
}

/// Shared left-pointer map interaction for mouse and touch (place / bulldoze / dispatch / …).
pub(super) fn handle_map_left_pointer_down(
    state: &mut ViewerState,
    screen: Vec2,
    window_size: (u32, u32),
    pixel_scale: f32,
    painting: &mut bool,
    paint_tile: &mut Option<(usize, usize)>,
    shift_down: bool,
    ctrl_down: bool,
    option_down: bool,
    video: &sdl3::VideoSubsystem,
    window: &sdl3::video::Window,
    sound: Option<&crate::audio::SoundPlayer>,
) {
    if begin_view_press(state, screen, window_size, pixel_scale) {
        *painting = false;
        *paint_tile = None;
        return;
    }
    if begin_mac_option_center(
        state,
        screen,
        window_size,
        pixel_scale,
        shift_down || ctrl_down,
        option_down,
        |state, effect| apply_map_feedback(state, effect, video, window, sound),
    ) {
        *painting = false;
        *paint_tile = None;
        return;
    }
    begin_map_pointer_interaction_with_modifiers(
        state,
        screen,
        window_size,
        pixel_scale,
        painting,
        paint_tile,
        shift_down,
        ctrl_down,
        |state, effect| apply_map_feedback(state, effect, video, window, sound),
    );
}

/// City and terrain views: presses on the scroll bars go to them. On Win95
/// the view's own `0x4106c0` then drops the press armed by the shortcut menu
/// (`[+0x10c]`) and ignores its size-box rect `+0xe8` before any tool runs.
/// Returns whether the press was taken.
pub(super) fn begin_view_press(
    state: &mut ViewerState,
    screen: Vec2,
    window_size: (u32, u32),
    pixel_scale: f32,
) -> bool {
    if !matches!(state.mode, AppMode::CityView | AppMode::EditNewMap) {
        return false;
    }
    state.begin_pe_scrollbar_press(screen, window_size, pixel_scale)
        || (state.engine_fidelity.uses_win95()
            && std::mem::take(&mut state.pe_skip_next_view_click))
}

/// Mac map presses replace the selected tool with the Option centring path.
/// The city loop `FUN_00002cb2` tests Option, then Shift, then the B key (later
/// wins); the terrain-editor loop `FUN_0000810e` tests only Option.
/// Returns whether it took the press.
pub(super) fn begin_mac_option_center(
    state: &mut ViewerState,
    screen: Vec2,
    window_size: (u32, u32),
    pixel_scale: f32,
    city_override_down: bool,
    option_down: bool,
    mut feedback: impl FnMut(&ViewerState, MapInteractionFeedback),
) -> bool {
    if !option_down
        || state.engine_fidelity.uses_win95()
        || match state.mode {
            AppMode::CityView => city_override_down,
            AppMode::EditNewMap => false,
            _ => true,
        }
    {
        return false;
    }
    state.close_tool_menu();
    state.end_mac_option_center();
    if state.step_mac_option_center(screen, window_size, pixel_scale) {
        feedback(
            state,
            MapInteractionFeedback::PlaySound(PlacementSound::CenterHelicopter),
        );
    }
    true
}

/// One pass of the held Option loop (`_StillDown` in `FUN_00002cb2`):
/// re-pick under the pointer, which keeps scrolling until the clamp holds it.
pub(super) fn tick_mac_option_center(
    state: &mut ViewerState,
    held: bool,
    screen: Vec2,
    window_size: (u32, u32),
    pixel_scale: f32,
    mut feedback: impl FnMut(&ViewerState, MapInteractionFeedback),
) -> bool {
    if !state.mac_option_center_active() {
        return false;
    }
    if !held {
        state.end_mac_option_center();
        return false;
    }
    let before = state.camera;
    if state.step_mac_option_center(screen, window_size, pixel_scale) {
        feedback(
            state,
            MapInteractionFeedback::PlaySound(PlacementSound::CenterHelicopter),
        );
    }
    state.camera != before
}

#[allow(clippy::too_many_arguments)]
pub(super) fn tick_mac_option_center_with_feedback(
    state: &mut ViewerState,
    held: bool,
    screen: Vec2,
    window_size: (u32, u32),
    pixel_scale: f32,
    video: &sdl3::VideoSubsystem,
    window: &sdl3::video::Window,
    sound: Option<&crate::audio::SoundPlayer>,
) -> bool {
    tick_mac_option_center(
        state,
        held,
        screen,
        window_size,
        pixel_scale,
        |state, effect| apply_map_feedback(state, effect, video, window, sound),
    )
}

/// The caller chooses whether painting starts fresh (touch) or is retained (mouse).
/// Feedback runs immediately at the original point in the tool operation.
pub(super) fn begin_map_pointer_interaction(
    state: &mut ViewerState,
    screen: Vec2,
    window_size: (u32, u32),
    pixel_scale: f32,
    painting: &mut bool,
    paint_tile: &mut Option<(usize, usize)>,
    shift_down: bool,
    feedback: impl FnMut(&ViewerState, MapInteractionFeedback),
) {
    begin_map_pointer_interaction_with_modifiers(
        state,
        screen,
        window_size,
        pixel_scale,
        painting,
        paint_tile,
        shift_down,
        false,
        feedback,
    );
}

/// Win95 city clicks pass `WM_LBUTTONDOWN` flags to dispatcher `0x43f220`,
/// which runs command 16 (Query) for `MK_SHIFT` and command 0 sub-mode 0
/// (Bulldoze) for `MK_CONTROL` in place of the selected command. On Mac,
/// `ctrl_down` carries the B key: `FUN_00002cb2` tests Shift (slot 16), then
/// key code `0x0b` (slot 0, Bulldozer sub-tool `fffff10c = 0`), later winning.
#[allow(clippy::too_many_arguments)]
pub(super) fn begin_map_pointer_interaction_with_modifiers(
    state: &mut ViewerState,
    screen: Vec2,
    window_size: (u32, u32),
    pixel_scale: f32,
    painting: &mut bool,
    paint_tile: &mut Option<(usize, usize)>,
    shift_down: bool,
    ctrl_down: bool,
    mut feedback: impl FnMut(&ViewerState, MapInteractionFeedback),
) {
    state.close_tool_menu();
    let mac = !state.engine_fidelity.uses_win95();
    if state.mode == AppMode::CityView && (shift_down || ctrl_down) {
        let borrowed = if shift_down && !(mac && ctrl_down) {
            EditTool::Query
        } else {
            EditTool::Bulldoze
        };
        if state.tool != borrowed {
            state.pe_modifier_tool_restore.get_or_insert(state.tool);
            state.tool = borrowed;
        }
    }
    state.update_hover_tile(screen, window_size, pixel_scale);
    // `MK_CONTROL` writes sub-mode `[0x4cc950] = 0` and only the normal exit
    // restores it; an off-map press leaves the Bulldozer on Demolish/Clear.
    // Mac never restores `fffff10c`, so the reset holds on every B press.
    if (state.hover_tile.is_none() || mac)
        && state.mode == AppMode::CityView
        && ctrl_down
        && (mac || !shift_down)
        && let Some(restore) = state.pe_modifier_tool_restore.as_mut()
        && (matches!(
            restore,
            EditTool::LevelTerrain
                | EditTool::RaiseTerrain
                | EditTool::LowerTerrain
                | EditTool::DeZone
        ) || (mac && *restore == EditTool::SpreadTerrain))
    {
        *restore = EditTool::Bulldoze;
    }
    *paint_tile = None;
    // `FUN_00002cb2` reaches slot 0 only for an on-map tile.
    state.mac_bulldozer_hold = mac
        && state.mode == AppMode::CityView
        && state.hover_tile.is_some()
        && matches!(
            state.tool,
            EditTool::Bulldoze
                | EditTool::LevelTerrain
                | EditTool::RaiseTerrain
                | EditTool::LowerTerrain
                | EditTool::DeZone
        );
    if state.mac_bulldozer_hold
        && let Some(tile) = state.hover_tile
    {
        state.begin_mac_bulldozer_actor_hold(tile);
    }
    if state.mode == AppMode::EditNewMap {
        if state.edit_map_sampled_height_tool() {
            *painting = state.begin_edit_map_height_hold();
            *paint_tile = state.hover_tile;
        } else if state.tool == EditTool::StretchTerrain {
            *painting = state.begin_edit_map_stretch_drag(screen, window_size, pixel_scale);
        } else if state.tool == EditTool::LevelTerrain {
            *painting = state.begin_edit_map_level_drag(screen, window_size, pixel_scale);
        } else {
            *painting = true;
            state.apply_tool_at_with_shift(screen, window_size, pixel_scale, shift_down);
            *paint_tile = state.hover_tile;
        }
    } else if state.mode == AppMode::CityView && state.tool == EditTool::Query {
        state.inspect_tile_at(screen, window_size, pixel_scale);
        feedback(state, MapInteractionFeedback::UpdateTitle);
        if state.sign_dialog.is_some() {
            feedback(state, MapInteractionFeedback::StartSignInput);
        }
    } else if state.mode == AppMode::CityView && state.tool == EditTool::Center {
        if let Some((tile_x, tile_y)) = state.hover_tile {
            if state.city.pe_center_tool_downs_helicopter(tile_x, tile_y) {
                feedback(
                    state,
                    MapInteractionFeedback::PlaySound(PlacementSound::CenterHelicopter),
                );
            }
            state.center_view_on_tile(tile_x, tile_y, window_size, pixel_scale);
            feedback(
                state,
                MapInteractionFeedback::PlaySound(PlacementSound::Center),
            );
        }
    } else if state.mode == AppMode::CityView && zone_id_for_tool(state.tool).is_some() {
        if let Some((tile_x, tile_y)) = state.hover_tile
            && let Some(zone_id) = zone_id_for_tool(state.tool)
        {
            *painting = true;
            state.begin_zone_drag(tile_x, tile_y, zone_id);
        }
    } else if state.mode == AppMode::CityView && network_kind_for_tool(state.tool).is_some() {
        if !shift_down
            && let Some((tile_x, tile_y)) = state.hover_tile
            && let Some(kind) = network_kind_for_tool(state.tool)
        {
            *painting = true;
            state.begin_network_drag(tile_x, tile_y, kind);
        }
    } else if state.mode == AppMode::CityView && underground_kind_for_tool(state.tool).is_some() {
        if !shift_down
            && let Some((tile_x, tile_y)) = state.hover_tile
            && let Some(kind) = underground_kind_for_tool(state.tool)
        {
            *painting = true;
            state.begin_underground_drag(tile_x, tile_y, kind);
        }
    } else if state.mode == AppMode::CityView && state.tool == EditTool::Highway {
        if !shift_down && let Some((tile_x, tile_y)) = state.hover_tile {
            *painting = true;
            state.begin_highway_drag(tile_x, tile_y);
        }
    } else if state.mode == AppMode::CityView
        && matches!(
            state.tool,
            EditTool::RaiseTerrain
                | EditTool::LowerTerrain
                | EditTool::LevelTerrain
                | EditTool::StretchTerrain
                | EditTool::SpreadTerrain
        )
    {
        if !shift_down && let Some((tile_x, tile_y)) = state.hover_tile {
            *painting = true;
            state.begin_terrain_drag(tile_x, tile_y);
        }
    } else if state.mode == AppMode::CityView
        && matches!(state.tool, EditTool::Trees | EditTool::Water)
    {
        if let Some((tile_x, tile_y)) = state.hover_tile {
            *painting = true;
            state.begin_nature_drag_with_shift(tile_x, tile_y, state.tool, shift_down);
        }
    } else if state.mode == AppMode::CityView && state.tool == EditTool::Forest {
        *painting = true;
        let placed = state.apply_tool_at_with_shift(screen, window_size, pixel_scale, shift_down);
        *paint_tile = state.hover_tile;
        if placed && let Some(effect) = one_click_placement_sound(state.tool) {
            feedback(state, MapInteractionFeedback::PlaySound(effect));
        }
    } else if let Some(message) = (state.mode == AppMode::CityView && state.tool == EditTool::Sign)
        .then(|| state.tile_at_screen(screen, window_size, pixel_scale))
        .flatten()
        .and_then(|(tile_x, tile_y)| state.win95_sign_refusal(tile_x, tile_y))
    {
        *painting = true;
        feedback(state, MapInteractionFeedback::ShowMessage(message));
    } else {
        *painting = true;
        let placed = state.apply_tool_at(screen, window_size, pixel_scale);
        *paint_tile = state.hover_tile;
        if state.sign_dialog.is_some() {
            feedback(state, MapInteractionFeedback::StartSignInput);
        }
        for effect in one_click_sounds(state, placed).unwrap_or_default() {
            feedback(state, MapInteractionFeedback::PlaySound(effect));
        }
    }
    if !*painting || state.tool == EditTool::Query {
        state.restore_pe_modifier_tool();
    }
}

pub(super) fn update_map_paint_pointer_motion(
    state: &mut ViewerState,
    screen: Vec2,
    window_size: (u32, u32),
    pixel_scale: f32,
    painting: bool,
    paint_tile: &mut Option<(usize, usize)>,
    shift_down: bool,
    video: &sdl3::VideoSubsystem,
    window: &sdl3::video::Window,
) {
    move_map_pointer_interaction(
        state,
        screen,
        window_size,
        pixel_scale,
        painting,
        paint_tile,
        shift_down,
        |state, effect| apply_map_feedback(state, effect, video, window, None),
    );
}

pub(super) fn move_map_pointer_interaction(
    state: &mut ViewerState,
    screen: Vec2,
    window_size: (u32, u32),
    pixel_scale: f32,
    painting: bool,
    paint_tile: &mut Option<(usize, usize)>,
    shift_down: bool,
    mut feedback: impl FnMut(&ViewerState, MapInteractionFeedback),
) {
    state.update_hover_tile(screen, window_size, pixel_scale);
    if !painting {
        return;
    }
    if state.zone_drag_active() {
        state.update_zone_drag_at(screen, window_size, pixel_scale);
        state.refresh_status_line();
        feedback(state, MapInteractionFeedback::UpdateTitle);
    } else if state.network_drag_active() {
        state.update_network_drag_at(screen, window_size, pixel_scale);
        state.refresh_status_line();
        feedback(state, MapInteractionFeedback::UpdateTitle);
    } else if state.underground_drag_active() {
        state.update_underground_drag_at(screen, window_size, pixel_scale);
        state.refresh_status_line();
        feedback(state, MapInteractionFeedback::UpdateTitle);
    } else if state.highway_drag_active() {
        state.update_highway_drag_at(screen, window_size, pixel_scale);
        state.refresh_status_line();
        feedback(state, MapInteractionFeedback::UpdateTitle);
    } else if state.terrain_drag_active() {
        state.update_terrain_drag_at(screen, window_size, pixel_scale);
        state.refresh_status_line();
        feedback(state, MapInteractionFeedback::UpdateTitle);
    } else if state.edit_map_stretch_drag_active() {
        state.update_edit_map_stretch_drag_at(screen.y);
        state.refresh_status_line();
        feedback(state, MapInteractionFeedback::UpdateTitle);
    } else if state.edit_map_level_drag_active() {
        state.update_edit_map_level_drag();
        state.refresh_status_line();
        feedback(state, MapInteractionFeedback::UpdateTitle);
    } else if state.nature_drag_active() {
        state.update_nature_drag_at(screen, window_size, pixel_scale);
        state.refresh_status_line();
        feedback(state, MapInteractionFeedback::UpdateTitle);
    } else if state.mode == AppMode::EditNewMap {
        if let Some(tile) = state.hover_tile {
            let (_, next_tile) = state.paint_edit_map_tool_drag_to(*paint_tile, tile, shift_down);
            *paint_tile = next_tile;
        }
    } else if state.mode == AppMode::CityView {
        if let Some(tile) = state.hover_tile {
            // Mac `FUN_00002cb2` (`0x2d58`) and PE `0x410640` rerun the
            // command only when the held pointer enters a new tile, and each
            // run requests the command's success or Error sound.
            let has_sounds = one_click_sounds(state, true).is_some();
            if has_sounds && *paint_tile == Some(tile) {
                return;
            }
            let previous_tile = *paint_tile;
            let (applied, next_tile) = state.paint_city_tool_drag_to(previous_tile, tile);
            state.move_mac_bulldozer_actor_hold(previous_tile, tile);
            *paint_tile = next_tile;
            for effect in one_click_sounds(state, applied > 0).unwrap_or_default() {
                feedback(state, MapInteractionFeedback::PlaySound(effect));
            }
        }
    }
}

fn finish_map_left_pointer_up(
    state: &mut ViewerState,
    paint_tile: &mut Option<(usize, usize)>,
    shift_down: bool,
    video: &sdl3::VideoSubsystem,
    window: &sdl3::video::Window,
    sound: Option<&crate::audio::SoundPlayer>,
) {
    release_map_tools(state, shift_down, window, sound);
    *paint_tile = None;
    state.release_palette_button();
    state.update_window_title(video, window.id());
}

/// Sounds for one run of a one-click command at the pointer tile.
pub(super) fn one_click_sounds(state: &ViewerState, placed: bool) -> Option<Vec<PlacementSound>> {
    let on_map = state.hover_tile.is_some();
    if state.engine_fidelity.uses_win95() {
        let effect = one_click_placement_sound(state.tool)?;
        if state.pending_win95_tunnel_quote.is_some() {
            // The tunnel worker returns to the dispatcher only after its
            // Yes/No quote; the runtime plays the result's sound then.
            return Some(Vec::new());
        }
        // PE commands 2-7 and 12-14 play `0x1f5` when their worker fails.
        return Some(match (placed, on_map) {
            (true, _) => vec![effect],
            (false, true) => vec![PlacementSound::PlaceFailed],
            (false, false) => Vec::new(),
        });
    }
    if matches!(
        state.city_info_dialog,
        Some(super::CityInfoDialog::TunnelQuote { .. })
    ) {
        // CODE 5 `0x388` requests the result sound after the tunnel worker's
        // YesNoDialog returns.
        return Some(Vec::new());
    }
    mac_one_click_sounds(state.tool, placed)
        .map(|effects| if on_map { effects } else { Vec::new() })
}

/// Mac `FUN_00002cb2` sounds for one-click placements. Every failing slot
/// (3-8 and 12-14) requests Error (SND 501). Success is Build (500) for the
/// power, water, road, rail and port slots, the group effects for civic,
/// education, reward and park slots (the port slot is a zone drag), and the Rail Depot (`0x30ea`) requests
/// Train (524) and then falls into the common Build (500). Emergency dispatch
/// (slot 2) requests no sound in the dispatcher.
fn mac_one_click_sounds(tool: EditTool, placed: bool) -> Option<Vec<PlacementSound>> {
    use super::tool_controller::one_click_placement_sound;
    if super::tool_controller::is_dispatch_tool(tool) {
        return None;
    }
    let success = one_click_placement_sound(tool)?;
    Some(if !placed {
        vec![PlacementSound::PlaceFailed]
    } else if tool == EditTool::RailDepot {
        vec![success, PlacementSound::Build]
    } else {
        vec![success]
    })
}

/// Sounds for released zone, network, underground and highway drags.
pub(super) fn drag_release_sounds(
    state: &ViewerState,
    outcome: &super::tool_controller::DragReleaseOutcome,
) -> Vec<PlacementSound> {
    if outcome.drag_cancelled {
        return if state.engine_fidelity.uses_win95() && state.tool != EditTool::DeZone {
            vec![PlacementSound::PlaceFailed]
        } else {
            Vec::new()
        };
    }
    let (sound, wrote_tiles) = if let Some((kind, placed)) = outcome.network {
        (network_placement_sound(kind), placed > 0)
    } else if let Some((kind, placed)) = outcome.underground {
        (underground_placement_sound(kind), placed > 0)
    } else if state.tool == EditTool::Highway {
        (PlacementSound::Build, outcome.highway_segments > 0)
    } else if zone_id_for_tool(state.tool).is_some() {
        (zone_placement_sound(state.tool), outcome.placed_zones > 0)
    } else {
        return Vec::new();
    };
    if !state.engine_fidelity.uses_win95() {
        // Mac CODE 5 slots 8-11 test export 181's result: Error (SND 501) when
        // it refuses, otherwise the zone sound. De-zone runs from slot 0, which
        // never requests a sound. The other drag workers' results are not
        // established, so they keep the written-tiles test.
        if outcome.network.is_none()
            && outcome.underground.is_none()
            && state.tool != EditTool::Highway
        {
            if state.tool == EditTool::DeZone {
                return Vec::new();
            }
            return match outcome.drag_charged {
                Some(true) => vec![sound],
                Some(false) => vec![PlacementSound::PlaceFailed],
                None => Vec::new(),
            };
        }
        return if wrote_tiles { vec![sound] } else { Vec::new() };
    }
    // PE commands 3, 4 and 6-11 test their worker's debit result, not the
    // tiles written. De-Zone reaches the zone worker from Bulldozer command 0
    // (`0x442f0b`), which plays nothing.
    if state.tool == EditTool::DeZone {
        return Vec::new();
    }
    match outcome.drag_charged {
        Some(true) => vec![sound],
        Some(false) => vec![PlacementSound::PlaceFailed],
        None => Vec::new(),
    }
}

/// Commit/cancel tools, confirmations and held-tool cleanup before caller flag resets.
pub(super) fn release_map_tools(
    state: &mut ViewerState,
    shift_down: bool,
    window: &sdl3::video::Window,
    sound: Option<&crate::audio::SoundPlayer>,
) {
    state.edit_map_slider_drag = None;
    let outcome = state.release_left_mouse_drag(shift_down);
    show_highway_neighbor_link_confirmation(state, window, outcome.highway_neighbor_link);
    show_rail_neighbor_link_confirmation(state, window, outcome.rail_neighbor_link);
    show_road_neighbor_link_confirmation(state, window, outcome.road_neighbor_link);
    let sound_effects = state.sound_effects_player(sound);
    let release_sounds = drag_release_sounds(state, &outcome);
    if matches!(
        state.city_info_dialog,
        Some(super::CityInfoDialog::MacNeighborLink(_))
    ) {
        // The Mac dispatcher requests the tool sound after the worker's
        // YesNoDialog returns.
        state.mac_neighbor_link_sounds = release_sounds;
    } else {
        for effect in release_sounds {
            play_placement_sound(sound_effects, effect);
        }
    }
    state.restore_pe_modifier_tool();
    if outcome.terrain_tiles > 0 {
        play_placement_sound(sound_effects, PlacementSound::Build);
    }
    if let Some((tool, placed_tiles)) = outcome.nature {
        play_nature_placement_sound(sound_effects, tool, placed_tiles);
        if outcome.nature_refused > 0 {
            play_placement_sound(sound_effects, PlacementSound::PlaceFailed);
        }
    }
    if state.mode == AppMode::EditNewMap && state.tool == EditTool::SpreadTerrain {
        state.finish_edit_map_spread_hold();
    }
}
