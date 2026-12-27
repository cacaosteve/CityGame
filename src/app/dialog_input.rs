//! Pointer handling and action routing for modal dialogs.

use super::dialog_content::*;
use super::dialog_layout::*;
use super::map_interaction::show_win95_message;
use super::network::{
    answer_mac_neighbor_link, show_rail_neighbor_link_confirmation,
    show_road_neighbor_link_confirmation,
};
use super::*;

pub(super) fn handle_modal_pointer_down(
    state: &mut ViewerState,
    screen: Vec2,
    window_size: (u32, u32),
    pixel_scale: f32,
    shift_down: bool,
    video: &sdl3::VideoSubsystem,
    window: &sdl3::video::Window,
    sound: Option<&crate::audio::SoundPlayer>,
) -> bool {
    if state.pe_joke_dialog_pointer_down(screen, window_size)
        || state.pe_about_dialog_pointer_down(screen, window_size)
    {
        return true;
    }
    if state.win95_new_city_setup.is_some() {
        if state.win95_setup_pointer(screen, window_size) {
            push_command(AppCommand::FinishWin95Charter);
        }
        return true;
    }
    if state.sign_dialog.is_some() {
        let team = state.sign_dialog.as_ref().and_then(|dialog| dialog.team);
        let action = if let Some(team) = team {
            win95_team_dialog_hit_test(screen, window_size, team.listed)
        } else {
            sign_dialog_hit_test(screen, window_size, state.engine_fidelity.uses_win95())
        };
        match action {
            Some(SignDialogAction::Commit) => {
                if let Some(message) = state.sign_dialog_commit_refusal() {
                    play_placement_sound(
                        state.sound_effects_player(sound),
                        PlacementSound::PlaceFailed,
                    );
                    show_win95_message(window, message);
                } else {
                    state.commit_sign_dialog();
                }
            }
            Some(SignDialogAction::Cancel) => state.cancel_sign_dialog(),
            Some(SignDialogAction::Delete) => state.delete_sign_dialog(),
            Some(SignDialogAction::PickTeam(sport)) => state.pick_win95_stadium_team(sport),
            None => {}
        }
        if state.sign_dialog.is_none() {
            video.text_input().stop(window);
        }
        return true;
    }
    if state.military_base_dialog.is_some() {
        if let Some(action) =
            military_base_dialog_hit_test(screen, window_size, state.engine_fidelity)
        {
            state.handle_military_base_dialog_mouse_down(action);
            state.play_click_sound(sound);
        }
        return true;
    }
    if state.power_plant_dialog.is_some() {
        if let Some(action) = power_plant_dialog_hit_test(
            screen,
            window_size,
            state.power_plant_picker_slots().as_slice(),
            state.engine_fidelity == EngineFidelity::Mac68k,
        ) {
            state.handle_power_plant_dialog_mouse_down(action, video, window.id());
            state.play_click_sound(sound);
        }
        return true;
    }
    if state.arcology_dialog.is_some() {
        if let Some(action) =
            arcology_dialog_hit_test(screen, window_size, state.arcology_picker_cards())
        {
            state.handle_arcology_dialog_mouse_down(action, video, window.id());
            state.play_click_sound(sound);
        }
        return true;
    }
    if let Some(dialog) = state.city_info_dialog {
        if dismiss_mac_picture_dialog_from_input(state) {
            return true;
        }
        let screen = state.info_panel_input_point(screen, window_size);
        if matches!(dialog, CityInfoDialog::Newspaper(edition) if !edition.is_mac())
            && state.engine_fidelity.uses_win95()
            && handle_pe_paper_pointer(
                state,
                screen,
                city_info_dialog_rect_for_engine(dialog, window_size, state.engine_fidelity),
            )
        {
            return true;
        }
        if matches!(dialog, CityInfoDialog::Newspaper(edition) if edition.is_mac())
            && handle_mac_paper_pointer(
                state,
                screen,
                city_info_dialog_rect_for_engine(dialog, window_size, state.engine_fidelity),
            )
        {
            return true;
        }
        if state.bridge_info.take().is_some() {
            return true;
        }
        let hit_action = if dialog == CityInfoDialog::Help && state.engine_fidelity.uses_win95() {
            win95_help::hit_test(
                screen,
                city_info_dialog_rect_for_engine(dialog, window_size, state.engine_fidelity),
                state.help_context_selector,
                &state.win95_help_find_query,
            )
        } else {
            city_info_dialog_hit_test_for_engine(screen, window_size, dialog, state.engine_fidelity)
        };
        if let Some(action) = hit_action {
            let action = if shift_down && state.engine_fidelity == EngineFidelity::Mac68k {
                match (dialog, action) {
                    (CityInfoDialog::Graphs, CityInfoDialogAction::SetGraphScale(scale)) => {
                        GraphScale::ALL
                            .iter()
                            .position(|candidate| *candidate == scale)
                            .map(|index| {
                                CityInfoDialogAction::OpenMacBudgetHelp(0x640 + index as u16)
                            })
                            .unwrap_or(action)
                    }
                    (CityInfoDialog::Graphs, CityInfoDialogAction::ToggleGraphSeries(index)) => {
                        CityInfoDialogAction::OpenMacBudgetHelp(0x643 + index as u16)
                    }
                    (
                        CityInfoDialog::Industry,
                        CityInfoDialogAction::SetIndustryWindowMode(mode),
                    ) => CityInfoDialogAction::OpenMacBudgetHelp(0x67c + mode as u16),
                    (
                        CityInfoDialog::Industry,
                        CityInfoDialogAction::IndustryWindowClick { x, y },
                    ) => mac_industry_window_click_row((x, y))
                        .map(|row| CityInfoDialogAction::OpenMacBudgetHelp(0x686 + row as u16))
                        .unwrap_or(action),
                    _ => action,
                }
            } else {
                action
            };
            if !state.city_info_dialog_action_enabled(action) {
                return true;
            }
            apply_city_info_dialog_action(
                state,
                action,
                window_size,
                pixel_scale,
                video,
                window,
                sound,
            );
            return true;
        }
        if state.mac_loop_scheduler.january_budget_review_pending
            || (!state.engine_fidelity.uses_win95() && dialog.holds_mac_simulation())
            || state.win95_game_over_dialog_open()
            || point_in_float_rect(
                screen,
                city_info_dialog_rect_for_engine(dialog, window_size, state.engine_fidelity),
            )
        {
            return true;
        }
    }
    false
}

