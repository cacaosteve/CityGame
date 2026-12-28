//! Budget tax/funding controls and bond eligibility/action adapters.
//!
//! Preserve save-layout gates, selected-row edits, finance-check side effects and
//! status/reward/redraw order. Dialog routing, native finance models and monthly
//! accounting retain their existing owners.

use super::dialog_content::{
    WIN95_INDUSTRY_FRAME, mac_industry_window_click_row, mac_industry_window_drag_rate,
    win95_industry_window_click_rate, win95_industry_window_drag_rate,
    win95_industry_window_values,
};
use super::{
    BOND_DATA_MAX_COUNT, BOND_RATE_SCALE, BUDGET_BOND_AMOUNT, BUDGET_SERVICE_CURRENT_FIELD,
    BUDGET_SERVICE_FUNDING_FIELD, BUDGET_SERVICE_MISC_STRIDE, BUDGET_SERVICE_ROW_START,
    CityInfoDialog, DEFAULT_TAX_RATE, MAX_TAX_RATE, ViewerState, append_bond_rate_for_city,
    bond_issue_rate_scaled_for_city, bond_rates_scaled_for_city, budget_row_misc_offset_for_city,
    budget_service_built_counts_for_city, budget_service_funding_misc_offset_for_city,
    budget_service_funding_raw_for_city, budget_service_misc_offset_for_city,
    budget_tax_bases_for_city_with_fidelity, ensure_budget_misc_defaults_before_extension,
    ensure_industry_misc_defaults_before_extension, industry_stats_for_city,
    industry_tax_misc_offset, mac_bond_issue_city_value_allows_3a714,
    mac_bond_issue_rate_scaled_3a714, mac_industry_stats_for_city, outstanding_bond_count_for_city,
    pe_bond_issue_city_value_allows_41b270, remove_oldest_bond_rate_for_city,
    sync_bond_budget_row_for_city, tax_rate_for_city, tax_rate_misc_offset_for_city,
};
use super::{INDUSTRY_COUNT, IndustryStats};

impl ViewerState {
    /// The Mac budget window has one property-tax control. Its action steps
    /// residential and commercial independently, then steps the eleven
    /// industry rates and republishes their average when the industry row
    /// passes its own bound check.
    pub(super) fn adjust_mac_budget_property_tax(&mut self, delta: i32) -> bool {
        let step = delta.signum();
        if step == 0 {
            return false;
        }
        let mut changed = false;
        for index in 0..2 {
            let offset = tax_rate_misc_offset_for_city(&self.city, index).unwrap();
            let current = self
                .city
                .budget_misc_u32_at(offset)
                .unwrap_or(DEFAULT_TAX_RATE) as i32;
            if (step > 0 && current < 20) || (step < 0 && current > 0) {
                self.city
                    .set_budget_misc_u32_values(offset, &[current.wrapping_add(step) as u32]);
                changed = true;
            }
        }
        let offset = tax_rate_misc_offset_for_city(&self.city, 2).unwrap();
        let industry_rate = self
            .city
            .budget_misc_u32_at(offset)
            .unwrap_or(DEFAULT_TAX_RATE) as i32;
        if (step > 0 && industry_rate < 20) || (step < 0 && industry_rate > 0) {
            let mut sum = 0u32;
            for (index, row) in mac_industry_stats_for_city(&self.city).iter().enumerate() {
                let rate = row.tax.saturating_add(step).clamp(0, 20) as u32;
                sum += rate;
                self.city
                    .set_mac_state_misc_u32_at(industry_tax_misc_offset(index).unwrap(), rate);
            }
            self.city
                .set_budget_misc_u32_values(offset, &[(sum + 6) / 11]);
            changed = true;
        }
        if changed {
            self.city.mark_all_dirty();
        }
        changed
    }

    /// The Mac main budget window groups school/college and all six transit
    /// rows. Each row applies the native funding bound independently.
    pub(super) fn adjust_budget_service_funding_from_dialog(
        &mut self,
        service_index: usize,
        delta: i32,
    ) -> bool {
        if self.engine_fidelity.uses_win95() || service_index < 3 {
            return self.adjust_budget_service_funding(service_index, delta);
        }
        let range = match service_index {
            3..=4 => 3..5,
            5..=10 => 5..11,
            _ => return false,
        };
        let mut changed = false;
        for index in range {
            changed |= self.adjust_budget_service_funding(index, delta);
        }
        changed
    }

