use super::*;
use crate::app::map_interaction::{
    MapInteractionFeedback, begin_map_pointer_interaction, move_map_pointer_interaction,
};

const WINDOW: (u32, u32) = (1024, 768);
const SCALE: f32 = 1.0;

fn fixture(tool: EditTool, mode: AppMode, fidelity: EngineFidelity) -> ViewerState {
    let mut state = test_state(City::new_blank("map-input.sc2", "Map input").unwrap());
    state.tool = tool;
    state.mode = mode;
    state.engine_fidelity = fidelity;
    state.city.set_city_funds(100_000);
    state
}

fn tile_screen(state: &ViewerState, tile: (usize, usize)) -> Vec2 {
    let (anchor, _, _, _) = state.structure_anchor(WINDOW, SCALE, tile.0, tile.1);
    // Native Mac picking has a different threshold from the drawn anchor.
    // Find a point inside this cell so these tests exercise interaction gates.
    for radius in 0_i32..=48 {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                if dx.abs().max(dy.abs()) != radius {
                    continue;
                }
                let screen = anchor + Vec2::new(dx as f32, dy as f32);
                if state.tile_at_screen(screen, WINDOW, SCALE) == Some(tile) {
                    return screen;
                }
            }
        }
    }
    panic!("no screen point for tile {tile:?}");
}

fn lower_map_state_snapshot(city: &City) -> Vec<u8> {
    let mut snapshot = Vec::with_capacity(CITY_WIDTH * CITY_HEIGHT * 8);
    for x in 0..CITY_WIDTH {
        for y in 0..CITY_HEIGHT {
            let altitude = city.altm_at(x, y);
            snapshot.extend_from_slice(&[
                altitude.land,
                altitude.water,
                altitude.tunnel_levels,
                city.terrain_at(x, y),
                city.building_at(x, y),
                city.tile_bits_at(x, y).unwrap().raw_bits(),
                city.zone_at(x, y).unwrap().raw_bits(),
            ]);
        }
    }
    snapshot
}

fn lower_pointer_plane_fingerprints(city: &City) -> [u64; 5] {
    fn hash_bytes(bytes: impl IntoIterator<Item = u8>) -> u64 {
        bytes.into_iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
    }

    let mut altm = Vec::with_capacity(CITY_WIDTH * CITY_HEIGHT * 2);
    let mut terrain = Vec::with_capacity(CITY_WIDTH * CITY_HEIGHT);
    let mut buildings = Vec::with_capacity(CITY_WIDTH * CITY_HEIGHT);
    let mut bits = Vec::with_capacity(CITY_WIDTH * CITY_HEIGHT);
    let mut zones = Vec::with_capacity(CITY_WIDTH * CITY_HEIGHT);
    for x in 0..CITY_WIDTH {
        for y in 0..CITY_HEIGHT {
            let sample = city.altm_at(x, y);
            altm.extend_from_slice(
                &(u16::from(sample.land)
                    | u16::from(sample.water) << 5
                    | u16::from(sample.tunnel_levels) << 10)
                    .to_le_bytes(),
            );
            terrain.push(city.terrain_at(x, y));
            buildings.push(city.building_at(x, y));
            bits.push(city.tile_bits_at(x, y).unwrap().raw_bits());
            zones.push(city.zone_at(x, y).unwrap().raw_bits());
        }
    }
    [
        hash_bytes(altm),
        hash_bytes(terrain),
        hash_bytes(buildings),
        hash_bytes(bits),
        hash_bytes(zones),
    ]
}

fn win95_flat_lower_map_input_state() -> ViewerState {
    let mut state = fixture(
        EditTool::LowerTerrain,
        AppMode::EditNewMap,
        EngineFidelity::Win95,
    );
    state.city.kind = CityFileKind::WinSc2;
    for x in 0..CITY_WIDTH {
        for y in 0..CITY_HEIGHT {
            state.city.set_altitude(x, y, 10, 0);
            state.city.set_terrain(x, y, 0);
        }
    }
    state.city.set_city_funds(100);
    state.city.prepare_pe_fidelity_from_saved_city();
    state.pe_process_crt = Win95CrtRand::new(1);
    state
}

#[test]
fn map_down_matrix_retains_mouse_painting_only_on_the_audited_no_action_paths() {
    let tools = [
        EditTool::Query,
        EditTool::ZoneResidential,
        EditTool::Road,
        EditTool::Rail,
        EditTool::Power,
        EditTool::Pipes,
        EditTool::Highway,
        EditTool::RaiseTerrain,
        EditTool::LowerTerrain,
        EditTool::LevelTerrain,
        EditTool::StretchTerrain,
        EditTool::SpreadTerrain,
        EditTool::Trees,
        EditTool::Water,
        EditTool::Forest,
        EditTool::SmallPark,
        EditTool::Sign,
    ];
    for fidelity in [EngineFidelity::Win95, EngineFidelity::Mac68k] {
        for mode in [AppMode::CityView, AppMode::EditNewMap] {
            for tool in tools {
                for shift in [false, true] {
                    // False also covers the fresh state used by the touch caller.
                    for initial_painting in [false, true] {
                        let mut state = fixture(tool, mode, fidelity);
                        let screen = tile_screen(&state, (20, 20));
                        let mut painting = initial_painting;
                        let mut paint_tile = Some((11, 12));
                        begin_map_pointer_interaction(
                            &mut state,
                            screen,
                            WINDOW,
                            SCALE,
                            &mut painting,
                            &mut paint_tile,
                            shift,
                            |_, _| {},
                        );
                        // City Shift-click is Query: Win95 dispatcher `0x43f220`
                        // (MK_SHIFT), Mac `FUN_00002cb2` slot 16.
                        let retains =
                            mode == AppMode::CityView && (tool == EditTool::Query || shift);
                        assert_eq!(
                            painting,
                            if retains { initial_painting } else { true },
                            "{mode:?} {fidelity:?} {tool:?} shift={shift} prior={initial_painting}"
                        );
                        assert!(
                            paint_tile.is_none() || paint_tile == Some((20, 20)),
                            "stale paint tile must be cleared: {paint_tile:?}"
                        );
                        assert_eq!(state.hover_tile, Some((20, 20)));
                    }
                }
            }
        }
    }
}

#[test]
fn valid_network_down_respects_shift_without_resetting_prior_mouse_painting() {
    for fidelity in [EngineFidelity::Win95, EngineFidelity::Mac68k] {
        for tool in [EditTool::Road, EditTool::Pipes, EditTool::Highway] {
            for shift in [false, true] {
                for initial_painting in [false, true] {
                    if shift {
                        // City Shift-click queries instead; see
                        // `win95_shift_click_queries_and_ctrl_click_bulldozes_with_any_tool`
                        // and `mac_shift_click_queries_with_any_city_tool`.
                        continue;
                    }
                    let mut state = fixture(tool, AppMode::CityView, fidelity);
                    let screen = tile_screen(&state, (20, 20));
                    let mut painting = initial_painting;
                    let mut paint_tile = Some((10, 10));
                    begin_map_pointer_interaction(
                        &mut state,
                        screen,
                        WINDOW,
                        SCALE,
                        &mut painting,
                        &mut paint_tile,
                        shift,
                        |_, effect| panic!("unexpected feedback: {effect:?}"),
                    );
                    assert_eq!(painting, !shift || initial_painting);
                    assert_eq!(paint_tile, None);
                    assert_eq!(
                        state.network_drag_active(),
                        !shift && tool == EditTool::Road
                    );
                    assert_eq!(
                        state.underground_drag_active(),
                        !shift && tool == EditTool::Pipes
                    );
                    assert_eq!(
                        state.highway_drag_active(),
                        !shift && tool == EditTool::Highway
                    );
                }
            }
        }
    }
}

#[test]
fn query_title_feedback_observes_the_completed_inspection() {
    let mut state = fixture(EditTool::Query, AppMode::CityView, EngineFidelity::Win95);
    let screen = tile_screen(&state, (20, 20));
    let mut painting = true;
    let mut paint_tile = Some((1, 1));
    let mut effects = Vec::new();
    begin_map_pointer_interaction(
        &mut state,
        screen,
        WINDOW,
        SCALE,
        &mut painting,
        &mut paint_tile,
        false,
        |state, effect| {
            assert!(state.query_is_inspect);
            assert_eq!(state.hover_tile, Some((20, 20)));
            assert!(state.city_info_dialog.is_some());
            effects.push(effect);
        },
    );
    assert_eq!(effects, [MapInteractionFeedback::UpdateTitle]);
    assert!(painting);
    assert_eq!(paint_tile, None);
}

#[test]
fn sign_feedback_starts_text_input_after_creating_the_sign() {
    let mut state = fixture(EditTool::Sign, AppMode::CityView, EngineFidelity::Win95);
    let screen = tile_screen(&state, (20, 20));
    let mut painting = false;
    let mut paint_tile = None;
    let mut effects = Vec::new();
    begin_map_pointer_interaction(
        &mut state,
        screen,
        WINDOW,
        SCALE,
        &mut painting,
        &mut paint_tile,
        false,
        |state, effect| {
            assert!(state.sign_dialog.is_some());
            // `0x44d7c0` writes XTXT only when the dialog returns OK with text.
            assert_eq!(state.city.text_overlay_at(20, 20), Some(0));
            effects.push(effect);
        },
    );
    assert_eq!(effects, [MapInteractionFeedback::StartSignInput]);
    assert!(painting);
    assert_eq!(paint_tile, Some((20, 20)));
}

#[test]
fn placement_sound_feedback_observes_the_completed_build() {
    let mut state = fixture(
        EditTool::SmallPark,
        AppMode::CityView,
        EngineFidelity::Win95,
    );
    let screen = tile_screen(&state, (20, 20));
    let mut painting = false;
    let mut paint_tile = None;
    let mut effects = Vec::new();
    begin_map_pointer_interaction(
        &mut state,
        screen,
        WINDOW,
        SCALE,
        &mut painting,
        &mut paint_tile,
        false,
        |state, effect| {
            assert_eq!(state.city.building_at(20, 20), SMALL_PARK_BUILDING_ID);
            effects.push(effect);
        },
    );
    assert_eq!(
        effects,
        [MapInteractionFeedback::PlaySound(PlacementSound::Cheers)]
    );
    assert!(painting);
}

