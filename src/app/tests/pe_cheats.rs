use super::*;
use crate::app::bond_prompts::PeBondPrompt;
use crate::app::budget::outstanding_bond_count_for_city;
use crate::app::disaster_start::disaster_kind_misc_type;
use crate::app::pe_cheats::PeCheatMatcher;

fn win95_city() -> ViewerState {
    let mut state = test_state(City::new_blank("cheats.sc2", "Cheats").unwrap());
    state.mode = AppMode::CityView;
    state.engine_fidelity = EngineFidelity::Win95;
    state.city.set_city_funds(20_000);
    state
}

fn type_text(state: &mut ViewerState, text: &str) -> Vec<(bool, Option<PeBondPrompt>)> {
    text.bytes()
        .map(|ch| {
            let feed = state.feed_pe_cheat_char(ch);
            (feed.consumed, feed.prompt)
        })
        .collect()
}

#[test]
fn win95_cheat_matcher_follows_the_wm_char_handler_0x40ca30() {
    let completed = |text: &str| {
        let mut matcher = PeCheatMatcher::default();
        text.bytes()
            .filter_map(|ch| matcher.feed(ch))
            .collect::<Vec<_>>()
    };
    assert_eq!(completed("fund"), vec![0]);
    assert_eq!(completed("joke"), vec![7]);
    assert_eq!(completed("xxnoahxx"), vec![3]);
    // The first sequence with a matching first byte wins: `noah` shadows `newhouse`.
    assert!(completed("newhouse").is_empty());
    // A mismatch resets without re-testing the character that broke the match.
    assert!(completed("ffund").is_empty());
    assert_eq!(completed("fxfund"), vec![0]);
}

#[test]
fn win95_typed_cheats_run_their_jump_table_arms() {
    let mut state = win95_city();
    let feeds = type_text(&mut state, "fund");
    assert_eq!(
        feeds
            .iter()
            .map(|(consumed, _)| *consumed)
            .collect::<Vec<_>>(),
        vec![false, true, true, true]
    );
    let prompt = feeds[3].1.expect("fund offers a bond");
    assert_eq!(prompt, PeBondPrompt::IssueOffer { rate_percent: 25 });
    assert!(prompt.message().starts_with("Current Rates are 25%"));
    let bonds = outstanding_bond_count_for_city(&state.city);
    assert!(state.accept_pe_bond_prompt(prompt));
    assert_eq!(state.city.city_funds(), 30_000);
    assert_eq!(outstanding_bond_count_for_city(&state.city), bonds + 1);

    let funds = state.city.city_funds();
    type_text(&mut state, "cass");
    assert_eq!(state.city.city_funds(), funds + 250);

    state.city.pe_w_trigger_disaster = 0;
    type_text(&mut state, "noah");
    assert_eq!(
        u32::from(state.city.pe_w_trigger_disaster),
        disaster_kind_misc_type(DisasterKind::BlizzardFlood)
    );
    assert_eq!(
        state.pe_idle_scheduler.pending_disaster_point,
        Some(state.city.pe_city_center())
    );

    assert!(state.military_base_dialog.is_none());
    type_text(&mut state, "gilmartin");
    assert!(state.military_base_dialog.is_some());
    // The dialog is modal, so typing is not seen until it closes.
    state.military_base_dialog = None;

    let mut mac = win95_city();
    mac.engine_fidelity = EngineFidelity::Mac68k;
    let funds = mac.city.city_funds();
    assert!(
        type_text(&mut mac, "cass")
            .iter()
            .all(|feed| *feed == (false, None))
    );
    assert_eq!(mac.city.city_funds(), funds);
}

#[test]
fn win95_fund_cheat_refuses_past_fifty_bonds() {
    let mut state = win95_city();
    while outstanding_bond_count_for_city(&state.city) < 50 {
        assert!(state.accept_pe_bond_prompt(PeBondPrompt::IssueOffer { rate_percent: 25 }));
    }
    let feeds = type_text(&mut state, "fund");
    assert_eq!(feeds[3].1, Some(PeBondPrompt::IssueLimit));
}

