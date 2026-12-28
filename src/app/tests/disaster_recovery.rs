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

fn run_aging_plant_recovery(fidelity: EngineFidelity, extension: &str) -> anyhow::Result<()> {
    let _live_growth_rng = LiveGrowthRng::enable();
    let directory = tempfile::tempdir()?;
    let path = directory.path().join(format!("two-plants.{extension}"));
    make_flood_fixture(&path, fidelity)?;

    let mut state = test_state(City::load(&path)?);
    state.engine_fidelity = fidelity;
    state.tool = EditTool::PowerPlantCoal;
    assert_eq!(state.place_building_at(51, 50, PLANT), 16);
    assert_eq!(state.place_building_at(59, 50, PLANT), 16);

    // Start with two plants connected to the same pump. The second plant has
    // one year left after the first retires.
    let [first_slot, second_slot] = [51, 59].map(|x| {
        let marker = state.city.text_overlay_at(x, 50).expect("plant marker");
        usize::from(
            marker
                .checked_sub(MIN_SIM_TEXT_ENTRIES)
                .expect("XMIC marker"),
        )
    });
    assert_ne!(first_slot, second_slot);
    assert!(state.city.set_microsim_stat0(first_slot, 50));
    assert!(state.city.set_microsim_stat0(second_slot, 49));
    // Let December run so the normal budget worker arms the January update.
    state.city.set_saved_date_and_day(
        CityDate {
            year: 1965,
            month: 11,
        },
        24,
    );
    state.city.set_city_funds(1_000);
    assert!(pump_is_powered(&state.city));
    state.city.save(&path)?;

    state.load_city(&path, WINDOW, 1.0)?;
    state.traffic.set_speed(GameSpeed::Cheetah);
    if fidelity == EngineFidelity::Mac68k {
        state.mac_loop_scheduler.start_captured_clock(0);
    }

    advance_until(&mut state, "first plant did not retire", |s| {
        s.city.building_at(51, 50) != PLANT
    })?;
    assert_eq!(
        (state.game_clock.year(), state.game_clock.month()),
        (1966, 1)
    );
    assert_eq!(state.city.microsim_at(first_slot).unwrap().tile_id, 0);
    assert_eq!(state.city.building_at(59, 50), PLANT);
    for x in FOOTPRINT {
        for y in 50..54 {
            assert_ne!(
                state.city.building_at(x, y),
                PLANT,
                "retired plant at {x},{y}"
            );
        }
    }
    advance_until(&mut state, "January grid rebuild did not finish", |s| {
        (s.game_clock.year(), s.game_clock.month()) >= (1966, 2)
    })?;
    assert!(pump_is_powered(&state.city));
    assert_eq!(state.city.microsim_at(second_slot).unwrap().stat0, 50);
    state.save_city(&path, WINDOW, 1.0)?;
    state.load_city(&path, WINDOW, 1.0)?;
    assert!(pump_is_powered(&state.city));
    assert_eq!(state.city.microsim_at(second_slot).unwrap().stat0, 50);
    state.traffic.set_speed(GameSpeed::Cheetah);
    if fidelity == EngineFidelity::Mac68k {
        state.mac_loop_scheduler.start_captured_clock(0);
    }
    advance_until(
        &mut state,
        "last plant did not retire and take the pump offline",
        |s| s.city.building_at(59, 50) != PLANT && !pump_is_powered(&s.city),
    )?;
    assert_eq!(
        (state.game_clock.year(), state.game_clock.month()),
        (1967, 1)
    );
    assert_eq!(state.city.building_at(PUMP.0, PUMP.1), PUMP_ID);
    assert_eq!(state.city.microsim_at(second_slot).unwrap().tile_id, 0);
    state.save_city(&path, WINDOW, 1.0)?;
    state.load_city(&path, WINDOW, 1.0)?;
    assert!(!pump_is_powered(&state.city));
    assert_eq!(state.city.building_at(PUMP.0, PUMP.1), PUMP_ID);
    assert_eq!(state.city.microsim_at(second_slot).unwrap().tile_id, 0);

    // Make capital available for replacement after verifying the saved outage.
    state.city.set_city_funds(10_000);
    state.tool = EditTool::Bulldoze;
    for x in FOOTPRINT {
        for y in 50..54 {
            if state.city.building_at(x, y) != 0 {
                state.bulldoze_at(x, y);
            }
        }
    }
    state.tool = EditTool::PowerPlantCoal;
    assert_eq!(state.place_building_at(51, 50, PLANT), 16);
    assert!(state.city.city_funds() < 10_000);
    assert!(pump_is_powered(&state.city));
    Ok(())
}

#[test]
fn win95_aging_plants_keep_power_until_last_retirement() -> anyhow::Result<()> {
    run_aging_plant_recovery(EngineFidelity::Win95, "sc2")
}

#[test]
fn mac68k_aging_plants_keep_power_until_last_retirement() -> anyhow::Result<()> {
    run_aging_plant_recovery(EngineFidelity::Mac68k, "city")
}