/// Dispatch Win95 clicks in the same viewport used by the recovered layout.
pub(super) fn handle_pe_paper_pointer(
    state: &mut ViewerState,
    screen: Vec2,
    page: FloatRect,
) -> bool {
    if let Some(article) = state.pe_newspaper_article.as_ref() {
        if point_in_float_rect(screen, newspaper::pe_detail_close_rect(page, &article.body)) {
            state.pe_newspaper_article = None;
        } else if newspaper::pe_detail_scroll_max(&article.body) > 0
            && point_in_float_rect(
                screen,
                newspaper::pe_detail_scroll_rect(page, &article.body, false),
            )
        {
            state.scroll_pe_newspaper_article(-3);
        } else if newspaper::pe_detail_scroll_max(&article.body) > 0
            && point_in_float_rect(
                screen,
                newspaper::pe_detail_scroll_rect(page, &article.body, true),
            )
        {
            state.scroll_pe_newspaper_article(3);
        }
        return true;
    }
    if let Some(paint) = state.pe_newspaper_paint.as_ref() {
        if point_in_float_rect(screen, newspaper::pe_close_rect(page)) {
            state.close_city_info_dialog();
            return true;
        }
        let hits = newspaper::pe_hit_positions(page, paint.style, screen);
        for position in hits {
            // Native visits overlapping regions in order. Its article guard
            // prevents opening another dialog after the first successful hit.
            if state.open_pe_newspaper_article(position) {
                break;
            }
        }
        return point_in_float_rect(screen, page);
    }
    if point_in_float_rect(screen, newspaper::lead_hit_rect(page)) {
        let _ = state.open_pe_newspaper_article(4);
        return true;
    }
    false
}

/// Handle the lead article and its modal detail before ordinary paper clicks.
pub(super) fn handle_mac_paper_pointer(
    state: &mut ViewerState,
    screen: Vec2,
    page: FloatRect,
) -> bool {
    if state.mac_newspaper.detail_open {
        if point_in_float_rect(screen, newspaper::detail_scroll_rect(page, false)) {
            reset_mac_disaster_paper_timeout(state);
            state.scroll_mac_paper_detail(-3);
        } else if point_in_float_rect(screen, newspaper::detail_scroll_rect(page, true)) {
            reset_mac_disaster_paper_timeout(state);
            state.scroll_mac_paper_detail(3);
        } else if point_in_float_rect(screen, newspaper::detail_close_rect(page))
            || !point_in_float_rect(screen, newspaper::detail_rect(page))
        {
            reset_mac_disaster_paper_timeout(state);
            state.close_mac_paper_detail();
        }
        return true;
    }
    if state.mac_newspaper.paint.is_some() {
        if point_in_float_rect(screen, newspaper::mac_close_rect(page)) {
            state.close_city_info_dialog();
            return true;
        }
        let family = state.mac_newspaper.paint.as_ref().unwrap().family;
        for position in 4..=10 {
            if newspaper::mac_story_hit_rect(page, family, position)
                .is_some_and(|rect| point_in_float_rect(screen, rect))
            {
                reset_mac_disaster_paper_timeout(state);
                // The original leaves the weather and survey boxes inert in layout 2.
                if family != 2 || (position != 5 && position != 6) {
                    state.open_mac_paper_detail_at(position);
                }
                return true;
            }
        }
        return false;
    }
    if point_in_float_rect(screen, newspaper::lead_hit_rect(page)) {
        reset_mac_disaster_paper_timeout(state);
        state.open_mac_paper_detail();
        return true;
    }
    false
}

fn reset_mac_disaster_paper_timeout(state: &mut ViewerState) {
    if state.city_info_dialog == Some(CityInfoDialog::Newspaper(NewspaperEdition::MacDisaster)) {
        state.mac_loop_scheduler.mac_disaster_paper_started_at =
            Some(state.mac_loop_scheduler.current_tick());
    }
}

pub(super) fn close_city_info_dialog_from_input(
    state: &mut ViewerState,
    window: &sdl3::video::Window,
) {
    let dialog = state.city_info_dialog;
    if matches!(dialog, Some(CityInfoDialog::StadiumTeam { .. })) {
        return;
    }
    state.close_city_info_dialog();
    match dialog {
        Some(CityInfoDialog::RoadBridge {
            mac_neighbor_link, ..
        }) => {
            show_road_neighbor_link_confirmation(state, window, mac_neighbor_link);
        }
        Some(CityInfoDialog::RailBridge { neighbor_link, .. }) => {
            show_rail_neighbor_link_confirmation(state, window, neighbor_link);
        }
        _ => {}
    }
}

