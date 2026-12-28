use super::*;
use crate::app::bond_prompts::PeBondPrompt;
use std::time::Duration;

const WINDOW: (u32, u32) = (800, 600);
const FIRE_SERVICE: usize = 1;
const FUNDING_AFTER_CUT: u32 = 50;
const STARTING_CASH: i32 = 25;

fn advance_until(
    state: &mut ViewerState,
    description: &str,
    target: impl Fn(&ViewerState) -> bool,
) -> anyhow::Result<()> {
    for _ in 0..2048 {
        if target(state) {
            return Ok(());
        }
        if state.city_info_dialog.is_some() {
            state.close_city_info_dialog();
        }
        state.advance_frame_simulation(Duration::from_millis(200));
    }
    anyhow::bail!(
        "{:?}: {description} at {}",
        state.engine_fidelity,
        state.game_clock.status_line()
    )
}

fn open_and_run(state: &mut ViewerState, path: &Path) -> anyhow::Result<()> {
    state.load_city(path, WINDOW, 1.0)?;
    state.traffic.set_speed(GameSpeed::Cheetah);
    if state.engine_fidelity == EngineFidelity::Mac68k {
        state.mac_loop_scheduler.start_captured_clock(0);
    }
    Ok(())
}

fn ledger_entry(city: &City, row: usize, field: usize) -> u32 {
    let offset = budget_row_misc_offset_for_city(city, row, field).expect("budget row");
    city.budget_misc_u32_at(offset).expect("budget field")
}