#[test]
fn win95_budget_bond_buttons_prompt_like_0x473a40_and_0x473bb0() {
    let mut state = win95_city();
    assert!(state.budget_bond_action_enabled(true));
    assert!(state.budget_bond_action_enabled(false));
    assert_eq!(state.win95_repay_bond_prompt(), None);

    let rate = crate::app::budget::bond_issue_rate_percent_for_city(&state.city);
    let prompt = state.win95_issue_bond_prompt();
    assert_eq!(prompt, PeBondPrompt::IssueOffer { rate_percent: rate });
    assert!(prompt.asks_yes_no());
    assert_eq!(outstanding_bond_count_for_city(&state.city), 0);
    assert!(state.accept_pe_bond_prompt(prompt));
    assert_eq!(outstanding_bond_count_for_city(&state.city), 1);
    assert_eq!(state.city.city_funds(), 30_000);

    assert!(state.accept_pe_bond_prompt(PeBondPrompt::IssueOffer { rate_percent: 9 }));
    let repay = state.win95_repay_bond_prompt().expect("bonds outstanding");
    assert_eq!(repay, PeBondPrompt::RepayOffer { rate_percent: rate });
    assert!(
        repay
            .message()
            .starts_with(&format!("Oldest Bond Rate is {rate}%"))
    );

    state.city.set_city_funds(9_999);
    let needs_cash = state.win95_repay_bond_prompt().unwrap();
    assert_eq!(needs_cash, PeBondPrompt::RepayNeedsCash);
    assert!(!needs_cash.asks_yes_no());
    assert!(!state.accept_pe_bond_prompt(needs_cash));
    assert_eq!(outstanding_bond_count_for_city(&state.city), 2);

    state.city.set_city_funds(10_000);
    assert!(state.accept_pe_bond_prompt(repay));
    assert_eq!(state.city.city_funds(), 0);
    assert_eq!(
        state.win95_repay_bond_prompt(),
        Some(PeBondPrompt::RepayNeedsCash)
    );
}

#[test]
fn win95_joke_cheat_opens_the_timed_modal_dialog_0xe8() {
    let mut state = win95_city();
    type_text(&mut state, "joke");
    assert!(state.pe_joke_dialog.is_some());
    assert!(state.pe_dialog_owns_input());
    // Modal: typing does not reach the cheat matcher.
    let funds = state.city.city_funds();
    type_text(&mut state, "cass");
    assert_eq!(state.city.city_funds(), funds);

    let window = (1024, 768);
    assert!(state.pe_joke_dialog_pointer_down(Vec2::new(2.0, 2.0), window));
    assert!(state.pe_joke_dialog.is_some());

    state.advance_pe_joke_dialog(Duration::from_millis(4999));
    assert!(state.pe_joke_dialog.is_some());
    state.advance_pe_joke_dialog(Duration::from_millis(1));
    assert!(state.pe_joke_dialog.is_none());
    assert!(!state.pe_dialog_owns_input());

    type_text(&mut state, "joke");
    let close = crate::app::joke_dialog::pe_joke_close_rect(
        crate::app::joke_dialog::pe_joke_dialog_rect(window),
    );
    assert!(state.pe_joke_dialog_pointer_down(Vec2::new(close.x + 2.0, close.y + 2.0), window));
    assert!(state.pe_joke_dialog.is_none());
    assert!(!state.pe_joke_dialog_pointer_down(Vec2::new(2.0, 2.0), window));
}