#[test]
fn painting_motion_keeps_zone_priority_over_an_existing_network_drag() {
    let mut state = fixture(
        EditTool::ZoneResidential,
        AppMode::CityView,
        EngineFidelity::Win95,
    );
    state.begin_zone_drag(20, 20, ZONE_RESIDENTIAL_LIGHT);
    state.begin_network_drag(18, 18, NetworkKind::Road);
    let screen = tile_screen(&state, (22, 22));
    let mut paint_tile = Some((20, 20));
    let mut effects = Vec::new();
    move_map_pointer_interaction(
        &mut state,
        screen,
        WINDOW,
        SCALE,
        true,
        &mut paint_tile,
        false,
        |state, effect| {
            assert_eq!(state.zone_drag.as_ref().unwrap().current, (22, 22));
            assert_eq!(state.network_drag.as_ref().unwrap().current, (18, 18));
            effects.push(effect);
        },
    );
    assert_eq!(effects, [MapInteractionFeedback::UpdateTitle]);
    assert_eq!(paint_tile, Some((20, 20)));
}

#[test]
fn idle_motion_updates_hover_without_painting_or_moving_the_camera() {
    let mut state = fixture(
        EditTool::ZoneResidential,
        AppMode::CityView,
        EngineFidelity::Win95,
    );
    state.begin_zone_drag(20, 20, ZONE_RESIDENTIAL_LIGHT);
    let screen = tile_screen(&state, (22, 22));
    let camera = state.camera;
    let mut paint_tile = Some((20, 20));
    move_map_pointer_interaction(
        &mut state,
        screen,
        WINDOW,
        SCALE,
        false,
        &mut paint_tile,
        false,
        |_, effect| panic!("unexpected feedback: {effect:?}"),
    );
    assert_eq!(state.hover_tile, Some((22, 22)));
    assert_eq!(state.zone_drag.as_ref().unwrap().current, (20, 20));
    assert_eq!(paint_tile, Some((20, 20)));
    assert_eq!(state.camera, camera);
}

#[test]
fn power_pointer_drag_builds_on_first_press_motion_and_release_in_both_city_layouts() {
    for kind in [CityFileKind::MacCity, CityFileKind::WinSc2] {
        for end in [(24, 20), (20, 24)] {
            let mut state = fixture(EditTool::Power, AppMode::CityView, EngineFidelity::Win95);
            state.city.kind = kind;
            let start = (20, 20);
            let mut painting = false;
            let mut paint_tile = None;
            let screen = tile_screen(&state, start);
            begin_map_pointer_interaction(
                &mut state,
                screen,
                WINDOW,
                SCALE,
                &mut painting,
                &mut paint_tile,
                false,
                |_, _| {},
            );
            assert!(painting);
            assert!(state.network_drag_active());
            let screen = tile_screen(&state, end);
            move_map_pointer_interaction(
                &mut state,
                screen,
                WINDOW,
                SCALE,
                painting,
                &mut paint_tile,
                false,
                |_, _| {},
            );
            let outcome = state.release_left_mouse_drag(false);
            assert_eq!(
                outcome.network,
                Some((NetworkKind::Power, 5)),
                "{kind:?} {end:?}"
            );
            assert!(!state.network_drag_active());
            for (x, y) in network_drag_path_for_kind(start, end, NetworkKind::Power) {
                assert!(state.city.tile_bits_at(x, y).unwrap().powerable());
                assert_eq!(
                    state.city.building_at(x, y),
                    if end.0 == start.0 { 0x0e } else { 0x0f }
                );
            }
            assert_eq!(state.city.city_funds(), 100_000 - 5 * 2);
        }
    }
}

#[test]
fn win95_editor_raise_repeats_stationary_native_samples_until_release() {
    let mut state = fixture(
        EditTool::RaiseTerrain,
        AppMode::EditNewMap,
        EngineFidelity::Win95,
    );
    state.city.set_selected_water_height_word(0);
    state.city.set_city_funds(100);
    state.pe_process_crt = Win95CrtRand::new(1);
    for x in 0..CITY_WIDTH {
        for y in 0..CITY_HEIGHT {
            state.city.set_altitude(x, y, 10, 0);
        }
    }
    state.city.set_text_overlay(20, 20, 0xc9);
    let press = tile_screen(&state, (20, 20));
    let mut painting = false;
    let mut paint_tile = None;
    begin_map_pointer_interaction(
        &mut state,
        press,
        WINDOW,
        SCALE,
        &mut painting,
        &mut paint_tile,
        false,
        |_, _| {},
    );
    assert!(painting);
    assert!(state.hover_cost_overlay().is_none());
    assert_eq!(state.pe_process_crt.seed(), 3_884_216_597);
    assert_eq!(state.city.altitude_at(18, 22), 11);

    // Motion changes hover without sampling the moved-to tile or the path.
    let away = tile_screen(&state, (25, 25));
    for pointer in [away, press] {
        move_map_pointer_interaction(
            &mut state,
            pointer,
            WINDOW,
            SCALE,
            painting,
            &mut paint_tile,
            false,
            |_, _| {},
        );
    }
    assert_eq!(state.pe_process_crt.seed(), 3_884_216_597);

    assert!(state.tick_edit_map_height_hold(true));
    assert!(state.tick_edit_map_height_hold(true));
    assert_eq!(state.city.altitude_at(21, 20), 11);
    assert_eq!(state.city.altitude_at(22, 20), 11);
    assert_eq!(state.pe_process_crt.seed(), 1_844_513_277);
    assert_eq!(state.city.city_funds(), 100);

    state.release_left_mouse_drag(false);
    assert!(!state.tick_edit_map_height_hold(true));
    assert_eq!(state.pe_process_crt.seed(), 1_844_513_277);
    assert_eq!(state.city.text_overlay_at(20, 20), Some(0xc9));

    assert!(state.begin_edit_map_height_hold());
    let seed = state.pe_process_crt.seed();
    assert!(state.cancel_active_drag());
    assert!(!state.tick_edit_map_height_hold(true));
    assert_eq!(state.pe_process_crt.seed(), seed);
}

#[test]
fn win95_editor_lower_pointer_motion_only_retargets_the_next_held_sample() {
    let mut state = win95_flat_lower_map_input_state();
    let press = tile_screen(&state, (20, 20));
    let mut painting = false;
    let mut paint_tile = None;
    begin_map_pointer_interaction(
        &mut state,
        press,
        WINDOW,
        SCALE,
        &mut painting,
        &mut paint_tile,
        false,
        |_, _| {},
    );
    assert!(painting);
    assert!(state.hover_cost_overlay().is_none());
    assert_eq!(state.pe_process_crt.seed(), 3_884_216_597);
    let before_edit = lower_map_state_snapshot(&state.city);

    let next = tile_screen(&state, (24, 24));
    move_map_pointer_interaction(
        &mut state,
        next,
        WINDOW,
        SCALE,
        painting,
        &mut paint_tile,
        false,
        |_, _| {},
    );
    assert_eq!(state.hover_tile, Some((24, 24)));
    assert_eq!(state.pe_process_crt.seed(), 3_884_216_597);
    assert!(state.tick_edit_map_height_hold(true));
    assert_eq!(state.pe_process_crt.seed(), 1_924_036_713);

    state.release_left_mouse_drag(false);
    assert!(!state.tick_edit_map_height_hold(true));

    let after_edit = lower_map_state_snapshot(&state.city);
    assert_ne!(
        after_edit, before_edit,
        "held Lower samples should edit the map"
    );
    assert_eq!(
        lower_pointer_plane_fingerprints(&state.city),
        [
            0xe863_943e_980a_c225,
            0xe858_5ff9_3b0f_7d7d,
            0x9c1b_da7f_8c87_2325,
            0x9c1b_da7f_8c87_2325,
            0x9c1b_da7f_8c87_2325,
        ],
        "native two-pick held sequence"
    );
    let path = std::env::temp_dir().join(format!(
        "citygame-win95-editor-lower-pointer-roundtrip-{}.sc2",
        std::process::id()
    ));
    state.city.save(&path).expect("save pointer-edited map");
    let loaded = City::load(&path).expect("reload pointer-edited map");
    std::fs::remove_file(&path).expect("remove pointer-edited map");
    assert_eq!(
        lower_map_state_snapshot(&loaded),
        after_edit,
        "all terrain, zoning, and tile planes from the input sequence survive WinSc2 reload"
    );
}

#[test]
fn win95_editor_lower_cancel_keeps_native_press_sample_without_an_extra_worker() {
    let mut state = win95_flat_lower_map_input_state();
    let press = tile_screen(&state, (20, 20));
    let mut painting = false;
    let mut paint_tile = None;
    begin_map_pointer_interaction(
        &mut state,
        press,
        WINDOW,
        SCALE,
        &mut painting,
        &mut paint_tile,
        false,
        |_, _| {},
    );
    assert!(painting);
    assert_eq!(state.pe_process_crt.seed(), 3_884_216_597);

    // Match Escape's input branch: cancel the hold, then clear its UI painting
    // state. Cancellation preserves the already-applied press sample.
    assert!(state.cancel_active_drag());
    painting = false;
    paint_tile = None;
    let seed_after_press = state.pe_process_crt.seed();
    let moved = tile_screen(&state, (24, 24));
    move_map_pointer_interaction(
        &mut state,
        moved,
        WINDOW,
        SCALE,
        painting,
        &mut paint_tile,
        false,
        |_, _| {},
    );
    assert!(!state.tick_edit_map_height_hold(true));
    assert_eq!(state.pe_process_crt.seed(), seed_after_press);
    assert_eq!(state.city.city_funds(), 100);
    assert_eq!(
        lower_pointer_plane_fingerprints(&state.city),
        [
            0x608d_73f0_07cb_c5b6,
            0x94f7_5cae_2af5_5b91,
            0x9c1b_da7f_8c87_2325,
            0x9c1b_da7f_8c87_2325,
            0x9c1b_da7f_8c87_2325,
        ],
        "native press-only Lower sample"
    );
}

