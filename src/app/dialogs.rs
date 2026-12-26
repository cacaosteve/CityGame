//! Modal dialog state, controls, and layout.
//!
//! Placement and simulation workers remain in their existing modules. These
//! views preserve their existing cancellation, modal pause, and click behavior.

pub(super) use super::dialog_layout::*;

use super::{
    GraphScale, MILITARY_BASE_AIR_FORCE, MILITARY_BASE_ARMY, MILITARY_BASE_DECLINED,
    MILITARY_BASE_MISSILE_SILOS, MILITARY_BASE_NAVY, MISC_MILITARY_BASE_TYPE_OFFSET,
    PlacementSound, SIGN_LABEL_MAX_BYTES, ViewerState, newspaper_choice_for_city,
    ordinance_enabled_for_city_with_fidelity, ordinance_index_is_valid,
    pe_powerline_post_place_power_recalc_43f396, raw_tax_rate_for_city, set_city_newspaper_choice,
    set_city_ordinance_enabled_with_fidelity,
};
use crate::city::CityFileKind;
use crate::engine_fidelity::EngineFidelity;
use crate::ui::EditTool;

pub(super) use super::dialog_content::*;
pub(super) use super::dialog_input::*;

impl ViewerState {
    pub(super) fn open_mac_budget_context_help(&mut self, selector: u16) -> bool {
        if super::budget_window::mac_budget_help_topic(selector).is_none()
            && super::ordinances::mac_ordinance_help_topic(selector).is_none()
            && super::graph_window::mac_graph_help_topic(selector).is_none()
            && super::industry::mac_industry_help_topic(selector).is_none()
        {
            return false;
        }
        self.help_context_selector = Some(selector);
        self.open_city_info_dialog(CityInfoDialog::Help);
        true
    }

    pub(super) fn close_other_modal_dialogs(&mut self) {
        self.win95_new_city_setup = None;
        self.power_plant_dialog = None;
        self.arcology_dialog = None;
        self.cancel_sign_dialog();
        self.military_base_dialog = None;
        self.sync_pe_city_info_modal_state();
    }

    pub(super) fn mac_modal_loop_open(&self) -> bool {
        self.military_base_dialog.is_some()
            || self.power_plant_dialog.is_some()
            || self.arcology_dialog.is_some()
    }

    pub(super) fn close_modal_dialogs(&mut self) {
        self.pe_founding_mode_transition_pending = false;
        self.close_other_modal_dialogs();
        self.city_info_dialog = None;
        self.budget_book_open = None;
        self.help_return_dialog = None;
        self.help_context_selector = None;
        self.mac_newspaper.detail_open = false;
        self.mac_newspaper.paint = None;
        self.pe_newspaper_paint = None;
        self.pe_newspaper_article = None;
        self.pe_joke_dialog = None;
        self.pe_about.dialog = None;
        self.pe_newspaper_paint_attempted = false;
        self.sync_pe_city_info_modal_state();
    }

    pub(super) fn open_power_plant_dialog(&mut self) {
        self.close_tool_menu();
        self.close_modal_dialogs();
        self.cancel_zone_drag();
        self.cancel_network_drag();
        self.cancel_underground_drag();
        self.cancel_highway_drag();
        self.cancel_terrain_drag();
        self.cancel_edit_map_stretch_drag();
        self.cancel_edit_map_level_drag();
        self.cancel_edit_map_height_hold();
        self.cancel_edit_map_spread_hold();
        self.cancel_nature_drag();
        self.power_plant_dialog = Some(PowerPlantDialogState {
            info_tool: None,
            pressed_tool: None,
        });
        self.sync_pe_city_info_modal_state();
        // Mac CODE 11 `0x7f4` plays ZZap (514) after the window's update draw.
        if self.engine_fidelity == EngineFidelity::Mac68k {
            self.queue_disaster_extra_sounds(PlacementSound::PowerLine, 1);
        }
        self.query_is_inspect = false;
        self.refresh_status_line();
    }

    pub(super) fn close_power_plant_dialog(&mut self) {
        self.power_plant_dialog = None;
        self.sync_pe_city_info_modal_state();
    }

    pub(super) fn open_arcology_dialog(&mut self) {
        self.close_tool_menu();
        self.close_modal_dialogs();
        self.cancel_zone_drag();
        self.cancel_network_drag();
        self.cancel_underground_drag();
        self.cancel_highway_drag();
        self.cancel_terrain_drag();
        self.cancel_edit_map_stretch_drag();
        self.cancel_edit_map_level_drag();
        self.cancel_edit_map_height_hold();
        self.cancel_edit_map_spread_hold();
        self.cancel_nature_drag();
        if self.arcology_picker_cards().count == 0 {
            return;
        }
        self.arcology_dialog = Some(ArcologyDialogState {
            info_tool: None,
            pressed_tool: None,
        });
        self.sync_pe_city_info_modal_state();
        // Mac CODE 11 `0xb38` plays Arco2 (526) after the window's update draw.
        if self.engine_fidelity == EngineFidelity::Mac68k {
            self.queue_disaster_extra_sounds(PlacementSound::ArcologyQuery, 1);
        }
        self.query_is_inspect = false;
        self.refresh_status_line();
    }