pub(super) fn apply_city_info_dialog_action(
    state: &mut ViewerState,
    action: CityInfoDialogAction,
    window_size: (u32, u32),
    pixel_scale: f32,
    video: &sdl3::VideoSubsystem,
    window: &sdl3::video::Window,
    sound: Option<&crate::audio::SoundPlayer>,
) {
    // The Advice dialog is modal over the budget.
    if matches!(
        state.budget_book_open,
        Some(budget_window::Win95BudgetBook::Advice { .. })
    ) && !matches!(action, CityInfoDialogAction::CloseAdvice)
    {
        return;
    }
    // The Win95 bonds list replaces the budget rows, so their controls are hidden.
    if state.budget_book_open.is_some()
        && matches!(
            action,
            CityInfoDialogAction::ToggleAutoBudget
                | CityInfoDialogAction::AdjustBudgetTax { .. }
                | CityInfoDialogAction::AdjustBudgetFunding { .. }
                | CityInfoDialogAction::AdjustWin95PropertyTaxes { .. }
                | CityInfoDialogAction::AdjustWin95EducationFunding { .. }
                | CityInfoDialogAction::AdjustWin95TransitFunding { .. }
        )
    {
        return;
    }
    match action {
        CityInfoDialogAction::Close => {
            video.text_input().stop(window);
            close_city_info_dialog_from_input(state, window);
        }
        CityInfoDialogAction::DismissGameOver => state.close_game_over_dialog(),
        CityInfoDialogAction::OpenHelp => {
            state.help_context_selector = None;
            state.open_city_info_dialog(CityInfoDialog::Help);
            state.play_click_sound(sound);
        }
        CityInfoDialogAction::OpenMacBudgetHelp(selector) => {
            if state.open_mac_budget_context_help(selector) {
                state.play_click_sound(sound);
            }
        }
        CityInfoDialogAction::SelectWin95HelpRow(row) => {
            if state.engine_fidelity.uses_win95()
                && let Some(topic_id) = win95_help::topic_for_row(state.help_context_selector, row)
                && let Some(selector) =
                    win95_help::select_topic(state.help_context_selector, topic_id)
            {
                state.help_context_selector = Some(selector);
                state.play_click_sound(sound);
            }
        }
        CityInfoDialogAction::SelectWin95HelpKeyword(row) => {
            if state.engine_fidelity.uses_win95()
                && let Some(index) = win95_help::keyword_for_row(state.help_context_selector, row)
            {
                state.help_context_selector =
                    win95_help::select_keyword(state.help_context_selector, index);
                state.play_click_sound(sound);
            }
        }
        CityInfoDialogAction::SelectWin95HelpIndexTarget(target) => {
            if state.engine_fidelity.uses_win95()
                && let Some(selector) =
                    win95_help::select_index_target(state.help_context_selector, target)
            {
                state.help_context_selector = Some(selector);
                state.play_click_sound(sound);
            }
        }
        CityInfoDialogAction::SelectWin95HelpFindResult(row) => {
            if state.engine_fidelity.uses_win95()
                && let Some(topic_id) = win95_help::finder_topic_for_row(
                    state.help_context_selector,
                    &state.win95_help_find_query,
                    row,
                )
                && let Some(selector) =
                    win95_help::select_topic(state.help_context_selector, topic_id)
            {
                state.help_context_selector = Some(selector);
                state.play_click_sound(sound);
            }
        }
        CityInfoDialogAction::FollowWin95HelpLink { topic_id, popup } => {
            if state.engine_fidelity.uses_win95() {
                let selector = if popup {
                    win95_help::show_popup(state.help_context_selector, topic_id)
                } else {
                    win95_help::select_topic(state.help_context_selector, topic_id)
                };
                if let Some(selector) = selector {
                    state.help_context_selector = Some(selector);
                    state.play_click_sound(sound);
                }
            }
        }
        CityInfoDialogAction::DismissWin95HelpPopup => {
            if state.engine_fidelity.uses_win95() {
                state.help_context_selector =
                    Some(win95_help::dismiss_popup(state.help_context_selector));
                state.play_click_sound(sound);
            }
        }
        CityInfoDialogAction::NavigateWin95HelpTopics(delta) => {
            if state.engine_fidelity.uses_win95() {
                state.help_context_selector = Some(win95_help::move_topic_page(
                    state.help_context_selector,
                    delta,
                ));
                state.play_click_sound(sound);
            }
        }
        CityInfoDialogAction::NavigateWin95HelpIndex(delta) => {
            if state.engine_fidelity.uses_win95() {
                state.help_context_selector = Some(win95_help::move_index_page(
                    state.help_context_selector,
                    delta,
                ));
                state.play_click_sound(sound);
            }
        }
        CityInfoDialogAction::NavigateWin95HelpFind(delta) => {
            if state.engine_fidelity.uses_win95() {
                state.help_context_selector = Some(win95_help::move_finder_page(
                    state.help_context_selector,
                    &state.win95_help_find_query,
                    delta,
                ));
                state.play_click_sound(sound);
            }
        }
        CityInfoDialogAction::NavigateWin95HelpArticle(delta) => {
            if state.engine_fidelity.uses_win95() {
                state.help_context_selector = Some(win95_help::move_article_page(
                    state.help_context_selector,
                    delta,
                ));
                state.play_click_sound(sound);
            }
        }
        CityInfoDialogAction::ShowWin95HelpContents => {
            if state.engine_fidelity.uses_win95() {
                state.help_context_selector =
                    Some(win95_help::show_contents(state.help_context_selector));
                video.text_input().stop(window);
                state.play_click_sound(sound);
            }
        }
        CityInfoDialogAction::ShowWin95HelpIndex => {
            if state.engine_fidelity.uses_win95() {
                state.help_context_selector =
                    Some(win95_help::show_index(state.help_context_selector));
                video.text_input().stop(window);
                state.play_click_sound(sound);
            }
        }
        CityInfoDialogAction::ShowWin95HelpFind => {
            if state.engine_fidelity.uses_win95() {
                state.help_context_selector =
                    Some(win95_help::show_finder(state.help_context_selector));
                state.win95_help_find_query.clear();
                video.text_input().start(window);
                state.play_click_sound(sound);
            }
        }
        CityInfoDialogAction::CenterMapOn { x, y } => {
            state.center_tile_at_viewport(x, y, window_size, pixel_scale);
            state.play_click_sound(sound);
        }
        CityInfoDialogAction::ToggleAutoBudget => {
            state.toggle_auto_budget();
            state.play_click_sound(sound);
            state.update_window_title(video, window.id());
        }
        CityInfoDialogAction::ToggleGraphSeries(index) => {
            state.toggle_graph_series(index);
            if graph_control_plays_click(state.engine_fidelity) {
                state.play_click_sound(sound);
            }
        }
        CityInfoDialogAction::SetGraphScale(scale) => {
            state.set_graph_scale(scale);
            if graph_control_plays_click(state.engine_fidelity) {
                state.play_click_sound(sound);
            }
        }
        CityInfoDialogAction::SetIndustryWindowMode(mode) => {
            // Mac indConte plays `0x1f9` and redraws on every button press.
            if state.industry_window_mode != mode || !state.engine_fidelity.uses_win95() {
                state.industry_window_mode = mode;
                state.play_click_sound(sound);
            }
        }
        CityInfoDialogAction::IndustryWindowClick { x, y } => {
            if state.industry_window_click(x, y) {
                state.update_window_title(video, window.id());
            }
        }
        CityInfoDialogAction::SetPopulationWindowMode(mode) => {
            if state.population_window_mode != mode {
                state.population_window_mode = mode;
                state.play_click_sound(sound);
            }
        }
        CityInfoDialogAction::ToggleOrdinance(index) => {
            state.toggle_ordinance(index);
            state.play_click_sound(sound);
            state.update_window_title(video, window.id());
        }
        CityInfoDialogAction::AdjustBudgetTax { tax_index, delta } => {
            let changed = if state.engine_fidelity.uses_win95() {
                state.adjust_budget_tax_rate(tax_index, delta)
            } else {
                state.adjust_mac_budget_property_tax(delta)
            };
            if changed {
                state.play_click_sound(sound);
                state.update_window_title(video, window.id());
            }
        }
        CityInfoDialogAction::AdjustWin95PropertyTaxes { delta } => {
            if state.adjust_win95_budget_property_taxes(delta) {
                state.play_click_sound(sound);
                state.update_window_title(video, window.id());
            }
        }
        CityInfoDialogAction::AdjustBudgetFunding {
            service_index,
            delta,
        } => {
            if state.adjust_budget_service_funding_from_dialog(service_index, delta) {
                state.play_click_sound(sound);
                state.update_window_title(video, window.id());
            }
        }
        CityInfoDialogAction::AdjustWin95EducationFunding { delta } => {
            if state.adjust_win95_budget_funding_group(3..5, delta, false) {
                state.play_click_sound(sound);
                state.update_window_title(video, window.id());
            }
        }
        CityInfoDialogAction::AdjustWin95TransitFunding { delta } => {
            if state.adjust_win95_budget_funding_group(5..11, delta, true) {
                state.play_click_sound(sound);
                state.update_window_title(video, window.id());
            }
        }
        CityInfoDialogAction::ToggleBondBook => {
            // Row 2 BOOK (control 140) opens the bonds list over the rows.
            if state.budget_book_open.is_none() {
                state.budget_book_open = Some(budget_window::Win95BudgetBook::Bonds);
                state.play_click_sound(sound);
            }
        }
        CityInfoDialogAction::CloseBudgetBook => {
            // OK: the Loan Rating dialog returns to the bonds list, any list closes.
            let next = match state.budget_book_open {
                Some(budget_window::Win95BudgetBook::Loan) => {
                    Some(budget_window::Win95BudgetBook::Bonds)
                }
                _ => None,
            };
            if state.budget_book_open.is_some() && next != state.budget_book_open {
                state.budget_book_open = next;
                state.play_click_sound(sound);
            }
        }
        CityInfoDialogAction::ToggleLoanRating => {
            // `Show Bonds` (208) opens the Loan Rating dialog; its OK returns to the list.
            let next = match state.budget_book_open {
                Some(budget_window::Win95BudgetBook::Bonds) => {
                    Some(budget_window::Win95BudgetBook::Loan)
                }
                Some(budget_window::Win95BudgetBook::Loan) => {
                    Some(budget_window::Win95BudgetBook::Bonds)
                }
                other => other,
            };
            if next != state.budget_book_open {
                state.budget_book_open = next;
                state.play_click_sound(sound);
            }
        }
        CityInfoDialogAction::AdjustWin95BookFunding { slot, delta } => {
            if state.adjust_win95_book_funding_editor(slot, delta) {
                state.play_click_sound(sound);
                state.update_window_title(video, window.id());
            }
        }
        CityInfoDialogAction::OpenAdvice(advisor) => {
            // `0x41a490` picks the message when the dialog opens.
            if state.budget_book_open.is_none() {
                let month = pe_budget_month_index(state.game_clock.month());
                let crt = &mut state.pe_process_crt;
                let message =
                    super::advisor::pe_advice_message(&state.city, advisor, month, || {
                        crt.random_u15()
                    });
                state.budget_book_open = Some(budget_window::Win95BudgetBook::Advice {
                    advisor: advisor as u8,
                    message: message as u8,
                });
                state.play_click_sound(sound);
            }
        }
        CityInfoDialogAction::CloseAdvice => {
            if matches!(
                state.budget_book_open,
                Some(budget_window::Win95BudgetBook::Advice { .. })
            ) {
                state.budget_book_open = None;
                state.play_click_sound(sound);
            }
        }
        CityInfoDialogAction::OpenOrdinancesBook => {
            // Row 1 BOOK (`0x417380`) runs the Ordinances dialog over the budget.
            if state.budget_book_open.is_none() {
                state.open_city_info_dialog(CityInfoDialog::Ordinances);
                state.help_return_dialog = Some(CityInfoDialog::Budget);
                state.play_click_sound(sound);
            }
        }
        CityInfoDialogAction::ToggleBudgetBook(book) => {
            // The row BOOK buttons are hidden while a list replaces the rows.
            if state.budget_book_open.is_none() {
                state.toggle_budget_book(book);
                state.play_click_sound(sound);
            }
        }
        CityInfoDialogAction::IssueBond | CityInfoDialogAction::RepayBond
            if state.budget_book_open != Some(budget_window::Win95BudgetBook::Bonds)
                && state.engine_fidelity.uses_win95() => {}
        CityInfoDialogAction::IssueBond => {
            let issued = if state.engine_fidelity.uses_win95() {
                let prompt = state.win95_issue_bond_prompt();
                super::bond_prompts::show_pe_bond_prompt(window, prompt)
                    && state.accept_pe_bond_prompt(prompt)
            } else {
                state.click_mac_issue_bond();
                false
            };
            if issued {
                state.play_click_sound(sound);
                state.update_window_title(video, window.id());
            }
        }
        CityInfoDialogAction::RepayBond => {
            let repaid = if state.engine_fidelity.uses_win95() {
                state.win95_repay_bond_prompt().is_some_and(|prompt| {
                    super::bond_prompts::show_pe_bond_prompt(window, prompt)
                        && state.accept_pe_bond_prompt(prompt)
                })
            } else {
                state.click_mac_repay_bond();
                false
            };
            if repaid {
                state.play_click_sound(sound);
                state.update_window_title(video, window.id());
            }
        }
        CityInfoDialogAction::SelectRoadBridge(selector) => {
            if let Some(CityInfoDialog::RoadBridge {
                seed_x,
                seed_y,
                direction,
                span_count,
                selector_mask,
                ..
            }) = state.city_info_dialog
                && selector_mask & (1 << selector) != 0
            {
                let placed =
                    state.finish_road_bridge((seed_x, seed_y), direction, span_count, selector);
                if placed > 0 || !state.engine_fidelity.uses_win95() {
                    close_city_info_dialog_from_input(state, window);
                }
                if placed > 0 {
                    state.play_click_sound(sound);
                    state.update_window_title(video, window.id());
                }
            }
        }
        CityInfoDialogAction::SelectHighwayWaterBridge(selector) => {
            if let Some(CityInfoDialog::HighwayWaterBridge { candidate }) = state.city_info_dialog
                && candidate.selector_mask & (1 << selector) != 0
            {
                let placed = state.finish_highway_water_bridge(candidate, selector);
                if placed > 0 || !state.engine_fidelity.uses_win95() {
                    close_city_info_dialog_from_input(state, window);
                }
                if placed > 0 {
                    state.play_click_sound(sound);
                    state.update_window_title(video, window.id());
                }
            }
        }
        CityInfoDialogAction::ShowBridgeInfo(bridge_type) => {
            state.bridge_info = Some(bridge_type);
            state.play_click_sound(sound);
        }
        CityInfoDialogAction::SelectStadiumTeam(team) => {
            if state.finish_mac_stadium_team(team) {
                state.play_click_sound(sound);
                state.update_window_title(video, window.id());
            }
        }
        CityInfoDialogAction::SelectRailBridge => {
            if let Some(CityInfoDialog::RailBridge {
                seed_x,
                seed_y,
                direction,
                span_count,
                ..
            }) = state.city_info_dialog
            {
                let placed = state.finish_rail_bridge((seed_x, seed_y), direction, span_count);
                close_city_info_dialog_from_input(state, window);
                if placed > 0 {
                    state.play_click_sound(sound);
                    state.update_window_title(video, window.id());
                }
            }
        }
        CityInfoDialogAction::AnswerMacBondOffer(accepted) => {
            if state.answer_mac_bond_offer(accepted) {
                state.play_click_sound(sound);
                state.update_window_title(video, window.id());
            }
        }
        CityInfoDialogAction::AnswerMacNeighborLink(accepted) => {
            if let Some(CityInfoDialog::MacNeighborLink(link)) = state.city_info_dialog {
                state.close_city_info_dialog();
                answer_mac_neighbor_link(state, link, accepted);
                let sounds = std::mem::take(&mut state.mac_neighbor_link_sounds);
                let player = state.sound_effects_player(sound);
                for effect in sounds {
                    play_placement_sound(player, effect);
                }
                state.update_window_title(video, window.id());
            }
        }
        // CODE 5 `0x3bc`: Build (`0x1f4`) for a nonzero tunnel result, else
        // Error (`0x1f5`).
        CityInfoDialogAction::ConfirmTunnel => {
            let placed = state.accept_mac_tunnel_quote() > 0;
            play_placement_sound(
                state.sound_effects_player(sound),
                if placed {
                    PlacementSound::Build
                } else {
                    PlacementSound::PlaceFailed
                },
            );
            state.update_window_title(video, window.id());
        }
        CityInfoDialogAction::DeclineTunnel => {
            state.close_city_info_dialog();
            play_placement_sound(
                state.sound_effects_player(sound),
                PlacementSound::PlaceFailed,
            );
        }
        CityInfoDialogAction::SelectPowerBridge => {
            if let Some(CityInfoDialog::PowerBridge {
                seed_x,
                seed_y,
                direction,
                span_count,
                ..
            }) = state.city_info_dialog
            {
                let placed = state.finish_power_bridge((seed_x, seed_y), direction, span_count);
                state.close_city_info_dialog();
                if placed > 0 {
                    state.play_click_sound(sound);
                    state.update_window_title(video, window.id());
                }
            }
        }
        CityInfoDialogAction::SelectCityMapTab(tab) => {
            state.city_map_window.select_win95_tab(tab);
        }
        CityInfoDialogAction::SelectCityMapSubMode(sub_mode) => {
            state.city_map_window.select_win95_sub_mode(sub_mode);
        }
        CityInfoDialogAction::ToggleCityMapShowInWindow => {
            state.city_map_window.show_in_window = !state.city_map_window.show_in_window;
        }
        CityInfoDialogAction::ClickMacCityMapButton(button) => {
            if state.city_map_window.click_mac_button(button) {
                state.play_click_sound(sound);
            }
        }
    }
}