#[test]
fn mac_shift_click_queries_with_any_city_tool() {
    let mut state = fixture(EditTool::Road, AppMode::CityView, EngineFidelity::Mac68k);
    let screen = tile_screen(&state, (20, 20));
    let funds = state.city.city_funds();
    let (mut painting, mut paint_tile) = (false, None);
    begin_map_pointer_interaction(
        &mut state,
        screen,
        WINDOW,
        SCALE,
        &mut painting,
        &mut paint_tile,
        true,
        |_, _| {},
    );
    assert!(state.query_is_inspect, "slot 16 opened the query");
    assert!(state.network_drag.is_none());
    assert_eq!(state.city.city_funds(), funds);
    assert_eq!(state.tool, EditTool::Road, "the selected tool is restored");

    // The terrain-editor loop does not test Shift.
    let mut edit = fixture(EditTool::Trees, AppMode::EditNewMap, EngineFidelity::Mac68k);
    let screen = tile_screen(&edit, (20, 20));
    let (mut painting, mut paint_tile) = (false, None);
    begin_map_pointer_interaction(
        &mut edit,
        screen,
        WINDOW,
        SCALE,
        &mut painting,
        &mut paint_tile,
        true,
        |_, _| {},
    );
    assert_eq!(edit.tool, EditTool::Trees);
    assert!(!edit.query_is_inspect);
}

#[test]
fn mac_option_click_downs_a_helicopter_and_centres_instead_of_the_tool() {
    use crate::app::map_interaction::{begin_mac_option_center, tick_mac_option_center};
    use crate::win95_overlay::{
        Win95OverlayRecord, XTHG_HELICOPTER, XTHG_PROXY_BASE, empty_overlay_table,
    };
    let mut state = fixture(EditTool::Road, AppMode::CityView, EngineFidelity::Mac68k);
    state.zoom = 1.0;
    let mut table = empty_overlay_table();
    table[3] = Win95OverlayRecord {
        kind: XTHG_HELICOPTER,
        state: 2,
        tile_x: 24,
        tile_y: 24,
        ..Default::default()
    };
    state.city.set_traffic_overlays_for_test(table);
    // Export 122 probes `fffffb44` at (x + 4, y + 4).
    state.city.set_text_overlay(24, 24, XTHG_PROXY_BASE + 3);
    let center = view_navigation::viewport_center(WINDOW);

    let screen = tile_screen(&state, (20, 20));
    let funds = state.city.city_funds();
    let mut effects = Vec::new();
    assert!(begin_mac_option_center(
        &mut state,
        screen,
        WINDOW,
        SCALE,
        false,
        true,
        |_, effect| effects.push(effect),
    ));
    assert_eq!(
        effects,
        vec![MapInteractionFeedback::PlaySound(
            PlacementSound::CenterHelicopter
        )]
    );
    assert_eq!(state.city.traffic_overlays().unwrap()[3].state, 5);
    let mut expected = fixture(EditTool::Road, AppMode::CityView, EngineFidelity::Mac68k);
    expected.zoom = 1.0;
    expected.center_tile_at_viewport(20, 20, WINDOW, SCALE);
    // Export 87 then floors the Mac scroll x to `fff0` (`FUN_000065f6`).
    expected.native_scroll_view_by((0, 0), WINDOW, SCALE);
    assert_eq!(state.camera, expected.camera);
    assert_eq!(state.city.city_funds(), funds, "the Road tool did not run");
    assert!(!NetworkKind::Road.contains(state.city.building_at(20, 20)));

    // A held press keeps re-picking under the stationary pointer, so the
    // view walks toward it until the pick leaves the map (at mode 2 the
    // vertical clamp lies past the bottom corner).
    let mut moves = 0;
    let pointer = Vec2::new(center.x, WINDOW.1 as f32 * 0.85);
    for _ in 0..400 {
        if !tick_mac_option_center(&mut state, true, pointer, WINDOW, SCALE, |_, _| {}) {
            break;
        }
        moves += 1;
    }
    assert!((2..400).contains(&moves), "held Option keeps centring");
    assert!(!state.mac_option_center_active(), "off-map ends the press");
    state.mac_option_center_tile = Some((0, 0));
    assert!(!tick_mac_option_center(
        &mut state,
        false,
        pointer,
        WINDOW,
        SCALE,
        |_, _| {}
    ));
    assert!(!state.mac_option_center_active(), "release ends the loop");

    // Export 87 keeps `scroll.x - anchor.x` within ±2000 at mode 2, so both
    // corner tiles clamp to the same view.
    let option_center = |tile: (usize, usize)| {
        let mut state = fixture(EditTool::Road, AppMode::CityView, EngineFidelity::Mac68k);
        state.zoom = 1.0;
        state.center_tile_at_viewport(tile.0, tile.1, WINDOW, SCALE);
        let screen = tile_screen(&state, tile);
        assert!(begin_mac_option_center(
            &mut state,
            screen,
            WINDOW,
            SCALE,
            false,
            true,
            |_, _| {}
        ));
        state.camera
    };
    assert_eq!(option_center((127, 0)), option_center((126, 1)));

    let declined = |fidelity, shift, option| {
        let mut state = fixture(EditTool::Road, AppMode::CityView, fidelity);
        let screen = tile_screen(&state, (20, 20));
        begin_mac_option_center(&mut state, screen, WINDOW, SCALE, shift, option, |_, _| {})
    };
    assert!(
        !declined(EngineFidelity::Mac68k, true, true),
        "Shift or B wins"
    );
    assert!(!declined(EngineFidelity::Mac68k, false, false));
    assert!(!declined(EngineFidelity::Win95, false, true));

    // `FUN_0000810e` tests only Option, so Shift/B do not override it there.
    let mut edit = fixture(EditTool::Trees, AppMode::EditNewMap, EngineFidelity::Mac68k);
    let screen = tile_screen(&edit, (20, 20));
    assert!(begin_mac_option_center(
        &mut edit,
        screen,
        WINDOW,
        SCALE,
        true,
        true,
        |_, _| {}
    ));
}

#[test]
fn win95_center_tool_downs_a_helicopter_then_recenters_on_the_clicked_tile() {
    use crate::win95_overlay::{
        Win95OverlayRecord, XTHG_HELICOPTER, XTHG_PROXY_BASE, empty_overlay_table,
    };
    let mut state = fixture(EditTool::Center, AppMode::CityView, EngineFidelity::Win95);
    let mut table = empty_overlay_table();
    table[3] = Win95OverlayRecord {
        kind: XTHG_HELICOPTER,
        state: 2,
        tile_x: 24,
        tile_y: 24,
        ..Default::default()
    };
    state.city.set_traffic_overlays_for_test(table);
    // FUN_00454650 probes XTXT at (x + 4, y + 4), not the clicked cell.
    state.city.set_text_overlay(24, 24, XTHG_PROXY_BASE + 3);

    let center = Vec2::new(WINDOW.0 as f32 * 0.5, WINDOW.1 as f32 * 0.5);
    let before = state.tile_at_screen(center, WINDOW, SCALE);
    assert_ne!(before, Some((40, 30)));
    for (tile, expected) in [
        (
            (20, 20),
            vec![
                MapInteractionFeedback::PlaySound(PlacementSound::CenterHelicopter),
                MapInteractionFeedback::PlaySound(PlacementSound::Center),
            ],
        ),
        (
            (40, 30),
            vec![MapInteractionFeedback::PlaySound(PlacementSound::Center)],
        ),
    ] {
        let screen = tile_screen(&state, tile);
        let mut painting = false;
        let mut paint_tile = None;
        let mut effects = Vec::new();
        begin_map_pointer_interaction(
            &mut state,
            screen,
            WINDOW,
            SCALE,
            &mut painting,
            &mut paint_tile,
            false,
            |_, effect| effects.push(effect),
        );
        assert_eq!(effects, expected, "{tile:?}");
        assert!(!painting);
        let (cx, cy) = state.tile_at_screen(center, WINDOW, SCALE).unwrap();
        assert!(
            cx.abs_diff(tile.0) <= 1 && cy.abs_diff(tile.1) <= 1,
            "{tile:?} centered at {:?}",
            (cx, cy)
        );
        assert_eq!(
            state.city.traffic_overlays().unwrap()[3].state,
            5,
            "{tile:?}"
        );
    }
    assert_eq!(state.tool, EditTool::Center);
}

#[test]
fn win95_failed_one_click_placement_plays_the_command_failure_sound() {
    for (fidelity, expected) in [
        (
            EngineFidelity::Win95,
            vec![MapInteractionFeedback::PlaySound(
                PlacementSound::PlaceFailed,
            )],
        ),
        // FUN_00002cb2 slot 14 (`0x333a`) requests SND 501 on a refused park.
        (
            EngineFidelity::Mac68k,
            vec![MapInteractionFeedback::PlaySound(
                PlacementSound::PlaceFailed,
            )],
        ),
    ] {
        let mut state = fixture(EditTool::SmallPark, AppMode::CityView, fidelity);
        state.city.set_city_funds(0);
        let screen = tile_screen(&state, (20, 20));
        let mut painting = false;
        let mut paint_tile = None;
        let mut effects = Vec::new();
        begin_map_pointer_interaction(
            &mut state,
            screen,
            WINDOW,
            SCALE,
            &mut painting,
            &mut paint_tile,
            false,
            |_, effect| effects.push(effect),
        );
        assert_ne!(state.city.building_at(20, 20), SMALL_PARK_BUILDING_ID);
        assert_eq!(effects, expected, "{fidelity:?}");
    }
}