    pub(super) fn close_arcology_dialog(&mut self) {
        self.arcology_dialog = None;
        self.sync_pe_city_info_modal_state();
    }

    pub(super) fn cancel_arcology_dialog(&mut self) {
        self.close_arcology_dialog();
        self.pe_palette_shows_center = self.engine_fidelity.uses_win95();
    }

    pub(super) fn open_military_base_dialog(&mut self) {
        self.close_tool_menu();
        self.close_modal_dialogs();
        self.cancel_zone_drag();
        self.cancel_network_drag();
        self.cancel_underground_drag();
        self.cancel_highway_drag();
        self.cancel_terrain_drag();
        self.cancel_edit_map_stretch_drag();
        self.cancel_edit_map_level_drag();
        self.cancel_edit_map_height_hold();
        self.cancel_edit_map_spread_hold();
        self.cancel_nature_drag();
        self.military_base_dialog = Some(MilitaryBaseDialogState::default());
        self.query_is_inspect = false;
        self.set_sim_status_announcement("Military Base Offered");
    }

    pub(super) fn close_military_base_dialog(&mut self) {
        self.military_base_dialog = None;
    }

    pub(super) fn accept_military_base_offer(&mut self) -> bool {
        let placed = if self.engine_fidelity.uses_win95() {
            self.try_place_military_base()
        } else {
            super::military_base::place_mac_military_base(&mut self.city, || {
                self.mac_process_rng.random_u16()
            })
        };
        match placed {
            Some((base_type, center)) => {
                self.finish_military_base_offer(base_type);
                self.show_military_result(base_type);
                self.city.mark_all_dirty();
                self.query_is_inspect = false;
                // PE Game_CenterOnTileCoords after army/AF/naval/silo placement.
                if self.auto_goto_enabled || !self.engine_fidelity.uses_win95() {
                    self.pending_disaster_auto_goto = Some(center);
                }
                self.set_sim_status_announcement(match base_type {
                    MILITARY_BASE_AIR_FORCE => "Air Force Base Established",
                    MILITARY_BASE_ARMY => "Army Base Established",
                    MILITARY_BASE_NAVY => "Naval Yard Established",
                    MILITARY_BASE_MISSILE_SILOS => "Missile Silos Established",
                    _ => "Military Base Established",
                });
                self.finish_mac_military_scenario_tail();
                true
            }
            None => {
                self.decline_military_base_offer_with_message("Military Base Declined");
                self.show_military_result(MILITARY_BASE_DECLINED);
                false
            }
        }
    }

    /// PE `0x41442e` / `0x4147a2` / `0x4147b8`: `AfxMessageBox` of string
    /// `0xf1` (army), `0xf2` (air force), `0xf3` (navy), `0xf4` (silos) or
    /// `0x19b` (no site). Mac CODE 14 uses its `0x12fe` text box.
    fn show_military_result(&mut self, base_type: u32) {
        if self.engine_fidelity.uses_win95() {
            self.pending_win95_message = Some(
                match base_type {
                    MILITARY_BASE_ARMY => "The Army has built a base in your city.",
                    MILITARY_BASE_AIR_FORCE => "An Air Force base has been placed here.",
                    MILITARY_BASE_NAVY => "A Naval base is built on your coastline.",
                    MILITARY_BASE_MISSILE_SILOS => {
                        "Six missile sites have been placed in your city."
                    }
                    _ => "The military is unable to find a suitable\nlocation for a base near your city.  You\nhave the thanks of the nation for your\npatriotic acquiesence.  SALUTE!!",
                }
                .to_owned(),
            );
        } else {
            self.open_mac_text_notice(super::mac_loop_scheduler::MacNoticeText::Military(
                base_type,
            ));
        }
    }

    pub(super) fn decline_military_base_offer(&mut self) {
        self.decline_military_base_offer_with_message("Military Base Declined");
    }

    pub(super) fn decline_military_base_offer_with_message(&mut self, message: &str) {
        self.finish_military_base_offer(MILITARY_BASE_DECLINED);
        self.query_is_inspect = false;
        self.set_sim_status_announcement(message);
        self.finish_mac_military_scenario_tail();
    }

    fn finish_mac_military_scenario_tail(&mut self) {
        if !self.engine_fidelity.uses_win95() {
            self.tick_mac_scenario_tail();
        }
    }

    fn finish_military_base_offer(&mut self, base_type: u32) {
        self.close_military_base_dialog();
        if self.engine_fidelity.uses_win95() {
            self.city.set_pe_military_base_type(base_type);
        } else {
            self.city.set_mac_city_progression(4);
            self.city
                .set_mac_state_misc_u32_at(MISC_MILITARY_BASE_TYPE_OFFSET, base_type);
            self.city.refresh_mac_arcology_latch();
        }
    }

    pub(super) fn open_sign_dialog(&mut self, sign_id: u8) {
        self.close_tool_menu();
        self.close_modal_dialogs();
        let text = self.city.label_at(sign_id).unwrap_or("").to_owned();
        self.cancel_zone_drag();
        self.cancel_network_drag();
        self.cancel_underground_drag();
        self.cancel_highway_drag();
        self.cancel_terrain_drag();
        self.cancel_edit_map_stretch_drag();
        self.cancel_edit_map_level_drag();
        self.cancel_edit_map_height_hold();
        self.cancel_edit_map_spread_hold();
        self.cancel_nature_drag();
        self.sign_dialog = Some(SignDialogState {
            sign_id,
            pending_tile: None,
            building_name: false,
            select_all: false,
            caret: text.chars().count(),
            original_text: text.clone(),
            text,
            team: None,
        });
        self.query_is_inspect = false;
        self.refresh_status_line();
    }

