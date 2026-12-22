//! Win95 bond message boxes: issue `0x41b270` → `0x473a40`, repay `0x473bb0`.
//!
//! The PE budget buttons are never disabled; each refusal is a message box and
//! each bond change waits for a Yes answer.

use super::*;
use sdl3::messagebox::{
    ButtonData, ClickedButton, MessageBoxButtonFlag, MessageBoxFlag, show_message_box,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PeBondPrompt {
    /// String `0x121`, MB_YESNO; Yes issues a $10,000 bond at this rate.
    IssueOffer { rate_percent: u32 },
    /// String `0x120` once 50 bonds are outstanding.
    IssueLimit,
    /// String `0x125` when the `0x41b270` city-value gate refuses.
    IssueCredit,
    /// String `0x123`, MB_YESNO with the oldest bond's rate; Yes repays it.
    RepayOffer { rate_percent: u32 },
    /// String `0x122` when funds are below $10,000.
    RepayNeedsCash,
}

impl PeBondPrompt {
    pub(super) fn message(self) -> String {
        match self {
            Self::IssueOffer { rate_percent } => {
                format!("Current Rates are {rate_percent}%\r\nDo You Want to Issue the Bond?")
            }
            Self::IssueLimit => {
                "The City Council believes that 50 outstanding bonds are enough.\n".to_string()
            }
            Self::IssueCredit => "Sorry, your city may not issue more bonds\r\nuntil your credit \
                                  rating improves.\n"
                .to_string(),
            Self::RepayOffer { rate_percent } => {
                format!("Oldest Bond Rate is {rate_percent}%\r\nDo You Want to Repay the Bond?")
            }
            Self::RepayNeedsCash => {
                "You Need $10,000 Cash\r\nto Repay an Outstanding Bond.\n".to_string()
            }
        }
    }

    pub(super) fn asks_yes_no(self) -> bool {
        matches!(self, Self::IssueOffer { .. } | Self::RepayOffer { .. })
    }
}

impl ViewerState {
    /// `0x41b270`: the city-value gate runs first, then `0x473a40` checks the
    /// 50-bond limit before offering at the national rate plus one.
    pub(super) fn win95_issue_bond_prompt(&mut self) -> PeBondPrompt {
        if !pe_bond_issue_city_value_allows_41b270(&mut self.city) {
            return PeBondPrompt::IssueCredit;
        }
        self.pe_bond_issue_offer(bond_issue_rate_percent_for_city(&self.city))
    }

    /// `0x473a40` alone, as the `fund` cheat calls it.
    pub(super) fn pe_bond_issue_offer(&self, rate_percent: u32) -> PeBondPrompt {
        if outstanding_bond_count_for_city(&self.city) == BOND_DATA_MAX_COUNT as u32 {
            PeBondPrompt::IssueLimit
        } else {
            PeBondPrompt::IssueOffer { rate_percent }
        }
    }

    /// `0x473bb0`: silent with no bonds, then the signed $10,000 cash check.
    pub(super) fn win95_repay_bond_prompt(&self) -> Option<PeBondPrompt> {
        let oldest = *bond_rates_scaled_for_city(&self.city).first()?;
        Some(if self.city.city_funds() < BUDGET_BOND_AMOUNT {
            PeBondPrompt::RepayNeedsCash
        } else {
            PeBondPrompt::RepayOffer {
                rate_percent: oldest / BOND_RATE_SCALE,
            }
        })
    }

    /// Applies a Yes answer.
    pub(super) fn accept_pe_bond_prompt(&mut self, prompt: PeBondPrompt) -> bool {
        match prompt {
            PeBondPrompt::IssueOffer { rate_percent } => {
                self.issue_bond_at_rate_scaled(rate_percent * BOND_RATE_SCALE)
            }
            PeBondPrompt::RepayOffer { .. } => self.repay_budget_bond(),
            _ => false,
        }
    }
}

/// Shows the prompt; returns whether a Yes/No prompt was answered Yes.
pub(super) fn show_pe_bond_prompt(window: &sdl3::video::Window, prompt: PeBondPrompt) -> bool {
    let message = prompt.message();
    let yes_no = [
        ButtonData {
            flags: MessageBoxButtonFlag::RETURNKEY_DEFAULT,
            button_id: 6,
            text: "Yes",
        },
        ButtonData {
            flags: MessageBoxButtonFlag::ESCAPEKEY_DEFAULT,
            button_id: 7,
            text: "No",
        },
    ];
    let ok = [ButtonData {
        flags: MessageBoxButtonFlag::RETURNKEY_DEFAULT | MessageBoxButtonFlag::ESCAPEKEY_DEFAULT,
        button_id: 1,
        text: "OK",
    }];
    let buttons: &[ButtonData] = if prompt.asks_yes_no() { &yes_no } else { &ok };
    match show_message_box(
        MessageBoxFlag::empty(),
        buttons,
        "SimCity 2000",
        &message,
        window,
        None,
    ) {
        Ok(ClickedButton::CustomButton(button)) => button.button_id == 6,
        Ok(ClickedButton::CloseButton) => false,
        Err(error) => {
            log::warn!("could not show bond prompt: {error}");
            false
        }
    }
}