#[test]
fn mac_one_click_sounds_follow_the_dispatcher_slots() {
    let press = |tool: EditTool, funds: i32| {
        let mut state = fixture(tool, AppMode::CityView, EngineFidelity::Mac68k);
        state.city.set_city_funds(funds);
        let screen = tile_screen(&state, (20, 20));
        let mut painting = false;
        let mut paint_tile = None;
        let mut effects = Vec::new();
        begin_map_pointer_interaction(
            &mut state,
            screen,
            WINDOW,
            SCALE,
            &mut painting,
            &mut paint_tile,
            false,
            |_, effect| effects.push(effect),
        );
        effects
    };
    let play = |sounds: &[PlacementSound]| {
        sounds
            .iter()
            .map(|sound| MapInteractionFeedback::PlaySound(*sound))
            .collect::<Vec<_>>()
    };
    // Slot 14 `0x3348`: SND 513 for parks; slot 3's generic `0x314c` tail: 500.
    assert_eq!(
        press(EditTool::SmallPark, 1_000_000),
        play(&[PlacementSound::Cheers])
    );
    // Every refusing slot requests SND 501, including the ones CityGame
    // previously kept silent.
    for tool in [
        EditTool::SmallPark,
        EditTool::PowerPlantCoal,
        EditTool::BusDepot,
        EditTool::RailDepot,
        EditTool::School,
        EditTool::Police,
        EditTool::MayorHouse,
    ] {
        assert_eq!(
            press(tool, 0),
            play(&[PlacementSound::PlaceFailed]),
            "{tool:?}"
        );
    }
    // Slot 2 requests no sound of its own.
    assert_eq!(press(EditTool::DispatchPolice, 0), Vec::new());
    // `0x30ea` requests Train (SND 524) and then the shared Build (SND 500).
    assert_eq!(
        press(EditTool::RailDepot, 1_000_000),
        play(&[PlacementSound::Train, PlacementSound::Build])
    );
}

#[test]
fn held_one_click_tool_requests_its_sound_per_entered_tile_like_2cb2_and_410640() {
    for fidelity in [EngineFidelity::Mac68k, EngineFidelity::Win95] {
        let mut state = fixture(EditTool::SmallPark, AppMode::CityView, fidelity);
        state.city.set_city_funds(1_000_000);
        let mut painting = false;
        let mut paint_tile = None;
        let press = tile_screen(&state, (20, 20));
        begin_map_pointer_interaction(
            &mut state,
            press,
            WINDOW,
            SCALE,
            &mut painting,
            &mut paint_tile,
            false,
            |_, _| {},
        );
        let mut move_to = |state: &mut ViewerState, tile| {
            let mut effects = Vec::new();
            let screen = tile_screen(state, tile);
            move_map_pointer_interaction(
                state,
                screen,
                WINDOW,
                SCALE,
                painting,
                &mut paint_tile,
                false,
                |_, effect| effects.push(effect),
            );
            effects
        };
        // Same tile: Mac `0x2d58` and PE `0x4105c7` skip the command.
        let same = move_to(&mut state, (20, 20));
        // A fresh tile runs the command again; then back onto the placed park.
        let fresh = move_to(&mut state, (23, 23));
        let refused = move_to(&mut state, (20, 20));
        assert_eq!(same, Vec::new(), "{fidelity:?}");
        assert_eq!(
            fresh,
            vec![MapInteractionFeedback::PlaySound(PlacementSound::Cheers)],
            "{fidelity:?}"
        );
        assert_eq!(
            refused,
            vec![MapInteractionFeedback::PlaySound(
                PlacementSound::PlaceFailed
            )],
            "{fidelity:?}"
        );
        assert_eq!(
            state.city.building_at(23, 23),
            SMALL_PARK_BUILDING_ID,
            "{fidelity:?}"
        );
    }
}

#[test]
fn mac_bulldozer_press_holds_snd_508_loop_until_release_like_8546() {
    let press = |tool: EditTool, fidelity: EngineFidelity, tile: Option<(usize, usize)>| {
        let mut state = fixture(tool, AppMode::CityView, fidelity);
        state.sound_effects_enabled = true;
        let screen = match tile {
            Some(tile) => tile_screen(&state, tile),
            None => Vec2::new(-100_000.0, -100_000.0),
        };
        let mut painting = false;
        let mut paint_tile = None;
        begin_map_pointer_interaction(
            &mut state,
            screen,
            WINDOW,
            SCALE,
            &mut painting,
            &mut paint_tile,
            false,
            |_, _| {},
        );
        state
    };
    for tool in [
        EditTool::Bulldoze,
        EditTool::LevelTerrain,
        EditTool::RaiseTerrain,
        EditTool::LowerTerrain,
        EditTool::DeZone,
    ] {
        let mut state = press(tool, EngineFidelity::Mac68k, Some((20, 20)));
        assert_eq!(
            state.mac_bulldozer_loop(),
            Some(crate::audio::MAC_BULLDOZER_LOOP),
            "{tool:?}"
        );
        state.release_left_mouse_drag(false);
        assert_eq!(state.mac_bulldozer_loop(), None, "{tool:?}");
    }
    // Export 20 also runs when a held drag is cancelled.
    let mut state = press(EditTool::Bulldoze, EngineFidelity::Mac68k, Some((20, 20)));
    state.cancel_active_drag();
    assert_eq!(state.mac_bulldozer_loop(), None);
    // `ffffd608` gates the loop.
    let mut state = press(EditTool::Bulldoze, EngineFidelity::Mac68k, Some((20, 20)));
    state.sound_effects_enabled = false;
    assert_eq!(state.mac_bulldozer_loop(), None);
    // Off-map presses never reach slot 0; other slots and Win95 have no loop.
    assert_eq!(
        press(EditTool::Bulldoze, EngineFidelity::Mac68k, None).mac_bulldozer_loop(),
        None
    );
    assert_eq!(
        press(EditTool::SmallPark, EngineFidelity::Mac68k, Some((20, 20))).mac_bulldozer_loop(),
        None
    );
    assert_eq!(
        press(EditTool::Bulldoze, EngineFidelity::Win95, Some((20, 20))).mac_bulldozer_loop(),
        None
    );
}

#[test]
fn mac_landscape_counts_a_funds_refusal_per_entered_tile_like_2e22() {
    for (fidelity, tool, expected) in [
        (EngineFidelity::Mac68k, EditTool::Trees, 3),
        (EngineFidelity::Mac68k, EditTool::Water, 3),
        (EngineFidelity::Win95, EditTool::Trees, 0),
    ] {
        let mut state = fixture(tool, AppMode::CityView, fidelity);
        state.city.set_city_funds(2);
        state.begin_nature_drag_with_shift(20, 20, tool, false);
        state.update_nature_drag_to((22, 20));
        let outcome = state.release_left_mouse_drag(false);
        assert_eq!(outcome.nature_refused, expected, "{fidelity:?} {tool:?}");
    }
    // An affordable press is never refused.
    let mut state = fixture(EditTool::Trees, AppMode::CityView, EngineFidelity::Mac68k);
    state.city.set_city_funds(1_000);
    state.begin_nature_drag_with_shift(20, 20, EditTool::Trees, false);
    assert_eq!(state.release_left_mouse_drag(false).nature_refused, 0);
}

#[test]
fn mac_zone_drag_sound_follows_the_export_181_result() {
    use crate::app::map_interaction::drag_release_sounds;
    let release = |state: &mut ViewerState, tool: EditTool, zone: u8| {
        state.tool = tool;
        state.begin_zone_drag(40, 40, zone);
        state.update_zone_drag_to((42, 41));
        let outcome = state.release_left_mouse_drag(false);
        drag_release_sounds(state, &outcome)
    };
    let mut state = fixture(
        EditTool::ZoneResidential,
        AppMode::CityView,
        EngineFidelity::Mac68k,
    );
    assert_eq!(
        release(
            &mut state,
            EditTool::ZoneResidential,
            ZONE_RESIDENTIAL_LIGHT
        ),
        [PlacementSound::Plop]
    );
    // Slots 9-11 (`0x31c8`..`0x3240`) request SND 501 when export 181 refuses
    // a zero-priced re-zone or an unaffordable drag.
    assert_eq!(
        release(
            &mut state,
            EditTool::ZoneResidential,
            ZONE_RESIDENTIAL_LIGHT
        ),
        [PlacementSound::PlaceFailed]
    );
    state.city.set_city_funds(0);
    assert_eq!(
        release(&mut state, EditTool::ZoneCommercial, ZONE_COMMERCIAL_LIGHT),
        [PlacementSound::PlaceFailed]
    );
    state.city.set_city_funds(100_000);
    // De-zone belongs to Bulldozer slot 0, which requests no sound.
    assert!(release(&mut state, EditTool::DeZone, 0).is_empty());
}

