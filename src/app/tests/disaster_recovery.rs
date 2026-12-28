use super::*;
use std::time::Duration;

const WINDOW: (u32, u32) = (800, 600);
const SHORE: (usize, usize) = (50, 51);
const PUMP: (usize, usize) = (58, 51);
const PLANT: u8 = 207;
const FOOTPRINT: std::ops::Range<usize> = 51..55;
const PUMP_ID: u8 = 220;

fn make_flood_fixture(path: &Path, fidelity: EngineFidelity) -> anyhow::Result<()> {
    let mut city = City::new_blank(path, "Shoreline Utility")?;
    if fidelity == EngineFidelity::Mac68k {
        city.kind = CityFileKind::MacCity;
        city.set_mac_kind2_hotspot(SHORE.0 as u16, SHORE.1 as u16);
    }
    city.set_misc_u32_at(MISC_CITY_MODE_OFFSET, CITY_MODE_GAMEPLAY);
    city.set_saved_date(CityDate {
        year: 1965,
        month: 1,
    });
    city.set_city_funds(100_000);
    set_auto_budget_enabled_for_engine(&mut city, fidelity, true);
    set_no_disasters_enabled_for_engine(&mut city, fidelity, true);
    garrison_for_disasters(&mut city);

    // The plant sits below the transmission line and pump. Only the plant
    // district is exposed to water spreading from the east-facing bank.
    for (y, terrain) in [(50, 0x10), (51, 0x20), (52, 0x10)] {
        city.set_terrain(SHORE.0, y, terrain);
        city.set_altitude(SHORE.0, y, 5, 5);
        city.set_tile_bits(SHORE.0, y, TileBits::default().with_water_tile(true));
    }
    for x in FOOTPRINT {
        for y in 50..54 {
            city.set_altitude(x, y, 5, 0);
        }
    }
    for x in 55..58 {
        city.set_building(x, PUMP.1, 0x0f);
        stamp_xbit_powerable(&mut city, x, PUMP.1);
    }
    city.set_building(PUMP.0, PUMP.1, PUMP_ID);
    stamp_xbit_powerable(&mut city, PUMP.0, PUMP.1);
    city.save(path)
}

fn pump_is_powered(city: &City) -> bool {
    city.tile_bits_at(PUMP.0, PUMP.1)
        .is_some_and(|bits| bits.powered())
}

fn advance_until(
    state: &mut ViewerState,
    description: &str,
    mut condition: impl FnMut(&ViewerState) -> bool,
) -> anyhow::Result<usize> {
    for frame in 0..=1024 {
        if condition(state) {
            return Ok(frame);
        }
        state.advance_frame_simulation(Duration::from_millis(200));
        if state.city_info_dialog.is_some() {
            state.close_city_info_dialog();
        }
    }
    anyhow::bail!(
        "{:?}: {description} at {}",
        state.engine_fidelity,
        state.game_clock.status_line()
    )
}

fn run_flood_recovery(fidelity: EngineFidelity, extension: &str) -> anyhow::Result<()> {
    let _live_growth_rng = LiveGrowthRng::enable();
    let directory = tempfile::tempdir()?;
    let path = directory.path().join(format!("shoreline.{extension}"));
    make_flood_fixture(&path, fidelity)?;

    let mut state = test_state(City::new_blank(&path, "Placeholder")?);
    state.engine_fidelity = fidelity;
    state.load_city(&path, WINDOW, 1.0)?;
    state.traffic.set_speed(GameSpeed::Cheetah);
    if fidelity == EngineFidelity::Mac68k {
        state.mac_loop_scheduler.start_captured_clock(0);
    }

    state.tool = EditTool::PowerPlantCoal;
    assert_eq!(state.place_building_at(51, 50, PLANT), 16);
    advance_until(&mut state, "initial pump supply never came online", |s| {
        pump_is_powered(&s.city)
    })?;

    state.hover_tile = Some(SHORE);
    assert!(state.start_disaster(DisasterKind::Flood));
    advance_until(&mut state, "no flood markers appeared", |s| {
        s.city.has_active_disaster()
    })?;
    let held_clock = state.game_clock;
    let flood_frames = advance_until(&mut state, "flood markers never receded", |s| {
        !s.city.has_active_disaster()
    })?;
    assert_eq!(state.game_clock, held_clock);
    for x in FOOTPRINT {
        for y in 50..54 {
            assert_ne!(
                state.city.building_at(x, y),
                PLANT,
                "flood left plant tile {x},{y}"
            );
        }
    }
    assert_eq!(state.city.building_at(PUMP.0, PUMP.1), PUMP_ID);
    advance_until(&mut state, "pump stayed powered after the flood", |s| {
        !pump_is_powered(&s.city) && s.game_clock != held_clock
    })?;
    let damaged_footprint: Vec<_> = FOOTPRINT
        .flat_map(|x| (50..54).map(move |y| (x, y)))
        .map(|(x, y)| ((x, y), state.city.building_at(x, y)))
        .collect();
    let outage_age = state.city.city_age_days();
    state.save_city(&path, WINDOW, 1.0)?;
    state.load_city(&path, WINDOW, 1.0)?;
    assert_eq!(state.city.city_age_days(), outage_age);
    assert!(!state.city.has_active_disaster());
    assert!(!pump_is_powered(&state.city));
    assert_eq!(state.city.building_at(PUMP.0, PUMP.1), PUMP_ID);
    for ((x, y), building) in damaged_footprint {
        assert_eq!(
            state.city.building_at(x, y),
            building,
            "reopened damage at {x},{y}"
        );
    }
    state.traffic.set_speed(GameSpeed::Cheetah);
    if fidelity == EngineFidelity::Mac68k {
        state.mac_loop_scheduler.start_captured_clock(0);
    }

    state.tool = EditTool::Bulldoze;
    for x in FOOTPRINT {
        for y in 50..54 {
            if state.city.building_at(x, y) != 0 {
                state.bulldoze_at(x, y);
                assert_eq!(state.city.building_at(x, y), 0, "cleanup at {x},{y}");
            }
        }
    }
    let funds_before = state.city.city_funds();
    state.tool = EditTool::PowerPlantCoal;
    assert_eq!(state.place_building_at(51, 50, PLANT), 16);
    assert!(state.city.city_funds() < funds_before);
    let recovery_frames =
        advance_until(&mut state, "rebuilt plant failed to power the pump", |s| {
            pump_is_powered(&s.city)
        })?;

    state.save_city(&path, WINDOW, 1.0)?;
    state.load_city(&path, WINDOW, 1.0)?;
    assert!(!state.city.has_active_disaster());
    assert_eq!(state.city.building_at(51, 50), PLANT);
    assert_eq!(state.city.building_at(PUMP.0, PUMP.1), PUMP_ID);
    assert!(pump_is_powered(&state.city));
    eprintln!(
        "{fidelity:?}: flood receded in {flood_frames} frames, power returned in {recovery_frames} frames after rebuilding"
    );
    Ok(())
}

#[test]
fn win95_flood_recovery_restores_power() -> anyhow::Result<()> {
    run_flood_recovery(EngineFidelity::Win95, "sc2")
}

#[test]
fn mac68k_flood_recovery_restores_power() -> anyhow::Result<()> {
    run_flood_recovery(EngineFidelity::Mac68k, "city")
}
