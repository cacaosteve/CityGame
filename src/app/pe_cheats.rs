//! Win95 typed cheats: main-frame `WM_CHAR` handler `0x40ca30` (map entry
//! `0x4d2cd8`, thunk `0x4029e1`) and its jump table `0x40cd08`.

use super::bond_prompts::PeBondPrompt;
use super::disaster_start::disaster_kind_misc_type;
use super::*;

/// The eight sequences, unscrambled: the PE stores each string at `0x4e63e0`
/// with a nine-entry character order at `0x4e6400 + 36 * index`.
const PE_CHEATS: [&[u8]; 8] = [
    b"fund",
    b"cass",
    b"imacheat",
    b"noah",
    b"newhouse",
    b"priscilla",
    b"gilmartin",
    b"joke",
];

/// `FUN_00473A40` rate argument from the `fund` arm (`push 0x19`).
const FUND_BOND_RATE_PERCENT: u32 = 0x19;

/// Matcher state: `[0x4e6520]` (sequence, -1 when idle) and `[0x4e6524]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct PeCheatMatcher {
    current: Option<usize>,
    position: usize,
}

impl PeCheatMatcher {
    /// Feeds one character and returns the completed sequence index.
    pub(super) fn feed(&mut self, ch: u8) -> Option<usize> {
        let ch = ch.to_ascii_lowercase();
        let Some(current) = self.current else {
            // The first sequence whose first byte matches wins, so `noah`
            // shadows `newhouse`.
            if let Some(index) = PE_CHEATS.iter().position(|cheat| cheat[0] == ch) {
                self.current = Some(index);
                self.position = 1;
            }
            return None;
        };
        let cheat = PE_CHEATS[current];
        if cheat[self.position] != ch {
            // A mismatch resets without re-testing this character.
            *self = Self::default();
            return None;
        }
        self.position += 1;
        if self.position == cheat.len() {
            *self = Self::default();
            return Some(current);
        }
        None
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct PeCheatFeed {
    pub(super) consumed: bool,
    pub(super) prompt: Option<PeBondPrompt>,
}

/// The `WM_CHAR` byte a key press produces, for keys the matcher can see.
pub(super) fn pe_wm_char_for_key(keycode: sdl3::keyboard::Keycode) -> Option<u8> {
    use sdl3::keyboard::Keycode;
    match keycode {
        Keycode::Space => Some(b' '),
        Keycode::Return | Keycode::KpEnter => Some(b'\r'),
        Keycode::Backspace => Some(0x08),
        Keycode::Tab => Some(b'\t'),
        Keycode::Escape => Some(0x1b),
        _ => {
            let name = keycode.name();
            let mut bytes = name.bytes();
            match (bytes.next(), bytes.next()) {
                (Some(byte), None) if byte.is_ascii_graphic() => Some(byte),
                _ => None,
            }
        }
    }
}

impl ViewerState {
    fn pe_cheat_input_active(&self) -> bool {
        self.engine_fidelity.uses_win95()
            && self.mode == AppMode::CityView
            && !self.pe_modal_active()
            && self.pe_joke_dialog.is_none()
            && self.city_info_dialog.is_none()
            && self.sign_dialog.is_none()
            && self.military_base_dialog.is_none()
            && self.power_plant_dialog.is_none()
            && self.arcology_dialog.is_none()
    }

    /// Feeds a typed character. `consumed` is set when the character continued
    /// or completed a sequence, so host-only letter shortcuts should not run.
    pub(super) fn feed_pe_cheat_char(&mut self, ch: u8) -> PeCheatFeed {
        if !self.pe_cheat_input_active() {
            return PeCheatFeed::default();
        }
        let was_matching = self.pe_cheat_matcher.current.is_some();
        let completed = self.pe_cheat_matcher.feed(ch);
        PeCheatFeed {
            consumed: was_matching
                && (completed.is_some() || self.pe_cheat_matcher.current.is_some()),
            prompt: completed.and_then(|index| self.run_pe_cheat(index)),
        }
    }

    fn run_pe_cheat(&mut self, index: usize) -> Option<PeBondPrompt> {
        match index {
            0 => return Some(self.pe_bond_issue_offer(FUND_BOND_RATE_PERCENT)),
            1 => {
                // `0x40cb19`: a 1-in-16 game-LFSR roll aims a firestorm at the
                // city center, then funds always gain $250.
                if self.pe_process_lfsr.random_mod(0x10) == 0 {
                    self.set_pe_cheat_trigger_disaster(DisasterKind::Firestorm);
                }
                self.city
                    .set_city_funds(self.city.city_funds().wrapping_add(0xfa));
                self.refresh_status_line();
            }
            2 => {
                self.city.pe_cheat_clear_fame_40cb75();
                self.refresh_status_line();
            }
            3 => self.set_pe_cheat_trigger_disaster(DisasterKind::BlizzardFlood),
            4 => self.set_pe_cheat_trigger_disaster(DisasterKind::Firestorm),
            5 => self.insert_pe_debug_menu(),
            6 => self.open_military_base_dialog(),
            7 => self.open_pe_joke_dialog(),
            _ => {}
        }
        None
    }

    /// `0x40cb28`/`0x40cb7f`/`0x40cba9`: store the trigger type in
    /// `[0x4ca420]` and the city center (`0x4cb458/0x4cb45c`) in `0x4caa58`.
    fn set_pe_cheat_trigger_disaster(&mut self, kind: DisasterKind) {
        self.set_pe_trigger_disaster_at(kind, self.city.pe_city_center());
    }

    /// `[0x4ca420] = type` and `0x40174e(0x4caa58, x, y)`: the idle poll starts it.
    pub(super) fn set_pe_trigger_disaster_at(&mut self, kind: DisasterKind, point: (i16, i16)) {
        let trigger = disaster_kind_misc_type(kind);
        self.city.pe_w_trigger_disaster = trigger as u16;
        if pe_misc_mirror_storage_active(&self.city, self.engine_fidelity) {
            self.city
                .set_misc_u32_at(MISC_TRIGGER_DISASTER_OFFSET, trigger);
        }
        self.pe_idle_scheduler.pending_disaster_point = Some(point);
    }

    /// Win95 Disasters menu handlers `0x40f5b0..0x40f7b0` only write the
    /// trigger word and, for most kinds, the Point `0x4caa58`; the gameplay
    /// idle poll `0x405be8` -> `0x45cf10` starts it later (never while
    /// paused). CRT draws are y first. Air Crash and Hurricane keep the Point.
    pub(super) fn queue_pe_menu_disaster(&mut self, kind: DisasterKind) -> bool {
        let (cx, cy) = self.city.pe_city_center();
        let point = match kind {
            // `0x40f5b0`: `rand() % 40 + center - 20`.
            DisasterKind::Fire => {
                let y = self.pe_process_crt.random_mod(40) as i16;
                let x = self.pe_process_crt.random_mod(40) as i16;
                Some((cx.wrapping_add(x) - 20, cy.wrapping_add(y) - 20))
            }
            // `0x40f610`: the developed center itself.
            DisasterKind::Flood => Some((cx, cy)),
            // `0x40f640` (0x12) and `0x40f7b0` (0x10): trigger only.
            DisasterKind::AirCrash | DisasterKind::Hurricane => None,
            // `0x40f650` / `0x40f6a0`: `rand() % 126 + 1`.
            DisasterKind::Tornado | DisasterKind::Earthquake => {
                let y = self.pe_process_crt.random_mod(0x7e) as i16 + 1;
                let x = self.pe_process_crt.random_mod(0x7e) as i16 + 1;
                Some((x, y))
            }
            // `0x40f6f0` / `0x40f750`: `(rand() & 0x1f) + center - 15`.
            DisasterKind::Monster | DisasterKind::Rioters => {
                let y = (self.pe_process_crt.random_u16() & 0x1f) as i16;
                let x = (self.pe_process_crt.random_u16() & 0x1f) as i16;
                Some((cx.wrapping_add(x) - 15, cy.wrapping_add(y) - 15))
            }
            _ => return false,
        };
        match point {
            Some(point) => self.set_pe_trigger_disaster_at(kind, point),
            None => {
                let trigger = disaster_kind_misc_type(kind);
                self.city.pe_w_trigger_disaster = trigger as u16;
                if pe_misc_mirror_storage_active(&self.city, self.engine_fidelity) {
                    self.city
                        .set_misc_u32_at(MISC_TRIGGER_DISASTER_OFFSET, trigger);
                }
            }
        }
        true
    }
}
