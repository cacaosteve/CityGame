//! Win95 typed cheats: main-frame `WM_CHAR` handler `0x40ca30` (map entry
//! `0x4d2cd8`, thunk `0x4029e1`) and its jump table `0x40cd08`.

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
    pub(super) prompt: Option<PeCheatPrompt>,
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

/// A completed cheat that needs a host prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PeCheatPrompt {
    /// `0x473a40` string `0x121`, Yes issues the bond.
    BondOffer { rate_percent: u32 },
    /// `0x473a78` string `0x120` once 50 bonds are outstanding.
    BondLimit,
}

impl PeCheatPrompt {
    pub(super) fn message(self) -> String {
        match self {
            Self::BondOffer { rate_percent } => {
                format!("Current Rates are {rate_percent}%\r\nDo You Want to Issue the Bond?")
            }
            Self::BondLimit => {
                "The City Council believes that 50 outstanding bonds are enough.\n".to_string()
            }
        }
    }
}

impl ViewerState {
    fn pe_cheat_input_active(&self) -> bool {
        self.engine_fidelity.uses_win95()
            && self.mode == AppMode::CityView
            && !self.pe_modal_active()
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

    fn run_pe_cheat(&mut self, index: usize) -> Option<PeCheatPrompt> {
        match index {
            0 => {
                return Some(
                    if outstanding_bond_count_for_city(&self.city) == BOND_DATA_MAX_COUNT as u32 {
                        PeCheatPrompt::BondLimit
                    } else {
                        PeCheatPrompt::BondOffer {
                            rate_percent: FUND_BOND_RATE_PERCENT,
                        }
                    },
                );
            }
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
            6 => self.open_military_base_dialog(),
            _ => {}
        }
        None
    }

    /// `0x40cb28`/`0x40cb7f`/`0x40cba9`: store the trigger type in
    /// `[0x4ca420]` and the city center (`0x4cb458/0x4cb45c`) in `0x4caa58`.
    fn set_pe_cheat_trigger_disaster(&mut self, kind: DisasterKind) {
        let trigger = disaster_kind_misc_type(kind);
        self.city.pe_w_trigger_disaster = trigger as u16;
        if pe_misc_mirror_storage_active(&self.city, self.engine_fidelity) {
            self.city
                .set_misc_u32_at(MISC_TRIGGER_DISASTER_OFFSET, trigger);
        }
        self.pe_idle_scheduler.pending_disaster_point = Some(self.city.pe_city_center());
    }

    pub(super) fn accept_pe_cheat_prompt(&mut self, prompt: PeCheatPrompt) -> bool {
        match prompt {
            PeCheatPrompt::BondOffer { rate_percent } => {
                self.issue_bond_at_rate_scaled(rate_percent * BOND_RATE_SCALE)
            }
            PeCheatPrompt::BondLimit => false,
        }
    }
}
