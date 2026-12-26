//! Win95 Debug menu (MENU 223), inserted by the `priscilla` cheat (`0x40cbd3`).
//!
//! The arm inserts the popup once (`[0x4c7104]`) at `0x40cf50(6) + 6`, before
//! Help. Its handlers sit at `0x4120e0..0x4124a0` and `0x412c50`.

use super::*;

const XGRP_SERIES: usize = 16;
const XGRP_SERIES_LEN: usize = 52;

impl ViewerState {
    pub(super) fn insert_pe_debug_menu(&mut self) {
        if self.menu_checks.pe_debug_menu {
            return;
        }
        self.menu_checks.pe_debug_menu = true;
        mac_menu::set_pe_debug_menu(true);
    }

    /// Runs MENU 223 item `index` (resource order).
    pub(super) fn run_pe_debug_command(&mut self, index: u8) {
        if !self.engine_fidelity.uses_win95()
            || !self.menu_checks.pe_debug_menu
            || self.mode != AppMode::CityView
        {
            return;
        }
        match index {
            // `0x4120e0` reads `.\version.inf`, which the game does not ship;
            // a failed open returns without output.
            0 => {}
            // `0x412280`: `add [0x4ca444], 0x7a120`.
            1 => {
                self.city
                    .set_city_funds(self.city.city_funds().wrapping_add(0x7_a120));
                self.refresh_status_line();
            }
            2 => {
                self.city.pe_clear_neighbor_fame_ranks_and_rebuild_412290();
                self.refresh_status_line();
            }
            // `0x412320` is `CWinApp::WinHelp(0, HELP_FINDER)` despite its
            // label; open the extracted Win95 topic browser.
            3 => self.open_city_info_dialog(CityInfoDialog::Help),
            4 => self.set_pe_trigger_disaster_at(DisasterKind::Meltdown, (0, 0)),
            5 => self.set_pe_trigger_disaster_at(DisasterKind::Microwave, (0, 0)),
            6 => {
                let point = self.pe_debug_random_point();
                self.set_pe_trigger_disaster_at(DisasterKind::Volcano, point);
            }
            7 => {
                self.set_pe_trigger_disaster_at(DisasterKind::Firestorm, self.city.pe_city_center())
            }
            8 => {
                self.set_pe_trigger_disaster_at(DisasterKind::MassRiot, self.city.pe_city_center())
            }
            9 => {
                let point = self.pe_debug_random_point();
                self.set_pe_trigger_disaster_at(DisasterKind::BlizzardFlood, point);
            }
            10 => self
                .set_pe_trigger_disaster_at(DisasterKind::ToxicSpill, self.city.pe_city_center()),
            11 => self.pe_graph_kludge_412c50(),
            _ => {}
        }
    }

    /// `0x4123a9..0x4123cc`: two CRT `rand() % 126 + 1` draws; the first is
    /// pushed last, so it becomes y.
    fn pe_debug_random_point(&mut self) -> (i16, i16) {
        let y = self.pe_process_crt.random_mod(0x7e) + 1;
        let x = self.pe_process_crt.random_mod(0x7e) + 1;
        (x as i16, y as i16)
    }

    /// `0x412c50`: each XGRP series' maximum over its newest 12 samples
    /// (floored by `0x4e72b0`) becomes its graph maximum and clamps all 52
    /// samples; series 1..3 then copy series 0's maximum.
    fn pe_graph_kludge_412c50(&mut self) {
        let mut values = self
            .city
            .chunk_u32_values("XGRP", 0, XGRP_SERIES * XGRP_SERIES_LEN);
        if values.len() < XGRP_SERIES * XGRP_SERIES_LEN {
            return;
        }
        let mut maxima = self.city.graph_maxima();
        for (series, floor) in crate::city::PE_GRAPH_MAXIMA_FLOORS.into_iter().enumerate() {
            let samples = &mut values[series * XGRP_SERIES_LEN..][..XGRP_SERIES_LEN];
            let max = samples[..12]
                .iter()
                .fold(floor, |max, &value| max.max(value as i32));
            maxima[series] = max;
            for sample in samples.iter_mut() {
                if *sample as i32 > max {
                    *sample = max as u32;
                }
            }
        }
        let size = maxima[0];
        maxima[1..4].fill(size);
        self.city.set_graph_maxima(maxima);
        self.city.set_chunk_u32_values("XGRP", 0, &values);
        self.city.mark_all_dirty();
    }
}
