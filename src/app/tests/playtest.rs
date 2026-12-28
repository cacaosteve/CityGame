//! Longitudinal CityGame checks using authored maps and the normal frame scheduler.

use super::*;
use crate::app::underground::UNDER_TILE_PIPES_LR;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::time::Duration;

const WINDOW: (u32, u32) = (800, 600);
const FRAME_TIME: Duration = Duration::from_millis(200);
const LAST_PHASE: u8 = crate::game_clock::DAYS_PER_MONTH - 1;
const POWER_LINK: (usize, usize) = (20, 32);
const CUT_POWER_MONTH: u32 = 3;
const RESTORE_POWER_MONTH: u32 = 5;
const REOPEN_MONTH: u32 = 6;

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum Fixture {
    Developing,
    Established,
}

impl Fixture {
    fn name(self) -> &'static str {
        match self {
            Self::Developing => "Developing",
            Self::Established => "Established",
        }
    }

    fn width(self) -> usize {
        match self {
            Self::Developing => 12,
            Self::Established => 36,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct StoredState {
    age_days: Option<u32>,
    date: Option<[u16; 2]>,
    funds: i32,
    bond_rates: Vec<u32>,
    rci_demand: [Option<i32>; 3],
    layout_hash: String,
    traffic_density_total: u32,
}

impl StoredState {
    fn read(city: &City) -> Self {
        let mut layout = Sha256::new();
        for y in 0..CITY_HEIGHT {
            for x in 0..CITY_WIDTH {
                layout.update([
                    city.building_at(x, y),
                    city.zone_at(x, y).unwrap_or_default().raw_bits(),
                    city.underground_at(x, y),
                    city.terrain_at(x, y),
                    city.altitude_at(x, y),
                ]);
            }
        }
        Self {
            age_days: city.city_age_days(),
            date: city
                .saved_date()
                .map(|date| [date.year, u16::from(date.month)]),
            funds: city.city_funds(),
            bond_rates: bond_rates_scaled_for_city(city),
            rci_demand: std::array::from_fn(|i| city.misc_i32_at(RCI_DEMAND_MISC_OFFSET + i * 4)),
            layout_hash: layout
                .finalize()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect(),
            traffic_density_total: trip_generator::traffic_density_microsim_sum(city),
        }
    }
}

#[derive(Serialize)]
struct MonthSample {
    month: u32,
    frames: usize,
    stored: StoredState,
    total_population: u32,
    workforce: u32,
    unemployment_percent: u32,
    developed_rci_tiles: [u32; 3],
    powered_rci_tiles: u32,
    watered_rci_tiles: u32,
    transit_passengers: [u32; 3],
    land_value_total: Option<u32>,
    pollution_total: Option<u32>,
    crime_total: Option<u32>,
    civic_flags: u32,
}

impl MonthSample {
    fn read(state: &ViewerState, month: u32, frames: usize) -> Self {
        let city = &state.city;
        let population = state.live_population_stats_for_fidelity();
        let transit = state.transit_passenger_stats();
        let (mut powered, mut watered) = (0, 0);
        for y in 0..CITY_HEIGHT {
            for x in 0..CITY_WIDTH {
                if rci_building_kind(city.building_at(x, y)).is_some() {
                    let bits = city.tile_bits_at(x, y).unwrap_or_default();
                    powered += u32::from(bits.powered());
                    watered += u32::from(bits.watered());
                }
            }
        }
        Self {
            month,
            frames,
            stored: StoredState::read(city),
            total_population: population.total_population,
            workforce: population.work_force,
            unemployment_percent: unemployment_percent_for_city_with_fidelity(
                city,
                population,
                state.engine_fidelity,
            ),
            developed_rci_tiles: [
                population.residential_tiles,
                population.commercial_tiles,
                population.industrial_tiles,
            ],
            powered_rci_tiles: powered,
            watered_rci_tiles: watered,
            transit_passengers: [transit.bus, transit.rail, transit.subway],
            land_value_total: city.land_value_density_sum(),
            pollution_total: city.pollution_density_sum(),
            crime_total: city.crime_density_sum(),
            civic_flags: match state.engine_fidelity {
                EngineFidelity::Win95 => city.rewards_available_mask(),
                EngineFidelity::Mac68k => city.mac_civic_latch(),
            },
        }
    }
}

#[derive(Serialize)]
struct Playtest {
    fixture: Fixture,
    engine: &'static str,
    opening: MonthSample,
    samples: Vec<MonthSample>,
    reopened_at_month: u32,
}

fn set_power_link(city: &mut City, connected: bool) {
    let (x, y) = POWER_LINK;
    city.set_building(x, y, if connected { 0x0f } else { 0 });
    city.set_tile_bits(x, y, TileBits::default().with_powerable(connected));
}

fn make_city(path: &Path, fixture: Fixture, fidelity: EngineFidelity) -> anyhow::Result<()> {
    let mut city = City::new_blank(path, fixture.name())?;
    if fidelity == EngineFidelity::Mac68k {
        city.kind = CityFileKind::MacCity;
    }
    city.set_misc_u32_at(MISC_CITY_MODE_OFFSET, CITY_MODE_GAMEPLAY);
    city.set_saved_date(CityDate {
        year: 1965,
        month: 1,
    });
    city.set_city_funds(100_000);
    initialize_new_city_budget_rows(&mut city, fidelity);
    set_auto_budget_enabled_for_engine(&mut city, fidelity, true);
    set_no_disasters_enabled_for_engine(&mut city, fidelity, true);
    set_rci_demand_for_test(&mut city, 900, 900, 900);
    if matches!(fixture, Fixture::Established) {
        assert!(append_bond_rate_for_city(&mut city, 5 * BOND_RATE_SCALE));
    }

    // A single connection between the power station and the developed district.
    for y in 30..34 {
        for x in 16..20 {
            city.set_building(x, y, 207);
            stamp_xbit_powerable(&mut city, x, y);
        }
    }
    set_power_link(&mut city, true);
    for column in 0..fixture.width() {
        let x = 21 + column;
        city.set_building(x, 34, 0x1e);
        if matches!(fixture, Fixture::Established) {
            city.set_building(x, 29, 0x2d);
            // Existing commuter routes start with some congestion.
            city.set_traffic_density(x, 34, 24);
        }
        let (zone, building) = match column * 3 / fixture.width() {
            0 => (ZONE_RESIDENTIAL_LIGHT, RESIDENTIAL_1X1_BUILDINGS[2]),
            1 => (ZONE_COMMERCIAL_LIGHT, COMMERCIAL_1X1_BUILDINGS[2]),
            _ => (ZONE_INDUSTRIAL_LIGHT, INDUSTRIAL_1X1_BUILDINGS[0]),
        };
        for y in 30..34 {
            let developed = matches!(fixture, Fixture::Established) || y >= 32 && column % 4 < 2;
            city.set_zone(x, y, if developed { zone | 0xf0 } else { zone });
            if developed {
                city.set_building(x, y, building);
                stamp_xbit_powerable(&mut city, x, y);
            }
        }
        city.set_underground(x, 33, UNDER_TILE_PIPES_LR);
        let pipe_bits = city.tile_bits_at(x, 33).unwrap_or_default();
        city.set_tile_bits(x, 33, pipe_bits.with_piped(true));
    }
    city.set_building(21, 33, 220);
    city.set_zone(21, 33, 0);
    city.set_terrain(20, 33, 0x10);
    city.set_tile_bits(20, 33, TileBits::default().with_water_tile(true));
    if matches!(fixture, Fixture::Established) {
        // Transit stops connect the residential and industrial ends of the district.
        for (origin_x, id) in [
            (24, RAIL_STATION_BUILDING_ID),
            (49, RAIL_STATION_BUILDING_ID),
            (25, BUS_DEPOT_BUILDING_ID),
            (50, BUS_DEPOT_BUILDING_ID),
        ] {
            let size = usize::from(xbld_tile_size(id));
            let y = if id == RAIL_STATION_BUILDING_ID {
                29 - size
            } else {
                35
            };
            for row in y..y + size {
                for x in origin_x..origin_x + size {
                    city.set_building(x, row, id);
                }
            }
        }
    }
    city.save(path)
}

fn advance_to_month_end(state: &mut ViewerState, date: [u16; 2]) -> anyhow::Result<usize> {
    for frame in 1..=2048 {
        state.advance_frame_simulation(FRAME_TIME);
        if state.city_info_dialog.is_some() {
            // Model dismissing notifications and reviews without edits.
            state.close_city_info_dialog();
        }
        // Use the published date. A January review may advance the visible
        // clock before all the calendar work for that date has been saved.
        let clock = game_clock_from_city(&state.city);
        if [clock.year(), u16::from(clock.month())] == date && clock.day() == LAST_PHASE {
            return Ok(frame);
        }
    }
    anyhow::bail!(
        "{:?} failed to reach the end of {date:?} from {}",
        state.engine_fidelity,
        state.game_clock.status_line()
    )
}

fn run_playtest(
    output: &Path,
    fixture: Fixture,
    fidelity: EngineFidelity,
    months: u32,
) -> anyhow::Result<Playtest> {
    // The unit-test default forces growth rolls to pass, including abandonment.
    // Keep the production stream active for the entire session and its reopen.
    let _live_growth_rng = LiveGrowthRng::enable();
    let (engine, ext) = match fidelity {
        EngineFidelity::Win95 => ("win95", "sc2"),
        EngineFidelity::Mac68k => ("mac68k", "city"),
    };
    let path = output.join(format!("{}-{engine}.{ext}", fixture.name()));
    make_city(&path, fixture, fidelity)?;
    let mut state = test_state(City::new_blank(&path, "Placeholder")?);
    state.engine_fidelity = fidelity;
    state.load_city(&path, WINDOW, 1.0)?;
    state.traffic.set_speed(GameSpeed::Cheetah);
    if fidelity == EngineFidelity::Mac68k {
        state.mac_loop_scheduler.start_captured_clock(0);
    }
    anyhow::ensure!(
        state.no_disasters_enabled,
        "{engine}: fixture disasters option was lost"
    );
    anyhow::ensure!(
        auto_budget_enabled_for_engine(&state.city, fidelity),
        "{engine}: fixture Auto-Budget option was lost"
    );

    let first_month = state.game_clock;
    let opening = MonthSample::read(&state, 0, 0);
    let mut samples = Vec::new();
    for month in 1..=months {
        match month {
            CUT_POWER_MONTH => set_power_link(&mut state.city, false),
            RESTORE_POWER_MONTH => set_power_link(&mut state.city, true),
            _ => {}
        }
        let target = first_month
            .wrapping_add_days((month - 1) * u32::from(crate::game_clock::DAYS_PER_MONTH));
        let frames = advance_to_month_end(&mut state, [target.year(), u16::from(target.month())])?;
        let sample = MonthSample::read(&state, month, frames);
        if month == 1 {
            eprintln!(
                "{engine} {fixture:?}, first month population: {} → {}",
                opening.total_population, sample.total_population
            );
        }
        if month == REOPEN_MONTH {
            state.save_city(&path, WINDOW, 1.0)?;
            let saved = City::load(&path)?;
            assert_eq!(
                sample.stored,
                StoredState::read(&saved),
                "{engine} {fixture:?} saved"
            );
            state.load_city(&path, WINDOW, 1.0)?;
            assert_eq!(
                sample.stored,
                StoredState::read(&state.city),
                "{engine} {fixture:?} reopened"
            );
            state.traffic.set_speed(GameSpeed::Cheetah);
        }
        samples.push(sample);
    }
    let before = samples[(CUT_POWER_MONTH - 2) as usize].powered_rci_tiles;
    let outage = samples[(CUT_POWER_MONTH - 1) as usize].powered_rci_tiles;
    let restored = samples[(RESTORE_POWER_MONTH - 1) as usize].powered_rci_tiles;
    anyhow::ensure!(
        before > outage && restored > outage,
        "{engine} {fixture:?}: power cut and restore should affect the district ({before}/{outage}/{restored})"
    );
    Ok(Playtest {
        fixture,
        engine,
        opening,
        samples,
        reopened_at_month: REOPEN_MONTH,
    })
}

#[test]
#[ignore = "runs a multi-month headless playtest in both simulation modes"]
fn authored_cities_longitudinal_playtest() -> anyhow::Result<()> {
    use std::io::Write;

    let months = match std::env::var("CITYGAME_PLAYTEST_MONTHS") {
        Ok(raw) => raw.parse::<u32>()?,
        Err(std::env::VarError::NotPresent) => 12,
        Err(error) => return Err(error.into()),
    };
    anyhow::ensure!((7..=1200).contains(&months), "playtest needs 7–1200 months");
    let directory = tempfile::tempdir()?;
    let mut cases = Vec::new();
    for fidelity in [EngineFidelity::Win95, EngineFidelity::Mac68k] {
        for fixture in [Fixture::Developing, Fixture::Established] {
            eprintln!("Running {months} months in {fidelity:?} on {fixture:?}");
            cases.push(run_playtest(directory.path(), fixture, fidelity, months)?);
        }
    }
    let report = serde_json::json!({
        "schema_version": 2,
        "growth_rolls": "production",
        "frame_time_ms": FRAME_TIME.as_millis(),
        "cut_power_month": CUT_POWER_MONTH,
        "restore_power_month": RESTORE_POWER_MONTH,
        "cases": cases,
    });
    if let Some(path) = std::env::var_os("CITYGAME_PLAYTEST_REPORT") {
        let file = std::fs::File::options()
            .create_new(true)
            .write(true)
            .open(path)?;
        let mut output = std::io::BufWriter::new(file);
        serde_json::to_writer_pretty(&mut output, &report)?;
        output.write_all(b"\n")?;
        output.flush()?;
    } else {
        println!("{}", serde_json::to_string_pretty(&report)?);
    }
    Ok(())
}