pub(super) fn handle_modal_pointer_up(
    state: &mut ViewerState,
    screen: Vec2,
    window_size: (u32, u32),
    video: &sdl3::VideoSubsystem,
    window: &sdl3::video::Window,
) -> bool {
    if state.military_base_dialog.is_some() {
        state.handle_military_base_dialog_mouse_up(military_base_dialog_hit_test(
            screen,
            window_size,
            state.engine_fidelity,
        ));
        state.update_window_title(video, window.id());
        return true;
    }
    if state.power_plant_dialog.is_some() {
        state.handle_power_plant_dialog_mouse_up(
            power_plant_dialog_hit_test(
                screen,
                window_size,
                state.power_plant_picker_slots().as_slice(),
                state.engine_fidelity == EngineFidelity::Mac68k,
            ),
            video,
            window.id(),
        );
        state.update_window_title(video, window.id());
        return true;
    }
    if state.arcology_dialog.is_some() {
        state.handle_arcology_dialog_mouse_up(
            arcology_dialog_hit_test(screen, window_size, state.arcology_picker_cards()),
            video,
            window.id(),
        );
        state.update_window_title(video, window.id());
        return true;
    }
    false
}

/// Dismisses a Mac PictureDialog; after failure (case 0) or bankruptcy
/// (case 2) CODE 14 `0x2050` loops the CODE 3 `0x4e2c` start-up chooser
/// instead of resuming the city, which CityGame's start screen stands in for.
pub(super) fn dismiss_mac_picture_dialog_from_input(state: &mut ViewerState) -> bool {
    state.dismiss_mac_picture_dialog()
}