#[test]
fn power_shortage_tracks_published_allocation() -> anyhow::Result<()> {
    for (fidelity, extension) in [
        (EngineFidelity::Win95, "sc2"),
        (EngineFidelity::Mac68k, "city"),
    ] {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join(format!("power-district.{extension}"));
        let mut city = blank_city_layout_fixture(&path, "Power District");
        city.set_misc_u32_at(MISC_CITY_MODE_OFFSET, CITY_MODE_GAMEPLAY);
        city.set_saved_date(CityDate {
            year: 1965,
            month: 2,
        });
        city.set_city_funds(20_000);
        set_auto_budget_enabled_for_engine(&mut city, fidelity, true);
        set_no_disasters_enabled_for_engine(&mut city, fidelity, true);
        let customers: Vec<_> = (36..50)
            .flat_map(|x| (40..52).map(move |y| (x, y)))
            .collect();
        for &(x, y) in &customers {
            city.set_building(x, y, PUMP_ID);
            stamp_xbit_powerable(&mut city, x, y);
        }
        city.save(&path)?;

        let mut state = test_state(city);
        state.engine_fidelity = fidelity;
        state.load_city(&path, WINDOW, 1.0)?;
        state.tool = EditTool::PowerPlantGas;
        assert_eq!(state.place_building_at(32, 40, 0xc9), 16);
        state.traffic.set_speed(GameSpeed::Cheetah);
        if fidelity == EngineFidelity::Mac68k {
            state.mac_loop_scheduler.start_captured_clock(0);
        }
        advance_until(&mut state, "February power phase did not finish", |s| {
            s.game_clock.day() >= 2
        })?;
        let unpowered = |city: &City| {
            customers
                .iter()
                .copied()
                .filter(|&(x, y)| {
                    assert_eq!(city.building_at(x, y), PUMP_ID);
                    !city.tile_bits_at(x, y).is_some_and(TileBits::powered)
                })
                .collect::<Vec<_>>()
        };
        let outages = unpowered(&state.city);
        assert_eq!(outages.len(), 8, "{fidelity:?}");
        let (x, y) = outages[0];
        let power_query = |city: &City| {
            query_general_rows(city, x, y, fidelity)
                .into_iter()
                .find(|(label, _)| label == "Powered")
                .unwrap()
                .1
        };
        assert_eq!(power_query(&state.city), "No");
        assert!(
            state.service_status_line().contains("Power Shortage 8"),
            "{fidelity:?}"
        );

        state.toggle_ordinance(super::super::ordinances::ORDINANCE_ENERGY_CONSERVATION);
        assert_eq!(power_query(&state.city), "No");
        advance_until(&mut state, "March power phase did not finish", |s| {
            s.game_clock.month() == 3 && s.game_clock.day() >= 2
        })?;
        assert_eq!(unpowered(&state.city).len(), 0, "{fidelity:?}");
        assert_eq!(power_query(&state.city), "Yes");
        assert!(
            !state.service_status_line().contains("Power Shortage"),
            "{fidelity:?}"
        );
        state.save_city(&path, WINDOW, 1.0)?;
        state.load_city(&path, WINDOW, 1.0)?;
        assert_eq!(unpowered(&state.city).len(), 0, "{fidelity:?}");
        assert_eq!(power_query(&state.city), "Yes");
    }
    Ok(())
}

