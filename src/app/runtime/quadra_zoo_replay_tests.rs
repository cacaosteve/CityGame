use super::*;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[test]
#[ignore = "requires private Quadra ZooAge captures and save; see private fidelity evidence"]
fn mac_zoo_age_normal_path_replays_native_ticks() {
    let root = std::env::var_os("CITYGAME_MAC_ZOO_CAPTURE_DIR").unwrap();
    let root = Path::new(&root);
    let output = PathBuf::from(std::env::var_os("CITYGAME_MAC_ZOO_OUTPUT_DIR").unwrap());
    fs::create_dir_all(&output).unwrap();
    let save = std::env::var_os("CITYGAME_MAC_ZOO_SAVE").unwrap();
    let clock = fs::read_to_string(root.join("clock-input.txt")).unwrap();
    let mut lines = clock.lines();
    let mut header = lines
        .next()
        .unwrap()
        .split_whitespace()
        .map(|word| word.parse::<u32>().unwrap());
    let mut startup = MacTitleStartup::new(|| header.next().unwrap());
    startup.initialize_newspaper(header.next().unwrap());
    let mut music_ticks = header.by_ref().take(2).collect::<Vec<_>>().into_iter();
    let snapshot = |state: &ViewerState, stem: &str| {
        assert!(
            super::super::mac_auto_budget_enabled_for_city(&state.city),
            "auto-budget cleared at {stem}"
        );
        let mut xmic = Vec::new();
        for i in 0..150 {
            let m = state.city.microsim_at(i).unwrap();
            xmic.extend([m.tile_id, m.stat0]);
            for stat in [m.stat1, m.stat2, m.stat3] {
                xmic.extend(stat.to_be_bytes());
            }
        }
        fs::write(output.join(format!("{stem}-xmic.bin")), xmic).unwrap();
        let mut budget = Vec::new();
        for row in 0..16 {
            for field in 0..27 {
                let offset =
                    super::super::budget_row_misc_offset_for_city(&state.city, row, field).unwrap();
                budget.extend(
                    state
                        .city
                        .budget_misc_u32_at(offset)
                        .unwrap_or(0)
                        .to_be_bytes(),
                );
            }
        }
        fs::write(output.join(format!("{stem}-budget.bin")), budget).unwrap();
        println!(
            "STATE {stem} funds={} qd={:08x} game={:08x} lfsr={:04x} clock={:?} saved={:?} modal={:?}",
            state.city.city_funds(),
            state.mac_process_rng.seed(),
            state.mac_game_rng.state(),
            state.mac_app_lfsr.state(),
            state.game_clock,
            state.city.saved_date(),
            state.city_info_dialog
        );
        println!(
            "NOTICE {stem} {:?} {:?}",
            state.mac_loop_scheduler.status_message,
            state.status_panel_notice()
        );
    };
    let blank = crate::city::City::new_blank("Untitled.SC2", "Untitled").unwrap();
    let mut state = crate::app::tests::test_state(blank);
    state.engine_fidelity = EngineFidelity::Mac68k;
    startup.install(&mut state);
    commands::open_city_document(
        &mut state,
        Path::new(&save),
        (640, 480),
        1.0,
        |state| {
            assert!(
                state
                    .mac_music_callback(music_ticks.next().unwrap(), true)
                    .is_none()
            )
        },
        |_| (),
    )
    .unwrap();
    assert!(super::super::mac_auto_budget_enabled_for_city(&state.city));
    println!(
        "OPEN {} {:08x} {:08x} {:04x} {:?}",
        state.game_clock.day(),
        state.mac_process_rng.seed(),
        state.mac_game_rng.state(),
        state.mac_app_lfsr.state(),
        state.traffic.speed()
    );

    let mut index = 0;
    let mut previous = 0;
    let ns = |tick: u64| (tick * 1_000_000_000).div_ceil(60);
    for line in lines {
        let ticks: Vec<u64> = line
            .split_whitespace()
            .map(|word| word.parse().unwrap())
            .collect();
        let [prefix, actor_refresh, calendar, calendar_refresh] = ticks[..] else {
            panic!("expected four clock samples")
        };
        if calendar < previous {
            continue;
        }
        let waits = state.begin_mac_frame_actor_phase_with_tick_refresh(
            Duration::from_nanos(ns(prefix).saturating_sub(ns(previous))),
            || Duration::from_nanos(ns(actor_refresh) - ns(prefix)),
        );
        let advance = state.finish_mac_frame_calendar_phase_with_tick_refresh(
            Duration::from_nanos(ns(calendar) - ns(prefix)),
            waits,
            || Duration::from_nanos(ns(calendar_refresh) - ns(calendar)),
        );
        previous = calendar;
        if advance.days == 0 {
            continue;
        }
        assert_eq!(advance.days, 1);
        snapshot(&state, &format!("rust-{index:02}"));
        let bytes = crate::city::cgms_v4_from_city_for_test(&state.city).unwrap();
        fs::write(output.join(format!("rust-{index:02}.cgms")), bytes).unwrap();
        for (name, data) in [
            ("xplc", state.city.police_coverage_slice()),
            ("xfir", state.city.fire_coverage_slice()),
            ("xpop", state.city.population_density_slice()),
            ("xrog", state.city.rate_of_growth_slice()),
        ] {
            if let Some(data) = data {
                fs::write(output.join(format!("rust-{index:02}-{name}.bin")), data).unwrap();
            }
        }
        println!(
            "QUADRA {index} {:08x} {:08x}",
            state.mac_process_rng.seed(),
            state.mac_game_rng.state()
        );
        println!("LFSR {index} {:04x}", state.mac_app_lfsr.state());
        index += 1;
        if index == 367 {
            break;
        }
    }
    assert_eq!(index, 367);
}