    pub(super) fn adjust_win95_budget_property_taxes(&mut self, delta: i32) -> bool {
        let step = delta.signum();
        if step == 0 {
            return false;
        }

        let mut changed = false;
        for tax_index in 0..2 {
            let Some(offset) = tax_rate_misc_offset_for_city(&self.city, tax_index) else {
                continue;
            };
            let current = self
                .city
                .budget_misc_u32_at(offset)
                .unwrap_or(DEFAULT_TAX_RATE) as i32;
            if (step > 0 && current < MAX_TAX_RATE as i32) || (step < 0 && current > 0) {
                let next = current.wrapping_add(step);
                let next = if tax_index == 0 {
                    next.clamp(0, MAX_TAX_RATE as i32)
                } else {
                    next
                };
                self.set_win95_budget_tax_rate(tax_index, next as u32);
                changed = true;
            } else if tax_index == 0 {
                // The native residential-rate arm applies its final clamp even
                // when the prior-value gate prevented a one-point step.
                let next = current.clamp(0, MAX_TAX_RATE as i32) as u32;
                if next != current as u32 {
                    self.set_win95_budget_tax_rate(tax_index, next);
                    changed = true;
                }
            }
        }

        let industry_average_offset = tax_rate_misc_offset_for_city(&self.city, 2);
        if let Some(offset) = industry_average_offset {
            let average = self
                .city
                .budget_misc_u32_at(offset)
                .unwrap_or(DEFAULT_TAX_RATE) as i32;
            if (step > 0 && average < MAX_TAX_RATE as i32) || (step < 0 && average > 0) {
                ensure_industry_misc_defaults_before_extension(&mut self.city);
                let mut sum = 0i32;
                for index in 0..super::INDUSTRY_COUNT {
                    let Some(rate_offset) = industry_tax_misc_offset(index) else {
                        continue;
                    };
                    let current = self
                        .city
                        .misc_u32_at(rate_offset)
                        .unwrap_or(DEFAULT_TAX_RATE) as i32;
                    let next = current.wrapping_add(step).clamp(0, MAX_TAX_RATE as i32);
                    self.city.set_misc_u32_at(rate_offset, next as u32);
                    sum += next;
                }
                self.set_win95_budget_tax_rate(2, ((sum + 6) / 11) as u32);
                changed = true;
            }
        }

        if changed {
            self.city.mark_all_dirty();
        }
        changed
    }

    /// Education (template 125) and Transit (126) list spin buttons
    /// (`0x41b870` / `0x41c5e0`): one editor per funding row, +-1 per click.
    /// Education clamps to 0..=100 only on the side being stepped toward;
    /// Transit clamps both bounds after the step.
    /// Property Taxes (template 120, `0x419dc0`): Res%/Com%/Ind% step budget
    /// rows 0..2 within 0..=20; Ind% writes only the row's average rate
    /// (`0x419ff0`), leaving the per-industry rates alone.
    pub(super) fn adjust_win95_book_funding_editor(&mut self, slot: usize, delta: i32) -> bool {
        if self.budget_book_open == Some(super::budget_window::Win95BudgetBook::Taxes) {
            let Some(offset) = tax_rate_misc_offset_for_city(&self.city, slot).filter(|_| slot < 3)
            else {
                return false;
            };
            let current = self
                .city
                .budget_misc_u32_at(offset)
                .unwrap_or(DEFAULT_TAX_RATE) as i32;
            let next = current
                .wrapping_add(delta.signum())
                .clamp(0, MAX_TAX_RATE as i32);
            if next == current {
                return false;
            }
            self.set_win95_budget_tax_rate(slot, next as u32);
            self.city.mark_all_dirty();
            return true;
        }
        let service_index = match self.budget_book_open {
            Some(super::budget_window::Win95BudgetBook::Education) if slot < 2 => 3 + slot,
            Some(super::budget_window::Win95BudgetBook::Transit) if slot < 6 => 5 + slot,
            _ => return false,
        };
        let Some(offset) = budget_service_funding_misc_offset_for_city(&self.city, service_index)
        else {
            return false;
        };
        let current = self.city.budget_misc_u32_at(offset).unwrap_or(100) as i32;
        let next = if self.budget_book_open == Some(super::budget_window::Win95BudgetBook::Transit)
        {
            // 0x41c5e0 adds the step and then clamps both bounds.
            current.wrapping_add(delta.signum()).clamp(0, 100)
        } else if delta < 0 {
            current.wrapping_sub(1).max(0)
        } else {
            current.wrapping_add(1).min(100)
        };
        if next == current {
            return false;
        }
        self.city.set_budget_misc_u32_values(offset, &[next as u32]);
        self.city.set_win95_budget_funding_explicit_zero(
            BUDGET_SERVICE_ROW_START + service_index,
            next == 0,
        );
        self.city.mark_all_dirty();
        true
    }