#[test]
fn win95_zone_drag_sound_follows_the_worker_debit() {
    use crate::app::map_interaction::drag_release_sounds;
    let release = |state: &mut ViewerState, tool: EditTool, zone: u8| {
        state.tool = tool;
        state.begin_zone_drag(40, 40, zone);
        state.update_zone_drag_to((42, 41));
        let outcome = state.release_left_mouse_drag(false);
        drag_release_sounds(state, &outcome).first().copied()
    };
    let mut state = fixture(
        EditTool::ZoneResidential,
        AppMode::CityView,
        EngineFidelity::Win95,
    );
    assert_eq!(
        release(
            &mut state,
            EditTool::ZoneResidential,
            ZONE_RESIDENTIAL_LIGHT
        ),
        Some(PlacementSound::Plop)
    );
    // Re-zoning the same type prices zero: FUN_004495F0 returns 0 → 0x1f5.
    assert_eq!(
        release(
            &mut state,
            EditTool::ZoneResidential,
            ZONE_RESIDENTIAL_LIGHT
        ),
        Some(PlacementSound::PlaceFailed)
    );
    state.city.set_city_funds(0);
    assert_eq!(
        release(&mut state, EditTool::ZoneCommercial, ZONE_COMMERCIAL_LIGHT),
        Some(PlacementSound::PlaceFailed),
        "insufficient funds"
    );
    state.city.set_city_funds(100_000);
    assert_eq!(
        release(&mut state, EditTool::DeZone, 0),
        None,
        "Bulldozer De-Zone"
    );

    // Priced water cells: debit succeeds though the commit scan writes nothing.
    let mut state = fixture(
        EditTool::ZoneResidential,
        AppMode::CityView,
        EngineFidelity::Win95,
    );
    for x in 40..=42 {
        for y in 40..=41 {
            state
                .city
                .set_tile_bits(x, y, crate::city::TileBits::new(0x04));
        }
    }
    let funds = state.city.city_funds();
    let sound = release(
        &mut state,
        EditTool::ZoneResidential,
        ZONE_RESIDENTIAL_LIGHT,
    );
    assert!(state.city.city_funds() < funds, "water cells are priced");
    assert!(
        state
            .city
            .zone_at(40, 40)
            .is_none_or(|zone| zone.zone_id() != ZONE_RESIDENTIAL_LIGHT),
        "commit scan skips water"
    );
    assert_eq!(sound, Some(PlacementSound::Plop));

    let mut state = fixture(
        EditTool::ZoneResidential,
        AppMode::CityView,
        EngineFidelity::Mac68k,
    );
    assert_eq!(
        release(
            &mut state,
            EditTool::ZoneResidential,
            ZONE_RESIDENTIAL_LIGHT
        ),
        Some(PlacementSound::Plop)
    );
    assert_eq!(
        release(
            &mut state,
            EditTool::ZoneResidential,
            ZONE_RESIDENTIAL_LIGHT
        ),
        Some(PlacementSound::PlaceFailed),
        "Mac slot 9 requests SND 501 when export 181 refuses (0x31c8)"
    );
}

#[test]
fn win95_line_drag_sound_follows_the_worker_debit() {
    use crate::app::map_interaction::drag_release_sounds;
    let network = |state: &mut ViewerState, tool: EditTool, kind: NetworkKind| {
        state.tool = tool;
        state.begin_network_drag(30, 30, kind);
        state.update_network_drag_to((33, 30));
        let outcome = state.release_left_mouse_drag(false);
        drag_release_sounds(state, &outcome)
    };
    let underground = |state: &mut ViewerState, tool: EditTool, kind: UndergroundKind| {
        state.tool = tool;
        state.begin_underground_drag(30, 34, kind);
        state.update_underground_drag_to((33, 34));
        let outcome = state.release_left_mouse_drag(false);
        drag_release_sounds(state, &outcome)
    };
    let mut state = fixture(EditTool::Road, AppMode::CityView, EngineFidelity::Win95);
    let fresh = state.city.city_funds();
    assert_eq!(
        network(&mut state, EditTool::Road, NetworkKind::Road),
        [PlacementSound::Build]
    );
    assert_eq!(state.city.city_funds(), fresh - 40);
    // `0x448f50` refuses a step onto a parallel straight (only the
    // perpendicular one sums to 0x1e), so a re-drag along finished road walks
    // just its start tile; `0x448a90` still charges that tile and it sounds.
    let funds = state.city.city_funds();
    let tiles: Vec<_> = (30..=33).map(|x| state.city.building_at(x, 30)).collect();
    assert_eq!(
        network(&mut state, EditTool::Road, NetworkKind::Road),
        [PlacementSound::Build]
    );
    assert_eq!(state.city.city_funds(), funds - 10);
    assert_eq!(
        (30..=33)
            .map(|x| state.city.building_at(x, 30))
            .collect::<Vec<_>>(),
        tiles
    );
    state.city.set_city_funds(0);
    assert_eq!(
        network(&mut state, EditTool::Road, NetworkKind::Road),
        [PlacementSound::PlaceFailed],
        "0x449bb0 cannot debit"
    );
    assert_eq!(
        network(&mut state, EditTool::Power, NetworkKind::Power),
        [PlacementSound::PlaceFailed],
        "0x44a310 cannot debit"
    );
    assert_eq!(
        underground(&mut state, EditTool::Pipes, UndergroundKind::Pipes),
        [PlacementSound::PlaceFailed],
        "0x44a5a0 cannot debit"
    );
    state.city.set_city_funds(100_000);
    assert_eq!(
        network(&mut state, EditTool::Power, NetworkKind::Power),
        [PlacementSound::PowerLine]
    );
    assert_eq!(
        underground(&mut state, EditTool::Pipes, UndergroundKind::Pipes),
        [PlacementSound::Pipe]
    );

    let mut state = fixture(EditTool::Road, AppMode::CityView, EngineFidelity::Mac68k);
    assert_eq!(
        network(&mut state, EditTool::Road, NetworkKind::Road),
        [PlacementSound::Build]
    );
    state.city.set_city_funds(0);
    assert!(
        network(&mut state, EditTool::Road, NetworkKind::Road).is_empty(),
        "Mac keeps its written-tile gate"
    );
}

#[test]
fn win95_shift_cancelled_drag_plays_the_command_failure_sound() {
    use crate::app::map_interaction::drag_release_sounds;
    let cancel = |fidelity: EngineFidelity, tool: EditTool| {
        let mut state = fixture(tool, AppMode::CityView, fidelity);
        match tool {
            EditTool::Road => state.begin_network_drag(30, 30, NetworkKind::Road),
            EditTool::Pipes => state.begin_underground_drag(30, 30, UndergroundKind::Pipes),
            EditTool::ZoneResidential => state.begin_zone_drag(30, 30, ZONE_RESIDENTIAL_LIGHT),
            EditTool::DeZone => state.begin_zone_drag(30, 30, 0),
            _ => unreachable!(),
        }
        let funds = state.city.city_funds();
        let outcome = state.release_left_mouse_drag(true);
        assert_eq!(state.city.city_funds(), funds, "{tool:?}");
        drag_release_sounds(&state, &outcome)
    };
    for tool in [EditTool::Road, EditTool::Pipes, EditTool::ZoneResidential] {
        assert_eq!(
            cancel(EngineFidelity::Win95, tool),
            [PlacementSound::PlaceFailed],
            "{tool:?}"
        );
        assert!(cancel(EngineFidelity::Mac68k, tool).is_empty(), "{tool:?}");
    }
    assert!(cancel(EngineFidelity::Win95, EditTool::DeZone).is_empty());
    let mut idle = fixture(EditTool::Road, AppMode::CityView, EngineFidelity::Win95);
    let outcome = idle.release_left_mouse_drag(true);
    assert!(drag_release_sounds(&idle, &outcome).is_empty(), "no drag");
}

#[test]
fn win95_pick_walks_the_altitude_staircase_to_the_frontmost_tile() {
    // 0x445690 steps x/y alternately from the ground-level guess and keeps the
    // last tile whose `8*coord - 6*height` is still above the click, so a
    // raised tile wins the screen area it covers.
    let mut state = fixture(EditTool::Query, AppMode::CityView, EngineFidelity::Win95);
    let ground = tile_screen(&state, (34, 34));
    assert_eq!(state.tile_at_screen(ground, WINDOW, SCALE), Some((34, 34)));
    // Eight 12-unit layers lift (40,40) by twelve 8-unit diagonal rows.
    let base = state.city.altitude_at(40, 40);
    state.city.set_altitude(40, 40, base + 8, 0);
    assert_eq!(state.tile_at_screen(ground, WINDOW, SCALE), Some((40, 40)));
    state.city.set_altitude(40, 40, base, base + 8);
    assert_eq!(
        state.tile_at_screen(ground, WINDOW, SCALE),
        Some((40, 40)),
        "0x445ad0 uses the higher of land and water"
    );
    state.show_underground = true;
    assert_eq!(state.tile_at_screen(ground, WINDOW, SCALE), Some((34, 34)));
}

#[test]
fn win95_shift_click_queries_and_ctrl_click_bulldozes_with_any_tool() {
    use crate::app::map_interaction::begin_map_pointer_interaction_with_modifiers;
    let click = |state: &mut ViewerState, tile: (usize, usize), shift: bool, ctrl: bool| {
        let screen = tile_screen(state, tile);
        let mut painting = false;
        let mut paint_tile = None;
        begin_map_pointer_interaction_with_modifiers(
            state,
            screen,
            WINDOW,
            SCALE,
            &mut painting,
            &mut paint_tile,
            shift,
            ctrl,
            |_, _| {},
        );
        painting
    };
    let mut state = fixture(EditTool::Road, AppMode::CityView, EngineFidelity::Win95);
    state.begin_network_drag(20, 20, NetworkKind::Road);
    state.update_network_drag_to((22, 20));
    state.release_left_mouse_drag(false);
    assert!(NetworkKind::Road.contains(state.city.building_at(21, 20)));

    assert!(!click(&mut state, (21, 20), true, false));
    assert!(state.query_is_inspect && state.city_info_dialog.is_some());
    assert_eq!(state.tool, EditTool::Road, "Query restores at once");
    assert!(state.network_drag.is_none());
    state.close_city_info_dialog();

    assert!(click(&mut state, (21, 20), false, true));
    assert_eq!(state.tool, EditTool::Bulldoze, "held Ctrl drag bulldozes");
    assert_eq!(state.displayed_tool(), EditTool::Road);
    assert!(!NetworkKind::Road.contains(state.city.building_at(21, 20)));
    state.restore_pe_modifier_tool();
    assert_eq!(state.tool, EditTool::Road);

    // Only 0x43f220's normal exit restores sub-mode `[0x4cc950]`; an off-map
    // Ctrl press leaves Bulldozer sub-tools on Demolish/Clear.
    let off_map = Vec2::new(-100_000.0, -100_000.0);
    assert!(state.tile_at_screen(off_map, WINDOW, SCALE).is_none());
    // Probe between the centers of two neighbouring tiles, where the nearest
    // center and the containing diamond differ on this anisotropic grid.
    let (a, b) = (tile_screen(&state, (40, 40)), tile_screen(&state, (41, 40)));
    let holes = (0..=40)
        .flat_map(|i| (-8..=8).map(move |j| (i, j)))
        .map(|(i, j)| a + (b - a) * (i as f32 / 40.0) + Vec2::new(0.0, j as f32))
        .filter(|&point| state.tile_at_screen(point, WINDOW, SCALE).is_none())
        .count();
    assert_eq!(holes, 0, "interior points between tiles stay on the map");
    let press = |state: &mut ViewerState, point: Vec2, shift: bool, ctrl: bool| {
        let (mut painting, mut paint_tile) = (false, None);
        begin_map_pointer_interaction_with_modifiers(
            state,
            point,
            WINDOW,
            SCALE,
            &mut painting,
            &mut paint_tile,
            shift,
            ctrl,
            |_, _| {},
        );
        state.restore_pe_modifier_tool();
        state.tool
    };
    for tool in [
        EditTool::LevelTerrain,
        EditTool::RaiseTerrain,
        EditTool::LowerTerrain,
        EditTool::DeZone,
    ] {
        state.tool = tool;
        assert_eq!(press(&mut state, off_map, true, true), tool, "Shift wins");
        let on_map = tile_screen(&state, (5, 5));
        assert_eq!(press(&mut state, on_map, false, true), tool, "{tool:?}");
        assert_eq!(press(&mut state, off_map, false, true), EditTool::Bulldoze);
    }
    state.tool = EditTool::Road;
    assert_eq!(press(&mut state, off_map, false, true), EditTool::Road);
}