fn run_budget_recovery(fidelity: EngineFidelity, extension: &str) -> anyhow::Result<()> {
    let _live_growth_rng = LiveGrowthRng::enable();
    let directory = tempfile::tempdir()?;
    let path = directory.path().join(format!("fire-district.{extension}"));
    let mut city = City::new_blank(&path, "Fire District")?;
    if fidelity == EngineFidelity::Mac68k {
        city.kind = CityFileKind::MacCity;
    }
    city.set_misc_u32_at(MISC_CITY_MODE_OFFSET, CITY_MODE_GAMEPLAY);
    city.set_saved_date(CityDate {
        year: 1964,
        month: 11,
    });
    city.set_city_funds(20_000);
    initialize_new_city_budget_rows(&mut city, fidelity);
    set_no_disasters_enabled_for_engine(&mut city, fidelity, true);
    set_auto_budget_enabled_for_engine(&mut city, fidelity, true);
    city.save(&path)?;

    let mut state = test_state(city);
    state.engine_fidelity = fidelity;
    open_and_run(&mut state, &path)?;
    state.tool = EditTool::FireStation;
    assert_eq!(state.place_building_at(48, 50, FIRE_STATION_BUILDING_ID), 9);
    // Run December's service census before the first January accrual. Mac
    // initializes both current and funding fields with defaults, and the first
    // monthly snapshot precedes its rebuild of the actual service counts.
    advance_until(&mut state, "missing first January accrual", |s| {
        s.game_clock == GameClock::new_with_day(1965, 1, 1)
    })?;
    let fire_row = BUDGET_SERVICE_ROW_START + FIRE_SERVICE;
    let ytd = BUDGET_SERVICE_YEAR_TO_DATE_FIELD;
    assert_eq!(ledger_entry(&state.city, fire_row, ytd), 100);
    // Start the distressed fixture with $25 after the new year opens.
    state.city.set_city_funds(STARTING_CASH);
    advance_until(&mut state, "missing annual fiscal-crisis notice", |s| {
        s.city_info_dialog == Some(CityInfoDialog::FiscalCrisis)
    })?;
    assert_eq!(state.game_clock, GameClock::new(1966, 1));
    let deficit = state.city.city_funds();
    assert_eq!(
        deficit,
        STARTING_CASH - 100,
        "{fidelity:?}: first annual fire expense"
    );
    assert!(!auto_budget_enabled_for_engine(&state.city, fidelity));

    if fidelity == EngineFidelity::Mac68k {
        // Let the notice finish its own timed continuation before opening Budget.
        state.advance_frame_simulation(Duration::from_secs(32));
    } else {
        state.close_city_info_dialog();
        state.advance_frame_simulation(Duration::ZERO);
    }
    assert_eq!(state.city_info_dialog, None);
    assert_eq!(state.city.city_funds(), deficit);

    state.open_city_info_dialog(CityInfoDialog::Budget);
    for _ in 0..10 {
        assert!(
            state.adjust_budget_service_funding_from_dialog(FIRE_SERVICE, -BUDGET_FUNDING_STEP)
        );
    }
    assert_eq!(
        budget_service_funding_percent_for_city(&state.city, FIRE_SERVICE),
        FUNDING_AFTER_CUT
    );
    let rate_percent = if fidelity.uses_win95() {
        let prompt = state.win95_issue_bond_prompt();
        let PeBondPrompt::IssueOffer { rate_percent } = prompt else {
            anyhow::bail!("Win95 refused the district's first bond: {prompt:?}");
        };
        assert!(state.accept_pe_bond_prompt(prompt));
        rate_percent
    } else {
        state.click_mac_issue_bond();
        let Some(CityInfoDialog::MacBondOffer {
            issue: true,
            rate_percent,
        }) = state.city_info_dialog
        else {
            anyhow::bail!("Mac68k refused the district's first bond");
        };
        assert!(state.answer_mac_bond_offer(true));
        rate_percent
    };
    state.close_city_info_dialog();
    let loan_balance = deficit + BUDGET_BOND_AMOUNT;
    assert_eq!(state.city.city_funds(), loan_balance);

    advance_until(&mut state, "missing June month end", |s| {
        game_clock_from_city(&s.city) == GameClock::new_with_day(1966, 6, 24)
    })?;
    let june_fire = ledger_entry(&state.city, fire_row, ytd);
    let june_bond = ledger_entry(&state.city, BUDGET_BOND_ROW, ytd);
    assert_eq!(june_fire, 100 + 5 * FUNDING_AFTER_CUT);
    assert_eq!(june_bond, 5 * rate_percent * BOND_RATE_SCALE);
    assert_eq!(state.city.city_funds(), loan_balance);
    state.save_city(&path, WINDOW, 1.0)?;
    open_and_run(&mut state, &path)?;
    assert_eq!(state.city.city_funds(), loan_balance);
    assert_eq!(
        bond_rates_scaled_for_city(&state.city),
        [rate_percent * BOND_RATE_SCALE]
    );
    assert!(!auto_budget_enabled_for_engine(&state.city, fidelity));
    assert_eq!(
        budget_service_funding_percent_for_city(&state.city, FIRE_SERVICE),
        FUNDING_AFTER_CUT
    );
    assert_eq!(ledger_entry(&state.city, fire_row, ytd), june_fire);
    assert_eq!(ledger_entry(&state.city, BUDGET_BOND_ROW, ytd), june_bond);

    advance_until(&mut state, "missing manual annual review", |s| {
        s.city_info_dialog == Some(CityInfoDialog::Budget)
    })?;
    assert_eq!(state.game_clock, GameClock::new(1967, 1));
    assert_eq!(
        state.city.city_funds(),
        loan_balance,
        "review holds settlement"
    );
    // January 1966 accrued before the cut and the issue. The other eleven
    // months billed half funding and one month's share of the bond coupon.
    let fire_cost = ((100 + 11 * FUNDING_AFTER_CUT) / 12) as i32;
    let interest = (11 * rate_percent * 100 / 12) as i32;
    let settled_balance = loan_balance - fire_cost - interest;
    state.close_city_info_dialog();
    advance_until(&mut state, "annual cash did not settle", |s| {
        s.city.city_funds() != loan_balance
    })?;
    assert_eq!(state.city.city_funds(), settled_balance);
    advance_until(&mut state, "calendar stalled after review", |s| {
        s.game_clock == GameClock::new_with_day(1967, 1, 1)
    })?;
    assert_eq!(
        state.city.city_funds(),
        settled_balance,
        "settlement occurs once"
    );
    eprintln!(
        "{fidelity:?}: fiscal balance {deficit}; {rate_percent}% bond restored cash to {loan_balance}; annual fire {fire_cost}, interest {interest}, settled {settled_balance}"
    );
    Ok(())
}

#[test]
fn win95_budget_recovery_with_bond_and_fire_funding() -> anyhow::Result<()> {
    run_budget_recovery(EngineFidelity::Win95, "sc2")
}

#[test]
fn mac68k_budget_recovery_with_bond_and_fire_funding() -> anyhow::Result<()> {
    run_budget_recovery(EngineFidelity::Mac68k, "city")
}