    pub(super) fn adjust_win95_budget_funding_group(
        &mut self,
        service_indices: std::ops::Range<usize>,
        delta: i32,
        transport_group: bool,
    ) -> bool {
        if delta == 0 {
            return false;
        }
        let mut changed = false;
        for service_index in service_indices {
            let Some(offset) =
                budget_service_funding_misc_offset_for_city(&self.city, service_index)
            else {
                continue;
            };
            let current = self.city.budget_misc_u32_at(offset).unwrap_or(100) as i32;
            let may_step = if delta > 0 {
                current < 100
            } else {
                current > 0
            };
            let stepped = if may_step {
                current.wrapping_add(delta)
            } else {
                current
            };
            let next = if !transport_group && service_index == 4 {
                stepped.clamp(0, 100) as u32
            } else {
                stepped as u32
            };
            if next == current as u32 {
                continue;
            }
            // Native group handlers change only the saved funding dword. Keep
            // current counts, month history, and year-to-date byte-for-byte.
            self.city.set_budget_misc_u32_values(offset, &[next]);
            self.city.set_win95_budget_funding_explicit_zero(
                BUDGET_SERVICE_ROW_START + service_index,
                next == 0,
            );
            changed = true;
        }
        if changed {
            // The PE group button changes only the saved funding DWORDs; its
            // redraw/export path does not rebuild current costs or accrual.
            self.city.mark_all_dirty();
        }
        changed
    }

    fn set_win95_budget_tax_rate(&mut self, tax_index: usize, funding: u32) {
        ensure_budget_misc_defaults_before_extension(&mut self.city);
        if let Some(offset) = tax_rate_misc_offset_for_city(&self.city, tax_index) {
            // PE FUN_00418330 changes the tax funding fields and its industry
            // helper, then recalculates dialog totals. It does not rebuild the
            // saved current/YTD/history fields.
            self.city.set_budget_misc_u32_values(offset, &[funding]);
        }
    }

    pub(super) fn adjust_budget_tax_rate(&mut self, tax_index: usize, delta: i32) -> bool {
        if tax_rate_misc_offset_for_city(&self.city, tax_index).is_none() {
            return false;
        }
        let current = tax_rate_for_city(&self.city, tax_index);
        let next = (current as i32 + delta).clamp(0, MAX_TAX_RATE as i32) as u32;
        if next == current {
            return false;
        }
        ensure_budget_misc_defaults_before_extension(&mut self.city);
        if let Some(row_offset) = budget_row_misc_offset_for_city(&self.city, tax_index, 0) {
            let population = self.live_population_stats_for_fidelity();
            let tax_bases = budget_tax_bases_for_city_with_fidelity(
                &self.city,
                population,
                self.engine_fidelity,
            );
            let mut values = self
                .city
                .budget_misc_u32_values(row_offset, BUDGET_SERVICE_MISC_STRIDE);
            values.resize(BUDGET_SERVICE_MISC_STRIDE, 0);
            values[BUDGET_SERVICE_CURRENT_FIELD] = tax_bases[tax_index];
            values[BUDGET_SERVICE_FUNDING_FIELD] = next;
            self.city.set_budget_misc_u32_values(row_offset, &values);
        }
        let (population, _) = self.refresh_live_misc_current_values();
        self.refresh_tax_budget_rows(population);
        self.city.mark_all_dirty();
        true
    }

    pub(super) fn adjust_industry_tax_rate(&mut self, industry_index: usize, delta: i32) -> bool {
        if !self.engine_fidelity.uses_win95() {
            if industry_index >= super::INDUSTRY_COUNT {
                return false;
            }
            let rows = mac_industry_stats_for_city(&self.city);
            let current = rows[industry_index].tax;
            let next = current.saturating_add(delta).clamp(0, 20);
            if next == current {
                return false;
            }
            self.publish_mac_industry_tax(&rows, industry_index, next, false);
            return true;
        }
        let Some(offset) = industry_tax_misc_offset(industry_index) else {
            return false;
        };
        let current = industry_stats_for_city(&self.city)[industry_index].tax;
        let next = (current + delta).clamp(0, MAX_TAX_RATE as i32);
        if next == current {
            return false;
        }
        ensure_industry_misc_defaults_before_extension(&mut self.city);
        let next = next as u32;
        self.city.set_misc_u32_at(offset, next);
        self.refresh_live_misc_current_values();
        self.city.mark_all_dirty();
        true
    }

