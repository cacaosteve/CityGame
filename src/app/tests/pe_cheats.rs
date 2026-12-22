use super::*;
use crate::app::budget::outstanding_bond_count_for_city;
use crate::app::disaster_start::disaster_kind_misc_type;
use crate::app::pe_cheats::{PeCheatMatcher, PeCheatPrompt};

fn win95_city() -> ViewerState {
    let mut state = test_state(City::new_blank("cheats.sc2", "Cheats").unwrap());
    state.mode = AppMode::CityView;
    state.engine_fidelity = EngineFidelity::Win95;
    state.city.set_city_funds(20_000);
    state
}

fn type_text(state: &mut ViewerState, text: &str) -> Vec<(bool, Option<PeCheatPrompt>)> {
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
    assert_eq!(prompt, PeCheatPrompt::BondOffer { rate_percent: 25 });
    assert!(prompt.message().starts_with("Current Rates are 25%"));
    let bonds = outstanding_bond_count_for_city(&state.city);
    assert!(state.accept_pe_cheat_prompt(prompt));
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
        assert!(state.accept_pe_cheat_prompt(PeCheatPrompt::BondOffer { rate_percent: 25 }));
    }
    let feeds = type_text(&mut state, "fund");
    assert_eq!(feeds[3].1, Some(PeCheatPrompt::BondLimit));
}