#[test]
fn mac_transit_zero_funding_survives_monthly_refresh_and_rubble_clear() -> anyhow::Result<()> {
    const ROAD_SERVICE: usize = 5;
    for extension in ["city", "sc2"] {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join(format!("transit.{extension}"));
        let mut city = blank_city_layout_fixture(&path, "Transit District");
        let fidelity = EngineFidelity::Mac68k;
        city.set_misc_u32_at(MISC_CITY_MODE_OFFSET, CITY_MODE_GAMEPLAY);
        city.set_saved_date(CityDate {
            year: 1965,
            month: 2,
        });
        city.set_city_funds(30_000);
        initialize_new_city_budget_rows(&mut city, fidelity);
        set_auto_budget_enabled_for_engine(&mut city, fidelity, true);
        set_no_disasters_enabled_for_engine(&mut city, fidelity, true);

        // A dormant Transit Authority with no historical spending. Its
        // funding is the only nonzero entry in each transit row.
        for service in ROAD_SERVICE..BUDGET_SERVICE_COUNT {
            let mut values = [0; BUDGET_SERVICE_MISC_STRIDE];
            values[BUDGET_SERVICE_FUNDING_FIELD] = 5;
            let offset = budget_service_misc_offset_for_city(&city, service, 0).unwrap();
            city.set_budget_misc_u32_values(offset, &values);
        }
        city.set_building(20, 20, 1);
        city.save(&path)?;
        let mut state = test_state(city);
        state.engine_fidelity = fidelity;
        open_and_run(&mut state, &path)?;

        state.open_city_info_dialog(CityInfoDialog::Budget);
        assert!(state.adjust_budget_service_funding_from_dialog(ROAD_SERVICE, -5));
        state.close_city_info_dialog();
        let assert_funding = |city: &City, value| {
            for service in ROAD_SERVICE..BUDGET_SERVICE_COUNT {
                assert_eq!(
                    mac_budget_service_funding_raw_for_city(city, service),
                    value,
                    "{extension} transit service {service}"
                );
            }
        };
        assert_funding(&state.city, 0);
        state.tool = EditTool::Bulldoze;
        state.bulldoze_at(20, 20);
        assert_eq!(state.city.building_at(20, 20), 0);
        assert_funding(&state.city, 0);
        advance_until(&mut state, "March budget never published", |s| {
            s.game_clock.month() == 3 && s.game_clock.day() >= 1
        })?;
        assert_funding(&state.city, 0);
        state.save_city(&path, WINDOW, 1.0)?;
        open_and_run(&mut state, &path)?;
        assert_funding(&state.city, 0);

        // Win-layout option and ordinance writers also extend the saved MISC.
        assert!(set_auto_budget_enabled_for_engine(
            &mut state.city,
            fidelity,
            false
        ));
        assert!(set_auto_budget_enabled_for_engine(
            &mut state.city,
            fidelity,
            true
        ));
        state.toggle_ordinance(super::super::ordinances::ORDINANCE_ENERGY_CONSERVATION);
        assert_funding(&state.city, 0);

        state.tool = EditTool::Road;
        state.begin_network_drag(30, 50, NetworkKind::Road);
        state.update_network_drag_to((109, 50));
        assert_eq!(state.finish_network_drag().unwrap().1, 80);
        advance_until(&mut state, "underfunded road never deteriorated", |s| {
            (30..=109).any(|x| is_rubble_tile(s.city.building_at(x, 50)))
        })?;
        assert_funding(&state.city, 0);
        state.open_city_info_dialog(CityInfoDialog::Budget);
        for _ in 0..20 {
            assert!(state.adjust_budget_service_funding_from_dialog(ROAD_SERVICE, 5));
        }
        state.close_city_info_dialog();
        assert_funding(&state.city, 100);

        let damaged: Vec<_> = (30..=109)
            .filter(|&x| is_rubble_tile(state.city.building_at(x, 50)))
            .collect();
        for x in damaged {
            state.begin_network_drag(x, 50, NetworkKind::Road);
            assert_eq!(state.finish_network_drag().unwrap().1, 1);
        }
        assert!((30..=109).all(|x| is_road_tile(state.city.building_at(x, 50))));
        let recovery_month = (state.game_clock.year(), state.game_clock.month());
        state.save_city(&path, WINDOW, 1.0)?;
        open_and_run(&mut state, &path)?;
        advance_until(
            &mut state,
            "funded February/March recovery did not advance",
            |s| {
                (s.game_clock.year(), s.game_clock.month()) > recovery_month
                    && s.game_clock.day() >= 19
            },
        )?;
        assert_funding(&state.city, 100);
        assert!((30..=109).all(|x| is_road_tile(state.city.building_at(x, 50))));
    }
    Ok(())
}