    /// Alt on Win95 (`0x42b480`), Option on Mac (`0x292`, `GetKeys` bit `0x3a`).
    fn industry_fill_all_rows(&self) -> bool {
        if self.engine_fidelity.uses_win95() {
            self.query_debug_key_down
        } else {
            self.option_key_down
        }
    }

    /// City Industry Tax Rates press. Win95 `0x4715e0` stores the rate in the
    /// clicked row (every row with Alt, even when unchanged), then
    /// `0x473d80(0)` clamps all rows and publishes `(sum + 6) / 11`. Mac CODE 5
    /// `indConte` runs its StillDown body once at the press point.
    pub(super) fn industry_window_click(&mut self, x: i32, y: i32) -> bool {
        self.industry_window_drag_row = None;
        if self.industry_window_mode != 1 {
            return false;
        }
        if !self.engine_fidelity.uses_win95() {
            let Some(row) = mac_industry_window_click_row((x, y)) else {
                return false;
            };
            self.industry_window_drag_row = Some(row);
            return self.industry_window_drag(x);
        }
        let rows = industry_stats_for_city(&self.city);
        let (_, max) = win95_industry_window_values(&rows, 1);
        let Some((row, rate)) = win95_industry_window_click_rate(max, WIN95_INDUSTRY_FRAME, (x, y))
        else {
            return false;
        };
        self.industry_window_drag_row = Some(row);
        let all = self.industry_fill_all_rows();
        if !all && rows[row].tax as i16 as i32 == rate {
            return false;
        }
        self.publish_win95_industry_tax(&rows, row, rate, all);
        true
    }

    /// Captured City Industry drag for the pressed row only; y is ignored and
    /// an unchanged row skips even the Alt/Option fill. Win95 OnMouseMove
    /// `0x471800` uses `(x-l)*max/trunc(w)`; Mac `indConte` `((h-l-1)*3)/7`.
    pub(super) fn industry_window_drag(&mut self, x: i32) -> bool {
        let Some(row) = self.industry_window_drag_row else {
            return false;
        };
        if self.industry_window_mode != 1 {
            return false;
        }
        let all = self.industry_fill_all_rows();
        if !self.engine_fidelity.uses_win95() {
            let rows = mac_industry_stats_for_city(&self.city);
            let rate = mac_industry_window_drag_rate(x);
            if rows[row].tax as i16 as i32 == rate {
                return false;
            }
            self.publish_mac_industry_tax(&rows, row, rate, all);
            return true;
        }
        let rows = industry_stats_for_city(&self.city);
        let (_, max) = win95_industry_window_values(&rows, 1);
        let rate = win95_industry_window_drag_rate(max, WIN95_INDUSTRY_FRAME, x);
        if rows[row].tax as i16 as i32 == rate {
            return false;
        }
        self.publish_win95_industry_tax(&rows, row, rate, all);
        true
    }

    /// Win95 OnLButtonUp `0x4717d0`; Mac StillDown turning false.
    pub(in crate::app) fn end_industry_window_drag(&mut self) -> bool {
        self.industry_window_drag_row.take().is_some()
    }

    /// Mac CODE 5 writes the selected WORD (all rows with Option), then calls
    /// CODE 4 export 228 (`0x742`) with step zero: it clamps all rows and
    /// publishes their average.
    fn publish_mac_industry_tax(
        &mut self,
        rows: &[IndustryStats; INDUSTRY_COUNT],
        row: usize,
        rate: i32,
        all: bool,
    ) {
        let mut sum = 0;
        for (index, current) in rows.iter().enumerate() {
            let value = if all || index == row {
                rate
            } else {
                current.tax
            };
            let value = value.clamp(0, 20) as u32;
            sum += value;
            self.city.set_mac_state_misc_u32_at(
                industry_tax_misc_offset(index).expect("valid Mac industry row"),
                value,
            );
        }
        if let Some(offset) = tax_rate_misc_offset_for_city(&self.city, 2) {
            self.city.set_mac_state_misc_u32_at(offset, (sum + 6) / 11);
        }
        self.city.mark_all_dirty();
    }