#[test]
fn win95_priscilla_inserts_debug_menu_223_and_runs_its_handlers() {
    use crate::menu_model::{CMD_PE_DEBUG_FIRST, PE_DEBUG_MENU_TITLE};
    let mut state = win95_city();
    assert!(!state.menu_checks.menu_visible(PE_DEBUG_MENU_TITLE));
    let funds = state.city.city_funds();
    state.run_pe_debug_command(1);
    assert_eq!(state.city.city_funds(), funds);

    type_text(&mut state, "priscilla");
    assert!(state.menu_checks.pe_debug_menu);
    assert!(state.menu_checks.menu_visible(PE_DEBUG_MENU_TITLE));
    let debug = crate::menu_model::menus()
        .iter()
        .position(|menu| menu.title == PE_DEBUG_MENU_TITLE)
        .unwrap();
    assert_eq!(crate::menu_model::menus()[debug + 1].title, "Help");
    assert!(matches!(
        crate::app::command_bus::app_command_for_menu_command(CMD_PE_DEBUG_FIRST + 11),
        Some(AppCommand::PeDebug(11))
    ));

    state.run_pe_debug_command(1);
    assert_eq!(state.city.city_funds(), funds + 500_000);

    state.run_pe_debug_command(7);
    assert_eq!(
        u32::from(state.city.pe_w_trigger_disaster),
        disaster_kind_misc_type(DisasterKind::Firestorm)
    );
    assert_eq!(
        state.pe_idle_scheduler.pending_disaster_point,
        Some(state.city.pe_city_center())
    );

    state.run_pe_debug_command(4);
    assert_eq!(
        u32::from(state.city.pe_w_trigger_disaster),
        disaster_kind_misc_type(DisasterKind::Meltdown)
    );
    assert_eq!(state.pe_idle_scheduler.pending_disaster_point, Some((0, 0)));

    let mut crt = state.pe_process_crt;
    let y = crt.random_mod(126) + 1;
    let x = crt.random_mod(126) + 1;
    state.run_pe_debug_command(6);
    assert_eq!(
        u32::from(state.city.pe_w_trigger_disaster),
        disaster_kind_misc_type(DisasterKind::Volcano)
    );
    assert_eq!(
        state.pe_idle_scheduler.pending_disaster_point,
        Some((x as i16, y as i16))
    );
    assert_eq!(state.pe_process_crt, crt);

    // Graph Kludge: newest-12 maximum (floored) clamps all 52 samples.
    state.city.set_chunk_u32_values("XGRP", 0, &[0; 16 * 52]);
    let mut series = vec![5_u32; 52];
    series[3] = 40;
    series[20] = 900;
    state.city.set_chunk_u32_values("XGRP", 0, &series);
    let mut police = vec![0_u32; 52];
    police[30] = 500;
    state.city.set_chunk_u32_values("XGRP", 8 * 52 * 4, &police);
    state.run_pe_debug_command(11);
    let graph = state.city.chunk_u32_values("XGRP", 0, 52);
    assert_eq!(graph[3], 40);
    assert_eq!(graph[20], 40);
    assert_eq!(graph[0], 5);
    assert_eq!(
        state.city.chunk_u32_values("XGRP", 8 * 52 * 4 + 30 * 4, 1),
        vec![100]
    );
    // Each kept maximum becomes the graph scale; series 1..3 share series 0's.
    let maxima = state.city.pe_graph_maxima();
    assert_eq!(maxima[..4], [40; 4]);
    assert_eq!(maxima[8], 100);
    assert_eq!(maxima[10], 150);

    let mut mac = win95_city();
    mac.engine_fidelity = EngineFidelity::Mac68k;
    mac.menu_checks.pe_debug_menu = true;
    mac.menu_checks.mac_fidelity = true;
    assert!(!mac.menu_checks.menu_visible(PE_DEBUG_MENU_TITLE));
}