#[test]
fn mac_b_key_click_bulldozes_and_resets_the_bulldozer_sub_tool() {
    use crate::app::map_interaction::begin_map_pointer_interaction_with_modifiers;
    // On Mac the `ctrl_down` argument carries key code 0x0b (B).
    let press = |state: &mut ViewerState, tile: (usize, usize), shift: bool, b: bool| {
        let screen = tile_screen(state, tile);
        let (mut painting, mut paint_tile) = (false, None);
        begin_map_pointer_interaction_with_modifiers(
            state,
            screen,
            WINDOW,
            SCALE,
            &mut painting,
            &mut paint_tile,
            shift,
            b,
            |_, _| {},
        );
        painting
    };
    let mut state = fixture(EditTool::Road, AppMode::CityView, EngineFidelity::Mac68k);
    state.begin_network_drag(20, 20, NetworkKind::Road);
    state.update_network_drag_to((22, 20));
    state.release_left_mouse_drag(false);
    assert!(NetworkKind::Road.contains(state.city.building_at(21, 20)));

    // B is tested after Shift in `FUN_00002cb2`, so it wins.
    assert!(press(&mut state, (21, 20), true, true));
    assert_eq!(state.tool, EditTool::Bulldoze);
    assert!(!state.query_is_inspect);
    assert!(!NetworkKind::Road.contains(state.city.building_at(21, 20)));
    state.restore_pe_modifier_tool();
    assert_eq!(state.tool, EditTool::Road, "slot 0 is a local override");

    // `fffff10c = 0` is never restored: Bulldozer sub-tools fall back to
    // Bulldoze, on or off the map.
    for tool in [
        EditTool::LevelTerrain,
        EditTool::RaiseTerrain,
        EditTool::LowerTerrain,
        EditTool::SpreadTerrain,
        EditTool::DeZone,
    ] {
        state.tool = tool;
        press(&mut state, (5, 5), false, true);
        state.restore_pe_modifier_tool();
        assert_eq!(state.tool, EditTool::Bulldoze, "{tool:?}");
    }

    // The terrain-editor loop `FUN_0000810e` does not test B.
    let mut edit = fixture(EditTool::Trees, AppMode::EditNewMap, EngineFidelity::Mac68k);
    press(&mut edit, (20, 20), false, true);
    assert_eq!(edit.tool, EditTool::Trees);
    assert!(edit.pe_modifier_tool_restore.is_none());
}

#[test]
fn win95_centering_clamps_the_scroll_like_0x411770() {
    for fidelity in [EngineFidelity::Win95, EngineFidelity::Mac68k] {
        let mut state = fixture(EditTool::Center, AppMode::CityView, fidelity);
        state.zoom = 1.0;
        state.center_view_on_tile(127, 0, WINDOW, SCALE);
        let corner = state.camera;
        state.center_view_on_tile(126, 1, WINDOW, SCALE);
        if fidelity == EngineFidelity::Win95 {
            // Mode 2 keeps `scroll.x - center.x` within ±2000; both tiles
            // project past it, so both clamp to the same scroll.
            assert_eq!(state.camera, corner);
            state.center_view_on_tile(64, 64, WINDOW, SCALE);
            let mut free = fixture(EditTool::Center, AppMode::CityView, fidelity);
            free.zoom = 1.0;
            free.center_tile_at_viewport(64, 64, WINDOW, SCALE);
            assert_eq!(state.camera, free.camera, "in-bounds centring is unchanged");
        } else {
            assert_ne!(state.camera, corner);
        }
    }
}

#[test]
fn win95_scrollbar_thumbs_round_trip_like_0x4119f0_and_0x4118d0() {
    use crate::app::pe_scrollbars::geometry::{
        scroll_for_thumbs_for_test, thumb_positions_for_test,
    };
    let center = (512, 384);
    for mode in 0..3 {
        // A centred scroll (`scroll.y - center.y = -bias`) shows both thumbs at 50.
        let centred = scroll_for_thumbs_for_test(mode, center, Some(50), Some(50)).unwrap();
        assert_eq!(
            thumb_positions_for_test(mode, center, centred),
            Some((50, 50))
        );
        for pos in [0_u16, 1, 25, 49, 51, 99, 100] {
            let scroll = scroll_for_thumbs_for_test(mode, center, Some(pos), Some(pos)).unwrap();
            assert_eq!(
                thumb_positions_for_test(mode, center, scroll),
                Some((pos, pos)),
                "mode {mode} pos {pos}"
            );
        }
    }
    // Mode 0: thumb 0 is the -500 / -470 scroll limit, thumb 100 the opposite.
    assert_eq!(
        scroll_for_thumbs_for_test(0, (0, 0), Some(0), Some(0)),
        Some((500, 30))
    );
    assert_eq!(
        scroll_for_thumbs_for_test(0, (0, 0), Some(100), Some(100)),
        Some((-500, -470))
    );
}

#[test]
fn win95_doubled_zoom_halves_scrollbar_steps_like_0x43ff20() {
    use crate::app::map_interaction::begin_view_press;
    use crate::menubar::MenubarUi;
    let (w, h) = (WINDOW.0 as f32, WINDOW.1 as f32);
    let top = MenubarUi::occupied_top(SCALE);
    let setup = |zoom| {
        let mut state = fixture(EditTool::Road, AppMode::CityView, EngineFidelity::Win95);
        state.zoom = zoom;
        state.center_tile_at_viewport(64, 64, WINDOW, SCALE);
        state
    };
    let press_up = |zoom| {
        let mut state = setup(zoom);
        let before = state.camera;
        assert!(begin_view_press(
            &mut state,
            Vec2::new(w - 8.0, top + 8.0),
            WINDOW,
            SCALE
        ));
        assert!(state.end_pe_scrollbar_press(WINDOW, SCALE));
        state.camera - before
    };
    // `0x43ff20` halves `[0x4cad34]` again, so a doubled line is half as
    // many buffer pixels: the same on-screen distance as mode 2.
    let line = (h as i16 / 2) >> 1;
    let mut expected = setup(2.0);
    let start = expected.camera;
    expected.native_scroll_view_by((0, line >> 1), WINDOW, SCALE);
    let doubled = press_up(2.0);
    assert_eq!(doubled, expected.camera - start);
    let normal = press_up(1.0);
    assert!(
        (doubled.y - normal.y).abs() <= 2.0 * SCALE,
        "{doubled} {normal}"
    );
}

#[test]
fn win95_scrollbar_arrows_pages_and_size_box_scroll_like_0x411560() {
    use crate::app::map_interaction::begin_view_press;
    use crate::app::pe_scrollbars::geometry::BAR_FOR_TEST as BAR;
    use crate::menubar::MenubarUi;
    let (w, h) = (WINDOW.0 as f32, WINDOW.1 as f32);
    let top = MenubarUi::occupied_top(SCALE);
    let setup = |mode| {
        let mut state = fixture(EditTool::Road, mode, EngineFidelity::Win95);
        state.zoom = 1.0;
        state.center_tile_at_viewport(64, 64, WINDOW, SCALE);
        state
    };
    let line_v = (h as i16 / 2) >> 1;
    let line_h = (w as i16 / 2) >> 1;
    for mode in [AppMode::CityView, AppMode::EditNewMap] {
        for (point, delta) in [
            (Vec2::new(w - 8.0, top + 8.0), (0, line_v)),
            (Vec2::new(w - 8.0, h - BAR - 8.0), (0, -line_v)),
            (Vec2::new(8.0, h - 8.0), (line_h, 0)),
            (Vec2::new(w - BAR - 8.0, h - 8.0), (-line_h, 0)),
            // Track below / right of the centred thumb pages forward.
            (
                Vec2::new(w - 8.0, h - BAR * 2.0 - 4.0),
                (0, -(h as i16 / 2) * 2),
            ),
            (Vec2::new(BAR + 4.0, h - 8.0), ((w as i16 / 2) * 2, 0)),
        ] {
            let mut state = setup(mode);
            let mut expected = setup(mode);
            expected.native_scroll_view_by(delta, WINDOW, SCALE);
            assert!(begin_view_press(&mut state, point, WINDOW, SCALE));
            assert_eq!(state.camera, expected.camera, "{mode:?} {point:?}");
            assert!(state.end_pe_scrollbar_press(WINDOW, SCALE));
        }
        // The size box takes the press; the view proper reaches the tool.
        let mut state = setup(mode);
        let before = state.camera;
        assert!(begin_view_press(
            &mut state,
            Vec2::new(w - 8.0, h - 8.0),
            WINDOW,
            SCALE
        ));
        assert!(!begin_view_press(
            &mut state,
            Vec2::new(w - BAR - 1.0, 400.0),
            WINDOW,
            SCALE
        ));
        assert_eq!(state.camera, before);
    }
}