    /// Win95 `QuerySpecificItem` (`0x44d24e..0x44d2e9`) and Mac export 158
    /// (`_TESetText`/`_TESetSelect`, then `_BlockMove` on OK) edit the XLAB name
    /// in place over the query; the copy-back is verbatim.
    pub(super) fn open_building_name_dialog(&mut self, text_id: u8) {
        let text = self.city.label_at(text_id).unwrap_or("").to_owned();
        self.sign_dialog = Some(SignDialogState {
            sign_id: text_id,
            pending_tile: None,
            building_name: true,
            select_all: true,
            caret: text.chars().count(),
            original_text: text.clone(),
            text,
            team: None,
        });
    }

    /// Win95 stadium arm of the placement worker (`0x4407c3`): when the placed
    /// stadium's XTXT is nonzero, DIALOG 190 (`0x47c970`) opens on its tile. The
    /// list (`0x47cbb0`) holds the sports not yet in `wSportsTeams`, or all five
    /// once the mask is full (`0x1f`).
    pub(super) fn open_win95_stadium_team_dialog(&mut self, x: usize, y: usize) {
        self.close_tool_menu();
        self.close_modal_dialogs();
        let mask = self.city.pe_w_sports_teams();
        let listed = if mask & 0x1f == 0x1f {
            0x1f
        } else {
            !mask & 0x1f
        };
        self.sign_dialog = Some(SignDialogState {
            sign_id: 0,
            pending_tile: Some((x, y)),
            building_name: false,
            select_all: false,
            caret: 0,
            original_text: String::new(),
            text: String::new(),
            team: Some(Win95TeamPick {
                listed,
                selected: None,
            }),
        });
    }

    /// `0x47cec0` (LBN_SELCHANGE): the edit box takes the sport's current team name.
    pub(super) fn pick_win95_stadium_team(&mut self, sport: u8) {
        let name = self.city.label_at(0xfb + sport).unwrap_or("").to_owned();
        if let Some(dialog) = self.sign_dialog.as_mut()
            && let Some(team) = dialog.team.as_mut()
            && team.listed & (1 << sport) != 0
        {
            team.selected = Some(sport);
            dialog.caret = name.chars().count();
            dialog.text = name;
        }
    }