pub(super) fn mac_yes_no_action(dialog: CityInfoDialog, yes: bool) -> CityInfoDialogAction {
    match dialog {
        CityInfoDialog::MacNeighborLink(_) => CityInfoDialogAction::AnswerMacNeighborLink(yes),
        CityInfoDialog::MacBondOffer { .. } => CityInfoDialogAction::AnswerMacBondOffer(yes),
        _ if yes => CityInfoDialogAction::ConfirmTunnel,
        _ => CityInfoDialogAction::DeclineTunnel,
    }
}

/// Win95 graph controls only refresh window `0x98` (`0x40bb10`), silently;
/// Mac `graphCon` plays `0x1f9` for every button press, changed or not.
pub(super) fn graph_control_plays_click(fidelity: EngineFidelity) -> bool {
    !fidelity.uses_win95()
}

pub(super) fn city_info_dialog_hit_test(
    screen: Vec2,
    window_size: (u32, u32),
    active_dialog: CityInfoDialog,
) -> Option<CityInfoDialogAction> {
    city_info_dialog_hit_test_for_engine(screen, window_size, active_dialog, EngineFidelity::Win95)
}

pub(super) fn city_info_dialog_hit_test_for_engine(
    screen: Vec2,
    window_size: (u32, u32),
    active_dialog: CityInfoDialog,
    fidelity: EngineFidelity,
) -> Option<CityInfoDialogAction> {
    let dialog = city_info_dialog_rect_for_engine(active_dialog, window_size, fidelity);
    if active_dialog == CityInfoDialog::Help && fidelity.uses_win95() {
        return win95_help::hit_test(screen, dialog, None, "");
    }
    if let CityInfoDialog::StadiumTeam { available, .. } = active_dialog {
        return (0..5)
            .find(|&team| {
                available & (1 << team) != 0
                    && point_in_float_rect(screen, stadium_team_choice_rect(dialog, team))
            })
            .map(CityInfoDialogAction::SelectStadiumTeam);
    }
    if let Some((_, types)) = bridge_dialog_offer(active_dialog) {
        return match bridge_dialog_hit_test(screen, dialog, &types, !fidelity.uses_win95())? {
            BridgeHit::Cancel => Some(CityInfoDialogAction::Close),
            BridgeHit::Info(bridge_type) => Some(CityInfoDialogAction::ShowBridgeInfo(bridge_type)),
            BridgeHit::Choose(bridge_type) => Some(match active_dialog {
                CityInfoDialog::RailBridge { .. } => CityInfoDialogAction::SelectRailBridge,
                CityInfoDialog::PowerBridge { .. } => CityInfoDialogAction::SelectPowerBridge,
                CityInfoDialog::HighwayWaterBridge { .. } => {
                    CityInfoDialogAction::SelectHighwayWaterBridge(bridge_type)
                }
                _ => CityInfoDialogAction::SelectRoadBridge(bridge_type),
            }),
        };
    }
    if let Some((_, bitmap, text)) =
        win95_game_over_dialog(active_dialog).filter(|_| fidelity.uses_win95())
    {
        let layout = win95_game_over_layout(text, bitmap);
        return point_in_float_rect(
            screen,
            win95_game_over_rect(dialog, layout.client, layout.ok),
        )
        .then_some(CityInfoDialogAction::DismissGameOver);
    }
    if let Some(lines) = mac_yes_no_dialog_lines(active_dialog) {
        let answer = [true, false].into_iter().find(|&yes| {
            point_in_float_rect(screen, mac_yes_no_button_rect(dialog, &lines, yes))
        })?;
        return Some(mac_yes_no_action(active_dialog, answer));
    }
    let close = if active_dialog == CityInfoDialog::Ordinances {
        if fidelity.uses_win95() {
            win95_ordinance_ok_rect(dialog)
        } else {
            mac_ordinance_done_rect(dialog)
        }
    } else if matches!(active_dialog, CityInfoDialog::Newspaper(_)) {
        newspaper::close_rect(dialog)
    } else if active_dialog == CityInfoDialog::Budget {
        if fidelity.uses_win95() {
            budget_window::close_rect(dialog)
        } else {
            budget_window::mac_close_rect(dialog)
        }
    } else if matches!(active_dialog, CityInfoDialog::MacMicrosimQuery { .. }) {
        mac_microsim_query_close_rect(dialog)
    } else {
        city_info_close_rect(dialog)
    };
    if point_in_float_rect(screen, close) {
        return Some(CityInfoDialogAction::Close);
    }
    if active_dialog == CityInfoDialog::Map {
        let mac = !fidelity.uses_win95();
        let client = win95_population_client_rect(dialog);
        if let Some((x, y)) = city_map_tile_for_point(screen, dialog, mac) {
            return Some(CityInfoDialogAction::CenterMapOn { x, y });
        }
        if mac {
            for button in 0..MAC_CITY_MAP_BUTTON_COUNT {
                if point_in_float_rect(screen, mac_city_map_button_rect(client, button)) {
                    return Some(CityInfoDialogAction::ClickMacCityMapButton(button));
                }
            }
        } else {
            for tab in 0..CITY_MAP_TAB_COUNT {
                if point_in_float_rect(screen, win95_city_map_tab_rect(client, tab)) {
                    return Some(CityInfoDialogAction::SelectCityMapTab(tab));
                }
            }
            for row in 0..CITY_MAP_LISTBOX_ROWS {
                if point_in_float_rect(screen, win95_city_map_listbox_row_rect(client, row)) {
                    return Some(CityInfoDialogAction::SelectCityMapSubMode(row));
                }
            }
            if point_in_float_rect(screen, win95_city_map_show_in_window_rect(client)) {
                return Some(CityInfoDialogAction::ToggleCityMapShowInWindow);
            }
        }
    }
    if active_dialog == CityInfoDialog::Population {
        for mode in 0..WIN95_POPULATION_MODES.len() as u8 {
            let rect = population_mode_rect(dialog, mode, !fidelity.uses_win95());
            if point_in_float_rect(screen, rect) {
                return Some(CityInfoDialogAction::SetPopulationWindowMode(mode));
            }
        }
    }
    if active_dialog == CityInfoDialog::Graphs {
        for (index, scale) in GraphScale::ALL.into_iter().enumerate() {
            if point_in_float_rect(
                screen,
                graph_scale_rect(dialog, index, !fidelity.uses_win95()),
            ) {
                return Some(CityInfoDialogAction::SetGraphScale(scale));
            }
        }
        for index in 0..WIN95_GRAPH_SERIES {
            if point_in_float_rect(
                screen,
                graph_series_checkbox_rect(dialog, index, !fidelity.uses_win95()),
            ) {
                return Some(CityInfoDialogAction::ToggleGraphSeries(index));
            }
        }
    }
    if active_dialog == CityInfoDialog::Budget {
        if !fidelity.uses_win95() {
            if point_in_float_rect(screen, budget_window::mac_help_rect(dialog)) {
                return Some(CityInfoDialogAction::OpenHelp);
            }
            for row in 0..8 {
                if budget_window::mac_row_help_rect(dialog, row)
                    .is_some_and(|rect| point_in_float_rect(screen, rect))
                {
                    return Some(CityInfoDialogAction::OpenMacBudgetHelp(0x51d + row as u16));
                }
            }
            for increase in [false, true] {
                if point_in_float_rect(screen, budget_window::mac_tax_adjust_rect(dialog, increase))
                {
                    return Some(CityInfoDialogAction::AdjustBudgetTax {
                        tax_index: 0,
                        delta: if increase {
                            BUDGET_TAX_STEP
                        } else {
                            -BUDGET_TAX_STEP
                        },
                    });
                }
            }
            for service_index in [0, 1, 2, 3, 5] {
                for increase in [false, true] {
                    if point_in_float_rect(
                        screen,
                        budget_window::mac_service_adjust_rect(dialog, service_index, increase)?,
                    ) {
                        return Some(CityInfoDialogAction::AdjustBudgetFunding {
                            service_index,
                            delta: if increase {
                                BUDGET_FUNDING_STEP
                            } else {
                                -BUDGET_FUNDING_STEP
                            },
                        });
                    }
                }
            }
            return None;
        }
        if point_in_float_rect(screen, budget_advice_ok_rect(dialog)) {
            return Some(CityInfoDialogAction::CloseAdvice);
        }
        for slot in 0..6 {
            for increase in [false, true] {
                if point_in_float_rect(screen, budget_book_editor_rect(dialog, slot, increase)) {
                    return Some(CityInfoDialogAction::AdjustWin95BookFunding {
                        slot,
                        delta: if increase { 1 } else { -1 },
                    });
                }
            }
        }
        for index in 0..8 {
            if point_in_float_rect(screen, budget_row_advice_rect(dialog, index)) {
                return Some(CityInfoDialogAction::OpenAdvice(index));
            }
        }
        if point_in_float_rect(screen, budget_row_book_rect(dialog, 1)) {
            return Some(CityInfoDialogAction::OpenOrdinancesBook);
        }
        if point_in_float_rect(screen, budget_row_book_rect(dialog, 2)) {
            return Some(CityInfoDialogAction::ToggleBondBook);
        }
        for (index, book) in [
            (0, budget_window::Win95BudgetBook::Taxes),
            (3, budget_window::Win95BudgetBook::Police),
            (4, budget_window::Win95BudgetBook::Fire),
            (5, budget_window::Win95BudgetBook::Health),
            (6, budget_window::Win95BudgetBook::Education),
            (7, budget_window::Win95BudgetBook::Transit),
        ] {
            if point_in_float_rect(screen, budget_row_book_rect(dialog, index)) {
                return Some(CityInfoDialogAction::ToggleBudgetBook(book));
            }
        }
        if point_in_float_rect(screen, budget_book_ok_rect(dialog)) {
            return Some(CityInfoDialogAction::CloseBudgetBook);
        }
        if point_in_float_rect(screen, budget_show_bonds_rect(dialog)) {
            return Some(CityInfoDialogAction::ToggleLoanRating);
        }
        if point_in_float_rect(screen, budget_bond_button_rect(dialog, true)) {
            return Some(CityInfoDialogAction::IssueBond);
        }
        if point_in_float_rect(screen, budget_bond_button_rect(dialog, false)) {
            return Some(CityInfoDialogAction::RepayBond);
        }
        for (group_index, increase) in [0, 3, 4, 5, 6, 7]
            .into_iter()
            .flat_map(|group_index| [(group_index, false), (group_index, true)])
        {
            if !budget_window::win95_group_adjust_rect(dialog, group_index, increase)
                .is_some_and(|rect| point_in_float_rect(screen, rect))
            {
                continue;
            }
            let delta = if increase {
                BUDGET_FUNDING_STEP
            } else {
                -BUDGET_FUNDING_STEP
            };
            return Some(match group_index {
                0 => CityInfoDialogAction::AdjustWin95PropertyTaxes {
                    delta: delta.signum(),
                },
                3..=5 => CityInfoDialogAction::AdjustBudgetFunding {
                    service_index: group_index - 3,
                    delta,
                },
                6 => CityInfoDialogAction::AdjustWin95EducationFunding { delta },
                7 => CityInfoDialogAction::AdjustWin95TransitFunding { delta },
                _ => unreachable!("only native budget control groups are listed"),
            });
        }
    }
    if active_dialog == CityInfoDialog::Industry {
        let mac = !fidelity.uses_win95();
        for mode in 0..WIN95_INDUSTRY_MODES.len() as u8 {
            if point_in_float_rect(screen, industry_mode_rect(dialog, mode, mac)) {
                return Some(CityInfoDialogAction::SetIndustryWindowMode(mode));
            }
        }
        let (x, y) = industry_window_point(dialog, screen, mac);
        let (l, t, r, b) = if mac {
            MAC_INDUSTRY_GRAPH
        } else {
            WIN95_INDUSTRY_FRAME
        };
        return (x >= l && x < r && y >= t && y < b)
            .then_some(CityInfoDialogAction::IndustryWindowClick { x, y });
    }
    if active_dialog == CityInfoDialog::Ordinances {
        for index in 0..ORDINANCE_CHOICES.len() {
            if fidelity.uses_win95() {
                if point_in_float_rect(screen, win95_ordinance_row_rect(dialog, index)) {
                    return Some(CityInfoDialogAction::ToggleOrdinance(index));
                }
            } else if point_in_float_rect(screen, mac_ordinance_checkbox_rect(dialog, index)) {
                return Some(CityInfoDialogAction::ToggleOrdinance(index));
            } else if point_in_float_rect(screen, mac_ordinance_label_rect(dialog, index)) {
                return Some(CityInfoDialogAction::OpenMacBudgetHelp(
                    0x5dc + index as u16,
                ));
            }
        }
    }
    None
}