#[test]
fn win95_scrollbar_repeats_held_arrows_and_drops_dragged_thumb() {
    use crate::app::map_interaction::begin_view_press;
    use crate::app::pe_scrollbars::geometry::BAR_FOR_TEST as BAR;
    use crate::menubar::MenubarUi;
    use std::time::Duration;
    let (w, h) = (WINDOW.0 as f32, WINDOW.1 as f32);
    let top = MenubarUi::occupied_top(SCALE);
    let setup = || {
        let mut state = fixture(EditTool::Road, AppMode::CityView, EngineFidelity::Win95);
        state.zoom = 1.0;
        state.center_tile_at_viewport(64, 64, WINDOW, SCALE);
        state
    };
    let line_v = (h as i16 / 2) >> 1;

    // Held up arrow: one line on press, the next after 200 ms, then every 50 ms.
    let arrow = Vec2::new(w - 8.0, top + 8.0);
    let mut state = setup();
    let mut expected = setup();
    assert!(begin_view_press(&mut state, arrow, WINDOW, SCALE));
    expected.native_scroll_view_by((0, line_v), WINDOW, SCALE);
    assert!(!state.tick_pe_scrollbar_press(arrow, Duration::from_millis(199), WINDOW, SCALE));
    assert_eq!(state.camera, expected.camera);
    assert!(state.tick_pe_scrollbar_press(arrow, Duration::from_millis(1), WINDOW, SCALE));
    expected.native_scroll_view_by((0, line_v), WINDOW, SCALE);
    assert_eq!(state.camera, expected.camera);
    state.tick_pe_scrollbar_press(arrow, Duration::from_millis(100), WINDOW, SCALE);
    expected.native_scroll_view_by((0, line_v), WINDOW, SCALE);
    expected.native_scroll_view_by((0, line_v), WINDOW, SCALE);
    assert_eq!(state.camera, expected.camera);
    // Off the arrow, the repeat pauses.
    let before = state.camera;
    state.tick_pe_scrollbar_press(
        Vec2::new(300.0, 300.0),
        Duration::from_millis(500),
        WINDOW,
        SCALE,
    );
    assert_eq!(state.camera, before);
    assert!(state.end_pe_scrollbar_press(WINDOW, SCALE));

    // Thumb drag: tracking does not scroll; the drop applies `0x4118d0`.
    let mut state = setup();
    let (hpos, vpos) = state.pe_thumb_positions(WINDOW, SCALE).unwrap();
    let track_start = top + BAR;
    let room = (h - BAR - BAR) - track_start - BAR;
    let thumb = track_start + (room * f32::from(vpos) / 100.0).trunc();
    let grab = Vec2::new(w - 8.0, thumb + 4.0);
    let before = state.camera;
    assert!(begin_view_press(&mut state, grab, WINDOW, SCALE));
    assert_eq!(state.camera, before);
    state.tick_pe_scrollbar_press(
        Vec2::new(w - 8.0, h),
        Duration::from_millis(16),
        WINDOW,
        SCALE,
    );
    assert_eq!(state.camera, before, "SB_THUMBTRACK is ignored");
    assert!(state.end_pe_scrollbar_press(WINDOW, SCALE));
    assert_eq!(state.pe_thumb_positions(WINDOW, SCALE), Some((hpos, 100)));
}

#[test]
fn mac_scroll_bars_step_repeat_and_drop_both_axes_like_code5_61c2() {
    use crate::app::map_interaction::begin_view_press;
    use crate::app::pe_scrollbars::geometry::BAR_FOR_TEST as BAR;
    use crate::menubar::MenubarUi;
    use std::time::Duration;
    let (w, h) = (WINDOW.0 as f32, WINDOW.1 as f32);
    let top = MenubarUi::occupied_top(SCALE);
    let setup = |fidelity| {
        let mut state = fixture(EditTool::Road, AppMode::CityView, fidelity);
        state.zoom = 1.0;
        state.center_tile_at_viewport(64, 64, WINDOW, SCALE);
        state
    };
    let mac = || setup(EngineFidelity::Mac68k);

    // Exports 90..97: fixed steps through export 87, whatever the window size.
    for (point, delta) in [
        (Vec2::new(w - 8.0, top + 8.0), (0, 20)),
        (Vec2::new(w - 8.0, h - BAR - 8.0), (0, -20)),
        (Vec2::new(8.0, h - 8.0), (32, 0)),
        (Vec2::new(w - BAR - 8.0, h - 8.0), (-32, 0)),
        (Vec2::new(w - 8.0, h - BAR * 2.0 - 4.0), (0, -64)),
        (Vec2::new(BAR + 4.0, h - 8.0), (128, 0)),
    ] {
        let mut state = mac();
        let mut expected = mac();
        expected.native_scroll_view_by(delta, WINDOW, SCALE);
        assert!(begin_view_press(&mut state, point, WINDOW, SCALE));
        assert_eq!(state.camera, expected.camera, "{point:?}");
        // `TrackControl` keeps calling the action procedure with no delay.
        state.tick_pe_scrollbar_press(point, Duration::from_micros(16_667), WINDOW, SCALE);
        expected.native_scroll_view_by(delta, WINDOW, SCALE);
        assert_eq!(state.camera, expected.camera, "{point:?} repeat");
        assert!(state.end_pe_scrollbar_press(WINDOW, SCALE));
    }

    // A vertical thumb drop re-derives x from the horizontal control too
    // (`FUN_0000678a` reads both values); Win95 keeps x.
    for fidelity in [EngineFidelity::Mac68k, EngineFidelity::Win95] {
        let mut state = setup(fidelity);
        state.native_scroll_view_by((7, 0), WINDOW, SCALE);
        let (hpos, vpos) = state.pe_thumb_positions(WINDOW, SCALE).unwrap();
        let track_start = top + BAR;
        let room = (h - BAR - BAR) - track_start - BAR;
        let thumb = track_start + (room * f32::from(vpos) / 100.0).trunc();
        let before = state.camera;
        assert!(begin_view_press(
            &mut state,
            Vec2::new(w - 8.0, thumb + 4.0),
            WINDOW,
            SCALE
        ));
        state.tick_pe_scrollbar_press(
            Vec2::new(w - 8.0, h),
            Duration::from_millis(16),
            WINDOW,
            SCALE,
        );
        assert_eq!(state.camera, before, "{fidelity:?} tracking");
        assert!(state.end_pe_scrollbar_press(WINDOW, SCALE));
        assert_eq!(
            state.pe_thumb_positions(WINDOW, SCALE),
            Some((hpos, 100)),
            "{fidelity:?}"
        );
        if fidelity == EngineFidelity::Mac68k {
            assert_ne!(state.camera.x, before.x, "x snaps to the thumb grid");
        } else {
            assert_eq!(state.camera.x, before.x);
        }
    }

    // Presses in the map still reach the tool.
    let mut state = mac();
    assert!(!begin_view_press(
        &mut state,
        Vec2::new(300.0, 300.0),
        WINDOW,
        SCALE
    ));
}

#[test]
fn win95_view_cursor_is_arrow_over_scrollbars_and_host_ui_like_0x4104c0() {
    use crate::app::cursors::{GameCursor, HeldCursorKeys};
    let keys = HeldCursorKeys::default();
    let corner = Vec2::new(WINDOW.0 as f32 - 8.0, WINDOW.1 as f32 - 8.0);
    let view = Vec2::new(300.0, 300.0);
    let state = fixture(EditTool::Road, AppMode::CityView, EngineFidelity::Win95);
    let tool = state.cursor_kind(false);
    assert_ne!(tool, GameCursor::Arrow);
    assert_eq!(
        state.cursor_kind_at(false, view, WINDOW, SCALE, false, keys),
        tool
    );
    assert_eq!(
        state.cursor_kind_at(false, corner, WINDOW, SCALE, false, keys),
        GameCursor::Arrow
    );
    assert_eq!(
        state.cursor_kind_at(false, view, WINDOW, SCALE, true, keys),
        GameCursor::Arrow
    );
    // The scrollbar children get the arrow too; panning keeps Pan.
    let strip = Vec2::new(WINDOW.0 as f32 - 8.0, 300.0);
    assert_eq!(
        state.cursor_kind_at(false, strip, WINDOW, SCALE, false, keys),
        GameCursor::Arrow
    );
    assert_eq!(
        state.cursor_kind_at(true, corner, WINDOW, SCALE, true, keys),
        GameCursor::Pan
    );
}

#[test]
fn mac_cursor_is_tool_in_the_map_window_and_arrow_elsewhere_like_3adfc() {
    use crate::app::cursors::{GameCursor, HeldCursorKeys};
    let keys = HeldCursorKeys::default();
    let mac = fixture(EditTool::Road, AppMode::CityView, EngineFidelity::Mac68k);
    let tool = mac.cursor_kind(false);
    assert_ne!(tool, GameCursor::Arrow);
    // The scroll bars and grow box are in the map window's content region.
    for point in [
        Vec2::new(300.0, 300.0),
        Vec2::new(WINDOW.0 as f32 - 8.0, 300.0),
        Vec2::new(WINDOW.0 as f32 - 8.0, WINDOW.1 as f32 - 8.0),
    ] {
        assert_eq!(
            mac.cursor_kind_at(false, point, WINDOW, SCALE, false, keys),
            tool
        );
    }
    // Menubar, palette and other windows are not: cursor 0.
    assert_eq!(
        mac.cursor_kind_at(false, Vec2::new(300.0, 300.0), WINDOW, SCALE, true, keys),
        GameCursor::Arrow
    );
    assert_eq!(
        mac.cursor_kind_at(true, Vec2::new(300.0, 300.0), WINDOW, SCALE, true, keys),
        GameCursor::Pan
    );
}