#[test]
fn water_shortage_follows_tower_reserve_across_monthly_allocations() -> anyhow::Result<()> {
    const PUMP: (usize, usize) = (30, 30);
    const TOWER: (usize, usize) = (32, 30);
    let customers: Vec<_> = (34..44)
        .flat_map(|x| (30..44).map(move |y| (x, y)))
        .collect();
    for (fidelity, extension) in [
        (EngineFidelity::Win95, "sc2"),
        (EngineFidelity::Mac68k, "city"),
    ] {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join(format!("water-district.{extension}"));
        let mut city = blank_city_layout_fixture(&path, "Water District");
        city.set_misc_u32_at(MISC_CITY_MODE_OFFSET, CITY_MODE_GAMEPLAY);
        city.set_misc_u32_at(0x68, 0);
        city.set_saved_date_and_day(
            CityDate {
                year: 1965,
                month: 2,
            },
            19,
        );
        city.set_mac_selected_water_height(8);
        set_auto_budget_enabled_for_engine(&mut city, fidelity, true);
        set_no_disasters_enabled_for_engine(&mut city, fidelity, true);

        stamp_complete_building_for_test(&mut city, 26, 29, PLANT, 4);
        for x in 26..30 {
            for y in 29..33 {
                stamp_xbit_powerable(&mut city, x, y);
            }
        }
        city.set_building(PUMP.0, PUMP.1, PUMP_ID);
        city.set_building(31, 30, 0x0f);
        stamp_complete_building_for_test(&mut city, TOWER.0, TOWER.1, 0xeb, 2);
        for &(x, y) in &customers {
            city.set_building(x, y, 0x70);
        }
        for (x, y) in
            customers
                .iter()
                .copied()
                .chain([PUMP, (31, 30), TOWER, (32, 31), (33, 30), (33, 31)])
        {
            let bits = TileBits::default()
                .with_powerable(true)
                .with_powered(true)
                .with_piped(true)
                .with_watered((x, y) == TOWER);
            city.set_tile_bits(x, y, bits);
        }

        let mut state = test_state(city);
        state.engine_fidelity = fidelity;
        state.game_clock = GameClock::new_with_day(1965, 2, 19);
        state.traffic.set_speed(GameSpeed::Cheetah);
        if fidelity == EngineFidelity::Mac68k {
            state.mac_loop_scheduler.start_captured_clock(0);
        }
        let dry = |city: &City| {
            customers
                .iter()
                .filter(|&&(x, y)| {
                    assert_eq!(city.building_at(x, y), 0x70);
                    !city.tile_bits_at(x, y).is_some_and(TileBits::watered)
                })
                .count()
        };
        assert_eq!(dry(&state.city), 140);
        assert!(
            state.service_status_line().contains("Water Shortage 140"),
            "{fidelity:?} before allocation"
        );
        advance_until(&mut state, "February water phase did not finish", |s| {
            s.game_clock.day() >= 20
        })?;
        assert_eq!(
            dry(&state.city),
            0,
            "{fidelity:?} tower supplies the deficit"
        );
        let storage = query_general_rows(&state.city, TOWER.0, TOWER.1, fidelity)
            .into_iter()
            .find(|(label, _)| label == "Watered")
            .unwrap()
            .1;
        assert_eq!(storage, "0 Stored Gallons");
        assert!(
            !state.service_status_line().contains("Water Shortage"),
            "{fidelity:?} after using reserve"
        );

        advance_until(&mut state, "March water phase did not finish", |s| {
            s.game_clock.month() == 3 && s.game_clock.day() >= 20
        })?;
        let shortage = dry(&state.city);
        assert!(
            (50..=100).contains(&shortage),
            "{fidelity:?} pump-only shortfall {shortage}"
        );
        assert!(
            state
                .service_status_line()
                .contains(&format!("Water Shortage {shortage}")),
            "{fidelity:?}"
        );
        state.save_city(&path, WINDOW, 1.0)?;
        assert_eq!(dry(&City::load(&path)?), shortage);
    }
    Ok(())
}

#[test]
fn treatment_warning_tracks_served_water_and_pollution_bonus() -> anyhow::Result<()> {
    let pollution_site = (40, 40);
    for (fidelity, extension) in [
        (EngineFidelity::Win95, "sc2"),
        (EngineFidelity::Mac68k, "city"),
    ] {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join(format!("treatment.{extension}"));
        let mut city = blank_city_layout_fixture(&path, "Treatment District");
        city.set_city_funds(20_000);
        city.set_misc_u32_at(MISC_CITY_MODE_OFFSET, CITY_MODE_GAMEPLAY);
        city.set_mac_selected_water_height(8);
        stamp_complete_building_for_test(&mut city, 26, 29, PLANT, 4);
        for x in 26..30 {
            for y in 29..33 {
                stamp_xbit_powerable(&mut city, x, y);
            }
        }
        city.set_building(30, 30, PUMP_ID);
        city.set_building(31, 30, 0x70);
        city.set_building(32, 30, 0x70);
        for x in 30..=32 {
            city.set_tile_bits(
                x,
                30,
                TileBits::default().with_powerable(true).with_piped(true),
            );
        }
        city.set_building(pollution_site.0, pollution_site.1, PLANT);
        city.set_traffic_density(pollution_site.0, pollution_site.1, 104);

        let mut state = test_state(city);
        state.engine_fidelity = fidelity;
        let pollution = |s: &ViewerState| {
            let map = if fidelity.uses_win95() {
                live_pollution_density_map_for_city(&s.city)
            } else {
                live_mac_pollution_density_map_for_city(&s.city)
            };
            map[density_map_index(pollution_site.0, pollution_site.1)]
        };
        state.sim_calendar_day1_power();
        state.sim_calendar_day20_water();
        assert!(state.city.tile_bits_at(31, 30).unwrap().watered());
        let untreated = pollution(&state);
        assert!(state.service_status_line().contains("Treatment Missing 1"));
        assert!(!state.service_status_line().contains("Treatment Missing 9"));

        state.tool = EditTool::WaterTreatment;
        assert_eq!(state.place_building_at(70, 70, 0xf4), 4, "{fidelity:?}");
        state.sim_calendar_day20_water();
        assert!(state.city.tile_bits_at(31, 30).unwrap().watered());
        assert!(!state.service_status_line().contains("Treatment Missing"));
        assert!(
            pollution(&state) < untreated,
            "{fidelity:?} pollution bonus"
        );
        state.save_city(&path, WINDOW, 1.0)?;
        let reopened = City::load(&path)?;
        let status = ServiceStatus::for_status_line(&reopened, 0, fidelity);
        assert_eq!(status.treatment_missing(), 0);
    }
    Ok(())
}