#[test]
fn win95_zero_transit_budget_survives_repairs_and_reopen() -> anyhow::Result<()> {
    const ROAD_SERVICE: usize = 5;
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("transit.sc2");
    let mut city = blank_city_layout_fixture(&path, "Transit District");
    let fidelity = EngineFidelity::Win95;
    city.set_misc_u32_at(MISC_CITY_MODE_OFFSET, CITY_MODE_GAMEPLAY);
    city.set_saved_date(CityDate {
        year: 1965,
        month: 2,
    });
    city.set_city_funds(30_000);
    initialize_new_city_budget_rows(&mut city, fidelity);
    set_auto_budget_enabled_for_engine(&mut city, fidelity, true);
    set_no_disasters_enabled_for_engine(&mut city, fidelity, true);
    for service in ROAD_SERVICE..BUDGET_SERVICE_COUNT {
        let mut values = [0; BUDGET_SERVICE_MISC_STRIDE];
        values[BUDGET_SERVICE_FUNDING_FIELD] = 5;
        let offset = budget_service_misc_offset_for_city(&city, service, 0).unwrap();
        city.set_budget_misc_u32_values(offset, &values);
    }
    city.set_building(20, 20, 1);
    city.save(&path)?;

    let mut state = test_state(city);
    state.engine_fidelity = fidelity;
    open_and_run(&mut state, &path)?;
    state.open_city_info_dialog(CityInfoDialog::Budget);
    assert!(state.adjust_win95_budget_funding_group(ROAD_SERVICE..BUDGET_SERVICE_COUNT, -5, true));
    state.close_city_info_dialog();
    let assert_funding = |city: &City, value| {
        for service in ROAD_SERVICE..BUDGET_SERVICE_COUNT {
            assert_eq!(
                budget_service_funding_raw_for_city(city, service),
                value,
                "service {service}"
            );
        }
    };
    assert_funding(&state.city, 0);
    state.tool = EditTool::Bulldoze;
    state.bulldoze_at(20, 20);
    assert_eq!(state.city.building_at(20, 20), 0);
    assert_funding(&state.city, 0);
    state.save_city(&path, WINDOW, 1.0)?;
    open_and_run(&mut state, &path)?;
    assert_funding(&state.city, 0);
    let road_funding =
        budget_service_funding_misc_offset_for_city(&state.city, ROAD_SERVICE).unwrap();
    assert_eq!(state.city.budget_misc_u32_at(road_funding), Some(0));
    assert!(state.city.chunk("CGBF").is_some());

    state.tool = EditTool::Road;
    state.begin_network_drag(30, 50, NetworkKind::Road);
    state.update_network_drag_to((109, 50));
    assert_eq!(state.finish_network_drag().unwrap().1, 80);
    advance_until(
        &mut state,
        "underfunded Win95 road never deteriorated",
        |s| (30..=109).any(|x| is_rubble_tile(s.city.building_at(x, 50))),
    )?;
    assert_funding(&state.city, 0);
    state.open_city_info_dialog(CityInfoDialog::Budget);
    for _ in 0..20 {
        assert!(state.adjust_win95_budget_funding_group(
            ROAD_SERVICE..BUDGET_SERVICE_COUNT,
            5,
            true
        ));
    }
    state.close_city_info_dialog();
    assert_funding(&state.city, 100);

    let damaged: Vec<_> = (30..=109)
        .filter(|&x| is_rubble_tile(state.city.building_at(x, 50)))
        .collect();
    for x in damaged {
        state.begin_network_drag(x, 50, NetworkKind::Road);
        assert_eq!(state.finish_network_drag().unwrap().1, 1);
    }
    assert!((30..=109).all(|x| is_road_tile(state.city.building_at(x, 50))));
    state.save_city(&path, WINDOW, 1.0)?;
    open_and_run(&mut state, &path)?;
    assert_funding(&state.city, 100);
    assert!(state.city.chunk("CGBF").is_none());
    assert!((30..=109).all(|x| is_road_tile(state.city.building_at(x, 50))));
    Ok(())
}