    /// `0x47cda0` refuses OK with no list selection (message `0x190`).
    pub(super) fn sign_dialog_commit_refusal(&self) -> Option<&'static str> {
        let team = self.sign_dialog.as_ref()?.team?;
        team.selected
            .is_none()
            .then_some(super::zoning_signs::WIN95_TEAM_SPORT_MESSAGE)
    }

    fn commit_win95_stadium_team(&mut self) {
        let Some(dialog) = self.sign_dialog.take() else {
            return;
        };
        let (Some(team), Some((x, y))) = (dialog.team, dialog.pending_tile) else {
            return;
        };
        let Some(sport) = team.selected else {
            self.sign_dialog = Some(dialog);
            return;
        };
        // `0x47ce23..0x47ce71`: copy the name into XLAB `0xfb + sport`, write the
        // sport and label id into the stadium's XMIC, then OR the sport's bit.
        self.city.set_label(0xfb + sport, dialog.text);
        let marker = self.city.text_overlay_at(x, y).unwrap_or(0);
        self.city
            .pe_write_sports_team_index_to_microsim_483816(marker, u16::from(sport));
        self.city.pe_or_w_sports_teams_bit_47ce74(u16::from(sport));
    }

    pub(super) fn cancel_sign_dialog(&mut self) {
        if self
            .sign_dialog
            .as_ref()
            .is_some_and(|dialog| dialog.team.is_some())
        {
            // Esc reaches the base OnCancel: nothing is written.
            self.sign_dialog = None;
            return;
        }
        if let Some(dialog) = self.sign_dialog.take() {
            match dialog.pending_tile {
                // Win95 `0x44d88e`: IDCANCEL (the class's OnCancel also empties the text
                // member) clears the tile's XTXT. XLAB keeps its text, as `0x401dca`
                // is not called on this path.
                Some((x, y)) if self.engine_fidelity.uses_win95() => {
                    self.city.set_text_overlay(x, y, 0);
                }
                Some(_) => {}
                None => self.city.set_label(dialog.sign_id, dialog.original_text),
            }
        }
    }

    /// Win95 Delete button (`0x4297e0`): empty the text member, then OnOK.
    pub(super) fn delete_sign_dialog(&mut self) {
        if let Some(dialog) = self.sign_dialog.as_mut() {
            dialog.text.clear();
            dialog.caret = 0;
            dialog.select_all = false;
        }
        self.commit_sign_dialog();
    }

    pub(super) fn open_city_info_dialog(&mut self, dialog: CityInfoDialog) {
        if dialog == CityInfoDialog::Scenario && self.city.kind != CityFileKind::WinScenario {
            return;
        }
        if dialog == CityInfoDialog::Help && self.engine_fidelity.uses_win95() {
            self.help_context_selector = None;
        }
        if dialog == CityInfoDialog::Help
            && self.city_info_dialog == Some(CityInfoDialog::Help)
            && let Some(return_dialog) = self.help_return_dialog.take()
        {
            self.help_context_selector = None;
            self.city_info_dialog = Some(return_dialog);
            self.sync_pe_city_info_modal_state();
            return;
        }
        if dialog == CityInfoDialog::Help
            && self.engine_fidelity == EngineFidelity::Mac68k
            && matches!(
                self.city_info_dialog,
                Some(CityInfoDialog::Budget | CityInfoDialog::Ordinances)
            )
        {
            self.help_return_dialog = self.city_info_dialog;
        } else if dialog != CityInfoDialog::Help {
            self.help_return_dialog = None;
            self.help_context_selector = None;
        }
        // The custom newspaper UI uses Win95 MISC fields. On Mac those same
        // offsets are CODE 4 state-vector slots, so keep this PE-only dialog
        // out of Mac-layout saves even when the selected simulation is Win95.
        // The authored founding edition bypasses those saved PE fields entirely.
        if let CityInfoDialog::Newspaper(edition) = dialog
            && !edition.is_mac()
            && (!self.menu_checks.citygame_newspaper
                || (edition != NewspaperEdition::Founding
                    && (!self.engine_fidelity.uses_win95()
                        || self.city.kind == CityFileKind::MacCity)))
        {
            return;
        }
        if let CityInfoDialog::Newspaper(edition) = dialog
            && edition != NewspaperEdition::Founding
            && !edition.is_mac()
        {
            let choice = newspaper_choice_for_city(&self.city);
            set_city_newspaper_choice(&mut self.city, choice);
        }
        let next_dialog = (self.city_info_dialog != Some(dialog)).then_some(dialog);
        let mut parade = false;
        if matches!(self.city_info_dialog, Some(CityInfoDialog::Newspaper(_)))
            || matches!(next_dialog, Some(CityInfoDialog::Newspaper(_)))
        {
            self.pe_newspaper_paint = None;
            self.pe_newspaper_article = None;
            self.pe_newspaper_paint_attempted = false;
        }
        if self.engine_fidelity.uses_win95()
            && let Some(CityInfoDialog::Newspaper(edition)) = next_dialog
        {
            let tax_rate = raw_tax_rate_for_city(&self.city, 0);
            parade = self
                .city
                .run_pe_opinion_poll_with_rng(tax_rate, &mut self.pe_process_crt);
            let paper = if edition == NewspaperEdition::Founding {
                0
            } else {
                newspaper_choice_for_city(&self.city) as usize
            };
            let _ = self.city.prepare_pe_newspaper_open_rows(paper);
            // PE newspaper initialization at 0x477a37 chooses one of five
            // audio cues from the shared Game_Random stream, even when the
            // city has no population and the opinion poll makes no draws.
            let choice = usize::from(self.pe_process_lfsr.random_mod(5));
            self.pending_newspaper_music = Some([10_009, 10_015, 10_014, 10_006, 10_002][choice]);
        }
        if next_dialog == Some(CityInfoDialog::Ordinances) {
            self.win95_ordinance_touched = 0;
        }
        if next_dialog == Some(CityInfoDialog::Population) {
            self.population_window_mode = 0;
        }
        if next_dialog == Some(CityInfoDialog::Industry) {
            self.industry_window_mode = 0;
            self.industry_window_drag_row = None;
        }
        if next_dialog == Some(CityInfoDialog::Budget) {
            self.info_panel_origin = None;
            self.info_panel_scale = 1.0;
            if self.engine_fidelity == EngineFidelity::Mac68k {
                // CODE 4 export 225 selects a SONG on both manual and annual
                // opens, including when music playback is unavailable.
                let choice = usize::from(self.mac_app_lfsr.bounded(4));
                self.pending_newspaper_music = Some([10_016, 10_005, 10_002, 10_010][choice]);
            }
        }
        self.close_tool_menu();
        // Replacing one native modal with another retains its outer speed
        // snapshot; there is no timer/idle opportunity between these views.
        self.close_other_modal_dialogs();
        self.cancel_zone_drag();
        self.cancel_network_drag();
        self.cancel_underground_drag();
        self.cancel_highway_drag();
        self.cancel_terrain_drag();
        self.cancel_edit_map_stretch_drag();
        self.cancel_edit_map_level_drag();
        self.cancel_edit_map_height_hold();
        self.cancel_edit_map_spread_hold();
        self.cancel_nature_drag();
        self.city_info_dialog = next_dialog;
        if matches!(next_dialog, Some(CityInfoDialog::Newspaper(edition)) if edition.is_mac()) {
            let page = if matches!(
                next_dialog,
                Some(CityInfoDialog::Newspaper(
                    NewspaperEdition::MacStandard | NewspaperEdition::MacStoryWindow
                ))
            ) {
                self.city
                    .mac_state_misc_u32_at(super::MISC_NEWSPAPER_CHOICE_OFFSET)
                    .unwrap_or(0) as u16 as usize
            } else {
                0
            };
            let _ = self.city.prepare_mac_newspaper_open_rows(page);
            self.prepare_mac_paper_headline();
            // When the original Mac paper resources are loaded,
            // prepare_mac_paper_headline synchronously executes its first
            // paint before CODE 7 export 233 selects a song and enters the
            // modal event loop. The selection advances the app LFSR even
            // when music playback is disabled.
            let choice = usize::from(self.mac_app_lfsr.bounded(5));
            self.pending_newspaper_music = Some([10_009, 10_015, 10_014, 10_006, 10_002][choice]);
        } else {
            self.mac_newspaper.detail_open = false;
            self.mac_newspaper.paint = None;
        }
        if next_dialog == Some(CityInfoDialog::Newspaper(NewspaperEdition::MacDisaster)) {
            self.mac_loop_scheduler.mac_disaster_paper_started_at =
                Some(self.mac_loop_scheduler.current_tick());
        }
        self.sync_pe_city_info_modal_state();
        if parade || self.take_mac_parade() {
            self.open_parade_picture();
        }
    }

    fn take_mac_parade(&mut self) -> bool {
        !self.engine_fidelity.uses_win95() && self.city.take_mac_parade_pending()
    }

    /// Polls reached inside the Mac simulation step (Extra bulletins) run
    /// their picture before control returns to the event loop.
    pub(super) fn open_pending_mac_parade(&mut self) {
        if self.take_mac_parade() {
            self.open_parade_picture();
        }
    }

    /// PE `0x4726d6` / Mac CODE 7 `0x2ee2`: the poll plays `0x201` and runs
    /// the modal picture before its caller's own dialog appears.
    pub(super) fn open_parade_picture(&mut self) {
        self.queue_disaster_extra_sounds(PlacementSound::Cheers, 1);
        self.picture_return_dialog = self.city_info_dialog.take();
        self.city_info_dialog = Some(CityInfoDialog::Parade);
        self.sync_pe_city_info_modal_state();
    }

    pub(super) fn open_mac_story_window(&mut self) {
        self.city
            .mac_poll_for_newspaper(|| self.mac_process_rng.random_u16());
        self.open_mac_story_window_after_poll();
    }

    pub(super) fn open_mac_story_window_after_poll(&mut self) {
        let started_at = self.mac_loop_scheduler.current_tick();
        self.open_city_info_dialog(CityInfoDialog::Newspaper(NewspaperEdition::MacStoryWindow));
        if self.city_info_dialog
            == Some(CityInfoDialog::Newspaper(NewspaperEdition::MacStoryWindow))
        {
            self.mac_loop_scheduler.mac_story_window_started_at = Some(started_at);
        }
    }

    /// Win95 budget `BOOK` buttons: the same button closes its own list.
    pub(super) fn toggle_budget_book(&mut self, book: super::budget_window::Win95BudgetBook) {
        self.budget_book_open = if self.budget_book_open == Some(book) {
            None
        } else {
            Some(book)
        };
    }

    pub(super) fn close_city_info_dialog(&mut self) {
        let closed = self.city_info_dialog.take();
        self.budget_book_open = None;
        self.bridge_info = None;
        let resume_mac_annual_story = (closed
            == Some(CityInfoDialog::Newspaper(NewspaperEdition::MacStoryWindow)))
        .then(|| self.mac_loop_scheduler.mac_annual_story_continuation.take())
        .flatten();
        if closed == Some(CityInfoDialog::Newspaper(NewspaperEdition::MacStoryWindow)) {
            self.mac_loop_scheduler.mac_story_window_started_at = None;
        }
        if closed == Some(CityInfoDialog::Newspaper(NewspaperEdition::MacDisaster)) {
            self.mac_loop_scheduler.mac_disaster_paper_started_at = None;
        }
        if matches!(
            closed,
            Some(CityInfoDialog::Help | CityInfoDialog::Ordinances)
        ) && let Some(return_dialog) = self.help_return_dialog.take()
        {
            self.help_context_selector = None;
            self.city_info_dialog = Some(return_dialog);
            self.sync_pe_city_info_modal_state();
            return;
        }
        if closed == Some(CityInfoDialog::Budget) {
            self.mac_loop_scheduler.january_budget_review_started_at = None;
        }
        if closed == Some(CityInfoDialog::Map) && self.engine_fidelity.uses_win95() {
            // Win95 `0x489800` clears `[0x4e7624]` ("Show City In Window") on close.
            self.city_map_window.show_in_window = false;
        }
        if matches!(closed, Some(CityInfoDialog::Newspaper(_))) {
            self.pe_newspaper_article = None;
            self.pe_newspaper_paint = None;
            self.pe_newspaper_paint_attempted = false;
            self.mac_newspaper.headline = None;
            self.mac_newspaper.article = None;
            self.mac_newspaper.detail_open = false;
            self.mac_newspaper.paint = None;
        }
        self.sync_pe_city_info_modal_state();
        if closed == Some(CityInfoDialog::Newspaper(NewspaperEdition::Founding)) {
            self.finish_pe_founding_mode_transition();
        }
        // The original dry tool succeeds even when its optional bridge is
        // canceled or refused. Its dispatcher refreshes power on that return.
        if matches!(
            closed,
            Some(CityInfoDialog::PowerBridge {
                dry_stroke: true,
                ..
            })
        ) {
            if self.engine_fidelity.uses_win95() {
                pe_powerline_post_place_power_recalc_43f396(
                    &mut self.city,
                    &mut self.pe_process_crt,
                );
            } else {
                self.mac_power_tool_post_place_recalc();
            }
        }
        if let Some(month) = resume_mac_annual_story {
            self.resume_mac_annual_story_continuation(month);
        }
    }

    pub(super) fn toggle_graph_series(&mut self, index: usize) -> bool {
        let Some(visible) = self.graph_series_visible.get_mut(index) else {
            return false;
        };
        *visible = !*visible;
        true
    }

    pub(super) fn set_graph_scale(&mut self, scale: GraphScale) -> bool {
        if self.graph_scale == scale {
            return false;
        }
        self.graph_scale = scale;
        true
    }

    pub(super) fn toggle_ordinance(&mut self, index: usize) {
        if !ordinance_index_is_valid(index) {
            return;
        }
        let enabled =
            !ordinance_enabled_for_city_with_fidelity(&self.city, index, self.engine_fidelity);
        if set_city_ordinance_enabled_with_fidelity(
            &mut self.city,
            index,
            enabled,
            self.engine_fidelity,
        ) {
            if !enabled {
                self.win95_ordinance_touched |= 1 << index;
            }
            let year_end = self.mac_loop_scheduler.january_budget_review_pending
                || super::budget_window::budget_year_end_flag_set(&self.city, self.engine_fidelity);
            super::sync_ordinance_budget_row(
                &mut self.city,
                super::pe_budget_month_index(self.game_clock.month()),
                year_end,
                self.engine_fidelity,
            );
            self.refresh_status_line();
        }
    }

    pub(super) fn commit_sign_dialog(&mut self) {
        if self
            .sign_dialog
            .as_ref()
            .is_some_and(|dialog| dialog.team.is_some())
        {
            self.commit_win95_stadium_team();
            return;
        }
        if let Some(dialog) = self.sign_dialog.take() {
            if let Some((x, y)) = dialog.pending_tile {
                if self.engine_fidelity.uses_win95() {
                    // `0x44d8a0..0x44d8c8`: empty text frees the label slot (`0x401dca`)
                    // and clears XTXT; otherwise write XTXT and copy the text.
                    if dialog.text.is_empty() {
                        self.city.pe_401dca_clear_xtxt_resources(dialog.sign_id);
                        self.city.set_label(dialog.sign_id, "");
                        self.city.set_text_overlay(x, y, 0);
                    } else {
                        self.city.set_label(dialog.sign_id, dialog.text);
                        self.city.set_text_overlay(x, y, dialog.sign_id);
                    }
                    return;
                }
                if dialog.text.is_empty() {
                    if self.city.text_overlay_at(x, y).unwrap_or(0) != 0 {
                        self.city.set_label(dialog.sign_id, "");
                        self.city.set_text_overlay(x, y, 0);
                    }
                } else {
                    self.city.set_label(dialog.sign_id, dialog.text);
                    self.city.set_text_overlay(x, y, dialog.sign_id);
                }
                return;
            }
            if dialog.building_name {
                self.city.set_label(dialog.sign_id, dialog.text);
                return;
            }
            let text = if dialog.text.is_empty() {
                "Sign".to_owned()
            } else {
                dialog.text
            };
            self.city.set_label(dialog.sign_id, text);
        }
    }

    pub(super) fn append_sign_dialog_text(&mut self, text: &str) {
        let mac_label = self.engine_fidelity == crate::engine_fidelity::EngineFidelity::Mac68k
            && self.city.kind == CityFileKind::MacCity;
        let Some(dialog) = self.sign_dialog.as_mut() else {
            return;
        };
        if mac_label {
            for ch in text
                .chars()
                .filter(|ch| !ch.is_control() && crate::city::mac_roman::encode_char(*ch).is_some())
            {
                if dialog.select_all {
                    dialog.text.clear();
                    dialog.caret = 0;
                    dialog.select_all = false;
                }
                if dialog.text.chars().count() >= 24 {
                    break;
                }
                let byte = dialog
                    .text
                    .char_indices()
                    .nth(dialog.caret)
                    .map_or(dialog.text.len(), |(i, _)| i);
                dialog.caret = dialog.caret.min(dialog.text.chars().count());
                dialog.text.insert(byte, ch);
                dialog.caret += 1;
            }
            return;
        }
        for ch in text.chars().filter(|ch| ch.is_ascii() && !ch.is_control()) {
            if dialog.select_all {
                dialog.text.clear();
                dialog.caret = 0;
                dialog.select_all = false;
            }
            if dialog.text.len() + ch.len_utf8() > SIGN_LABEL_MAX_BYTES {
                break;
            }
            let byte = dialog
                .text
                .char_indices()
                .nth(dialog.caret)
                .map_or(dialog.text.len(), |(i, _)| i);
            dialog.caret = dialog.caret.min(dialog.text.chars().count());
            dialog.text.insert(byte, ch);
            dialog.caret += 1;
        }
    }

    pub(super) fn backspace_sign_dialog_text(&mut self) {
        if let Some(dialog) = self.sign_dialog.as_mut() {
            if dialog.select_all {
                dialog.text.clear();
                dialog.caret = 0;
                dialog.select_all = false;
            } else {
                dialog.caret = dialog.caret.min(dialog.text.chars().count());
                if dialog.caret > 0 {
                    let byte = dialog.text.char_indices().nth(dialog.caret - 1).unwrap().0;
                    dialog.text.remove(byte);
                    dialog.caret -= 1;
                }
            }
        }
    }

    pub(super) fn move_sign_dialog_caret(&mut self, right: bool) {
        if let Some(dialog) = self.sign_dialog.as_mut() {
            let len = dialog.text.chars().count();
            if dialog.select_all {
                dialog.caret = if right { len } else { 0 };
                dialog.select_all = false;
            } else if right {
                dialog.caret = dialog.caret.saturating_add(1).min(len);
            } else {
                dialog.caret = dialog.caret.min(len).saturating_sub(1);
            }
        }
    }

    pub(super) fn handle_power_plant_dialog_mouse_down(
        &mut self,
        action: PowerPlantDialogAction,
        video: &sdl3::VideoSubsystem,
        window_id: u32,
    ) {
        self.apply_power_plant_dialog_mouse_down(action);
        self.update_window_title(video, window_id);
    }

    pub(super) fn handle_military_base_dialog_mouse_down(
        &mut self,
        action: MilitaryBaseDialogAction,
    ) {
        if let Some(dialog) = self.military_base_dialog.as_mut() {
            dialog.pressed = Some(action);
        }
    }

    pub(super) fn handle_military_base_dialog_mouse_up(
        &mut self,
        action: Option<MilitaryBaseDialogAction>,
    ) {
        let pressed = self
            .military_base_dialog
            .as_ref()
            .and_then(|dialog| dialog.pressed);
        if let Some(dialog) = self.military_base_dialog.as_mut() {
            dialog.pressed = None;
        }
        if pressed.is_some() && pressed == action {
            match action {
                Some(MilitaryBaseDialogAction::Accept) => {
                    let _ = self.accept_military_base_offer();
                }
                Some(MilitaryBaseDialogAction::Decline) => self.decline_military_base_offer(),
                None => {}
            }
        }
    }

    pub(super) fn apply_power_plant_dialog_mouse_down(&mut self, action: PowerPlantDialogAction) {
        match action {
            PowerPlantDialogAction::Cancel => self.close_power_plant_dialog(),
            PowerPlantDialogAction::Info(tool) => {
                if let Some(dialog) = self.power_plant_dialog.as_mut() {
                    dialog.info_tool = Some(tool);
                    dialog.pressed_tool = None;
                }
            }
            PowerPlantDialogAction::Select(tool) => {
                let enabled = self.chooser_tool_enabled(tool);
                if let Some(dialog) = self.power_plant_dialog.as_mut() {
                    dialog.pressed_tool = enabled.then_some(tool);
                }
            }
        }
    }

    pub(super) fn handle_power_plant_dialog_mouse_up(
        &mut self,
        action: Option<PowerPlantDialogAction>,
        video: &sdl3::VideoSubsystem,
        window_id: u32,
    ) {
        self.finish_power_plant_dialog_mouse_up(action);
        self.update_window_title(video, window_id);
    }

    pub(super) fn finish_power_plant_dialog_mouse_up(
        &mut self,
        action: Option<PowerPlantDialogAction>,
    ) -> Option<EditTool> {
        let pressed_tool = self
            .power_plant_dialog
            .and_then(|dialog| dialog.pressed_tool);
        if let Some(dialog) = self.power_plant_dialog.as_mut() {
            dialog.pressed_tool = None;
        }
        if let (Some(tool), Some(PowerPlantDialogAction::Select(released_tool))) =
            (pressed_tool, action)
            && tool == released_tool
            && self.chooser_tool_enabled(tool)
        {
            self.select_tool_state(tool);
            log::info!("tool: {}", tool.label());
            return Some(tool);
        }
        None
    }

    /// Win95 runs DIALOG 113/151 modally with Cancel as the default button, so
    /// Return and Escape both cancel. The Mac `0x4f4`/`0xb38` loops cancel only
    /// on Return/Enter (`0x0d`/`0x03`) and ignore other keys.
    /// The Mac bridge chooser's tracker (CODE 2 `0x1a4a`) cancels on Return
    /// or Enter (chars `0x0d`/`0x03`) and ignores every other key.
    pub(super) fn mac_bridge_dialog_open(&self) -> bool {
        !self.engine_fidelity.uses_win95()
            && self
                .city_info_dialog
                .and_then(bridge_dialog_offer)
                .is_some()
    }

    /// CODE 2 `0xe86(0)` holds a PictureDialog until any mouseDown or keyDown.
    pub(super) fn dismiss_mac_picture_dialog(&mut self) -> bool {
        if self.engine_fidelity.uses_win95()
            || self.city_info_dialog.and_then(mac_picture_dialog).is_none()
        {
            return false;
        }
        self.close_game_over_dialog();
        true
    }

    pub(super) fn win95_game_over_dialog_open(&self) -> bool {
        self.engine_fidelity.uses_win95()
            && self
                .city_info_dialog
                .and_then(super::dialog_content::win95_game_over_dialog)
                .is_some()
    }

    /// Mac CODE 14 `0x2050` cases 0 and 2 loop the start-up chooser; PE
    /// `0x4149b0` cases 0 and 2 set controller state 7 (`0x4c7334`), the
    /// `FUN_0040AD90` menu-selection route. Case 1 resumes the city.
    pub(super) fn queue_win95_message(&mut self, text: &str) {
        if self.pending_win95_message.is_none() {
            self.pending_win95_message = Some(text.to_owned());
        } else {
            self.queued_win95_messages.push(text.to_owned());
        }
    }

    pub(super) fn show_pe_simulation_messages(&mut self) {
        for id in self.city.take_pe_pending_message_ids() {
            let text = match id {
                crate::city::PE_MESSAGE_EXODUS_BEGUN => "The exodus has begun.",
                crate::city::PE_MESSAGE_LAUNCH_ARCOS_DEPARTED => {
                    "Your launch arcos have\ndeparted into space to\nfound new worlds. You \nhave been compensated\nfor their construction."
                }
                _ => continue,
            };
            self.queue_win95_message(text);
        }
    }

    pub(super) fn close_game_over_dialog(&mut self) {
        if self.city_info_dialog == Some(CityInfoDialog::Parade)
            && let Some(dialog) = self.picture_return_dialog.take()
        {
            self.city_info_dialog = Some(dialog);
            self.sync_pe_city_info_modal_state();
            return;
        }
        let ends_city = self
            .city_info_dialog
            .is_some_and(CityInfoDialog::game_over_ends_city);
        self.close_city_info_dialog();
        if std::mem::take(&mut self.bankruptcy_dialog_pending) {
            self.open_city_info_dialog(CityInfoDialog::Bankruptcy);
        } else if ends_city {
            self.game_over_leaves_city = true;
        }
    }

    /// PE `0x429a95` arms timer `0x8096` for 30 s; `0x429b20` kills it and
    /// ends the dialog as OK would.
    pub(super) fn tick_win95_game_over_timer(&mut self, elapsed: std::time::Duration) {
        if !self.win95_game_over_dialog_open() {
            self.win95_game_over_elapsed = std::time::Duration::ZERO;
            return;
        }
        self.win95_game_over_elapsed += elapsed;
        if self.win95_game_over_elapsed >= std::time::Duration::from_secs(30) {
            self.win95_game_over_elapsed = std::time::Duration::ZERO;
            self.close_game_over_dialog();
        }
    }

    /// The Mac `YesNoDialog` tracker (CODE 2 `0x1a4a`) answers Yes on Return
    /// or Enter and ignores every other key.
    pub(super) fn mac_yes_no_dialog_open(&self) -> bool {
        self.city_info_dialog
            .and_then(super::dialog_layout::mac_yes_no_dialog_lines)
            .is_some()
    }

    pub(super) fn cancel_picker_from_key(&mut self, escape: bool) -> bool {
        if self.power_plant_dialog.is_none() && self.arcology_dialog.is_none() {
            return false;
        }
        if escape && !self.engine_fidelity.uses_win95() {
            return true;
        }
        if self.power_plant_dialog.is_some() {
            self.close_power_plant_dialog();
        }
        if self.arcology_dialog.is_some() {
            self.cancel_arcology_dialog();
        }
        true
    }

    pub(super) fn handle_arcology_dialog_mouse_down(
        &mut self,
        action: ArcologyDialogAction,
        video: &sdl3::VideoSubsystem,
        window_id: u32,
    ) {
        self.apply_arcology_dialog_mouse_down(action);
        self.update_window_title(video, window_id);
    }

    pub(super) fn apply_arcology_dialog_mouse_down(&mut self, action: ArcologyDialogAction) {
        match action {
            ArcologyDialogAction::Cancel => self.cancel_arcology_dialog(),
            ArcologyDialogAction::Info(tool) => {
                if let Some(dialog) = self.arcology_dialog.as_mut() {
                    dialog.info_tool = Some(tool);
                    dialog.pressed_tool = None;
                }
            }
            ArcologyDialogAction::Select(tool) => {
                let enabled = self.chooser_tool_enabled(tool);
                if let Some(dialog) = self.arcology_dialog.as_mut() {
                    dialog.pressed_tool = enabled.then_some(tool);
                }
            }
        }
    }

    pub(super) fn handle_arcology_dialog_mouse_up(
        &mut self,
        action: Option<ArcologyDialogAction>,
        video: &sdl3::VideoSubsystem,
        window_id: u32,
    ) {
        self.finish_arcology_dialog_mouse_up(action);
        self.update_window_title(video, window_id);
    }

    pub(super) fn finish_arcology_dialog_mouse_up(
        &mut self,
        action: Option<ArcologyDialogAction>,
    ) -> Option<EditTool> {
        let pressed_tool = self.arcology_dialog.and_then(|dialog| dialog.pressed_tool);
        if let Some(dialog) = self.arcology_dialog.as_mut() {
            dialog.pressed_tool = None;
        }
        if let (Some(tool), Some(ArcologyDialogAction::Select(released_tool))) =
            (pressed_tool, action)
            && tool == released_tool
            && self.chooser_tool_enabled(tool)
        {
            self.select_tool_state(tool);
            log::info!("tool: {}", tool.label());
            return Some(tool);
        }
        None
    }
}