#[test]
fn mac_held_keys_pick_the_centre_query_bulldoze_and_help_cursors_like_3adfc() {
    use crate::app::cursors::{GameCursor, HeldCursorKeys};
    let view = Vec2::new(300.0, 300.0);
    let at = |state: &ViewerState, host_ui, option, shift, b| {
        state.cursor_kind_at(
            false,
            view,
            WINDOW,
            SCALE,
            host_ui,
            HeldCursorKeys { option, shift, b },
        )
    };
    let city = fixture(EditTool::Road, AppMode::CityView, EngineFidelity::Mac68k);
    let tool = city.cursor_kind(false);
    // Option (`0xb`) is tested first, then Shift (`0x17`), then B (2).
    assert_eq!(at(&city, false, true, true, true), GameCursor::Center);
    assert_eq!(at(&city, false, false, true, true), GameCursor::Query);
    assert_eq!(at(&city, false, false, false, true), GameCursor::Bulldoze);
    assert_eq!(at(&city, false, false, false, false), tool);
    // Outside the map window only Shift matters: `0x1d`, CURS 1029.
    assert_eq!(at(&city, true, false, true, false), GameCursor::Help);
    assert_eq!(at(&city, true, true, false, true), GameCursor::Arrow);
    assert_eq!(GameCursor::Help.resource_id(), 1000 + 0x1d);

    // The map editor (`ffffe0c4 == 0`) tests only Option.
    let editor = fixture(
        EditTool::RaiseTerrain,
        AppMode::EditNewMap,
        EngineFidelity::Mac68k,
    );
    let terrain = editor.cursor_kind(false);
    assert_eq!(at(&editor, false, true, false, false), GameCursor::Center);
    assert_eq!(at(&editor, false, false, true, true), terrain);

    // Win95 hover ignores these keys.
    let pe = fixture(EditTool::Road, AppMode::CityView, EngineFidelity::Win95);
    assert_eq!(at(&pe, false, true, true, true), pe.cursor_kind(false));
}

#[test]
fn win95_shortcut_menu_arms_one_skipped_view_press_like_0x412884() {
    use crate::app::map_interaction::begin_view_press;
    use crate::app::shortcut_menu::MapShortcutItem;
    let target = |state: &ViewerState| tile_screen(state, (40, 40));
    let item_point = |state: &ViewerState, item| {
        (0..WINDOW.1)
            .flat_map(|y| {
                (0..WINDOW.0)
                    .step_by(4)
                    .map(move |x| Vec2::new(x as f32, y as f32))
            })
            .find(|&p| state.map_shortcut_item_at(p, WINDOW, SCALE) == Some(item))
            .expect("menu item on screen")
    };
    let inner = Vec2::new(300.0, 300.0);

    // Query (and any non-Center close) arms the skip; one view press clears it.
    let mut state = fixture(EditTool::Road, AppMode::CityView, EngineFidelity::Win95);
    let point = target(&state);
    assert!(state.open_map_shortcut_menu(point, WINDOW, SCALE));
    let query = item_point(&state, MapShortcutItem::QueryTile);
    state.click_map_shortcut_menu(query, WINDOW, SCALE);
    state.close_city_info_dialog();
    assert!(begin_view_press(&mut state, inner, WINDOW, SCALE));
    assert!(!begin_view_press(&mut state, inner, WINDOW, SCALE));

    // Escape / outside dismissal arms it too.
    assert!(state.open_map_shortcut_menu(point, WINDOW, SCALE));
    assert!(state.close_map_shortcut_menu());
    assert!(begin_view_press(&mut state, inner, WINDOW, SCALE));
    assert!(!begin_view_press(&mut state, inner, WINDOW, SCALE));

    // Center Map `0x412960` clears it.
    assert!(state.open_map_shortcut_menu(point, WINDOW, SCALE));
    let center = item_point(&state, MapShortcutItem::CenterMap);
    state.click_map_shortcut_menu(center, WINDOW, SCALE);
    assert!(!begin_view_press(&mut state, inner, WINDOW, SCALE));
}

#[test]
fn win95_right_click_shortcut_menu_centers_queries_and_bulldozes() {
    use crate::app::shortcut_menu::MapShortcutItem;
    let item_point = |state: &ViewerState, item: MapShortcutItem| {
        // The popup is clamped on screen, so search the whole window.
        (0..WINDOW.1)
            .flat_map(|y| {
                (0..WINDOW.0)
                    .step_by(4)
                    .map(move |x| Vec2::new(x as f32, y as f32))
            })
            .find(|&point| state.map_shortcut_item_at(point, WINDOW, SCALE) == Some(item))
            .expect("menu item on screen")
    };
    let mut state = fixture(EditTool::Road, AppMode::CityView, EngineFidelity::Win95);
    state.begin_network_drag(20, 20, NetworkKind::Road);
    state.update_network_drag_to((22, 20));
    state.release_left_mouse_drag(false);
    let road = tile_screen(&state, (21, 20));

    assert!(state.open_map_shortcut_menu(road, WINDOW, SCALE));
    let point = item_point(&state, MapShortcutItem::QueryTile);
    assert_eq!(
        state.click_map_shortcut_menu(point, WINDOW, SCALE),
        Some(MapShortcutItem::QueryTile)
    );
    assert!(state.map_shortcut_menu.is_none());
    assert!(state.city_info_dialog.is_some());
    assert_eq!(state.tool, EditTool::Road);
    state.close_city_info_dialog();

    assert!(state.open_map_shortcut_menu(road, WINDOW, SCALE));
    let point = item_point(&state, MapShortcutItem::BulldozeTile);
    state.click_map_shortcut_menu(point, WINDOW, SCALE);
    assert!(!NetworkKind::Road.contains(state.city.building_at(21, 20)));
    assert!(NetworkKind::Road.contains(state.city.building_at(22, 20)));
    assert_eq!(state.tool, EditTool::Road);

    let mut expected = fixture(EditTool::Road, AppMode::CityView, EngineFidelity::Win95);
    expected.camera = state.camera;
    expected.zoom = state.zoom;
    let target = tile_screen(&state, (40, 30));
    expected.pe_center_view_on_point(target, WINDOW, SCALE);
    assert!(state.open_map_shortcut_menu(target, WINDOW, SCALE));
    let point = item_point(&state, MapShortcutItem::CenterMap);
    state.click_map_shortcut_menu(point, WINDOW, SCALE);
    assert_eq!(
        state.camera, expected.camera,
        "no helicopter check or sound"
    );
    // `0x412960` moves the clicked pixel itself to the centre.
    let center = view_navigation::viewport_center(WINDOW);
    assert_eq!(state.tile_at_screen(center, WINDOW, SCALE), Some((40, 30)));
    let mut shifted = fixture(EditTool::Road, AppMode::CityView, EngineFidelity::Win95);
    shifted.camera = expected.camera;
    shifted.zoom = expected.zoom;
    shifted.center_view_on_tile(40, 30, WINDOW, SCALE);
    assert_ne!(
        state.camera, shifted.camera,
        "the shortcut does not snap to the tile point"
    );

    assert!(state.open_map_shortcut_menu(target, WINDOW, SCALE));
    assert_eq!(
        state.click_map_shortcut_menu(target - Vec2::new(50.0, 50.0), WINDOW, SCALE),
        None
    );
    assert!(state.map_shortcut_menu.is_none(), "outside click dismisses");

    let mut mac = fixture(EditTool::Road, AppMode::CityView, EngineFidelity::Mac68k);
    assert!(!mac.open_map_shortcut_menu(road, WINDOW, SCALE));
    let mut edit = fixture(EditTool::Road, AppMode::EditNewMap, EngineFidelity::Win95);
    assert!(!edit.open_map_shortcut_menu(road, WINDOW, SCALE));
}

#[test]
fn win95_sign_dialog_hit_test_has_ok_cancel_and_delete() {
    use crate::app::dialog_content::SignDialogAction;
    use crate::app::dialog_layout::{
        sign_dialog_cancel_rect, sign_dialog_delete_rect, sign_dialog_hit_test,
        sign_dialog_ok_rect, sign_dialog_rect,
    };
    let dialog = sign_dialog_rect(WINDOW);
    let center = |r: crate::app::FloatRect| Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5);
    assert_eq!(
        sign_dialog_hit_test(center(sign_dialog_ok_rect(dialog, true)), WINDOW, true),
        Some(SignDialogAction::Commit)
    );
    assert_eq!(
        sign_dialog_hit_test(center(sign_dialog_cancel_rect(dialog, true)), WINDOW, true),
        Some(SignDialogAction::Cancel)
    );
    assert_eq!(
        sign_dialog_hit_test(center(sign_dialog_delete_rect(dialog)), WINDOW, true),
        Some(SignDialogAction::Delete)
    );
    // Mac keeps its two-button editor: its hit test never reports Delete.
    assert_ne!(
        sign_dialog_hit_test(center(sign_dialog_delete_rect(dialog)), WINDOW, false),
        Some(SignDialogAction::Delete)
    );
}

#[test]
fn win95_sign_tool_shows_the_label_refusal_message_instead_of_opening_the_dialog() {
    let mut state = fixture(EditTool::Sign, AppMode::CityView, EngineFidelity::Win95);
    state.city.set_text_overlay(20, 20, 0x40);
    let screen = tile_screen(&state, (20, 20));
    let mut painting = false;
    let mut paint_tile = None;
    let mut effects = Vec::new();
    begin_map_pointer_interaction(
        &mut state,
        screen,
        WINDOW,
        SCALE,
        &mut painting,
        &mut paint_tile,
        false,
        |_, effect| effects.push(effect),
    );
    assert_eq!(
        effects,
        [MapInteractionFeedback::ShowMessage(
            "You can't place a label\nhere at this time"
        )]
    );
    assert!(state.sign_dialog.is_none());
    assert_eq!(state.city.text_overlay_at(20, 20), Some(0x40));
}