/// The native Mac annual budget modal tracks the control under the initial
/// press, then commits only if release remains inside that same control.
pub(super) fn mac_budget_review_action_for_release(
    down: Vec2,
    release: Vec2,
    window_size: (u32, u32),
) -> Option<CityInfoDialogAction> {
    let pressed = city_info_dialog_hit_test_for_engine(
        down,
        window_size,
        CityInfoDialog::Budget,
        EngineFidelity::Mac68k,
    )?;
    (city_info_dialog_hit_test_for_engine(
        release,
        window_size,
        CityInfoDialog::Budget,
        EngineFidelity::Mac68k,
    ) == Some(pressed))
    .then_some(pressed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_annual_budget_action_commits_only_when_released_inside_pressed_control() {
        let done = Vec2::new(464.0, 126.0);
        assert_eq!(
            mac_budget_review_action_for_release(done, done, (640, 480)),
            Some(CityInfoDialogAction::Close),
        );
        assert_eq!(
            mac_budget_review_action_for_release(done, Vec2::new(464.0, 145.0), (640, 480)),
            None,
        );
    }

    #[test]
    fn mac_annual_budget_action_does_not_switch_controls_while_held() {
        let close = Vec2::new(464.0, 126.0);
        let police_decrease = Vec2::new(329.0, 228.0);
        assert_eq!(
            city_info_dialog_hit_test_for_engine(
                police_decrease,
                (640, 480),
                CityInfoDialog::Budget,
                EngineFidelity::Mac68k,
            ),
            Some(CityInfoDialogAction::AdjustBudgetFunding {
                service_index: 0,
                delta: -5,
            }),
        );
        assert_eq!(
            mac_budget_review_action_for_release(close, police_decrease, (640, 480)),
            None,
        );
        assert_eq!(
            mac_budget_review_action_for_release(police_decrease, police_decrease, (640, 480)),
            Some(CityInfoDialogAction::AdjustBudgetFunding {
                service_index: 0,
                delta: -5,
            }),
        );
    }

    #[test]
    fn mac_budget_done_point_maps_to_close_action() {
        let action = city_info_dialog_hit_test_for_engine(
            Vec2::new(464.0, 126.0),
            (640, 480),
            CityInfoDialog::Budget,
            EngineFidelity::Mac68k,
        );

        assert_eq!(action, Some(CityInfoDialogAction::Close));
    }

    #[test]
    fn mac_annual_budget_help_button_maps_to_open_help_action() {
        let dialog = city_info_dialog_rect_for_engine(
            CityInfoDialog::Budget,
            (640, 480),
            EngineFidelity::Mac68k,
        );
        let help_rect = budget_window::mac_help_rect(dialog);
        let help = Vec2::new(
            help_rect.x + help_rect.w * 0.5,
            help_rect.y + help_rect.h * 0.5,
        );

        assert_eq!(
            city_info_dialog_hit_test_for_engine(
                help,
                (640, 480),
                CityInfoDialog::Budget,
                EngineFidelity::Mac68k,
            ),
            Some(CityInfoDialogAction::OpenHelp),
        );
        assert_eq!(
            mac_budget_review_action_for_release(help, help, (640, 480)),
            Some(CityInfoDialogAction::OpenHelp),
        );
    }

    #[test]
    fn mac_budget_row_help_targets_map_to_native_text_selectors() {
        let dialog = city_info_dialog_rect_for_engine(
            CityInfoDialog::Budget,
            (640, 480),
            EngineFidelity::Mac68k,
        );
        let native_body_lengths = [534, 485, 362, 268, 281, 294, 347, 433];
        for row in 0..8 {
            let rect = budget_window::mac_row_help_rect(dialog, row).unwrap();
            let point = Vec2::new(rect.x + rect.w * 0.5, rect.y + rect.h * 0.5);
            let selector = 0x51d + row as u16;
            let (_, description) = budget_window::mac_budget_help_topic(selector).unwrap();
            assert_eq!(
                description.len(),
                native_body_lengths[row],
                "row {row} should retain the full recovered TEXT resource after control-byte cleanup"
            );
            let max_chars = ((544.0 - 72.0) / (6.0 * 1.25)) as usize;
            let lines = super::wrap_dialog_text(description, max_chars);
            assert!(
                lines.len() <= 12,
                "row {row} help should fit the contextual panel at 640x480"
            );
            assert!(
                lines
                    .iter()
                    .all(|line| crate::ui::pixel_text_width(line, 1.25) <= 544.0 - 72.0),
                "row {row} help lines should stay inside the panel's horizontal margins"
            );
            assert_eq!(
                city_info_dialog_hit_test_for_engine(
                    point,
                    (640, 480),
                    CityInfoDialog::Budget,
                    EngineFidelity::Mac68k,
                ),
                Some(CityInfoDialogAction::OpenMacBudgetHelp(selector)),
                "Mac budget row {row} should dispatch native TEXT selector {selector:#x}"
            );
        }

        let rect = budget_window::mac_row_help_rect(dialog, 0).unwrap();
        let point = Vec2::new(rect.x + rect.w * 0.5, rect.y + rect.h * 0.5);
        assert_eq!(
            mac_budget_review_action_for_release(point, point, (640, 480)),
            Some(CityInfoDialogAction::OpenMacBudgetHelp(0x51d))
        );
        assert_ne!(
            city_info_dialog_hit_test_for_engine(
                point,
                (640, 480),
                CityInfoDialog::Budget,
                EngineFidelity::Win95,
            ),
            Some(CityInfoDialogAction::OpenMacBudgetHelp(0x51d))
        );
    }
}
