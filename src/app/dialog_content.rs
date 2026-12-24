//! Dialog models and the data/text builders used by their views.

use super::*;
use crate::city::{MAX_SIM_TEXT_ENTRIES, MIN_SIM_TEXT_ENTRIES};
use crate::ui::UiAction;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SignDialogState {
    pub(super) sign_id: u8,
    pub(super) pending_tile: Option<(usize, usize)>,
    /// Renaming a microsim record's label from its special query window.
    pub(super) building_name: bool,
    pub(super) select_all: bool,
    pub(super) caret: usize,
    pub(super) text: String,
    pub(super) original_text: String,
    /// Win95 `Pick a Team and Name It` (DIALOG 190) for a freshly placed stadium.
    pub(super) team: Option<Win95TeamPick>,
}

/// Sports shown in the team list (`0x47cbb0`) and the current list selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Win95TeamPick {
    /// Bit `n` set: sport `n` (Football, Baseball, Soccer, Cricket, Rugby) is listed.
    pub(super) listed: u16,
    pub(super) selected: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SignDialogAction {
    Commit,
    Cancel,
    Delete,
    /// Win95 team list row (sport index).
    PickTeam(u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct MilitaryBaseDialogState {
    pub(super) pressed: Option<MilitaryBaseDialogAction>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MilitaryBaseDialogAction {
    Accept,
    Decline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NewspaperEdition {
    Founding,
    Subscription,
    Extra,
    Courier,
    /// Mac CODE 2 / CODE 14 ordinary paper.
    MacStandard,
    /// CODE 10's mandatory Mac disaster-completion paper.
    MacDisaster,
    /// CODE 7 automatic Extra story window, with its native timeout.
    MacStoryWindow,
}

impl NewspaperEdition {
    pub(super) fn is_mac(self) -> bool {
        matches!(
            self,
            Self::MacStandard | Self::MacDisaster | Self::MacStoryWindow
        )
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Founding => "Founding Edition",
            Self::Subscription => "Subscription",
            Self::Extra => "Extra!!!",
            Self::Courier => "Courier",
            Self::MacStandard => "Newspaper",
            Self::MacDisaster => "Disaster Report",
            Self::MacStoryWindow => "Newspaper",
        }
    }

    pub(super) fn masthead(self, city_name: &str, newspaper_choice: u32) -> String {
        match self {
            Self::Founding => format!("{city_name} Herald"),
            Self::Subscription => format!("{city_name} Newspaper Subscription"),
            Self::Extra => format!("{city_name} Extra!!!"),
            Self::Courier => format!("The {city_name} {}", newspaper_paper_name(newspaper_choice)),
            Self::MacStandard | Self::MacDisaster | Self::MacStoryWindow => {
                format!("{city_name} Newspaper")
            }
        }
    }

    pub(super) fn headline(
        self,
        services: &ServiceStatus,
        active_disaster_tiles: usize,
        available_rewards: u32,
    ) -> String {
        match self {
            Self::Founding => "Groundwork Laid for a New City".to_owned(),
            Self::MacStandard | Self::MacStoryWindow => "City News".to_owned(),
            Self::MacDisaster => "Disaster Report".to_owned(),
            Self::Subscription => {
                "Subscription active. City hall news delivery is available.".to_owned()
            }
            Self::Extra if active_disaster_tiles > 0 => "Extra: Disaster Reported".to_owned(),
            Self::Extra if available_rewards > 0 => {
                format!("Extra: {}", reward_available_status_line(available_rewards))
            }
            Self::Extra if services.has_warnings() => {
                format!("Extra: {}", services.warning_parts().join(", "))
            }
            Self::Extra => "Extra: no urgent city service warnings".to_owned(),
            Self::Courier if active_disaster_tiles > 0 => "Disaster Reported".to_owned(),
            Self::Courier if available_rewards > 0 => {
                reward_available_status_line(available_rewards).to_owned()
            }
            Self::Courier if services.has_warnings() => services.warning_parts().join(", "),
            Self::Courier => "City services report no active warnings".to_owned(),
        }
    }

    pub(super) fn story(
        self,
        city_name: &str,
        population: &PopulationStats,
        active_disaster_tiles: usize,
        available_rewards: u32,
    ) -> String {
        match self {
            Self::Founding => format!(
                "A new chapter begins for {city_name}. City hall has opened its doors, and the first neighborhoods are ready to take shape. The mayor's first priorities are power, road access, and places for residents to live and work. Local planners look forward to watching this landscape grow into a thriving city."
            ),
            Self::MacStandard | Self::MacStoryWindow => {
                format!("Reports from {city_name} cover the city's latest developments.")
            }
            Self::MacDisaster => {
                format!("City hall reports that the disaster in {city_name} has ended.")
            }
            Self::Subscription => format!(
                "{} residents receive regular reports from {} on city services, budgets, and local growth.",
                format_number(population.total_population),
                city_name
            ),
            Self::Extra if active_disaster_tiles > 0 => format!(
                "Emergency crews are tracking {} active disaster {} in {} while city hall coordinates response.",
                format_number(active_disaster_tiles as u32),
                if active_disaster_tiles == 1 {
                    "tile"
                } else {
                    "tiles"
                },
                city_name
            ),
            Self::Extra if available_rewards > 0 => format!(
                "{} has {} available mayoral {} waiting in the rewards menu.",
                city_name,
                format_number(available_rewards.count_ones()),
                if available_rewards.count_ones() == 1 {
                    "reward"
                } else {
                    "rewards"
                },
            ),
            Self::Extra => format!(
                "{} residents watch the latest bulletin as {} responds to current conditions.",
                format_number(population.total_population),
                city_name
            ),
            Self::Courier if active_disaster_tiles > 0 => format!(
                "{} residents monitor {} as emergency crews track {} active disaster {}.",
                format_number(population.total_population),
                city_name,
                format_number(active_disaster_tiles as u32),
                if active_disaster_tiles == 1 {
                    "tile"
                } else {
                    "tiles"
                },
            ),
            Self::Courier if available_rewards > 0 => format!(
                "{} residents hear that city hall has {} available {} for the mayor to place.",
                format_number(population.total_population),
                format_number(available_rewards.count_ones()),
                if available_rewards.count_ones() == 1 {
                    "reward"
                } else {
                    "rewards"
                },
            ),
            Self::Courier => format!(
                "{} residents continue to shape {} as city hall balances growth, services, and the monthly budget.",
                format_number(population.total_population),
                city_name
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CityInfoDialog {
    Map,
    Population,
    Neighbors,
    Graphs,
    Industry,
    Budget,
    /// PE January MessageBox: holds its caller without a temporary speed pause.
    FiscalCrisis,
    /// Mac saved-scenario deadline failure alert.
    ScenarioFailed,
    /// Mac scenario victory (CODE 14 `0x2050` case 1).
    ScenarioWon,
    /// Mac cash below -100,000 (CODE 14 `0x2050` case 2).
    Bankruptcy,
    /// NIMBY refusal of a placed facility: Mac CODE 5 `0xf22` and PE
    /// `0x440710` both open the picture dialog with picture 403.
    NimbyProtest,
    /// Disaster entry with no police, fire or military units: PE
    /// `0x44f9d5` and Mac CODE 3 `0x245a` (picture 406).
    NationalGuard,
    /// Bulldozing trees, 1 in 20: PE `0x4434b4` and Mac CODE 5 `0x5d8e`
    /// (picture 403).
    ForestProtest,
    /// Opinion poll crossing 80% approval: PE `0x4726f1` and Mac CODE 7
    /// `0x2efa` (picture 407).
    Parade,
    Ordinances,
    Newspaper(NewspaperEdition),
    Scenario,
    Help,
    /// Query-tool tile inspect (ClubOpolis QueryGeneral + QuerySpecific fields).
    Query {
        x: usize,
        y: usize,
    },
    /// Bridge chooser after a valid road-water span has been preflighted.
    RoadBridge {
        seed_x: usize,
        seed_y: usize,
        direction: u8,
        span_count: usize,
        selector_mask: u8,
        mac_neighbor_link: Option<RoadNeighborLinkCandidate>,
    },
    /// Rail selector-1 water span.
    RailBridge {
        seed_x: usize,
        seed_y: usize,
        direction: u8,
        span_count: usize,
        neighbor_link: Option<RailNeighborLinkCandidate>,
    },
    /// Power selector-0 water span.
    PowerBridge {
        seed_x: usize,
        seed_y: usize,
        direction: u8,
        span_count: usize,
        dry_stroke: bool,
    },
    /// Mac tunnel route quote awaiting the player.
    TunnelQuote {
        entrance: (usize, usize),
        exit: (usize, usize),
        cost: u32,
    },
    /// Mac neighbor-link offer in the CODE 2 `YesNoDialog`.
    MacNeighborLink(MacNeighborLink),
    /// CODE 4 `0x31c6` / `0x32cc` YesNoDialog over the budget window.
    MacBondOffer {
        issue: bool,
        rate_percent: u32,
    },
    /// Highway water-worker selector dialog.
    HighwayWaterBridge {
        candidate: HighwayWaterBridgeCandidate,
    },
    StadiumTeam {
        x: usize,
        y: usize,
        available: u16,
    },
}

impl CityInfoDialog {
    pub(super) fn for_action(action: UiAction) -> Option<Self> {
        match action {
            UiAction::OpenCityMap => Some(Self::Map),
            UiAction::OpenCityPopulation => Some(Self::Population),
            UiAction::OpenCityNeighbors => Some(Self::Neighbors),
            UiAction::OpenCityGraphs => Some(Self::Graphs),
            UiAction::OpenCityIndustry => Some(Self::Industry),
            UiAction::OpenBudget => Some(Self::Budget),
            UiAction::OpenHelp => Some(Self::Help),
            _ => None,
        }
    }

    pub(super) fn holds_mac_simulation(self) -> bool {
        matches!(
            self,
            Self::RoadBridge { .. }
                | Self::RailBridge { .. }
                | Self::PowerBridge { .. }
                | Self::TunnelQuote { .. }
                | Self::MacNeighborLink(_)
                | Self::MacBondOffer { .. }
                | Self::HighwayWaterBridge { .. }
                | Self::StadiumTeam { .. }
                | Self::Help
                | Self::ScenarioFailed
                | Self::ScenarioWon
                | Self::Bankruptcy
                | Self::NimbyProtest
                | Self::NationalGuard
                | Self::ForestProtest
                | Self::Parade
                | Self::Newspaper(
                    NewspaperEdition::MacDisaster
                        | NewspaperEdition::MacStandard
                        | NewspaperEdition::MacStoryWindow
                )
        )
    }

    pub(super) fn game_over_ends_city(self) -> bool {
        matches!(self, Self::ScenarioFailed | Self::Bankruptcy)
    }

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Map => "City Map",
            Self::Population => "Population",
            Self::Neighbors => "Neighbors",
            Self::Graphs => "City Graphs",
            Self::Industry => "Industry",
            Self::Budget => "Budget",
            // MFC `AfxMessageBox` captions with the application name.
            Self::FiscalCrisis => "SimCity 2000",
            Self::ScenarioFailed => "Scenario Failed",
            Self::ScenarioWon => "Scenario Won",
            Self::Bankruptcy => "Bankrupt",
            Self::NimbyProtest | Self::NationalGuard | Self::ForestProtest | Self::Parade => {
                "SimCity 2000"
            }
            Self::Ordinances => "Ordinances",
            Self::Newspaper(edition) => edition.label(),
            Self::Scenario => "Scenario Briefing",
            Self::Help => "CityGame Help",
            Self::Query { .. } => "Query",
            Self::RoadBridge { .. } => "Select Road Bridge",
            Self::RailBridge { .. } => "Select Rail Bridge",
            Self::PowerBridge { .. } => "Select Power Bridge",
            Self::TunnelQuote { .. } => "Engineer's Report",
            Self::MacNeighborLink(_) => "Neighbor Connection",
            Self::MacBondOffer { .. } => "Budget",
            Self::HighwayWaterBridge { .. } => "Select Highway Bridge",
            Self::StadiumTeam { .. } => "Select Stadium Team",
        }
    }

    pub(super) fn toolbar_action(self) -> Option<UiAction> {
        match self {
            Self::Map => Some(UiAction::OpenCityMap),
            Self::Population => Some(UiAction::OpenCityPopulation),
            Self::Neighbors => Some(UiAction::OpenCityNeighbors),
            Self::Graphs => Some(UiAction::OpenCityGraphs),
            Self::Industry => Some(UiAction::OpenCityIndustry),
            Self::Budget => Some(UiAction::OpenBudget),
            Self::FiscalCrisis => None,
            Self::ScenarioFailed | Self::ScenarioWon | Self::Bankruptcy => None,
            Self::NimbyProtest | Self::NationalGuard | Self::ForestProtest | Self::Parade => None,
            Self::Ordinances => None,
            Self::Newspaper(_) => None,
            Self::Scenario => None,
            Self::Help => Some(UiAction::OpenHelp),
            Self::Query { .. } => None,
            Self::RoadBridge { .. } => None,
            Self::RailBridge { .. } => None,
            Self::PowerBridge { .. } | Self::TunnelQuote { .. } => None,
            Self::MacNeighborLink(_) | Self::MacBondOffer { .. } => None,
            Self::HighwayWaterBridge { .. } | Self::StadiumTeam { .. } => None,
        }
    }
}

/// CODE 14 `0x2050` ("GameOver") calls CODE 2 `0x1412` ("PictureDialog")
/// with a PICT id and an A5 line template: case 0 PICT 403 with `ffffba46`,
/// case 1 PICT 128 with `ffffba32`, case 2 PICT 406 with `ffffba5a`.
/// Native PICT frames are (w, h).
pub(super) fn mac_picture_dialog(
    dialog: CityInfoDialog,
) -> Option<(u16, (f32, f32), &'static [&'static str])> {
    match dialog {
        CityInfoDialog::ScenarioFailed => Some((
            403,
            (155.0, 100.0),
            &[
                "You have failed to complete scenario objectives",
                "within the alloted span of time. It is with regret",
                "that your citizens vote you out of office in favor",
                "of fresh management.",
            ],
        )),
        CityInfoDialog::ScenarioWon => Some((
            128,
            (106.0, 54.0),
            &[
                "JOY! RAPTURE! DIVINITY! You have completed all necessary",
                "objectives for this scenario. You are awarded the key to",
                "the city and are asked to continue in your role as",
                "community leader.",
            ],
        )),
        CityInfoDialog::Bankruptcy => Some((
            406,
            (155.0, 100.0),
            &[
                "Due to your bungling management, your city has",
                "dropped into irretrievable debt. A delegation",
                "of citizens gently escort you from your office.",
            ],
        )),
        // CODE 5 `0xf1a`: template `ffff9d5e`.
        CityInfoDialog::NimbyProtest => Some((
            403,
            (155.0, 100.0),
            &[
                "Your citizens urge you to",
                " reconsider the placement",
                "of this facility.",
            ],
        )),
        // CODE 3 `0x2452`: template `ffffaa3e`.
        CityInfoDialog::NationalGuard => Some((
            406,
            (155.0, 100.0),
            &[
                "Because you have no",
                "police or firefighters, the",
                "National Guard has been",
                "deployed to your city",
            ],
        )),
        // CODE 5 `0x5db4`: template `ffff9ea0`.
        CityInfoDialog::ForestProtest => Some((
            403,
            (155.0, 100.0),
            &["Citizens are protesting your", "destruction of the forest."],
        )),
        // CODE 7 `0x2eee`: template `ffffca8c`.
        CityInfoDialog::Parade => Some((
            407,
            (155.0, 100.0),
            &[
                "The people of your city love you so dearly that they",
                "have thrown a spontaneous parade in your honor.",
            ],
        )),
        _ => None,
    }
}

/// PE `0x473576`: `AfxMessageBox(0x124, MB_OK)` after a negative January
/// settlement with Auto-Budget on.
pub(super) const PE_FISCAL_CRISIS_TEXT: &str = "Due to the current fiscal crisis, the city council urges you to cut back drastically on city expenditures.";

/// PE `0x4149b0` passes `Bitmaps\<id>.bmp` and an RT_STRING to the DIALOG
/// 163 class (`0x42b870`): case 0 bitmap 403 with string `0x11e`, case 1
/// bitmap 128 with `0x11d`, case 2 bitmap 406 with `0x11f`. Bitmap sizes are
/// the install's BMP headers.
pub(super) fn win95_game_over_dialog(
    dialog: CityInfoDialog,
) -> Option<(u16, (f32, f32), &'static str)> {
    match dialog {
        CityInfoDialog::ScenarioFailed => Some((
            403,
            (155.0, 100.0),
            "You have failed to complete scenario objectives\r\nwithin the alloted span of time. It is with regret\r\nthat your citizens vote you out of office in favor\r\nof fresh management.\n",
        )),
        CityInfoDialog::ScenarioWon => Some((
            128,
            (106.0, 53.0),
            "JOY! RAPTURE! DIVINITY! You have completed all necessary\r\nobjectives for this scenario. You are awarded the key to\r\nthe city and are asked to continue in your role as\r\ncommunity leader.\n",
        )),
        CityInfoDialog::Bankruptcy => Some((
            406,
            (155.0, 100.0),
            "Due to your bungling management, your city has\r\ndropped into irretrievable debt. A delegation\r\nof citizens gently escort you from your office\n",
        )),
        // `0x42b7d0(0x193, 0x6a)` loads RT_STRING `0x6a`.
        CityInfoDialog::NimbyProtest => Some((
            403,
            (155.0, 100.0),
            "Your citizens urge you to\r\n reconsider the placement\r\nof this facility",
        )),
        // `0x44f9d5`: `0x42b7d0(0x196, 0x77)`.
        CityInfoDialog::NationalGuard => Some((
            406,
            (155.0, 100.0),
            "Because you have no police or firefighters, the National Guard has been deployed to your city",
        )),
        // `0x4434b4`: `0x42b7d0(0x193, 0xec)`.
        CityInfoDialog::ForestProtest => Some((
            403,
            (155.0, 100.0),
            "Citizens are protesting your\r\ndestruction of the forest.\n",
        )),
        // `0x4726f1`: `0x42b7d0(0x197, 0x11c)`.
        CityInfoDialog::Parade => Some((
            407,
            (155.0, 100.0),
            "The people of your city love you so dearly that they\r\nhave thrown  a spontaneous parade in your honor.\n",
        )),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CityInfoDialogAction {
    Close,
    DismissGameOver,
    OpenHelp,
    OpenMacBudgetHelp(u16),
    CenterMapOn {
        x: usize,
        y: usize,
    },
    ToggleAutoBudget,
    ToggleGraphSeries(usize),
    SetGraphScale(GraphScale),
    SetPopulationWindowMode(u8),
    SetIndustryWindowMode(u8),
    /// City Industry press in window pixels (Win95 dialog `0xa0`, Mac `initIndW`).
    IndustryWindowClick {
        x: i32,
        y: i32,
    },
    ToggleOrdinance(usize),
    AdjustBudgetTax {
        tax_index: usize,
        delta: i32,
    },
    AdjustBudgetFunding {
        service_index: usize,
        delta: i32,
    },
    AdjustWin95PropertyTaxes {
        delta: i32,
    },
    AdjustWin95EducationFunding {
        delta: i32,
    },
    AdjustWin95TransitFunding {
        delta: i32,
    },
    IssueBond,
    RepayBond,
    ToggleBondBook,
    ToggleLoanRating,
    OpenOrdinancesBook,
    OpenAdvice(usize),
    AdjustWin95BookFunding {
        slot: usize,
        delta: i32,
    },
    CloseAdvice,
    ToggleBudgetBook(super::budget_window::Win95BudgetBook),
    /// OK of an open budget list (Loan Rating returns to the bonds list).
    CloseBudgetBook,
    SelectRoadBridge(u8),
    SelectRailBridge,
    SelectPowerBridge,
    ConfirmTunnel,
    DeclineTunnel,
    AnswerMacNeighborLink(bool),
    AnswerMacBondOffer(bool),
    SelectHighwayWaterBridge(u8),
    /// Win95 Select Bridge INFO for a DIALOG 153 type.
    ShowBridgeInfo(u8),
    SelectStadiumTeam(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PowerPlantDialogState {
    pub(super) info_tool: Option<EditTool>,
    pub(super) pressed_tool: Option<EditTool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PowerPlantDialogAction {
    Cancel,
    Select(EditTool),
    Info(EditTool),
}

/// INFO texts in `TEXT` record order: nine plants, then four arcologies.
#[derive(Clone, Debug, Default)]
pub(super) struct PickerHelpTexts {
    pub(super) mac: Option<std::sync::Arc<Vec<String>>>,
    pub(super) pe: Option<std::sync::Arc<Vec<String>>>,
    /// Win95 Select Bridge INFO texts, indexed by DIALOG 153 type.
    pub(super) pe_bridges: Option<std::sync::Arc<Vec<String>>>,
    /// Mac bridge INFO texts: CODE 13 `0xae` shows `TEXT` `2000 + type`.
    pub(super) mac_bridges: Option<std::sync::Arc<Vec<String>>>,
}

/// Win95 `0x426d9d`: DIALOG 153 labels type `t`'s button with string
/// `247 + t` and prints `[0x4e6fb8 + 4t] * span` dollars on its card.
pub(super) const PE_BRIDGE_TYPE_NAMES: [&str; 7] = [
    "Raised Wires",
    "Rail Bridge",
    "Causeway",
    "Raising Bridge",
    "Suspension",
    "Hiway",
    "Reinforced",
];
pub(super) const PE_BRIDGE_TYPE_COSTS: [u32; 7] = [10, 75, 25, 50, 75, 200, 300];

impl PickerHelpTexts {
    pub(super) fn bridge_text(&self, mac: bool, bridge_type: u8) -> Option<&str> {
        if mac {
            &self.mac_bridges
        } else {
            &self.pe_bridges
        }
        .as_deref()?
        .get(usize::from(bridge_type))
        .map(String::as_str)
    }

    /// The original record for `tool`, else the built-in fallback.
    pub(super) fn text(&self, mac: bool, tool: EditTool) -> Option<&str> {
        let (record, fallback) = if let Some(index) = POWER_PLANT_CHOICES
            .iter()
            .position(|choice| choice.tool == tool)
        {
            (index, POWER_PLANT_CHOICES[index].info)
        } else {
            let index = ARCOLOGY_CHOICES
                .iter()
                .position(|choice| choice.tool == tool)?;
            (
                POWER_PLANT_CHOICES.len() + index,
                ARCOLOGY_CHOICES[index].info,
            )
        };
        let texts = if mac { &self.mac } else { &self.pe };
        Some(
            texts
                .as_deref()
                .and_then(|texts| texts.get(record))
                .map_or(fallback, String::as_str),
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PowerPlantChoice {
    pub(super) tool: EditTool,
    pub(super) building: u8,
    pub(super) megawatts: u16,
    pub(super) cost: u32,
    pub(super) label: &'static str,
    pub(super) info: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ArcologyDialogState {
    pub(super) info_tool: Option<EditTool>,
    pub(super) pressed_tool: Option<EditTool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ArcologyDialogAction {
    Cancel,
    Select(EditTool),
    Info(EditTool),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ArcologyChoice {
    pub(super) tool: EditTool,
    pub(super) building: u8,
    pub(super) capacity: u32,
    pub(super) cost: u32,
    pub(super) label: &'static str,
    pub(super) info: &'static str,
}

pub(super) fn graph_panel_xgrp_series(city: &City, scale: GraphScale) -> Vec<Vec<u32>> {
    let values = city.chunk_u32_values(XGRP_CHUNK_NAME, 0, XGRP_VALUES);
    XGRP_GRAPH_LEGEND_SERIES
        .into_iter()
        .map(|series_index| xgrp_samples_oldest_first(&values, series_index, scale))
        .collect()
}

pub(super) fn query_dialog_field_pair(part: &str) -> (String, String) {
    if let Some((label, value)) = part.split_once(": ") {
        return (label.trim().to_string(), value.trim().to_string());
    }
    let mut pieces = part.splitn(2, ' ');
    let label = pieces.next().unwrap_or("").to_string();
    let value = pieces.next().unwrap_or("").to_string();
    (label, value)
}

/// Left = QueryGeneral fields; right = transit / microsim QuerySpecific fields.
pub(super) fn query_dialog_row_groups(
    city: &City,
    x: usize,
    y: usize,
    prefer_underground: bool,
    passengers: TransitPassengerStats,
    entry_seed: u32,
    fidelity: crate::engine_fidelity::EngineFidelity,
) -> (Vec<(String, String)>, Vec<(String, String)>) {
    let _ = prefer_underground;
    let general = query_general_rows(city, x, y, entry_seed, fidelity);

    let mut specific = Vec::new();
    if let Some(record) = city
        .text_overlay_at(x, y)
        .filter(|text| (MIN_SIM_TEXT_ENTRIES..=MAX_SIM_TEXT_ENTRIES).contains(text))
        .and_then(|text| city.microsim_at(usize::from(text - MIN_SIM_TEXT_ENTRIES)))
        .filter(|record| record.tile_id != 0)
    {
        for line in microsim_query_lines(city, record, fidelity) {
            specific.push(match line.split_once(" : ") {
                Some((label, value)) => (label.to_string(), value.to_string()),
                None => (line, String::new()),
            });
        }
    } else if let Some(extra) = transit_query_extra(city, city.building_at(x, y), passengers) {
        for part in extra.split("  ").filter(|part| !part.is_empty()) {
            specific.push(query_dialog_field_pair(part));
        }
    }
    (general, specific)
}

/// QueryGeneral paint (Win95 `0x428180`, Mac export 156 `0x14394`): eight fixed text
/// lines; skipped lines stay blank. The coordinate debug line is only drawn while Alt
/// (Win95 `0x42b480`) or Command (Mac export 76) is held, so it is omitted here.
pub(super) fn query_general_rows(
    city: &City,
    x: usize,
    y: usize,
    entry_seed: u32,
    fidelity: crate::engine_fidelity::EngineFidelity,
) -> Vec<(String, String)> {
    let win95 = fidelity.uses_win95();
    let blank = || (String::new(), String::new());
    let building = city.building_at(x, y);
    let zone = city.zone_at(x, y).map_or(0, |zone| zone.raw_bits() & 0xf);
    let mut rows = Vec::with_capacity(8);

    if zone != 0 {
        let name = match zone {
            1 | 2 => "Residential",
            3 | 4 => "Commercial",
            5 | 6 => "Industrial",
            7 => "Military",
            8 => "Airport",
            _ => "Seaport",
        };
        let density = match zone {
            1 | 3 | 5 => "low-density",
            2 | 4 | 6 => "high-density",
            _ => "",
        };
        rows.push(("Zoned".to_string(), name.to_string()));
        rows.push((String::new(), density.to_string()));
    } else if matches!(building, 0x1d..=0x2b | 0x3f..=0x46 | 0x49..=0x5b | 0x5d..=0x6b) {
        let traffic = |tx: Option<usize>, ty: Option<usize>| match (tx, ty) {
            (Some(tx), Some(ty)) => i32::from(city.traffic_density_at(tx, ty).unwrap_or(0)),
            _ => 0,
        };
        let mut cars = traffic(x.checked_sub(1), Some(y))
            + traffic(Some(x), y.checked_sub(1))
            + traffic(Some(x + 1), Some(y))
            + traffic(Some(x), Some(y + 1));
        if matches!(building, 0x49..=0x50 | 0x61..=0x6b) {
            cars *= 2;
        }
        rows.push((
            "Traffic".to_string(),
            format!("{} cars/minute", cars / 4 / 2),
        ));
        rows.push(blank());
    } else {
        rows.push(blank());
        rows.push(blank());
    }

    let height = i32::from(city.altitude_at(x, y) & 0x1f);
    let water_level = if win95 {
        city.misc_water_table_level()
    } else {
        city.mac_selected_water_height()
    }
    .unwrap_or(0) as u8 as i32;
    let terrain = city.terrain_at(x, y);
    let (feet, deep, under_water) = if height >= water_level {
        let feet = (height - water_level) * 100;
        match terrain {
            0 => (feet + 50, false, false),
            1..=0x0f => (feet + 100, false, false),
            _ => (feet + 50, false, true),
        }
    } else {
        ((water_level - height) * 100 - 50, true, true)
    };
    // Mac draws "feet deep" straight after NumToString; Win95 joins with a space.
    let unit = match (deep, win95) {
        (true, true) => " feet deep",
        (true, false) => "feet deep",
        (false, _) => " feet",
    };
    rows.push(("Altitude".to_string(), format!("{feet}{unit}")));

    if under_water {
        rows.push(blank());
    } else {
        let land = u32::from(city.land_value_at(x, y).unwrap_or(0)) + 1;
        rows.push((
            "Land Value".to_string(),
            format!("{}{land},000 acre", if win95 { "" } else { "$" }),
        ));
    }
    let crime = city.crime_density_at(x, y).unwrap_or(0);
    rows.push(("Crime".to_string(), query_metric_band(crime).to_string()));
    let pollution = city.pollution_density_at(x, y).unwrap_or(0);
    rows.push((
        "Pollution".to_string(),
        query_metric_band(pollution).to_string(),
    ));

    if building < 0x0d || zone == 7 || under_water {
        rows.push(blank());
        rows.push(blank());
        return rows;
    }
    let powered = query_service_yes_no(tile_power_status_text_with_entry_seed(
        city, x, y, entry_seed,
    )) == "Yes";
    rows.push((
        "Powered".to_string(),
        if powered { "Yes" } else { "No" }.to_string(),
    ));
    let watered = match building {
        0xdc => {
            let mut output = 0;
            if powered {
                let humidity = if win95 {
                    u32::from(city.pe_b_weather_humid)
                } else {
                    city.mac_weather_humidity().unwrap_or(0)
                };
                output = water_level * 5 + (humidity as u8 >> 1) as i32;
                for ny in y.saturating_sub(1)..=(y + 1).min(CITY_HEIGHT - 1) {
                    for nx in x.saturating_sub(1)..=(x + 1).min(CITY_WIDTH - 1) {
                        if city
                            .tile_bits_at(nx, ny)
                            .is_some_and(|bits| bits.raw_bits() & 5 == 4)
                        {
                            output += 10;
                        }
                    }
                }
            }
            format!("{} Gallons per Month", output * 720)
        }
        0xeb => {
            let water = water_service_maps_with_entry_seed(city, entry_seed);
            let stored = pe_destroy_building_footprint(city, x, y)
                .into_iter()
                .filter(|&(tx, ty)| {
                    query_service_yes_no(water.status_text_at(city, tx, ty)) == "Yes"
                })
                .count();
            format!("{} Stored Gallons", stored * 10_000)
        }
        _ => {
            let status = tile_water_status_text_with_entry_seed(city, x, y, entry_seed);
            if query_service_yes_no(status) == "Yes" {
                "Yes"
            } else {
                "No"
            }
            .to_string()
        }
    };
    rows.push(("Watered".to_string(), watered));
    rows
}

pub(super) fn population_panel_transit_rows(
    passengers: TransitPassengerStats,
) -> [(&'static str, u32); 3] {
    [
        ("Bus Passengers", passengers.bus),
        ("Rail Passengers", passengers.rail),
        ("Subway Passengers", passengers.subway),
    ]
}

pub(super) const POWER_PLANT_DIALOG_W: f32 = 680.0;

pub(super) const POWER_PLANT_DIALOG_H: f32 = 833.0;

pub(super) const POWER_PLANT_CARD_W: f32 = 200.6;

pub(super) const POWER_PLANT_CARD_H: f32 = 183.6;

pub(super) const POWER_PLANT_INFO_W: f32 = 88.4;

pub(super) const POWER_PLANT_INFO_H: f32 = 47.6;

pub(super) const POWER_PLANT_UI_SCALE: f32 = 3.0;

pub(super) const ARCOLOGY_DIALOG_W: f32 = 900.0;

pub(super) const ARCOLOGY_DIALOG_H: f32 = 429.0;

pub(super) const ARCOLOGY_CARD_W: f32 = 216.0;

pub(super) const ARCOLOGY_CARD_H: f32 = 327.0;

pub(super) const ARCOLOGY_INFO_W: f32 = 78.0;

pub(super) const ARCOLOGY_INFO_H: f32 = 42.0;

pub(super) const ARCOLOGY_UI_SCALE: f32 = 2.2;

pub(super) const CITY_INFO_DIALOG_W: f32 = 720.0;

pub(super) const CITY_INFO_DIALOG_H: f32 = 500.0;

pub(super) const CITY_INFO_UI_SCALE: f32 = 3.0;

pub(super) const CITY_MAP_GRID: usize = 32;

pub(super) const POWER_PLANT_CHOICES: &[PowerPlantChoice] = &[
    PowerPlantChoice {
        tool: EditTool::PowerPlantCoal,
        building: 207,
        megawatts: 200,
        cost: 4_000,
        label: "Coal Power",
        info: "COAL POWER - coal plants generate large amounts of vile black smoke that will cover your buildings in soot. Your citizens may start complaining when they have to repaint their buildings every two years.",
    },
    PowerPlantChoice {
        tool: EditTool::PowerPlantHydro,
        building: 198,
        megawatts: 20,
        cost: 400,
        label: "Hydro Electric",
        info: "HYDRO ELECTRIC - hydro plants are clean and cheap, but they must be built where falling water can drive the generators.",
    },
    PowerPlantChoice {
        tool: EditTool::PowerPlantOil,
        building: 202,
        megawatts: 220,
        cost: 6_600,
        label: "Oil Power",
        info: "OIL POWER - oil plants produce strong output but create heavy pollution and become expensive to keep running.",
    },
    PowerPlantChoice {
        tool: EditTool::PowerPlantGas,
        building: 201,
        megawatts: 50,
        cost: 2_000,
        label: "Gas Power",
        info: "GAS POWER - gas plants are smaller and cleaner than coal or oil, with modest output for a growing city.",
    },
    PowerPlantChoice {
        tool: EditTool::PowerPlantNuclear,
        building: 203,
        megawatts: 500,
        cost: 15_000,
        label: "Nuclear",
        info: "NUCLEAR POWER - nuclear plants provide a lot of power without smoke, but accidents can be catastrophic.",
    },
    PowerPlantChoice {
        tool: EditTool::PowerPlantWind,
        building: 200,
        megawatts: 4,
        cost: 100,
        label: "Wind Power",
        info: "WIND POWER - wind plants are cheap and clean, but each generator produces only a small amount of power.",
    },
    PowerPlantChoice {
        tool: EditTool::PowerPlantSolar,
        building: 204,
        megawatts: 50,
        cost: 1_300,
        label: "Solar Power",
        info: "SOLAR POWER - solar plants are clean and inexpensive, but their output is limited by available sunlight.",
    },
    PowerPlantChoice {
        tool: EditTool::PowerPlantMicrowave,
        building: 205,
        megawatts: 1600,
        cost: 28_000,
        label: "Microwave",
        info: "MICROWAVE POWER - microwave receivers collect power beamed down from orbit. Output is excellent, but failures can be dramatic.",
    },
    PowerPlantChoice {
        tool: EditTool::PowerPlantFusion,
        building: 206,
        megawatts: 2500,
        cost: 40_000,
        label: "Fusion",
        info: "FUSION POWER - fusion plants are expensive but produce enormous clean power for advanced cities.",
    },
];

pub(super) const ARCOLOGY_CHOICES: &[ArcologyChoice] = &[
    ArcologyChoice {
        tool: EditTool::ArcologyPlymouth,
        building: 251,
        capacity: 55_000,
        cost: 100_000,
        label: "Plymouth Arco",
        info: "PLYMOUTH ARCOLOGY - a rugged, industry-oriented arcology designed to withstand major earthquakes. It can attract up to 55,000 residents.",
    },
    ArcologyChoice {
        tool: EditTool::ArcologyForest,
        building: 252,
        capacity: 30_000,
        cost: 120_000,
        label: "Forest Arco",
        info: "FOREST ARCOLOGY - an ecologically focused community built around recycling, clean industry, and a forested upper level. It can attract up to 30,000 residents.",
    },
    ArcologyChoice {
        tool: EditTool::ArcologyDarco,
        building: 253,
        capacity: 45_000,
        cost: 150_000,
        label: "Darco",
        info: "DARCO - a de-urbanized arcological construct with an unconventional internal design. It can attract up to 45,000 residents.",
    },
    ArcologyChoice {
        tool: EditTool::ArcologyLaunch,
        building: 254,
        capacity: 65_000,
        cost: 200_000,
        label: "Launch Arco",
        info: "LAUNCH ARCOLOGY - the largest arcology, built to become a self-contained space colony. It can attract up to 65,000 residents.",
    },
];

pub(super) fn power_plant_choice_for_tool(tool: EditTool) -> Option<&'static PowerPlantChoice> {
    POWER_PLANT_CHOICES
        .iter()
        .find(|choice| choice.tool == tool)
}

pub(super) fn arcology_choice_for_tool(tool: EditTool) -> Option<&'static ArcologyChoice> {
    ARCOLOGY_CHOICES.iter().find(|choice| choice.tool == tool)
}

/// Modal overlays (budget / graphs / sign / plant pickers). Shared by mouse and finger.
/// Returns true when the pointer event should not fall through to map/tools.
pub(super) fn city_map_cell_color(city: &City, map_x: usize, map_y: usize) -> [f32; 4] {
    const TILE_BLOCK: usize = CITY_WIDTH / CITY_MAP_GRID;
    let mut counts = [0u16; 7];
    for x in map_x * TILE_BLOCK..(map_x + 1) * TILE_BLOCK {
        for y in map_y * TILE_BLOCK..(map_y + 1) * TILE_BLOCK {
            let building = city.building_at(x, y);
            if is_surface_infrastructure_tile(building) {
                counts[5] += 1;
                continue;
            }
            match city.zone_at(x, y).map(|zone| zone.zone_id()).unwrap_or(0) {
                1..=3 => counts[2] += 1,
                4..=6 => counts[3] += 1,
                7..=9 => counts[4] += 1,
                _ if building != 0 => counts[6] += 1,
                _ if city
                    .tile_bits_at(x, y)
                    .is_some_and(|bits| bits.water_tile())
                    || city.terrain_at(x, y) >= 0x10 =>
                {
                    counts[1] += 1
                }
                _ => counts[0] += 1,
            }
        }
    }
    let category = counts
        .iter()
        .enumerate()
        .max_by_key(|(index, count)| (**count, *index))
        .map(|(index, _)| index)
        .unwrap_or(0);
    match category {
        1 => [0.12, 0.28, 0.82, 1.0],
        2 => [0.15, 0.68, 0.18, 1.0],
        3 => [0.16, 0.32, 0.86, 1.0],
        4 => [0.88, 0.72, 0.08, 1.0],
        5 => [0.22, 0.22, 0.22, 1.0],
        6 => [0.48, 0.48, 0.48, 1.0],
        _ => [0.60, 0.50, 0.28, 1.0],
    }
}

pub(super) fn population_panel_demographic_rows(
    city: &City,
    population: PopulationStats,
    outcomes: CityServiceOutcomes,
) -> Vec<(&'static str, u32)> {
    population_panel_demographic_rows_with_power(
        city,
        population,
        outcomes,
        &power_service_maps(city),
    )
}

pub(super) fn population_panel_demographic_rows_with_power(
    city: &City,
    population: PopulationStats,
    outcomes: CityServiceOutcomes,
    power_maps: &PowerServiceMaps,
) -> Vec<(&'static str, u32)> {
    population_panel_demographic_rows_with_power_and_fidelity(
        city,
        population,
        outcomes,
        power_maps,
        EngineFidelity::Win95,
    )
}

pub(super) fn population_panel_demographic_rows_with_power_and_fidelity(
    city: &City,
    population: PopulationStats,
    outcomes: CityServiceOutcomes,
    power_maps: &PowerServiceMaps,
    fidelity: EngineFidelity,
) -> Vec<(&'static str, u32)> {
    let counters =
        live_city_scenario_counters_for_city_with_power(city, population, outcomes, power_maps);
    // PE stores fame at MISC +0x38, which Mac CODE 4 leaves as opaque state.
    let city_fame =
        if fidelity.uses_win95() && city.kind != CityFileKind::MacCity && city.pe_dw_city_fame != 0
        {
            city.pe_dw_city_fame
        } else {
            live_city_fame_value_with_fidelity(city, population, outcomes, counters, fidelity)
        };
    vec![
        (
            "Work Force %",
            work_force_percent_for_city_with_fidelity(city, population, fidelity),
        ),
        (
            "Unemployment %",
            unemployment_percent_for_city_with_fidelity(city, population, fidelity),
        ),
        ("Life Expectancy", outcomes.life_expectancy),
        ("Education Quotient", outcomes.education_quotient),
        ("Service Score", outcomes.service_score),
        ("City Fame", city_fame),
        ("National Population", city.pe_dw_national_population),
        ("National Value", city.pe_dw_national_value),
        ("National Tax", u32::from(city.pe_w_national_tax)),
        ("National Trend", u32::from(city.pe_w_national_trend)),
        ("Heat", u32::from(city.pe_b_weather_heat)),
        ("Wind", u32::from(city.pe_b_weather_wind)),
        ("Humid", u32::from(city.pe_b_weather_humid)),
        ("Weather Trend", u32::from(city.pe_b_weather_trend)),
        ("City Value", outcomes.city_value),
        ("Land Value", outcomes.land_value),
    ]
}

/// Win95 Population window (dialog `0x80`) radio buttons 252..254; `[this+0x98]`.
pub(super) const WIN95_POPULATION_MODES: [&str; 3] = ["Population", "Health", "Education"];
/// Dialog `0x80` client size and frame control 289 rect, in dialog pixels.
pub(super) const WIN95_POPULATION_CLIENT: (f32, f32) = (296.0, 224.0);
pub(super) const WIN95_POPULATION_FRAME: (i32, i32, i32, i32) = (45, 24, 290, 163);

/// Win95 `0x46dca8..0x46ddcd` / Mac CODE 11 `0x3062..0x3148`: the 20 bar
/// words and the headline word, both signed when drawn. Win95 reads
/// `0x4caa74` and the EQ_LE globals; Mac reads `fffff01a`, the `fffff062` /
/// `fffff066` / `fffff06a` lanes and the low words of `f026` / `f02e` / `f02a`.
pub(super) fn population_window_bins(city: &City, mode: u8, mac: bool) -> ([i16; 20], i16) {
    let mac_misc = |offset| city.mac_state_misc_u32_at(offset).unwrap_or(0);
    let mac_lane = |index: usize, lane: usize| mac_misc(0x7c + (index * 3 + lane) * 4);
    let mut bins = [0_i16; 20];
    let total = if mac {
        mac_misc(0x102c)
    } else {
        city.pe_dw_city_population()
    };
    if total == 0 {
        return (bins, 0);
    }
    for (index, bin) in bins.iter_mut().enumerate() {
        let (pop, aux, life) = if mac {
            (mac_lane(index, 0), mac_lane(index, 1), mac_lane(index, 2))
        } else {
            (
                city.pe_age_cohort_at(index),
                city.pe_eq_aux_points_at(index),
                city.pe_eq_life_points_at(index),
            )
        };
        let value = match mode {
            0 => {
                let value = (pop.wrapping_mul(600) / total) as u16;
                if pop != 0 && value == 0 { 1 } else { value }
            }
            1 if pop != 0 => (life / pop) as u16,
            2 if pop != 0 => {
                let divisor = pop.wrapping_mul(25);
                if divisor == 0 {
                    0
                } else {
                    (aux.wrapping_mul(15) / divisor) as u16
                }
            }
            _ => 0,
        };
        *bin = value as i16;
    }
    let headline = match (mode, mac) {
        (0, false) => city.pe_eq_workforce_percent(),
        (1, false) => city.pe_eq_life_average(),
        (_, false) => city.pe_eq_education_average(),
        (0, true) => mac_misc(0x44),
        (1, true) => mac_misc(0x48),
        (_, true) => mac_misc(0x4c),
    };
    (bins, headline as u16 as i16)
}

/// Win95 City Industry dialog `0xa0` (164x146 DLU) radio buttons 291..293.
pub(super) const WIN95_INDUSTRY_MODES: [&str; 3] = ["Ratios", "Tax Rates", "Demand"];
/// Dialog `0xa0` client, bar frame 295 and bitmap column 294, in dialog pixels.
pub(super) const WIN95_INDUSTRY_CLIENT: (f32, f32) = (246.0, 237.0);
pub(super) const WIN95_INDUSTRY_FRAME: (i32, i32, i32, i32) = (136, 3, 238, 208);
pub(super) const WIN95_INDUSTRY_COLUMN_LEFT: i32 = 115;

/// Win95 `0x470cdb..0x470d54`: Ratios plot `dwArrIndustrialPopulations`, Tax
/// Rates `wArrIndustrialTaxRates`, Demand `wArrIndustrialDemands`; the scale
/// starts at `{70, 30, 100}[mode]` (`0x4e98a4`) and grows to the largest value.
pub(super) fn win95_industry_window_values(
    rows: &[IndustryStats; INDUSTRY_COUNT],
    mode: u8,
) -> ([i32; INDUSTRY_COUNT], i32) {
    let values = rows.map(|row| match mode {
        0 => row.population,
        1 => row.tax as i16 as i32,
        _ => row.demand as i16 as i32,
    });
    let minimum = [70, 30, 100][usize::from(mode.min(2))];
    (values, values.into_iter().fold(minimum, i32::max))
}

fn win95_industry_row_pitch((_, t, _, b): (i32, i32, i32, i32)) -> f32 {
    (b - t) as f32 * (1.0_f32 / 11.0)
}

/// Win95 `0x470ef4..0x470fda`: row `i` spans `t+i*pitch+2 .. t+(i+1)*pitch-2`
/// and `l .. l+v/max*w` (`_ftol`); empty spans are skipped. GDI fills
/// inverted rects, so negative demand extends left of the frame edge.
pub(super) fn win95_industry_window_bars(
    values: &[i32; INDUSTRY_COUNT],
    max: i32,
    frame: (i32, i32, i32, i32),
) -> Vec<(usize, (i32, i32, i32, i32))> {
    let (l, t, r, _) = frame;
    let pitch = win95_industry_row_pitch(frame);
    let width = (r - l) as f32;
    values
        .iter()
        .enumerate()
        .filter_map(|(index, &value)| {
            let bottom = ((index + 1) as f32 * pitch) as i32 + t - 2;
            let right = (value as f32 / max as f32 * width) as i32 + l;
            let top = (t as f32 + index as f32 * pitch + 2.0) as i32;
            (right != l).then_some((index, (l.min(right), top, l.max(right), bottom)))
        })
        .collect()
}

/// Win95 `0x470ffc..0x4710b0`: dotted line at the average industrial rate.
pub(super) fn win95_industry_window_tax_line_x(
    city_tax: i32,
    max: i32,
    (l, _, r, _): (i32, i32, i32, i32),
) -> i32 {
    (city_tax as f32 / max as f32 * (r - l) as f32) as i32 + l
}

/// Win95 OnLButtonDown `0x4715e0` (Tax Rates only): `PtInRect(frame)`, row
/// `(y-t)/pitch`, rate `max/w*(x-l)` clamped to `0..=20`.
pub(super) fn win95_industry_window_click_rate(
    max: i32,
    frame: (i32, i32, i32, i32),
    (x, y): (i32, i32),
) -> Option<(usize, i32)> {
    let (l, t, r, b) = frame;
    if x < l || x >= r || y < t || y >= b {
        return None;
    }
    let row = ((y - t) as f32 / win95_industry_row_pitch(frame)) as i32;
    let rate = (max as f32 / (r - l) as f32 * (x - l) as f32) as i32;
    usize::try_from(row)
        .ok()
        .filter(|&row| row < INDUSTRY_COUNT)
        .map(|row| (row, rate.clamp(0, 20)))
}

/// Win95 OnMouseMove `0x471800`: `(x-l)*max / _ftol(w)` with `idiv`
/// truncation, clamped to `0..=20`.
pub(super) fn win95_industry_window_drag_rate(
    max: i32,
    (l, _, r, _): (i32, i32, i32, i32),
    x: i32,
) -> i32 {
    ((x - l).wrapping_mul(max) / (r - l)).clamp(0, 20)
}

/// Mac City Industry window (CODE 15 `initIndW`, 160x194): graph rect
/// `ffffb236` = (86,18)-(156,170), buttons `ffffe2ea + 8*mode`, names at
/// (2, 29+14i) with leader lines to x=68. Rects are `(left, top, right, bottom)`.
pub(super) const MAC_INDUSTRY_CLIENT: (f32, f32) = (160.0, 194.0);
pub(super) const MAC_INDUSTRY_GRAPH: (i32, i32, i32, i32) = (86, 18, 156, 170);
pub(super) const MAC_INDUSTRY_BUTTONS: [(i32, i32, i32, i32); 3] =
    [(2, 176, 54, 192), (54, 176, 106, 192), (106, 176, 158, 192)];
pub(super) const MAC_INDUSTRY_LEADER_RIGHT: i32 = 68;
const MAC_INDUSTRY_ROW_PITCH: i32 = 14;

/// Mac CODE 11 `DrawInd` `0x346e..0x34d8`: `SetRect(left, top+14i+2,
/// left + 70*v/max, top+14i+10)` with 32-bit `mulu.l`/`divs.l`. QuickDraw
/// paints nothing for empty rects, so zero and negative values draw no bar.
pub(super) fn mac_industry_window_bars(
    values: &[i32; INDUSTRY_COUNT],
    max: i32,
) -> Vec<(usize, (i32, i32, i32, i32))> {
    let (l, t, r, _) = MAC_INDUSTRY_GRAPH;
    values
        .iter()
        .enumerate()
        .filter_map(|(index, &value)| {
            let right = value.wrapping_mul(r - l) / max + l;
            let top = t + MAC_INDUSTRY_ROW_PITCH * index as i32;
            (right > l).then_some((index, (l, top + 2, right, top + 10)))
        })
        .collect()
}

/// Mac `DrawInd` `0x34ee..0x352a`: x of the 50%-pattern line at the city rate.
pub(super) fn mac_industry_window_tax_line_x(city_tax: i32, max: i32) -> i32 {
    let (l, _, r, _) = MAC_INDUSTRY_GRAPH;
    city_tax.wrapping_mul(r - l) / max + l
}

/// Mac CODE 5 `indConte` `0x3224..0x325c`: `PtInRect(graph)`, row
/// `(v-top)/14`; the StillDown loop rate is `((h-left-1)*3)/7` clamped to
/// `0..=20` (fixed 30/70 scale, independent of the drawn maximum).
pub(super) fn mac_industry_window_click_row((x, y): (i32, i32)) -> Option<usize> {
    let (l, t, r, b) = MAC_INDUSTRY_GRAPH;
    if x < l || x >= r || y < t || y >= b {
        return None;
    }
    usize::try_from((y - t) / MAC_INDUSTRY_ROW_PITCH)
        .ok()
        .filter(|&row| row < INDUSTRY_COUNT)
}

pub(super) fn mac_industry_window_drag_rate(x: i32) -> i32 {
    let left = MAC_INDUSTRY_GRAPH.0;
    (((x - left - 1) as i16).wrapping_mul(3) / 7).clamp(0, 20) as i32
}

/// Mac Population window `0x82` (210x154): CODE 15 `0xedc` frame, CODE 11
/// `0x2fc4` paint. Rects are `(left, top, right, bottom)`.
pub(super) const MAC_POPULATION_CLIENT: (f32, f32) = (210.0, 154.0);
pub(super) const MAC_POPULATION_FRAME: (i32, i32, i32, i32) = (38, 18, 204, 112);
pub(super) const MAC_POPULATION_BUTTONS: [(i32, i32, i32, i32); 3] = [
    (45, 136, 98, 152),
    (98, 136, 151, 152),
    (151, 136, 204, 152),
];

/// Mac CODE 11 `0x314e..0x31c2`: slot `i` is erased at `(41+8i, 20, 46+8i,
/// 112)`; nonzero bins fill from `112-v` (top stays 20 when `v >= 92`).
pub(super) fn mac_population_window_bars(bins: &[i16; 20]) -> Vec<(i32, i32, i32, i32)> {
    bins.iter()
        .enumerate()
        .filter(|&(_, &value)| value != 0)
        .map(|(index, &value)| {
            let left = 41 + 8 * index as i32;
            let top = if i32::from(value) < 0x5c {
                112 - i32::from(value)
            } else {
                20
            };
            (left, top, left + 5, 112)
        })
        .filter(|&(_, top, _, bottom)| top < bottom)
        .collect()
}

/// Mac CODE 11 `0x326a..0x3378`: right-aligned at x 34, baseline
/// `110 - 30k` for `k*5 "%"` (4 rows) or `110 - 15k` for `"yrs"` / `"eq"`.
pub(super) fn mac_population_window_y_labels(mode: u8) -> Vec<(i32, String)> {
    match mode {
        0 => (0..4)
            .map(|k| (110 - 30 * k, format!("{}%", 5 * k)))
            .collect(),
        1 => (0..7)
            .map(|k| (110 - 15 * k, format!("{}yrs", 15 * k)))
            .collect(),
        _ => (0..7)
            .map(|k| (110 - 15 * k, format!("{}eq", 25 * k)))
            .collect(),
    }
}

/// Mac CODE 11 `0x31c4..0x3202`: `{"% = ", "LE = ", "EQ = "}[mode]` then the
/// number, at (159, 13); "Work Force" is static frame text.
pub(super) fn mac_population_window_headline(mode: u8, value: i16) -> String {
    let label = ["% = ", "LE = ", "EQ = "][usize::from(mode.min(2))];
    format!("{label}{value}")
}

/// Win95 `0x46e1f2`: `sprintf("Work Force %s %d", {"% = ", "LE = ", "EQ = "}[mode], word)`.
pub(super) fn win95_population_window_headline(mode: u8, value: i16) -> String {
    let label = ["% = ", "LE = ", "EQ = "][usize::from(mode.min(2))];
    format!("Work Force {label} {value}")
}

/// Win95 `0x46ddd1..0x46dfe7` bar rectangles `(left, top, right, bottom)` for
/// frame `(l, t, r, b)`: width `2w`, pitch `4w` with `w = (r-l-2)/80`, height
/// `v*(b-t)/92`, top clamped to `>= 4`; zero bins take no slot.
pub(super) fn win95_population_window_bars(
    bins: &[i16; 20],
    mode: u8,
    (l, t, r, b): (i32, i32, i32, i32),
) -> Vec<(i32, i32, i32, i32)> {
    let w = (r - l - 2) as f32 * 0.0125;
    let y_scale = ((b - t) as f64 * (1.0 / 92.0)) as f32;
    let mut left = l as f32 + w + 1.0;
    let mut right = left + w * 2.0;
    let step = w * 4.0;
    let mut bars = Vec::new();
    for &value in bins {
        if value == 0 {
            continue;
        }
        let mut height = f32::from(value) * y_scale;
        if height <= 0.0 {
            height = if mode == 0 { 1.0 } else { 0.0 };
        }
        let top = (b as f32 - height).max(4.0);
        bars.push((left as i32, top as i32, right as i32, b));
        left += step;
        right += step;
    }
    bars
}

/// Work-force bracket over ages 20..55 as two polylines. Win95 `0x46e0d5..0x46e1ed`
/// uses `w = (r-l-2)*0.05` from `l+1`; Mac CODE 15 `0x1088..0x10c6` is fixed.
pub(super) fn population_window_bracket(
    mac: bool,
    (l, t, r, b): (i32, i32, i32, i32),
) -> [Vec<(i32, i32)>; 2] {
    if mac {
        return [
            vec![(71, 108), (71, 19), (127, 19), (127, 108)],
            vec![(99, 19), (99, 9), (102, 9)],
        ];
    }
    let w = (r - l - 2) as f32 * 0.05;
    let base = (l + 1) as f32;
    let (left, right) = ((base + w * 4.0) as i32, (base + w * 11.0) as i32);
    let mid = ((w * 4.0 + w * 11.0) * 0.5 + base) as i32;
    [
        vec![(left, b + 5), (left, t + 4), (right, t + 4), (right, b + 5)],
        vec![(mid, t + 4), (mid, t / 2), (mid + 10, t / 2)],
    ]
}

/// Win95 `0x46e3b4` / `0x46e4bd` / `0x46e5af`: seven Y ticks from `b-1` up in
/// `(b-t-2)/6` steps; Population labels only even ticks.
pub(super) fn win95_population_window_y_labels(mode: u8) -> Vec<(usize, String)> {
    (0..7)
        .filter_map(|tick| match mode {
            0 => (tick % 2 == 0).then(|| (tick, format!("{}%", tick * 5 / 2))),
            1 => Some((tick, format!("{}yrs", tick * 15))),
            _ => Some((tick, format!("{}eq", tick * 25))),
        })
        .collect()
}

pub(super) fn push_info_text(
    solids: &mut Vec<UiSolid>,
    label: &str,
    value: &str,
    x: f32,
    y: f32,
    depth: f32,
) {
    ui::push_pixel_text(solids, label, x, y, 2.5, [0.0, 0.0, 0.0, 1.0], depth);
    ui::push_pixel_text(
        solids,
        value,
        x,
        y + 18.0,
        2.5,
        [0.12, 0.12, 0.12, 1.0],
        depth,
    );
}

pub(super) fn push_compact_info_text(
    solids: &mut Vec<UiSolid>,
    label: &str,
    value: &str,
    x: f32,
    y: f32,
    depth: f32,
) {
    push_compact_info_text_colored(solids, label, value, [0.12, 0.12, 0.12, 1.0], x, y, depth);
}

pub(super) fn push_compact_info_text_colored(
    solids: &mut Vec<UiSolid>,
    label: &str,
    value: &str,
    value_color: [f32; 4],
    x: f32,
    y: f32,
    depth: f32,
) {
    ui::push_pixel_text(solids, label, x, y, 2.0, [0.0, 0.0, 0.0, 1.0], depth);
    ui::push_pixel_text(solids, value, x, y + 14.0, 2.0, value_color, depth);
}

/// QueryGeneral draws a Powered/Watered "No" in red: Win95 COLORREF
/// `[0x4e705c]` = `0x0000ff`; Mac `RGBForeColor(A5-0x531a)` = `(0xc000, 0, 0)`.
pub(super) fn query_general_value_color(
    label: &str,
    value: &str,
    fidelity: crate::engine_fidelity::EngineFidelity,
) -> Option<[f32; 4]> {
    if !matches!(label, "Powered" | "Watered") || value != "No" {
        return None;
    }
    Some(if fidelity.uses_win95() {
        [1.0, 0.0, 0.0, 1.0]
    } else {
        [0.75, 0.0, 0.0, 1.0]
    })
}

pub(super) fn push_demand_row(
    solids: &mut Vec<UiSolid>,
    label: &str,
    value: i32,
    bar: FloatRect,
    color: [f32; 4],
    depth: f32,
) {
    ui::push_pixel_text(
        solids,
        label,
        bar.x,
        bar.y - 18.0,
        2.0,
        [0.0, 0.0, 0.0, 1.0],
        depth,
    );
    push_ui_rect(solids, bar, [0.44, 0.44, 0.44, 1.0], depth);
    let center = bar.x + bar.w * 0.5;
    push_ui_rect(
        solids,
        FloatRect {
            x: center,
            y: bar.y,
            w: 1.0,
            h: bar.h,
        },
        [0.0, 0.0, 0.0, 1.0],
        depth + 0.1,
    );
    let normalized = (value.clamp(-2000, 2000) as f32 / 2000.0) * bar.w * 0.5;
    push_ui_rect(
        solids,
        FloatRect {
            x: if normalized < 0.0 {
                center + normalized
            } else {
                center
            },
            y: bar.y + 2.0,
            w: normalized.abs(),
            h: bar.h - 4.0,
        },
        color,
        depth + 0.2,
    );
}

pub(super) fn push_graph_series(
    solids: &mut Vec<UiSolid>,
    values: &[u32],
    chart: FloatRect,
    max_value: u32,
    color: [f32; 4],
    depth: f32,
) {
    if values.len() < 2 {
        return;
    }
    let step = (chart.w - 8.0) / (values.len() - 1) as f32;
    let point_y =
        |value: u32| chart.y + chart.h - 4.0 - (value as f32 / max_value as f32) * (chart.h - 8.0);
    for index in 0..values.len() - 1 {
        let x0 = chart.x + 4.0 + index as f32 * step;
        let x1 = chart.x + 4.0 + (index + 1) as f32 * step;
        let y0 = point_y(values[index]);
        let y1 = point_y(values[index + 1]);
        push_ui_rect(
            solids,
            FloatRect {
                x: x0,
                y: y0.min(y1),
                w: 2.0,
                h: (y1 - y0).abs().max(2.0),
            },
            color,
            depth,
        );
        push_ui_rect(
            solids,
            FloatRect {
                x: x0,
                y: y1,
                w: (x1 - x0 + 2.0).max(2.0),
                h: 2.0,
            },
            color,
            depth,
        );
    }
}

pub(super) fn push_dialog_button(
    solids: &mut Vec<UiSolid>,
    rect: FloatRect,
    label: &str,
    pressed: bool,
    depth: f32,
) {
    push_dialog_button_disabled(solids, rect, label, pressed, false, depth);
}

pub(super) fn push_dialog_button_disabled(
    solids: &mut Vec<UiSolid>,
    rect: FloatRect,
    label: &str,
    pressed: bool,
    disabled: bool,
    depth: f32,
) {
    push_ui_rect(
        solids,
        rect,
        if disabled {
            [0.58, 0.58, 0.58, 1.0]
        } else if pressed {
            [0.52, 0.52, 0.52, 1.0]
        } else {
            [0.66, 0.66, 0.66, 1.0]
        },
        depth,
    );
    push_ui_bevel(solids, rect, 3.0, pressed, depth + 0.1);
    ui::push_pixel_text(
        solids,
        label,
        rect.x + (rect.w - ui::pixel_text_width(label, POWER_PLANT_UI_SCALE)) * 0.5,
        rect.y + (rect.h - 5.0 * POWER_PLANT_UI_SCALE) * 0.5,
        POWER_PLANT_UI_SCALE,
        if disabled {
            [0.24, 0.24, 0.24, 1.0]
        } else {
            [0.0, 0.0, 0.0, 1.0]
        },
        depth + 0.2,
    );
}

/// Wraps each `\n`-separated paragraph of an original `TEXT` record.
pub(super) fn wrap_dialog_paragraphs(text: &str, max_chars: usize) -> Vec<String> {
    text.split('\n')
        .flat_map(|paragraph| wrap_dialog_text(paragraph, max_chars))
        .collect()
}

pub(super) fn wrap_dialog_text(text: &str, max_chars: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        let next_len = if current.is_empty() {
            word.len()
        } else {
            current.len() + 1 + word.len()
        };
        if next_len > max_chars && !current.is_empty() {
            lines.push(current);
            current = word.to_owned();
        } else {
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(word);
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}