    fn publish_win95_industry_tax(
        &mut self,
        rows: &[IndustryStats; INDUSTRY_COUNT],
        row: usize,
        rate: i32,
        all: bool,
    ) {
        ensure_industry_misc_defaults_before_extension(&mut self.city);
        let mut sum = 0;
        for (index, current) in rows.iter().enumerate() {
            let value = if all || index == row {
                rate
            } else {
                (current.tax as i16 as i32).clamp(0, MAX_TAX_RATE as i32)
            };
            if let Some(offset) = industry_tax_misc_offset(index) {
                self.city.set_misc_u32_at(offset, value as u32);
            }
            sum += value;
        }
        self.set_win95_budget_tax_rate(2, ((sum + 6) / 11) as u32);
        self.refresh_live_misc_current_values();
        self.city.mark_all_dirty();
    }

    pub(super) fn adjust_budget_service_funding(
        &mut self,
        service_index: usize,
        delta: i32,
    ) -> bool {
        let Some(offset) = budget_service_funding_misc_offset_for_city(&self.city, service_index)
        else {
            return false;
        };
        if self.engine_fidelity.uses_win95() {
            let current = budget_service_funding_raw_for_city(&self.city, service_index) as i32;
            let next = if service_index == 3 {
                // PE FUN_00418770 checks the prior school funding against
                // 0/100, then steps by five without a post-step clamp. This
                // preserves malformed saved values such as 99 -> 104.
                if delta == 0 || (delta > 0 && current >= 100) || (delta < 0 && current <= 0) {
                    return false;
                }
                current.wrapping_add(delta) as u32
            } else {
                // The other PE funding controls clamp after stepping; the
                // college arm shares FUN_00418770 but has its own clamps.
                let next = current.wrapping_add(delta).clamp(0, 100) as u32;
                if next == current as u32 {
                    return false;
                }
                next
            };
            ensure_budget_misc_defaults_before_extension(&mut self.city);
            if let Some(row_offset) =
                budget_service_misc_offset_for_city(&self.city, service_index, 0)
            {
                let live_current =
                    budget_service_built_counts_for_city(&self.city).by_budget_index(service_index);
                let mut values = self
                    .city
                    .budget_misc_u32_values(row_offset, BUDGET_SERVICE_MISC_STRIDE);
                values.resize(BUDGET_SERVICE_MISC_STRIDE, 0);
                if values[BUDGET_SERVICE_CURRENT_FIELD] == 0 {
                    values[BUDGET_SERVICE_CURRENT_FIELD] = live_current;
                }
                values[BUDGET_SERVICE_FUNDING_FIELD] = next;
                self.city.set_budget_misc_u32_values(row_offset, &values);
            } else {
                self.city.set_misc_u32_at(offset, next);
            }
            self.city.set_win95_budget_funding_explicit_zero(
                BUDGET_SERVICE_ROW_START + service_index,
                next == 0,
            );
            self.refresh_live_misc_current_values();
            self.refresh_budget_service_rows_from_live_counts();
            self.refresh_reward_availability();
        } else {
            // CODE 4's budget action checks the signed saved funding before
            // stepping it and leaves current, accrual and history untouched.
            let current = self.city.budget_misc_u32_at(offset).unwrap_or(100) as i32;
            if delta == 0 || (delta > 0 && current >= 100) || (delta < 0 && current <= 0) {
                return false;
            }
            self.city
                .set_budget_misc_u32_values(offset, &[current.wrapping_add(delta) as u32]);
        }
        if !self.query_is_inspect {
            self.refresh_status_line();
        }
        self.city.mark_all_dirty();
        true
    }

    pub(super) fn issue_budget_bond(&mut self) -> bool {
        let current_bonds = outstanding_bond_count_for_city(&self.city);
        if current_bonds >= BOND_DATA_MAX_COUNT as u32 {
            return false;
        }
        // The edition-specific issue gate is rooted in each binary's finance path.
        let may_issue = if self.engine_fidelity.uses_win95() {
            pe_bond_issue_city_value_allows_41b270(&mut self.city)
        } else {
            mac_bond_issue_city_value_allows_3a714(&mut self.city)
        };
        if !may_issue {
            return false;
        }
        let rate_scaled = if self.engine_fidelity.uses_win95() {
            bond_issue_rate_scaled_for_city(&self.city)
        } else {
            let Some(rate) = mac_bond_issue_rate_scaled_3a714(&self.city) else {
                return false;
            };
            rate
        };
        self.issue_bond_at_rate_scaled(rate_scaled)
    }