#[test]
fn win95_about_dialog_0x64_pauses_scrolls_credits_and_replays_its_cue() {
    use crate::app::about_dialog::{PE_ABOUT_MUSIC, PE_ABOUT_TIMER, pe_about_ok_rect};
    use crate::menu_model::{CMD_PE_ABOUT, MenuEntry, menus, visible_items};
    let help = menus().iter().find(|menu| menu.title == "Help").unwrap();
    let has_about = |checks| {
        visible_items(help, checks).iter().any(|item| {
            matches!(
                item,
                MenuEntry::Command {
                    id: CMD_PE_ABOUT,
                    ..
                }
            )
        })
    };
    assert!(has_about(crate::menu_model::MenuCheckState::default()));
    assert!(!has_about(crate::menu_model::MenuCheckState {
        mac_fidelity: true,
        ..Default::default()
    }));
    assert!(matches!(
        crate::app::command_bus::app_command_for_menu_command(CMD_PE_ABOUT),
        Some(AppCommand::OpenPeAbout)
    ));
    assert!(
        crate::app::command_bus::app_command_for_menu_command(crate::menu_model::CMD_PE_USING_HELP)
            .is_none()
    );

    let mut state = win95_city();
    state.city.set_label(0, "Ada");
    state.traffic.set_speed(GameSpeed::Cheetah);
    state.pe_about.credits = Some(std::sync::Arc::new(vec!["a".into(); 15]));
    state.open_pe_about_dialog();
    assert!(state.pe_about.dialog.is_some());
    assert!(state.pe_dialog_owns_input());
    assert_eq!(state.traffic.speed(), GameSpeed::Paused);
    assert_eq!(state.pending_newspaper_music.take(), Some(PE_ABOUT_MUSIC));

    // 15 * 14 = 210: rows 0..=19 scroll, then 191 + 19 >= 210 wraps to 0.
    let scroll = |state: &ViewerState| state.pe_about.dialog.unwrap().scroll;
    state.advance_pe_about_dialog(PE_ABOUT_TIMER - Duration::from_millis(1), 800, true);
    assert_eq!(scroll(&state), 0);
    state.advance_pe_about_dialog(Duration::from_millis(1), 800, true);
    assert_eq!(scroll(&state), 1);
    // A late WM_TIMER is coalesced: one pixel, not three.
    state.advance_pe_about_dialog(PE_ABOUT_TIMER * 3, 800, true);
    assert_eq!(scroll(&state), 2);
    for _ in 2..19 {
        state.advance_pe_about_dialog(PE_ABOUT_TIMER, 800, true);
    }
    assert_eq!(scroll(&state), 19);
    state.advance_pe_about_dialog(PE_ABOUT_TIMER, 800, true);
    assert_eq!(scroll(&state), 0);
    // Above 800 px the 16 px font makes the text 240 px tall.
    for _ in 0..30 {
        state.advance_pe_about_dialog(PE_ABOUT_TIMER, 1024, true);
    }
    assert_eq!(scroll(&state), 30);

    // `[0x4e60c8]` replays the cue after more than 100 silent ticks.
    for _ in 0..100 {
        state.advance_pe_about_dialog(PE_ABOUT_TIMER, 800, false);
    }
    assert_eq!(state.pending_newspaper_music, None);
    state.advance_pe_about_dialog(PE_ABOUT_TIMER, 800, false);
    assert_eq!(state.pending_newspaper_music.take(), Some(PE_ABOUT_MUSIC));
    assert_eq!(state.pe_about.silent_ticks, 0);

    let window = (1024, 768);
    assert!(state.pe_about_dialog_pointer_down(Vec2::new(2.0, 2.0), window));
    assert!(state.pe_about.dialog.is_some());
    let ok = pe_about_ok_rect(window);
    assert!(state.pe_about_dialog_pointer_down(Vec2::new(ok.x + 2.0, ok.y + 2.0), window));
    assert!(state.pe_about.dialog.is_none());
    assert_eq!(state.traffic.speed(), GameSpeed::Cheetah);
    assert!(!state.pe_dialog_owns_input());

    state.engine_fidelity = EngineFidelity::Mac68k;
    state.open_pe_about_dialog();
    assert!(state.pe_about.dialog.is_none());
}