    /// PE `FUN_00473A40` after its Yes answer: append the rate, add $10,000.
    pub(super) fn issue_bond_at_rate_scaled(&mut self, rate_scaled: u32) -> bool {
        if !append_bond_rate_for_city(&mut self.city, rate_scaled) {
            return false;
        }
        // PE `0x473ae5` and Mac CODE 4 `0x2cc38` both use a 32-bit ADD.
        self.city
            .set_city_funds(self.city.city_funds().wrapping_add(BUDGET_BOND_AMOUNT));
        let month_index = usize::from(self.game_clock.month().saturating_sub(1)).min(11);
        sync_bond_budget_row_for_city(&mut self.city, month_index);
        if !self.query_is_inspect {
            self.refresh_status_line();
        }
        self.city.mark_all_dirty();
        true
    }

    /// Neither edition disables its bond buttons: PE answers every click with
    /// a message box, and Mac CODE 4 `0x20d8` / `0x2138` highlight the button
    /// and refuse in the click handler.
    pub(super) fn budget_bond_action_enabled(&self, _issue: bool) -> bool {
        true
    }

    /// Mac CODE 4 `0x20d8`: the city-value gate refuses with template
    /// `ffffbf42`; otherwise `0x31c6` refuses at 50 bonds (`ffffc0ee`) or asks
    /// at the national rate plus the quotient plus one.
    pub(super) fn click_mac_issue_bond(&mut self) {
        use super::mac_loop_scheduler::MacNoticeText;
        if !mac_bond_issue_city_value_allows_3a714(&mut self.city) {
            self.open_mac_text_notice(MacNoticeText::Template(&[
                "Sorry, your city may not issue more bonds",
                "until your credit rating improves.",
            ]));
            return;
        }
        if outstanding_bond_count_for_city(&self.city) == BOND_DATA_MAX_COUNT as u32 {
            self.open_mac_text_notice(MacNoticeText::Template(&[
                "The City Council believes that",
                "50 outstanding bonds are enough.",
            ]));
            return;
        }
        let Some(rate_scaled) = mac_bond_issue_rate_scaled_3a714(&self.city) else {
            return;
        };
        self.open_mac_bond_offer(true, rate_scaled / BOND_RATE_SCALE);
    }

    /// Mac CODE 4 `0x2138`: with no bonds or under $10,000 the click only
    /// highlights; otherwise `0x32cc` asks with the oldest bond's rate.
    pub(super) fn click_mac_repay_bond(&mut self) {
        let Some(&oldest) = bond_rates_scaled_for_city(&self.city).first() else {
            return;
        };
        if self.city.city_funds() < BUDGET_BOND_AMOUNT {
            return;
        }
        self.open_mac_bond_offer(false, oldest / BOND_RATE_SCALE);
    }

    fn open_mac_bond_offer(&mut self, issue: bool, rate_percent: u32) {
        self.picture_return_dialog = self.city_info_dialog.take();
        self.city_info_dialog = Some(CityInfoDialog::MacBondOffer {
            issue,
            rate_percent,
        });
        self.sync_pe_city_info_modal_state();
    }

    /// Returns to the budget window, applying the bond change on Yes.
    pub(super) fn answer_mac_bond_offer(&mut self, accepted: bool) -> bool {
        let Some(CityInfoDialog::MacBondOffer {
            issue,
            rate_percent,
        }) = self.city_info_dialog
        else {
            return false;
        };
        self.city_info_dialog = self.picture_return_dialog.take();
        self.sync_pe_city_info_modal_state();
        if !accepted {
            return false;
        }
        if issue {
            self.issue_bond_at_rate_scaled(rate_percent * BOND_RATE_SCALE)
        } else {
            self.repay_budget_bond()
        }
    }

    pub(super) fn repay_budget_bond(&mut self) -> bool {
        if outstanding_bond_count_for_city(&self.city) == 0
            || self.city.city_funds() < BUDGET_BOND_AMOUNT
        {
            return false;
        }
        if !remove_oldest_bond_rate_for_city(&mut self.city) {
            return false;
        }
        self.city
            .set_city_funds(self.city.city_funds().saturating_sub(BUDGET_BOND_AMOUNT));
        let month_index = usize::from(self.game_clock.month().saturating_sub(1)).min(11);
        sync_bond_budget_row_for_city(&mut self.city, month_index);
        if !self.query_is_inspect {
            self.refresh_status_line();
        }
        self.city.mark_all_dirty();
        true
    }
}
