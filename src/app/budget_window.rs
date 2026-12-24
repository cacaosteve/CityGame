//! Budget presentation only: signed cash values and one shared geometry for drawing/hit tests.
use super::*;
use crate::newspaper_font as typeface;

const WIDTH: f32 = 1000.0;
/// Win95 DIALOG 102 is 240x251 dialog units; one unit is `WIDTH / 240` logical
/// pixels, below a caption bar of `TITLE`.
const DU: f32 = WIDTH / 240.0;
const TITLE: f32 = 34.0;
const HEIGHT: f32 = TITLE + 251.0 * DU;
const FACE: [f32; 4] = [0.753, 0.753, 0.753, 1.0];
const SHADOW: [f32; 4] = [0.50, 0.50, 0.50, 1.0];
const WHITE_FACE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
const INK: [f32; 4] = [0.011, 0.018, 0.024, 1.0];
const MUTED: [f32; 4] = [0.15, 0.18, 0.20, 1.0];
const NAVY: [f32; 4] = [0.016, 0.042, 0.065, 1.0];
const WHITE: [f32; 4] = [0.98, 0.98, 0.96, 1.0];
const LINE: [f32; 4] = [0.65, 0.69, 0.69, 1.0];
const INCOME: [f32; 4] = [0.015, 0.20, 0.11, 1.0];
const EXPENSE: [f32; 4] = [0.38, 0.035, 0.025, 1.0];

const BOND_BOOK_MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

const LABELS: [&str; BUDGET_TOTAL_COUNT] = [
    "Residential taxes",
    "Commercial taxes",
    "Industrial taxes",
    "City ordinances",
    "Bond interest",
    "Police department",
    "Fire department",
    "Health & welfare",
    "Schools",
    "Colleges",
    "Road maintenance",
    "Highways",
    "Bridges",
    "Rail network",
    "Subway",
    "Tunnels",
];

/// Win95 budget `BOOK` history lists implemented so far.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Win95BudgetBook {
    Bonds,
    Police,
    Fire,
    Health,
    Education,
    Transit,
    Taxes,
    Loan,
    /// Advice dialog (DIALOG 127) for budget row `advisor`; `message` indexes
    /// `PE_ADVICE_STRINGS` and is fixed when the button is pressed.
    Advice {
        advisor: u8,
        message: u8,
    },
}

#[derive(Clone, Debug)]
pub(super) struct Entry {
    label: &'static str,
    setting: Option<u32>,
    year_to_date: Option<i64>,
    mac_ytd_pre_month_division: Option<i64>,
    mac_estimate_pre_month_division: Option<i64>,
    /// The panel was opened by the January review (A5-`0x1b52` set).
    mac_annual_review: bool,
    annual: i64,
}

pub(super) struct Content<'a> {
    pub city: &'a str,
    pub date: &'a str,
    pub funds: i64,
    pub bonds: u32,
    pub rating: &'a str,
    pub auto_budget: bool,
    pub can_issue: bool,
    pub can_repay: bool,
    pub entries: &'a [Entry; BUDGET_TOTAL_COUNT],
    pub font_atlas: Option<usize>,
    pub dark_appearance: bool,
    pub mac_layout: bool,
    /// Win95 bonds history list (`0x41b030`) when the BOOK toggle is on.
    pub bond_book: Option<[Win95BondBookRow; 12]>,
    pub service_book: Option<(Win95BudgetBook, [Win95ServiceBookRow; 12])>,
    /// Education / Transit lists, pre-formatted per row (month, then columns).
    pub table_book: Option<(Win95BudgetBook, Vec<Vec<String>>)>,
    /// Loan Rating dialog (`0x41e540`) opened by the bonds list's Show Bonds button.
    pub loan_book: Option<Win95LoanRating>,
    /// In-list funding editors (label, funding %) of the Education / Transit lists.
    pub book_funding: Vec<(&'static str, i32)>,
    /// Advice dialog text over the rows.
    pub advice: Option<&'a str>,
    /// Highlighted month (`usize::MAX` for none).
    pub bond_book_month: usize,
}

#[derive(Clone, Copy)]
struct Win95Row {
    label: &'static str,
    setting: Option<u32>,
    year_to_date: Option<i64>,
    annual: i64,
}

fn win95_rows(entries: &[Entry; BUDGET_TOTAL_COUNT]) -> [Win95Row; 8] {
    let combine = |label: &'static str, range: std::ops::Range<usize>, rounding: i64| {
        let selected = &entries[range.clone()];
        let settings: Vec<u32> = selected.iter().filter_map(|entry| entry.setting).collect();
        let setting = (!settings.is_empty()).then(|| {
            ((settings.iter().map(|&value| i64::from(value)).sum::<i64>() + rounding)
                / settings.len() as i64) as u32
        });
        Win95Row {
            label,
            setting,
            year_to_date: selected
                .iter()
                .all(|entry| entry.year_to_date.is_some())
                .then(|| {
                    selected
                        .iter()
                        .map(|entry| entry.year_to_date.unwrap())
                        .sum()
                }),
            annual: selected.iter().map(|entry| entry.annual).sum(),
        }
    };
    [
        combine("Property Taxes", 0..3, 1),
        // The Win95 dialog template's static text is misspelled.
        combine("City Ordances", 3..4, 0),
        combine("Bond Payments", 4..5, 0),
        combine("Police Department", 5..6, 0),
        combine("Fire Department", 6..7, 0),
        combine("Health & Welfare", 7..8, 0),
        combine("Education", 8..10, 0),
        combine("Transit Authority", 10..BUDGET_TOTAL_COUNT, 3),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MacCashflowSummary {
    year_to_date: i64,
    estimated: i64,
    end_of_year_funds: i64,
}

pub(super) fn entries_for_city(
    city: &City,
    fidelity: EngineFidelity,
) -> [Entry; BUDGET_TOTAL_COUNT] {
    entries_for_city_for_month(city, fidelity, 1, false)
}

/// Year-end flag tested by the budget panels (Mac A5-`0x1b52`, Win95 `0x4cad2c`):
/// set by the December publication and cleared by the January settlement.
pub(super) fn budget_year_end_flag_set(city: &City, fidelity: EngineFidelity) -> bool {
    if fidelity.uses_win95() && city.kind != CityFileKind::MacCity {
        city.misc_u32_at(MISC_YEAR_END_OFFSET).unwrap_or(0) != 0
    } else {
        city.mac_state_misc_u32_at(MISC_YEAR_END_OFFSET)
            .unwrap_or(0) as u8
            != 0
    }
}

pub(super) fn entries_for_city_for_month(
    city: &City,
    fidelity: EngineFidelity,
    month: u8,
    annual_budget_review: bool,
) -> [Entry; BUDGET_TOTAL_COUNT] {
    let tax_bases = budget_tax_bases_for_city_with_fidelity(
        city,
        live_population_stats_for_city(city),
        fidelity,
    );
    let services = budget_service_rows_for_city(city);
    let month_index = i32::from(month.saturating_sub(1).min(11));
    std::array::from_fn(|index| {
        let offset = budget_row_misc_offset_for_city(city, index, 0);
        let values = offset
            .map(|offset| city.budget_misc_u32_values(offset, BUDGET_SERVICE_MISC_STRIDE))
            .unwrap_or_default();
        let field = |n: usize| values.get(n).copied().unwrap_or(0);
        let setting = if !fidelity.uses_win95() && index < BUDGET_TAX_COUNT {
            Some(mac_budget_tax_rate_raw_for_city(city, index).min(MAX_TAX_RATE))
        } else if !fidelity.uses_win95() && index >= BUDGET_SERVICE_ROW_START {
            Some(
                mac_budget_service_funding_raw_for_city(city, index - BUDGET_SERVICE_ROW_START)
                    .min(100),
            )
        } else if index < BUDGET_TAX_COUNT {
            Some(tax_rate_for_city(city, index))
        } else if index >= BUDGET_SERVICE_ROW_START {
            Some(services[index - BUDGET_SERVICE_ROW_START].funding)
        } else {
            None
        };
        let (annual, year_to_date) = if !fidelity.uses_win95() {
            // Mac stores signed raw numerators and settles each row with its own
            // CODE 4 divisor. Keep its accumulator interpretation separate from
            // the PE's FUN_004734A0 row walk, even where divisor values agree.
            let divisor = i64::from(PE_BUDGET_ROW_DIVISORS[index]);
            let annual_raw = (field(0) as i32).wrapping_mul(field(1) as i32);
            (
                i64::from(annual_raw) / divisor,
                Some(i64::from(field(2) as i32) / (divisor * 12)),
            )
        } else if index < BUDGET_TAX_COUNT {
            let current = if budget_row_is_unset(city, index) {
                tax_bases[index]
            } else {
                field(0)
            };
            let divisor = i64::from(PE_BUDGET_ROW_DIVISORS[index]) * 12;
            (
                i64::from(budget_row_annual_amount(index, current, setting.unwrap())),
                Some(i64::from(field(2) as i32) / divisor),
            )
        } else if index == BUDGET_ORDINANCE_ROW {
            let divisor = i64::from(PE_BUDGET_ROW_DIVISORS[index]) * 12;
            (
                ordinance_year_end_delta_for_city(city, live_population_stats_for_city(city)),
                Some(i64::from(field(2) as i32) / divisor),
            )
        } else if index == BUDGET_BOND_ROW {
            let divisor = i64::from(PE_BUDGET_ROW_DIVISORS[index]) * 12;
            let settled = i64::from(field(2) as i32) / divisor;
            (-annual_bond_interest_for_city(city), Some(-settled))
        } else {
            let row = services[index - BUDGET_SERVICE_ROW_START];
            let divisor = i64::from(PE_BUDGET_ROW_DIVISORS[index]) * 12;
            let settled = i64::from(field(2) as i32) / divisor;
            (
                -i64::from(budget_row_annual_amount(index, row.current, row.funding)),
                Some(-settled),
            )
        };
        Entry {
            label: LABELS[index],
            setting,
            year_to_date,
            mac_ytd_pre_month_division: (!fidelity.uses_win95())
                .then(|| i64::from(field(2) as i32) / i64::from(PE_BUDGET_ROW_DIVISORS[index])),
            mac_estimate_pre_month_division: (!fidelity.uses_win95()).then(|| {
                let divisor = i64::from(PE_BUDGET_ROW_DIVISORS[index]);
                let current_raw = (field(0) as i32).wrapping_mul(field(1) as i32);
                let projected_raw = if annual_budget_review {
                    current_raw.wrapping_mul(12)
                } else {
                    (field(2) as i32).wrapping_add(current_raw.wrapping_mul(11 - month_index))
                };
                i64::from(projected_raw) / divisor
            }),
            mac_annual_review: annual_budget_review,
            annual,
        }
    })
}

pub(super) fn page_rect(window: (u32, u32)) -> FloatRect {
    let scale = ((window.0 as f32 - 32.0).max(1.0) / WIDTH)
        .min((window.1 as f32 - 32.0).max(1.0) / HEIGHT)
        .min(1.6);
    FloatRect {
        x: (window.0 as f32 - WIDTH * scale) * 0.5,
        y: (window.1 as f32 - HEIGHT * scale) * 0.5,
        w: WIDTH * scale,
        h: HEIGHT * scale,
    }
}

pub(super) fn page_rect_for_engine(window: (u32, u32), fidelity: EngineFidelity) -> FloatRect {
    if fidelity.uses_win95() {
        return page_rect(window);
    }
    let scale = (window.0 as f32 / 640.0)
        .min(window.1 as f32 / 480.0)
        .max(0.25);
    let (w, h) = (328.0 * scale, 257.0 * scale);
    FloatRect {
        x: (window.0 as f32 - w) * 0.5,
        y: (window.1 as f32 - h) * 0.5,
        w,
        h,
    }
}

fn mac_area(page: FloatRect, x: f32, y: f32, w: f32, h: f32) -> FloatRect {
    let scale = page.w / 328.0;
    FloatRect {
        x: page.x + x * scale,
        y: page.y + y * scale,
        w: w * scale,
        h: h * scale,
    }
}

pub(super) fn mac_close_rect(page: FloatRect) -> FloatRect {
    mac_area(page, 284.0, 4.0, 36.0, 16.0)
}

pub(super) fn mac_help_rect(page: FloatRect) -> FloatRect {
    mac_area(page, 284.0, 22.0, 36.0, 16.0)
}

pub(super) fn mac_row_help_rect(page: FloatRect, row: usize) -> Option<FloatRect> {
    let y = [53.0, 72.0, 90.0, 117.0, 135.0, 153.0, 172.0, 191.0]
        .get(row)
        .copied()?;
    Some(mac_area(page, 300.0, y - 5.0, 18.0, 10.0))
}

pub(super) fn mac_budget_help_topic(selector: u16) -> Option<(&'static str, &'static str)> {
    Some(match selector {
        0x51d => (
            "Property Taxes",
            "These are your property taxes.  The tax rate shown to the right is an average of the rates levied against your three zoning types (Residential, Commercial, Industrial).  If you wish to alter taxes on a specific zone, then click on the book to the right. The arrows to the right of the percent box will increase or decrease your tax rate by one percentage point.  The minimum tax is 0% and the maximum is 20%.  A tax rate of 7% is average.  Low taxes attract citizens and businesses.  High taxes will drive them out, but earn you more.",
        ),
        0x51e => (
            "Programs and Ordinances",
            "This is a summary of the costs and revenues of city programs and ordinances.  To examine which programs are in effect (or to implement an ordinance) click on the book symbol to the right, which brings up the Ordinances Window. If you see money in this column, but have never implemented an ordinance, you might want to check the Ordinances Window. If you have been doing very well, the city counselors sometimes take it into their heads to begin beneficial programs using public funds.",
        ),
        0x51f => (
            "Bond Payments",
            "Bonds are moneys loaned to you by the public which you must repay at a given interest rate.  The rate on these bonds is based on the prime rate plus a percentage based on your city value.  The best rate is prime+1%.  Given that the prime rate changes from year to year, it is possible to have an outstanding bond with a rate that is lower than the current prime.",
        ),
        0x520 => (
            "Police Department",
            "This is your police department funding.  Police departments reduce crime and stop riots.  With less than 100% funding, the police will be less efficient, but the annual cost will decrease accordingly.  A single police station costs $100 for one full year of operation.",
        ),
        0x521 => (
            "Fire Department",
            "This is your fire department funding.  Fire departments prevent fires and clean up toxic spills.  With less than 100% funding, your firefighters will be less efficient, but the annual cost will decrease accordingly.  A single fire station costs $100 for one full year of operation.",
        ),
        0x522 => (
            "Health and Welfare",
            "This is your hospital funding. Hospitals receive matching funds from the state and federal government, but your money helps it to operate.  Try to maintain 100% funding over several decades, and your average Life Expectancy (LE) will improve.  Hospitals cost $50 for one full year of operation.",
        ),
        0x523 => (
            "Education",
            "This is your educational funding.  Without public schools, education is based on a verbal lore handed from parent to child.  Schools add to this Educational Quotient (EQ) and Colleges double EQ for 15-25 year olds.  Maintain 100% funding for several decades in order to improve the city EQ.  Schools cost $25 per year, Colleges cost $100 per year.",
        ),
        0x524 => (
            "Transit Authority",
            "Your city transit costs are broken down into six categories: Road, Highway, Bridge, Rail, Subway, Tunnel.  When your maintenance is less than 100%, these vital city services start to decay.  Roads, rails, and highways turn to rubble.  Sections of subway collapse.  Bridges and tunnels become unstable. You might reduce some of these expenses for a year or two during a financial crisis, but extended cutbacks will strangle your city.",
        ),
        _ => return None,
    })
}

pub(super) fn mac_tax_adjust_rect(page: FloatRect, increase: bool) -> FloatRect {
    mac_area(page, 166.0, if increase { 43.0 } else { 51.0 }, 15.0, 8.0)
}

fn mac_service_row_y(service_index: usize) -> Option<f32> {
    match service_index {
        0 => Some(117.0),
        1 => Some(135.0),
        2 => Some(153.0),
        3..=4 => Some(172.0),
        5..=10 => Some(191.0),
        _ => None,
    }
}

pub(super) fn mac_service_adjust_rect(
    page: FloatRect,
    service_index: usize,
    increase: bool,
) -> Option<FloatRect> {
    let y = mac_service_row_y(service_index)?;
    Some(mac_area(
        page,
        166.0,
        y + if increase { -12.0 } else { -4.0 },
        15.0,
        8.0,
    ))
}

fn area(page: FloatRect, x: f32, y: f32, w: f32, h: f32) -> FloatRect {
    let s = page.w / WIDTH;
    FloatRect {
        x: page.x + x * s,
        y: page.y + y * s,
        w: w * s,
        h: h * s,
    }
}

/// A DIALOG 102 control rectangle given in dialog units.
fn du_area(page: FloatRect, x: f32, y: f32, w: f32, h: f32) -> FloatRect {
    area(page, x * DU, TITLE + y * DU, w * DU, h * DU)
}
/// Logical y of Win95 budget row `index` (control rows sit at `40 + 20 * index` DU).
fn win95_row_y(index: usize) -> f32 {
    TITLE + (40.0 + 20.0 * index as f32) * DU
}
/// Win95 per-row `BOOK` button (9x9 DU owner-draw control at x=193).
pub(super) fn win95_row_book_rect(page: FloatRect, index: usize) -> FloatRect {
    du_area(page, 193.0, 40.0 + 20.0 * index as f32, 9.0, 9.0)
}
/// Win95 per-row `ADVICE` button (9x9 DU owner-draw control at x=214).
pub(super) fn win95_row_advice_rect(page: FloatRect, index: usize) -> FloatRect {
    du_area(page, 214.0, 40.0 + 20.0 * index as f32, 9.0, 9.0)
}
/// Funding editor strip under the Education (templates 125: two editors) and
/// Transit (126: six editors) lists; `slot` 0..6, minus then plus spin button.
pub(super) fn win95_book_editor_rect(page: FloatRect, slot: usize, increase: bool) -> FloatRect {
    area(
        page,
        28.0 + 157.0 * slot as f32 + if increase { 124.0 } else { 54.0 },
        626.0,
        22.0,
        22.0,
    )
}
/// Advice dialog (127) panel and its OK button.
pub(super) fn advice_panel_rect(page: FloatRect) -> FloatRect {
    area(page, 300.0, 290.0, 400.0, 210.0)
}
pub(super) fn advice_ok_rect(page: FloatRect) -> FloatRect {
    area(page, 584.0, 448.0, 96.0, 36.0)
}
/// Win95 row spin (scroll-bar control 10x15 DU at x=90): the upper arrow is
/// `SB_LINEUP` (increase), the lower arrow `SB_LINEDOWN` (decrease).
pub(super) fn win95_group_adjust_rect(
    page: FloatRect,
    group_index: usize,
    increase: bool,
) -> Option<FloatRect> {
    if !matches!(group_index, 0 | 3 | 4 | 5 | 6 | 7) {
        return None;
    }
    let y = 40.0 + 20.0 * group_index as f32;
    Some(du_area(
        page,
        90.0,
        if increase { y } else { y + 7.5 },
        10.0,
        7.5,
    ))
}
/// The lists' buttons share the free right column below the rows
/// (template 121 puts Show Bonds, Issue Bond, Repay Bond and OK in one row).
fn book_button_rect(page: FloatRect, slot: usize) -> FloatRect {
    area(page, 796.0, 868.0 + 42.0 * slot as f32, 196.0, 36.0)
}
/// Win95 `Show Bonds` (`208`) button of the bonds list.
pub(super) fn show_bonds_rect(page: FloatRect) -> FloatRect {
    book_button_rect(page, 0)
}
pub(super) fn bond_rect(page: FloatRect, issue: bool) -> FloatRect {
    book_button_rect(page, if issue { 1 } else { 2 })
}
/// OK of the open list (the Loan Rating dialog's OK returns to the bonds list).
pub(super) fn book_ok_rect(page: FloatRect) -> FloatRect {
    book_button_rect(page, 3)
}
pub(super) fn close_rect(page: FloatRect) -> FloatRect {
    du_area(page, 194.0, 2.0, 44.0, 14.0)
}

fn money(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut grouped = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    format!("{}${grouped}", if value < 0 { "-" } else { "" })
}
/// `money` without the dollar sign, for fields whose label already ends in `$`.
fn plain_money(value: i64) -> String {
    money(value).replacen('$', "", 1)
}
fn cash_color(value: i64) -> [f32; 4] {
    if value < 0 {
        EXPENSE
    } else if value > 0 {
        INCOME
    } else {
        MUTED
    }
}

fn mac_cashflow_summary(
    entries: &[Entry; BUDGET_TOTAL_COUNT],
    current_funds: i64,
) -> MacCashflowSummary {
    let total = |value: fn(&Entry) -> i64| {
        entries
            .iter()
            .fold(0_i32, |sum, entry| sum.wrapping_add(value(entry) as i32)) as i64
    };
    // CODE 4 export 225 first divides each saved +0x68 YTD or +0x6c projected
    // row accumulator by that row's signed divisor, sums those dwords, then
    // divides the combined total by 12. Dividing each row by divisor * 12
    // first loses remainder contributions that the native panel retains.
    let mac_ytd_accumulator = entries.iter().try_fold(0_i32, |sum, entry| {
        entry
            .mac_ytd_pre_month_division
            .map(|value| sum.wrapping_add(value as i32))
    });
    let year_to_date = mac_ytd_accumulator
        .map(|accumulator| i64::from(accumulator / 12))
        .unwrap_or_else(|| total(|entry| entry.year_to_date.unwrap_or(0)));
    let mac_estimate_accumulator = entries.iter().try_fold(0_i32, |sum, entry| {
        entry
            .mac_estimate_pre_month_division
            .map(|value| sum.wrapping_add(value as i32))
    });
    let estimated = mac_estimate_accumulator
        .map(|accumulator| i64::from(accumulator / 12))
        .unwrap_or_else(|| total(|entry| entry.annual));
    // Export 225 (`0x496bdc`): the January review adds the YTD sum, any other
    // opening adds the projected (+0x6c) sum.
    let annual_review = entries.iter().all(|entry| entry.mac_annual_review);
    let addend = if annual_review {
        year_to_date
    } else {
        estimated
    };
    let end_of_year_funds = (current_funds as i32).wrapping_add(addend as i32) as i64;
    MacCashflowSummary {
        year_to_date,
        estimated,
        end_of_year_funds,
    }
}

struct Canvas<'a> {
    page: FloatRect,
    solids: &'a mut Vec<UiSolid>,
    images: &'a mut Vec<UiImage>,
    atlas: Option<usize>,
    depth: f32,
}
impl Canvas<'_> {
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        push_ui_rect(
            self.solids,
            area(self.page, x, y, w, h),
            color,
            self.depth + 0.1,
        );
    }
    fn text(
        &mut self,
        value: &str,
        x: f32,
        y: f32,
        width: f32,
        em: f32,
        color: [f32; 4],
        right: bool,
    ) {
        let size = (em / 7.2).min(width / typeface::width(value, 1.0).max(1.0));
        let x = x + if right {
            width - typeface::width(value, size)
        } else {
            0.0
        };
        let p = area(self.page, x, y, 0.0, 0.0);
        let scale = self.page.w / WIDTH;
        if let Some(atlas) = self.atlas {
            typeface::draw(
                self.images,
                atlas,
                value,
                p.x,
                p.y,
                size * scale,
                color,
                self.depth + 0.3,
            );
        } else {
            let pixel_scale =
                (size * scale).min(width * scale / ui::pixel_text_width(value, 1.0).max(1.0));
            ui::push_pixel_text(
                self.solids,
                value,
                p.x,
                p.y,
                pixel_scale,
                color,
                self.depth + 0.3,
            );
        }
    }
    fn button(&mut self, rect: FloatRect, label: &str, active: bool, enabled: bool) {
        self.button_pad(rect, label, active, enabled, 16.0);
    }
    /// Win95 bevel (`raised` buttons, sunken fields) in logical coordinates.
    fn bevel(&mut self, x: f32, y: f32, w: f32, h: f32, raised: bool, fill: [f32; 4]) {
        let (light, dark) = if raised {
            (WHITE_FACE, SHADOW)
        } else {
            (SHADOW, WHITE_FACE)
        };
        self.rect(x, y, w, h, fill);
        self.rect(x, y, w, 2.0, light);
        self.rect(x, y, 2.0, h, light);
        self.rect(x, y + h - 2.0, w, 2.0, dark);
        self.rect(x + w - 2.0, y, 2.0, h, dark);
        self.rect(x - 1.0, y + h - 1.0, w + 2.0, 1.0, BLACK);
        self.rect(x + w - 1.0, y - 1.0, 1.0, h + 2.0, BLACK);
        if !raised {
            self.rect(x, y, w, 1.0, BLACK);
            self.rect(x, y, 1.0, h, BLACK);
        }
    }
    fn button_pad(&mut self, rect: FloatRect, label: &str, active: bool, enabled: bool, pad: f32) {
        let scale = self.page.w / WIDTH;
        let x = (rect.x - self.page.x) / scale;
        let y = (rect.y - self.page.y) / scale;
        let w = rect.w / scale;
        let h = rect.h / scale;
        self.bevel(x, y, w, h, !active, if active { NAVY } else { FACE });
        let color = if active {
            WHITE
        } else if enabled {
            BLACK
        } else {
            SHADOW
        };
        let size = (17.0_f32 / 7.2).min((w - pad) / typeface::width(label, 1.0).max(1.0));
        let label_x = x + (w - typeface::width(label, size)) * 0.5;
        self.text(
            label,
            label_x,
            y + (h - 17.0) * 0.5,
            w - 8.0,
            size * 7.2,
            color,
            false,
        );
    }
    /// One row's scroll-bar spin: arrows stacked in the 10x15 DU control.
    fn spin(&mut self, page: FloatRect, group_index: usize, enabled: bool) {
        let scale = page.w / WIDTH;
        for increase in [true, false] {
            let Some(rect) = win95_group_adjust_rect(page, group_index, increase) else {
                return;
            };
            let (x, y) = ((rect.x - page.x) / scale, (rect.y - page.y) / scale);
            let (w, h) = (rect.w / scale, rect.h / scale);
            self.bevel(x, y, w, h, true, FACE);
            let color = if enabled { BLACK } else { SHADOW };
            let (cx, cy) = (x + w * 0.5, y + h * 0.5);
            for step in 0..4 {
                let half = 2.0 + 3.0 * step as f32;
                let dy = if increase {
                    -6.0 + 3.0 * step as f32
                } else {
                    6.0 - 3.0 * step as f32 - 3.0
                };
                self.rect(cx - half, cy + dy, half * 2.0, 3.0, color);
            }
        }
    }
}

pub(super) fn draw(
    page: FloatRect,
    content: &Content<'_>,
    solids: &mut Vec<UiSolid>,
    images: &mut Vec<UiImage>,
    depth: f32,
) {
    if content.mac_layout {
        draw_mac(page, content, solids, images, depth);
        return;
    }
    push_ui_rect(
        solids,
        FloatRect {
            x: page.x + 7.0,
            y: page.y + 9.0,
            ..page
        },
        [0.0, 0.0, 0.0, 0.35],
        depth,
    );
    push_ui_rect(solids, page, FACE, depth + 0.05);
    let mut c = Canvas {
        page,
        solids,
        images,
        atlas: content.font_atlas,
        depth,
    };
    let (header, header_text) = if content.dark_appearance {
        ([0.055, 0.105, 0.135, 1.0], [0.80, 0.95, 0.93, 1.0])
    } else {
        (NAVY, WHITE)
    };
    c.rect(0.0, 0.0, WIDTH, TITLE, header);
    c.text("Budget", 14.0, 6.0, 300.0, 22.0, header_text, false);
    // Edit 101 (3,1,91,33 DU): city name and date.
    c.bevel(
        3.0 * DU,
        TITLE + DU,
        91.0 * DU,
        33.0 * DU,
        false,
        WHITE_FACE,
    );
    c.text(
        content.city,
        3.0 * DU + 12.0,
        TITLE + DU + 18.0,
        91.0 * DU - 24.0,
        30.0,
        BLACK,
        false,
    );
    c.text(
        content.date,
        3.0 * DU + 12.0,
        TITLE + DU + 78.0,
        91.0 * DU - 24.0,
        26.0,
        MUTED,
        false,
    );
    // Statics 305/306 (113,9) and (149,9), 40x26 DU, three centred lines.
    let year = content
        .date
        .split_whitespace()
        .find(|word| word.len() == 4 && word.chars().all(|ch| ch.is_ascii_digit()))
        .unwrap_or("");
    let rows_visible = content.bond_book.is_none()
        && content.service_book.is_none()
        && content.table_book.is_none()
        && content.loan_book.is_none();
    for (x, lines) in [
        (113.0, [year, "To Date", "Expense"]),
        (149.0, [year, "Year End", "Estimate"]),
    ]
    .into_iter()
    .filter(|_| rows_visible)
    {
        for (line, text) in lines.iter().enumerate() {
            let width = typeface::width(text, 24.0 / 7.2).min(40.0 * DU);
            c.text(
                text,
                x * DU + (40.0 * DU - width) * 0.5,
                TITLE + 9.0 * DU + line as f32 * 36.0,
                40.0 * DU,
                24.0,
                BLACK,
                false,
            );
        }
    }
    c.button(close_rect(page), "Done", false, true);
    let summary = mac_cashflow_summary(content.entries, content.funds);
    // Statics (4,200,82,27) / (91,200,95,27) and (4,232,82,9) / (91,232,95,9):
    // the same four cashflow lines as the Mac panel; the labels end in `$`.
    for (line, (label, value)) in [
        ("Year to Date Cashflow $", summary.year_to_date),
        ("Estimated Cashflow $", summary.estimated),
        ("Current Funds $", content.funds),
    ]
    .iter()
    .enumerate()
    {
        let y = TITLE + 200.0 * DU + line as f32 * 9.0 * DU;
        c.text(label, 4.0 * DU, y, 82.0 * DU, 24.0, BLACK, true);
        c.text(
            &plain_money(*value),
            91.0 * DU,
            y,
            95.0 * DU - 8.0,
            24.0,
            cash_color(*value),
            true,
        );
    }
    let y = TITLE + 232.0 * DU;
    c.text(
        "End of Year Funds $",
        4.0 * DU,
        y,
        82.0 * DU,
        24.0,
        BLACK,
        true,
    );
    c.text(
        &plain_money(summary.end_of_year_funds),
        91.0 * DU,
        y,
        95.0 * DU - 8.0,
        24.0,
        cash_color(summary.end_of_year_funds),
        true,
    );
    if let Some(rows) = content.bond_book {
        // PE bonds dialog list (`0x41b030`): Month / Bond$ / Rate% / Cost$ / Total$.
        c.rect(28.0, 190.0, 944.0, 31.0, [0.78, 0.82, 0.82, 1.0]);
        for (x, label, right) in [
            (42.0, "MONTH", false),
            (250.0, "BOND$", true),
            (420.0, "RATE%", true),
            (590.0, "COST$", true),
            (790.0, "TOTAL$", true),
        ] {
            c.text(label, x, 199.0, 150.0, 14.0, INK, right);
        }
        for (index, row) in rows.iter().enumerate() {
            let y = 234.0 + index as f32 * 33.0;
            let current = index == content.bond_book_month;
            c.rect(
                28.0,
                y - 7.0,
                944.0,
                33.0,
                if current {
                    [0.70, 0.84, 0.88, 1.0]
                } else if index % 2 == 0 {
                    WHITE
                } else {
                    [0.86, 0.88, 0.86, 1.0]
                },
            );
            let month = BOND_BOOK_MONTHS[row.month.min(11)];
            c.text(month, 42.0, y, 150.0, 19.0, INK, false);
            c.text(
                &row.bond_dollars.to_string(),
                250.0,
                y,
                150.0,
                19.0,
                INK,
                true,
            );
            c.text(
                &format!("{}%", row.rate_percent),
                420.0,
                y,
                150.0,
                19.0,
                INK,
                true,
            );
            c.text(&row.cost.to_string(), 590.0, y, 150.0, 19.0, INK, true);
            c.text(&row.total.to_string(), 790.0, y, 150.0, 19.0, INK, true);
        }
    } else if let Some((kind, rows)) = &content.table_book {
        // PE Schools/Colleges (`0x41bae0`) and Roads/Rail (`0x41ca60`) lists.
        let headings: &[&str] = if *kind == Win95BudgetBook::Taxes {
            &[
                "MONTH", "RES %", "RESIDENT", "COM %", "COMMERCE", "IND %", "INDUSTRY", "TOTAL",
            ]
        } else if *kind == Win95BudgetBook::Education {
            &[
                "MONTH", "SCHOOL", "%", "COST", "COLLEGE", "%", "COST", "TOTAL",
            ]
        } else {
            &[
                "MONTH", "ROAD", "HWY", "BRDG", "RAIL", "SUB", "TUNNEL", "TOTAL",
            ]
        };
        let columns = headings.len();
        let step = 900.0 / columns as f32;
        c.rect(28.0, 190.0, 944.0, 31.0, [0.78, 0.82, 0.82, 1.0]);
        for (column, label) in headings.iter().enumerate() {
            let x = 42.0 + step * column as f32;
            c.text(label, x, 199.0, step - 12.0, 14.0, INK, column != 0);
        }
        for (index, cells) in rows.iter().enumerate() {
            let y = 234.0 + index as f32 * 33.0;
            c.rect(
                28.0,
                y - 7.0,
                944.0,
                33.0,
                if index == content.bond_book_month {
                    [0.70, 0.84, 0.88, 1.0]
                } else if index % 2 == 0 {
                    WHITE
                } else {
                    [0.86, 0.88, 0.86, 1.0]
                },
            );
            for (column, cell) in cells.iter().enumerate() {
                let x = 42.0 + step * column as f32;
                c.text(cell, x, y, step - 12.0, 19.0, INK, column != 0);
            }
        }
    } else if let Some(loan) = &content.loan_book {
        // PE Loan Rating dialog (template 183): labels left, bond rates right.
        c.rect(28.0, 190.0, 944.0, 31.0, [0.78, 0.82, 0.82, 1.0]);
        c.text("LOAN RATING", 42.0, 199.0, 300.0, 14.0, INK, false);
        c.text("OUTSTANDING BONDS", 560.0, 199.0, 380.0, 14.0, INK, false);
        let next = loan
            .next_rate
            .map_or_else(|| "--".to_owned(), |rate| format!("{rate}%"));
        for (index, (label, value)) in [
            ("Loan Rating:", loan.rating.to_owned()),
            ("Total Bonds", money(loan.total_bonds)),
            ("Bank Rate%", format!("{}%", loan.bank_rate)),
            ("Next Bond%", next),
            ("City Value:", money(loan.city_value)),
        ]
        .iter()
        .enumerate()
        {
            let y = 234.0 + index as f32 * 40.0;
            c.text(label, 42.0, y, 200.0, 19.0, MUTED, false);
            c.text(value, 250.0, y, 260.0, 19.0, INK, true);
        }
        for (column, rates) in loan.rate_columns.iter().enumerate() {
            let x = 560.0 + column as f32 * 100.0;
            for (row, rate) in rates.iter().enumerate() {
                c.text(
                    &format!("{rate}%"),
                    x,
                    234.0 + row as f32 * 33.0,
                    80.0,
                    19.0,
                    INK,
                    true,
                );
            }
        }
    } else if let Some((kind, rows)) = content.service_book {
        // PE service list (`0x41ede0`): Month / count / Fund% / Cost / Total.
        let heading = match kind {
            Win95BudgetBook::Police => "POLICE",
            Win95BudgetBook::Fire => "FIRE",
            _ => "HEALTH",
        };
        c.rect(28.0, 190.0, 944.0, 31.0, [0.78, 0.82, 0.82, 1.0]);
        for (x, label, right) in [
            (42.0, "MONTH", false),
            (250.0, heading, true),
            (420.0, "FUND%", true),
            (590.0, "COST", true),
            (790.0, "TOTAL", true),
        ] {
            c.text(label, x, 199.0, 150.0, 14.0, INK, right);
        }
        for (index, row) in rows.iter().enumerate() {
            let y = 234.0 + index as f32 * 33.0;
            c.rect(
                28.0,
                y - 7.0,
                944.0,
                33.0,
                if index == content.bond_book_month {
                    [0.70, 0.84, 0.88, 1.0]
                } else if index % 2 == 0 {
                    WHITE
                } else {
                    [0.86, 0.88, 0.86, 1.0]
                },
            );
            c.text(
                BOND_BOOK_MONTHS[row.month.min(11)],
                42.0,
                y,
                150.0,
                19.0,
                INK,
                false,
            );
            c.text(&row.count.to_string(), 250.0, y, 150.0, 19.0, INK, true);
            c.text(
                &format!("{}%", row.funding),
                420.0,
                y,
                150.0,
                19.0,
                INK,
                true,
            );
            c.text(&row.cost.to_string(), 590.0, y, 150.0, 19.0, INK, true);
            c.text(&row.total.to_string(), 790.0, y, 150.0, 19.0, INK, true);
        }
    } else {
        let rows = win95_rows(content.entries);
        for (index, row) in rows.iter().enumerate() {
            let y = win95_row_y(index);
            // Statics at x=5: row captions (`Property Taxes` ... `Transit Authority`).
            c.text(row.label, 5.0 * DU, y + 8.0, 62.0 * DU, 26.0, BLACK, false);
            c.button_pad(win95_row_book_rect(page, index), "B", false, true, 6.0);
            c.button_pad(win95_row_advice_rect(page, index), "?", false, true, 6.0);
            if let Some(setting) = row.setting {
                // PE group handlers gate each underlying rate independently, so
                // the displayed average cannot determine whether the whole group
                // has reached either bound.
                c.spin(page, index, true);
                // Read-only edits 102/104..108 (68,y,20,15 DU) and the `%` caption.
                c.bevel(68.0 * DU, y, 20.0 * DU, 15.0 * DU, false, WHITE_FACE);
                c.text(
                    &setting.to_string(),
                    68.0 * DU,
                    y + 12.0,
                    20.0 * DU - 12.0,
                    26.0,
                    BLACK,
                    true,
                );
                c.text("%", 105.0 * DU, y + 8.0, 6.0 * DU, 26.0, BLACK, false);
            }
            // Read-only edits 200..207 (To Date) and 210..217 (Year End).
            for (x, value) in [(117.0, row.year_to_date), (152.0, Some(row.annual))] {
                c.bevel(x * DU, y, 32.0 * DU, 15.0 * DU, false, WHITE_FACE);
                match value {
                    Some(value) => c.text(
                        &plain_money(value),
                        x * DU,
                        y + 12.0,
                        32.0 * DU - 10.0,
                        24.0,
                        cash_color(value),
                        true,
                    ),
                    None => c.text("—", x * DU, y + 12.0, 32.0 * DU - 10.0, 24.0, MUTED, true),
                }
            }
        }
    }
    for (slot, (label, value)) in content.book_funding.iter().enumerate() {
        let x = 28.0 + 157.0 * slot as f32;
        c.text(label, x + 4.0, 631.0, 48.0, 13.0, INK, false);
        for increase in [false, true] {
            let rect = win95_book_editor_rect(page, slot, increase);
            c.button(rect, "", false, true);
            let scale = page.w / WIDTH;
            let (bx, by) = ((rect.x - page.x) / scale, (rect.y - page.y) / scale);
            c.rect(bx + 6.0, by + 10.0, 10.0, 1.5, INK);
            if increase {
                c.rect(bx + 10.0, by + 6.0, 1.5, 10.0, INK);
            }
        }
        c.text(&format!("{value}%"), x + 78.0, 632.0, 44.0, 15.0, INK, true);
    }
    // The lists' buttons (template 121: Show Bonds, Issue Bond, Repay Bond, OK).
    let bonds_list = content.bond_book.is_some();
    if bonds_list {
        c.button(show_bonds_rect(page), "Show Bonds", false, true);
        c.button(
            bond_rect(page, true),
            "Issue Bond",
            false,
            content.can_issue,
        );
        c.button(
            bond_rect(page, false),
            "Repay Bond",
            false,
            content.can_repay,
        );
    }
    if bonds_list
        || content.loan_book.is_some()
        || content.service_book.is_some()
        || content.table_book.is_some()
    {
        c.button(book_ok_rect(page), "OK", false, true);
    }
    if let Some(message) = content.advice {
        c.depth += 0.5;
        let panel = advice_panel_rect(page);
        let scale = page.w / WIDTH;
        let (x, y) = ((panel.x - page.x) / scale, (panel.y - page.y) / scale);
        let (w, h) = (panel.w / scale, panel.h / scale);
        c.rect(x - 3.0, y - 3.0, w + 6.0, h + 6.0, LINE);
        c.rect(x, y, w, h, WHITE);
        let size = 22.0 / 7.2;
        let mut line = String::new();
        let mut line_y = y + 26.0;
        for word in message.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if !line.is_empty() && typeface::width(&candidate, size) > w - 48.0 {
                c.text(&line, x + 24.0, line_y, w - 48.0, 22.0, INK, false);
                line_y += 34.0;
                line = word.to_string();
            } else {
                line = candidate;
            }
        }
        if !line.is_empty() {
            c.text(&line, x + 24.0, line_y, w - 48.0, 22.0, INK, false);
        }
        c.button(advice_ok_rect(page), "OK", false, true);
    }
}

fn draw_mac(
    page: FloatRect,
    content: &Content<'_>,
    solids: &mut Vec<UiSolid>,
    images: &mut Vec<UiImage>,
    depth: f32,
) {
    let factor = WIDTH / 328.0;
    let mut c = Canvas {
        page,
        solids,
        images,
        atlas: content.font_atlas,
        depth,
    };
    let rect = |x: f32, y: f32, w: f32, h: f32| mac_area(page, x, y, w, h);
    push_ui_rect(
        c.solids,
        FloatRect {
            x: page.x + 4.0,
            y: page.y + 5.0,
            ..page
        },
        [0.0, 0.0, 0.0, 0.32],
        depth,
    );
    push_ui_rect(c.solids, page, [0.82, 0.83, 0.81, 1.0], depth + 0.05);
    push_ui_rect(
        c.solids,
        rect(3.0, 3.0, 322.0, 22.0),
        [0.92, 0.92, 0.90, 1.0],
        depth + 0.08,
    );
    c.text(
        content.city,
        7.0 * factor,
        12.0 * factor,
        145.0 * factor,
        9.0 * factor,
        INK,
        false,
    );
    let year = content
        .date
        .split_whitespace()
        .last()
        .unwrap_or(content.date);
    c.text(
        &format!("{year} Budget"),
        7.0 * factor,
        23.0 * factor,
        145.0 * factor,
        9.0 * factor,
        INK,
        false,
    );
    c.text(
        content.date,
        7.0 * factor,
        34.0 * factor,
        145.0 * factor,
        9.0 * factor,
        INK,
        false,
    );
    let close = mac_close_rect(page);
    push_ui_rect(c.solids, close, [0.96, 0.96, 0.94, 1.0], depth + 0.1);
    c.text(
        "Done",
        284.0 * factor,
        8.0 * factor,
        36.0 * factor,
        9.0 * factor,
        INK,
        true,
    );
    let help = mac_help_rect(page);
    push_ui_rect(c.solids, help, [0.96, 0.96, 0.94, 1.0], depth + 0.1);
    c.text(
        "Help",
        284.0 * factor,
        26.0 * factor,
        36.0 * factor,
        9.0 * factor,
        INK,
        true,
    );
    c.text(
        "Year End",
        180.0 * factor,
        10.0 * factor,
        42.0 * factor,
        8.0 * factor,
        INK,
        false,
    );
    c.text(
        year,
        179.0 * factor,
        20.0 * factor,
        42.0 * factor,
        8.0 * factor,
        INK,
        true,
    );
    c.text(
        &year.parse::<u32>().map_or_else(
            |_| "Estimate".to_owned(),
            |year| year.saturating_add(1).to_string(),
        ),
        225.0 * factor,
        20.0 * factor,
        48.0 * factor,
        8.0 * factor,
        INK,
        true,
    );
    c.text(
        "Expense",
        179.0 * factor,
        29.0 * factor,
        42.0 * factor,
        8.0 * factor,
        INK,
        true,
    );
    c.text(
        "Estimate",
        225.0 * factor,
        29.0 * factor,
        48.0 * factor,
        8.0 * factor,
        INK,
        true,
    );

    let sum = |range: std::ops::Range<usize>, pick: fn(&Entry) -> i64| {
        range.map(|i| pick(&content.entries[i])).sum::<i64>()
    };
    let average_setting = |range: std::ops::Range<usize>| -> Option<u32> {
        let values: Vec<_> = range.filter_map(|i| content.entries[i].setting).collect();
        (!values.is_empty()).then(|| values.iter().sum::<u32>() / values.len() as u32)
    };
    let rows = [
        (
            "Property Taxes",
            average_setting(0..3),
            sum(0..3, |e| e.annual),
            sum(0..3, |e| e.year_to_date.unwrap_or(0)),
            Some(0usize),
        ),
        (
            "City Ordinances",
            None,
            content.entries[3].annual,
            content.entries[3].year_to_date.unwrap_or(0),
            None,
        ),
        (
            "Bond Payments",
            None,
            content.entries[4].annual,
            content.entries[4].year_to_date.unwrap_or(0),
            None,
        ),
        (
            "Police Department",
            content.entries[5].setting,
            content.entries[5].annual,
            content.entries[5].year_to_date.unwrap_or(0),
            Some(1usize),
        ),
        (
            "Fire Department",
            content.entries[6].setting,
            content.entries[6].annual,
            content.entries[6].year_to_date.unwrap_or(0),
            Some(2usize),
        ),
        (
            "Health & Welfare",
            content.entries[7].setting,
            content.entries[7].annual,
            content.entries[7].year_to_date.unwrap_or(0),
            Some(3usize),
        ),
        (
            "Education",
            average_setting(8..10),
            sum(8..10, |e| e.annual),
            sum(8..10, |e| e.year_to_date.unwrap_or(0)),
            Some(4usize),
        ),
        (
            "Transit Authority",
            average_setting(10..16),
            sum(10..16, |e| e.annual),
            sum(10..16, |e| e.year_to_date.unwrap_or(0)),
            Some(5usize),
        ),
    ];
    for (index, (label, setting, annual, ytd, control)) in rows.into_iter().enumerate() {
        let y = [53.0, 72.0, 90.0, 117.0, 135.0, 153.0, 172.0, 191.0][index];
        let row_top = (y - 8.0) * factor;
        c.rect(5.0 * factor, row_top, 157.0 * factor, 16.0 * factor, WHITE);
        c.rect(181.0 * factor, row_top, 44.0 * factor, 16.0 * factor, WHITE);
        c.rect(227.0 * factor, row_top, 45.0 * factor, 16.0 * factor, WHITE);
        c.rect(275.0 * factor, row_top, 19.0 * factor, 16.0 * factor, WHITE);
        c.rect(300.0 * factor, row_top, 18.0 * factor, 16.0 * factor, WHITE);
        for (x, width) in [
            (5.0, 157.0),
            (181.0, 44.0),
            (227.0, 45.0),
            (275.0, 19.0),
            (300.0, 18.0),
        ] {
            c.rect(x * factor, row_top, width * factor, 0.7 * factor, LINE);
            c.rect(
                x * factor,
                row_top + 15.3 * factor,
                width * factor,
                0.7 * factor,
                LINE,
            );
            c.rect(x * factor, row_top, 0.7 * factor, 16.0 * factor, LINE);
            c.rect(
                (x + width - 0.7) * factor,
                row_top,
                0.7 * factor,
                16.0 * factor,
                LINE,
            );
        }
        // The calendar icon reflects the displayed month/year. The adjacent
        // question mark opens the native row-specific help topic.
        c.rect(
            278.0 * factor,
            (y - 5.0) * factor,
            13.0 * factor,
            1.0 * factor,
            INK,
        );
        c.rect(
            278.0 * factor,
            (y - 5.0) * factor,
            1.0 * factor,
            9.0 * factor,
            INK,
        );
        c.rect(
            290.0 * factor,
            (y - 5.0) * factor,
            1.0 * factor,
            9.0 * factor,
            INK,
        );
        c.rect(
            278.0 * factor,
            (y + 3.0) * factor,
            13.0 * factor,
            1.0 * factor,
            INK,
        );
        c.text(
            "?",
            303.0 * factor,
            (y - 5.0) * factor,
            12.0 * factor,
            9.0 * factor,
            INK,
            true,
        );
        if index == 3 {
            c.rect(
                5.0 * factor,
                (y - 8.0) * factor,
                318.0 * factor,
                1.0 * factor,
                LINE,
            );
        }
        c.text(
            label,
            6.0 * factor,
            (y - 4.0) * factor,
            119.0 * factor,
            9.0 * factor,
            INK,
            false,
        );
        if let Some(setting) = setting {
            c.text(
                &format!("%{setting}"),
                129.0 * factor,
                (y - 4.0) * factor,
                34.0 * factor,
                9.0 * factor,
                INK,
                true,
            );
        }
        if let Some(service) = control {
            let row = if index == 0 { 53.0 } else { y };
            let spinner = rect(166.0, row - 9.0, 15.0, 18.0);
            push_ui_rect(c.solids, spinner, [0.96, 0.96, 0.94, 1.0], depth + 0.1);
            push_ui_rect(c.solids, rect(166.0, row, 15.0, 0.7), LINE, depth + 0.12);
            let x = (166.0 + 5.5) * factor;
            c.rect(x, (row - 6.0) * factor, 4.0 * factor, 1.0 * factor, INK);
            c.rect(
                x + 1.5 * factor,
                (row - 7.5) * factor,
                1.0 * factor,
                4.0 * factor,
                INK,
            );
            c.rect(x, (row + 3.0) * factor, 4.0 * factor, 1.0 * factor, INK);
            let _ = service;
        }
        c.text(
            &money(ytd),
            184.0 * factor,
            (y - 4.0) * factor,
            39.0 * factor,
            9.0 * factor,
            INCOME,
            true,
        );
        c.text(
            &money(annual),
            226.0 * factor,
            (y - 4.0) * factor,
            46.0 * factor,
            9.0 * factor,
            cash_color(annual),
            true,
        );
    }
    c.rect(
        5.0 * factor,
        207.0 * factor,
        313.0 * factor,
        0.8 * factor,
        LINE,
    );
    let summary = mac_cashflow_summary(content.entries, content.funds);
    c.text(
        "Year to Date Cashflow",
        8.0 * factor,
        214.0 * factor,
        144.0 * factor,
        9.0 * factor,
        INK,
        false,
    );
    c.text(
        &money(summary.year_to_date),
        184.0 * factor,
        214.0 * factor,
        82.0 * factor,
        9.0 * factor,
        cash_color(summary.year_to_date),
        true,
    );
    c.text(
        "Estimated Cashflow",
        8.0 * factor,
        224.0 * factor,
        144.0 * factor,
        9.0 * factor,
        INK,
        false,
    );
    c.text(
        &money(summary.estimated),
        184.0 * factor,
        224.0 * factor,
        82.0 * factor,
        9.0 * factor,
        cash_color(summary.estimated),
        true,
    );
    c.text(
        "Current Funds",
        8.0 * factor,
        234.0 * factor,
        144.0 * factor,
        9.0 * factor,
        INK,
        false,
    );
    c.text(
        &money(content.funds),
        184.0 * factor,
        234.0 * factor,
        82.0 * factor,
        9.0 * factor,
        INK,
        true,
    );
    c.text(
        "End of Year Funds",
        8.0 * factor,
        244.0 * factor,
        144.0 * factor,
        9.0 * factor,
        INK,
        false,
    );
    c.text(
        &money(summary.end_of_year_funds),
        184.0 * factor,
        244.0 * factor,
        82.0 * factor,
        9.0 * factor,
        INK,
        true,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_budget_cashflow_summary_matches_captured_reviews_and_live_edit() {
        let mut entries = std::array::from_fn(|i| Entry {
            label: LABELS[i],
            setting: None,
            year_to_date: Some(0),
            mac_ytd_pre_month_division: None,
            mac_estimate_pre_month_division: None,
            mac_annual_review: true,
            annual: 0,
        });
        entries[0].year_to_date = Some(221);
        entries[0].annual = 221;
        entries[1].year_to_date = Some(49);
        entries[1].annual = 49;
        entries[2].year_to_date = Some(249);
        entries[2].annual = 227;
        entries[5].year_to_date = Some(-100);
        entries[5].annual = -100;
        entries[6].year_to_date = Some(-100);
        entries[6].annual = -100;
        entries[8].year_to_date = Some(-25);
        entries[8].annual = -25;
        entries[10].year_to_date = Some(-23);
        entries[10].annual = -23;
        assert_eq!(
            mac_cashflow_summary(&entries, -9_604),
            MacCashflowSummary {
                year_to_date: 271,
                estimated: 249,
                end_of_year_funds: -9_333,
            }
        );

        for entry in &mut entries {
            entry.year_to_date = Some(0);
            entry.annual = 0;
        }
        entries[0].year_to_date = Some(-211);
        entries[0].annual = -217;
        assert_eq!(
            mac_cashflow_summary(&entries, 30_358),
            MacCashflowSummary {
                year_to_date: -211,
                estimated: -217,
                end_of_year_funds: 30_147,
            },
            "January 2047 Quadra screenshot also adds YTD to current funds"
        );

        for entry in &mut entries {
            entry.year_to_date = Some(0);
            entry.annual = 0;
        }
        entries[0].year_to_date = Some(225);
        entries[0].annual = 228;
        entries[1].year_to_date = Some(42);
        entries[1].annual = 42;
        entries[2].year_to_date = Some(259);
        entries[2].annual = 263;
        entries[5].year_to_date = Some(-100);
        entries[5].annual = -100;
        entries[6].year_to_date = Some(-100);
        entries[6].annual = -100;
        entries[8].year_to_date = Some(-25);
        entries[8].annual = -25;
        entries[10].year_to_date = Some(-23);
        entries[10].annual = -23;
        assert_eq!(
            mac_cashflow_summary(&entries, -8_661),
            MacCashflowSummary {
                year_to_date: 278,
                estimated: 285,
                end_of_year_funds: -8_383,
            },
            "January 2000 AutoDebt RAM confirms YTD-based end-of-year funds"
        );

        for entry in &mut entries {
            entry.year_to_date = Some(0);
            entry.annual = 0;
        }
        entries[0].year_to_date = Some(228);
        entries[0].annual = 228;
        entries[1].year_to_date = Some(42);
        entries[1].annual = 42;
        entries[2].year_to_date = Some(233);
        entries[2].annual = 233;
        entries[5].year_to_date = Some(-100);
        entries[5].annual = -95;
        entries[6].year_to_date = Some(-100);
        entries[6].annual = -100;
        entries[8].year_to_date = Some(-25);
        entries[8].annual = -25;
        entries[10].year_to_date = Some(-23);
        entries[10].annual = -23;
        assert_eq!(
            mac_cashflow_summary(&entries, -8_105),
            MacCashflowSummary {
                year_to_date: 255,
                estimated: 260,
                end_of_year_funds: -7_850,
            },
            "January 2002 Police decrease changes estimate, not YTD or end-of-year funds"
        );

        for entry in &mut entries {
            entry.year_to_date = Some(0);
            entry.annual = 0;
        }
        entries[0].year_to_date = Some(228);
        entries[0].annual = 228;
        entries[1].year_to_date = Some(42);
        entries[1].annual = 42;
        entries[2].year_to_date = Some(212);
        entries[2].annual = 242;
        entries[5].year_to_date = Some(-95);
        entries[5].annual = -95;
        entries[6].year_to_date = Some(-100);
        entries[6].annual = -100;
        entries[8].year_to_date = Some(-25);
        entries[8].annual = -25;
        entries[10].year_to_date = Some(-23);
        entries[10].annual = -23;
        assert_eq!(
            mac_cashflow_summary(&entries, -6_301),
            MacCashflowSummary {
                year_to_date: 239,
                estimated: 269,
                end_of_year_funds: -6_062,
            },
            "January 2009 AutoDebt RAM confirms YTD-based end-of-year funds"
        );

        for entry in &mut entries {
            entry.year_to_date = Some(0);
            entry.annual = 0;
        }
        entries[0].year_to_date = Some(225);
        entries[0].annual = 228;
        entries[1].year_to_date = Some(42);
        entries[1].annual = 42;
        entries[2].year_to_date = Some(236);
        entries[2].annual = 257;
        entries[5].year_to_date = Some(-95);
        entries[5].annual = -95;
        entries[6].year_to_date = Some(-100);
        entries[6].annual = -100;
        entries[8].year_to_date = Some(-25);
        entries[8].annual = -25;
        entries[10].year_to_date = Some(-23);
        entries[10].annual = -23;
        assert_eq!(
            mac_cashflow_summary(&entries, -6_062),
            MacCashflowSummary {
                year_to_date: 260,
                estimated: 284,
                end_of_year_funds: -5_802,
            },
            "January 2010 AutoDebt RAM confirms YTD-based end-of-year funds"
        );

        for entry in &mut entries {
            entry.year_to_date = Some(0);
            entry.annual = 0;
        }
        entries[0].year_to_date = Some(227);
        entries[0].annual = 221;
        entries[1].year_to_date = Some(42);
        entries[1].annual = 42;
        entries[2].year_to_date = Some(255);
        entries[2].annual = 174;
        entries[5].year_to_date = Some(-95);
        entries[5].annual = -95;
        entries[6].year_to_date = Some(-100);
        entries[6].annual = -100;
        entries[8].year_to_date = Some(-25);
        entries[8].annual = -25;
        entries[10].year_to_date = Some(-23);
        entries[10].annual = -23;
        assert_eq!(
            mac_cashflow_summary(&entries, -1_100),
            MacCashflowSummary {
                year_to_date: 281,
                estimated: 194,
                end_of_year_funds: -819,
            },
            "January 2029 Quadra RAM and paused screen agree on all three totals"
        );

        for entry in &mut entries {
            entry.year_to_date = Some(0);
            entry.annual = 0;
        }
        entries[10].year_to_date = Some(-18);
        entries[10].annual = -18;
        assert_eq!(
            mac_cashflow_summary(&entries, -59_687),
            MacCashflowSummary {
                year_to_date: -18,
                estimated: -18,
                end_of_year_funds: -59_705,
            },
            "January 2294 AutoDebt screen and RAM agree on Transit and end funds"
        );

        for entry in &mut entries {
            entry.year_to_date = Some(0);
            entry.annual = 0;
        }
        entries[0].year_to_date = Some(i64::from(i32::MAX));
        entries[1].year_to_date = Some(1);
        assert_eq!(
            mac_cashflow_summary(&entries, 0).year_to_date,
            i64::from(i32::MIN),
            "Mac summary aggregation follows the row dword representation"
        );
        assert_eq!(
            mac_cashflow_summary(&entries, 0).end_of_year_funds,
            i64::from(i32::MIN),
            "end-of-year funds add the wrapped year-to-date total"
        );

        entries[5].annual = i64::from(i32::MAX);
        entries[6].annual = 1;
        assert_eq!(
            mac_cashflow_summary(&entries, 0).estimated,
            i64::from(i32::MIN),
            "Mac summary aggregation follows the row dword representation"
        );
    }

    #[test]
    fn mac_budget_summary_divides_combined_row_accumulator_after_dividing_rows() {
        let mut entries = std::array::from_fn(|i| Entry {
            label: LABELS[i],
            setting: Some(0),
            year_to_date: Some(0),
            mac_ytd_pre_month_division: Some(0),
            mac_estimate_pre_month_division: Some(0),
            mac_annual_review: true,
            annual: 0,
        });
        let captures = [
            (
                [
                    2622, 593, 2529, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
                ],
                [
                    2609, 593, 2576, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
                ],
                [
                    218, 49, 210, 0, 0, -100, -100, 0, -25, 0, -23, 0, 0, 0, 0, 0,
                ],
                -8863,
                230,
                232,
            ),
            (
                [
                    2685, 593, 2479, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
                ],
                [
                    2609, 593, 2542, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
                ],
                [
                    223, 49, 206, 0, 0, -100, -100, 0, -25, 0, -23, 0, 0, 0, 0, 0,
                ],
                -7406,
                231,
                230,
            ),
            (
                [
                    2698, 504, 2758, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
                ],
                [
                    2688, 504, 3057, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
                ],
                [
                    224, 42, 229, 0, 0, -100, -100, 0, -25, 0, -23, 0, 0, 0, 0, 0,
                ],
                -5032,
                248,
                272,
            ),
            (
                [
                    2715, 504, 2893, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
                ],
                [
                    2788, 504, 2676, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
                ],
                [
                    226, 42, 241, 0, 0, -100, -100, 0, -25, 0, -23, 0, 0, 0, 0, 0,
                ],
                -4785,
                260,
                248,
            ),
            (
                [
                    2788, 504, 2831, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
                ],
                [
                    2788, 504, 2721, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
                ],
                [
                    232, 42, 235, 0, 0, -100, -100, 0, -25, 0, -23, 0, 0, 0, 0, 0,
                ],
                -4524,
                261,
                252,
            ),
            (
                [
                    2786, 504, 2401, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
                ],
                [
                    2788, 504, 2598, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
                ],
                [
                    232, 42, 200, 0, 0, -100, -100, 0, -25, 0, -23, 0, 0, 0, 0, 0,
                ],
                -4263,
                225,
                242,
            ),
        ];

        for (
            ytd_pre_month_division,
            estimate_pre_month_division,
            row_ytd,
            funds,
            expected_ytd,
            expected_estimate,
        ) in captures
        {
            for (entry, ((ytd_pre_month_division, estimate_pre_month_division), row_ytd)) in
                entries.iter_mut().zip(
                    ytd_pre_month_division
                        .into_iter()
                        .zip(estimate_pre_month_division)
                        .zip(row_ytd),
                )
            {
                entry.mac_ytd_pre_month_division = Some(ytd_pre_month_division);
                entry.mac_estimate_pre_month_division = Some(estimate_pre_month_division);
                entry.year_to_date = Some(row_ytd);
            }
            let summary = mac_cashflow_summary(&entries, funds);
            assert_eq!(summary.year_to_date, expected_ytd);
            assert_eq!(summary.estimated, expected_estimate);
            assert_eq!(summary.end_of_year_funds, funds + expected_ytd);
        }
    }

    #[test]
    fn mac_january_2012_budget_estimate_combines_row_contributions_before_twelfths() {
        let row_ytd = [
            224, 42, 207, 0, 0, -100, -100, 0, -25, 0, -23, 0, 0, 0, 0, 0,
        ];
        let row_estimate = [
            224, 42, 223, 0, 0, -100, -100, 0, -25, 0, -23, 0, 0, 0, 0, 0,
        ];
        let ytd_pre_month_division = [
            2697, 504, 2492, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
        ];
        let estimate_pre_month_division = [
            2688, 504, 2676, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
        ];
        let entries = std::array::from_fn(|index| Entry {
            label: LABELS[index],
            setting: Some(0),
            year_to_date: Some(row_ytd[index]),
            mac_ytd_pre_month_division: Some(ytd_pre_month_division[index]),
            mac_estimate_pre_month_division: Some(estimate_pre_month_division[index]),
            mac_annual_review: true,
            annual: row_estimate[index],
        });

        assert_eq!(row_estimate.into_iter().sum::<i64>(), 241);
        assert_eq!(
            mac_cashflow_summary(&entries, -5539),
            MacCashflowSummary {
                year_to_date: 225,
                estimated: 240,
                end_of_year_funds: -5314,
            },
            "R13 January 2012 panel uses the combined pre-division accumulators"
        );
    }

    #[test]
    fn mac_january_2013_budget_estimate_combines_row_contributions_before_twelfths() {
        let row_ytd = [
            224, 42, 198, 0, 0, -100, -100, 0, -25, 0, -23, 0, 0, 0, 0, 0,
        ];
        let row_estimate = [
            224, 42, 186, 0, 0, -100, -100, 0, -25, 0, -23, 0, 0, 0, 0, 0,
        ];
        let ytd_pre_month_division = [
            2695, 504, 2380, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
        ];
        let estimate_pre_month_division = [
            2699, 504, 2240, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
        ];
        let entries = std::array::from_fn(|index| Entry {
            label: LABELS[index],
            setting: Some(0),
            year_to_date: Some(row_ytd[index]),
            mac_ytd_pre_month_division: Some(ytd_pre_month_division[index]),
            mac_estimate_pre_month_division: Some(estimate_pre_month_division[index]),
            mac_annual_review: true,
            annual: row_estimate[index],
        });

        assert_eq!(row_estimate.into_iter().sum::<i64>(), 204);
        assert_eq!(
            mac_cashflow_summary(&entries, -5314),
            MacCashflowSummary {
                year_to_date: 216,
                estimated: 205,
                end_of_year_funds: -5098,
            },
            "R13 January 2013 panel uses the combined pre-division accumulators"
        );
    }

    #[test]
    fn mac_january_2020_budget_summary_combines_ytd_and_estimate_before_twelfths() {
        let row_ytd = [
            219, 42, 222, 0, 0, -100, -100, 0, -25, 0, -23, 0, 0, 0, 0, 0,
        ];
        let row_estimate = [
            209, 42, 238, 0, 0, -100, -100, 0, -25, 0, -23, 0, 0, 0, 0, 0,
        ];
        let ytd_pre_month_division = [
            2632, 504, 2665, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
        ];
        let estimate_pre_month_division = [
            2508, 504, 2856, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
        ];
        let entries = std::array::from_fn(|index| Entry {
            label: LABELS[index],
            setting: Some(0),
            year_to_date: Some(row_ytd[index]),
            mac_ytd_pre_month_division: Some(ytd_pre_month_division[index]),
            mac_estimate_pre_month_division: Some(estimate_pre_month_division[index]),
            mac_annual_review: true,
            annual: row_estimate[index],
        });

        assert_eq!(row_ytd.into_iter().sum::<i64>(), 235);
        assert_eq!(row_estimate.into_iter().sum::<i64>(), 241);
        assert_eq!(
            mac_cashflow_summary(&entries, -3482),
            MacCashflowSummary {
                year_to_date: 234,
                estimated: 240,
                end_of_year_funds: -3248,
            },
            "R13 January 2020 combines each native accumulator before dividing by 12"
        );
    }

    #[test]
    fn mac_january_2026_budget_summary_matches_native_accumulator_totals() {
        let row_ytd = [
            228, 42, 259, 0, 0, -100, -100, 0, -25, 0, -23, 0, 0, 0, 0, 0,
        ];
        let row_estimate = [
            228, 42, 245, 0, 0, -100, -100, 0, -25, 0, -23, 0, 0, 0, 0, 0,
        ];
        let ytd_pre_month_division = [
            2742, 504, 3114, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
        ];
        let estimate_pre_month_division = [
            2744, 504, 2945, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
        ];
        let entries = std::array::from_fn(|index| Entry {
            label: LABELS[index],
            setting: Some(0),
            year_to_date: Some(row_ytd[index]),
            mac_ytd_pre_month_division: Some(ytd_pre_month_division[index]),
            mac_estimate_pre_month_division: Some(estimate_pre_month_division[index]),
            mac_annual_review: true,
            annual: row_estimate[index],
        });

        assert_eq!(row_ytd.into_iter().sum::<i64>(), 281);
        assert_eq!(row_estimate.into_iter().sum::<i64>(), 267);
        assert_eq!(
            mac_cashflow_summary(&entries, -1966),
            MacCashflowSummary {
                year_to_date: 281,
                estimated: 267,
                end_of_year_funds: -1685,
            },
            "R13 January 2026 agrees with the captured native cashflow totals"
        );
    }

    #[test]
    fn mac_january_2034_budget_summary_combines_ytd_before_twelfths() {
        let row_ytd = [
            228, 42, 219, 0, 0, -100, -100, 0, -25, 0, -23, 0, 0, 0, 0, 0,
        ];
        let row_estimate = [
            226, 42, 227, 0, 0, -100, -100, 0, -25, 0, -23, 0, 0, 0, 0, 0,
        ];
        let ytd_pre_month_division = [
            2742, 504, 2628, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
        ];
        let estimate_pre_month_division = [
            2721, 504, 2732, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
        ];
        let entries = std::array::from_fn(|index| Entry {
            label: LABELS[index],
            setting: Some(0),
            year_to_date: Some(row_ytd[index]),
            mac_ytd_pre_month_division: Some(ytd_pre_month_division[index]),
            mac_estimate_pre_month_division: Some(estimate_pre_month_division[index]),
            mac_annual_review: true,
            annual: row_estimate[index],
        });

        assert_eq!(row_ytd.into_iter().sum::<i64>(), 241);
        assert_eq!(row_estimate.into_iter().sum::<i64>(), 247);
        assert_eq!(
            mac_cashflow_summary(&entries, 120),
            MacCashflowSummary {
                year_to_date: 240,
                estimated: 247,
                end_of_year_funds: 360,
            },
            "R13 January 2034 combines native YTD contributions before dividing by 12"
        );
    }

    #[test]
    fn mac_january_2036_budget_summary_combines_ytd_before_twelfths() {
        let row_ytd = [
            227, 42, 233, 0, 0, -100, -100, 0, -25, 0, -23, 0, 0, 0, 0, 0,
        ];
        let row_estimate = [
            228, 42, 247, 0, 0, -100, -100, 0, -25, 0, -23, 0, 0, 0, 0, 0,
        ];
        let ytd_pre_month_division = [
            2733, 504, 2806, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
        ];
        let estimate_pre_month_division = [
            2744, 504, 2968, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
        ];
        let entries = std::array::from_fn(|index| Entry {
            label: LABELS[index],
            setting: Some(0),
            year_to_date: Some(row_ytd[index]),
            mac_ytd_pre_month_division: Some(ytd_pre_month_division[index]),
            mac_estimate_pre_month_division: Some(estimate_pre_month_division[index]),
            mac_annual_review: true,
            annual: row_estimate[index],
        });

        assert_eq!(row_ytd.into_iter().sum::<i64>(), 254);
        assert_eq!(row_estimate.into_iter().sum::<i64>(), 269);
        assert_eq!(
            mac_cashflow_summary(&entries, 575),
            MacCashflowSummary {
                year_to_date: 255,
                estimated: 269,
                end_of_year_funds: 830,
            },
            "R13 January 2036 combines native YTD contributions before dividing by 12"
        );
    }

    #[test]
    fn mac_january_2037_budget_summary_combines_estimate_before_twelfths() {
        let row_ytd = [
            212, 35, 254, 0, 0, -100, -100, 0, -25, 0, -23, 0, 0, 0, 0, 0,
        ];
        let row_estimate = [
            189, 30, 243, 0, 0, -100, -100, 0, -25, 0, -23, 0, 0, 0, 0, 0,
        ];
        let ytd_pre_month_division = [
            2552, 420, 3053, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
        ];
        let estimate_pre_month_division = [
            2273, 369, 2923, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
        ];
        let entries = std::array::from_fn(|index| Entry {
            label: LABELS[index],
            setting: Some(0),
            year_to_date: Some(row_ytd[index]),
            mac_ytd_pre_month_division: Some(ytd_pre_month_division[index]),
            mac_estimate_pre_month_division: Some(estimate_pre_month_division[index]),
            mac_annual_review: true,
            annual: row_estimate[index],
        });

        assert_eq!(row_ytd.into_iter().sum::<i64>(), 253);
        assert_eq!(row_estimate.into_iter().sum::<i64>(), 214);
        assert_eq!(
            mac_cashflow_summary(&entries, 829),
            MacCashflowSummary {
                year_to_date: 253,
                estimated: 215,
                end_of_year_funds: 1082,
            },
            "R13 January 2037 combines native estimate contributions before dividing by 12"
        );
    }

    #[test]
    fn mac_january_2040_budget_summary_combines_negative_cashflows_before_twelfths() {
        let row_ytd = [68, 12, 79, 0, 0, -100, -100, 0, -25, 0, -23, 0, 0, 0, 0, 0];
        let row_estimate = [59, 12, 75, 0, 0, -100, -100, 0, -25, 0, -23, 0, 0, 0, 0, 0];
        let ytd_pre_month_division = [
            816, 155, 957, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
        ];
        let estimate_pre_month_division = [
            716, 145, 907, 0, 0, -1200, -1200, 0, -300, 0, -283, 0, 0, 0, 0, 0,
        ];
        let entries = std::array::from_fn(|index| Entry {
            label: LABELS[index],
            setting: Some(0),
            year_to_date: Some(row_ytd[index]),
            mac_ytd_pre_month_division: Some(ytd_pre_month_division[index]),
            mac_estimate_pre_month_division: Some(estimate_pre_month_division[index]),
            mac_annual_review: true,
            annual: row_estimate[index],
        });

        assert_eq!(row_ytd.into_iter().sum::<i64>(), -89);
        assert_eq!(row_estimate.into_iter().sum::<i64>(), -102);
        assert_eq!(
            mac_cashflow_summary(&entries, 1244),
            MacCashflowSummary {
                year_to_date: -87,
                estimated: -101,
                end_of_year_funds: 1157,
            },
            "R13 January 2040 uses signed aggregate-before-division order for negative totals"
        );
    }

    #[test]
    fn mac_budget_estimate_projection_uses_saved_ytd_and_remaining_months() {
        let mut city = City::new_blank("/tmp/mac-budget-projection.SC2", "Budget projection")
            .expect("blank city");
        let offset = budget_row_misc_offset_for_city(&city, 0, 0).expect("tax row");
        let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
        values[0] = 1_000;
        values[1] = 5;
        values[2] = 10_000;
        city.set_budget_misc_u32_values(offset, &values);

        let midyear = entries_for_city_for_month(&city, EngineFidelity::Mac68k, 6, false);
        assert_eq!(
            midyear[0].mac_estimate_pre_month_division,
            Some(40_000 / 75)
        );

        let annual_review = entries_for_city_for_month(&city, EngineFidelity::Mac68k, 1, true);
        assert_eq!(
            annual_review[0].mac_estimate_pre_month_division,
            Some(60_000 / 75)
        );
    }

    #[test]
    fn budget_panels_take_the_year_end_branch_from_the_december_flag() {
        let mut city =
            City::new_blank("/tmp/year-end-flag.SC2", "Year end flag").expect("blank city");
        let offset = budget_row_misc_offset_for_city(&city, 0, 0).expect("tax row");
        let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
        values[0] = 1_000;
        values[1] = 5;
        values[2] = 10_000;
        city.set_budget_misc_u32_values(offset, &values);

        assert!(!budget_year_end_flag_set(&city, EngineFidelity::Mac68k));
        assert!(!budget_year_end_flag_set(&city, EngineFidelity::Win95));
        let open = |city: &City, fidelity| {
            entries_for_city_for_month(city, fidelity, 12, budget_year_end_flag_set(city, fidelity))
        };
        let before = open(&city, EngineFidelity::Mac68k);
        assert!(!before[0].mac_annual_review);
        assert_eq!(before[0].mac_estimate_pre_month_division, Some(10_000 / 75));

        // Mac export 225 (`tst.b 0x771c06` at 0x496bdc) and Win95 paint
        // 0x416d70 (`[0x4cad2c]` at 0x41701b) switch projection and
        // End of Year Funds to the year-end branch once December sets it.
        city.set_mac_state_misc_low_byte_at(MISC_YEAR_END_OFFSET, 0xff);
        city.set_misc_u32_at(MISC_YEAR_END_OFFSET, 1);
        for fidelity in [EngineFidelity::Mac68k, EngineFidelity::Win95] {
            assert!(budget_year_end_flag_set(&city, fidelity));
            let entries = open(&city, fidelity);
            assert!(entries.iter().all(|entry| entry.mac_annual_review));
            let summary = mac_cashflow_summary(&entries, 500);
            assert_eq!(summary.end_of_year_funds, 500 + summary.year_to_date);
        }
        assert_eq!(
            open(&city, EngineFidelity::Mac68k)[0].mac_estimate_pre_month_division,
            Some(60_000 / 75)
        );
    }

    #[test]
    fn mac_budget_window_displays_zeroed_native_rows() {
        let mut city = City::new_blank("/tmp/budget-window-zero.SC2", "Zero budget").unwrap();
        for row in [0, BUDGET_SERVICE_ROW_START] {
            let offset = budget_row_misc_offset_for_city(&city, row, 0).unwrap();
            city.set_budget_misc_u32_values(offset, &[0; BUDGET_SERVICE_MISC_STRIDE]);
        }
        let mac = entries_for_city(&city, EngineFidelity::Mac68k);
        let win = entries_for_city(&city, EngineFidelity::Win95);
        assert_eq!(mac[0].setting, Some(0));
        assert_eq!(mac[BUDGET_SERVICE_ROW_START].setting, Some(0));
        assert_eq!(win[0].setting, Some(DEFAULT_TAX_RATE));
        assert_eq!(win[BUDGET_SERVICE_ROW_START].setting, Some(100));
    }

    #[test]
    fn budget_window_formats_signed_money_and_large_balances() {
        assert_eq!(money(-1234567), "-$1,234,567");
        assert_eq!(money(0), "$0");
        assert_eq!(money(i64::MIN), "-$9,223,372,036,854,775,808");
    }

    #[test]
    fn budget_window_cash_columns_use_their_engines_accumulator_units() {
        let mut city = City::new_blank("/tmp/budget-window.SC2", "Budget test").unwrap();
        let offset = budget_row_misc_offset_for_city(&city, 0, 0).unwrap();
        let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
        values[0] = 750;
        values[1] = 8;
        values[2] = 9000;
        city.set_budget_misc_u32_values(offset, &values);
        let windows = entries_for_city(&city, EngineFidelity::Win95);
        let mac = entries_for_city(&city, EngineFidelity::Mac68k);
        assert_eq!(windows[0].annual, 80);
        assert_eq!(mac[0].annual, 80);
        assert_eq!(windows[0].year_to_date, Some(10));
        assert_eq!(mac[0].year_to_date, Some(10));
        assert_eq!(
            windows[BUDGET_ORDINANCE_ROW].year_to_date,
            Some(0),
            "PE ordinances share the raw row accumulator and settlement divisor"
        );
    }

    #[test]
    fn win95_rows_aggregate_the_eight_native_budget_categories() {
        let entries = std::array::from_fn(|index| Entry {
            label: LABELS[index],
            setting: Some(index as u32),
            year_to_date: Some(index as i64),
            mac_ytd_pre_month_division: None,
            mac_estimate_pre_month_division: None,
            mac_annual_review: true,
            annual: index as i64 * 10,
        });

        let rows = win95_rows(&entries);
        assert_eq!(
            rows.map(|row| row.label),
            [
                "Property Taxes",
                "City Ordances",
                "Bond Payments",
                "Police Department",
                "Fire Department",
                "Health & Welfare",
                "Education",
                "Transit Authority",
            ]
        );
        assert_eq!(
            (rows[0].setting, rows[0].year_to_date, rows[0].annual),
            (Some(1), Some(3), 30)
        );
        assert_eq!(
            (rows[6].setting, rows[6].year_to_date, rows[6].annual),
            (Some(8), Some(17), 170)
        );
        assert_eq!(
            (rows[7].setting, rows[7].year_to_date, rows[7].annual),
            (Some(13), Some(75), 750)
        );
    }

    #[test]
    fn budget_window_content_and_controls_fit_small_and_retina_windows() {
        let entries = std::array::from_fn(|i| Entry {
            label: LABELS[i],
            setting: Some(100),
            year_to_date: Some(-9_999_999_999),
            mac_ytd_pre_month_division: None,
            mac_estimate_pre_month_division: None,
            mac_annual_review: true,
            annual: 9_999_999_999,
        });
        for window in [(400, 360), (1024, 768), (2624, 1644)] {
            let page = page_rect(window);
            let content = Content {
                city: "A city with a very long name",
                date: "August 1989",
                funds: -2_000_000_000,
                bonds: 50,
                rating: "AAA",
                auto_budget: true,
                can_issue: false,
                can_repay: false,
                entries: &entries,
                font_atlas: Some(0),
                dark_appearance: false,
                mac_layout: false,
                bond_book: None,
                service_book: None,
                table_book: None,
                loan_book: None,
                advice: None,
                book_funding: Vec::new(),
                bond_book_month: 0,
            };
            let (mut solids, mut images) = (Vec::new(), Vec::new());
            draw(page, &content, &mut solids, &mut images, 100.0);
            for image in images {
                assert!(image.x >= page.x - 0.5 && image.y >= page.y - 0.5);
                assert!(
                    image.x + image.w <= page.x + page.w + 0.5
                        && image.y + image.h <= page.y + page.h + 0.5
                );
            }
            for solid in solids {
                assert!(
                    solid.x >= 0.0
                        && solid.y >= 0.0
                        && solid.x + solid.w <= window.0 as f32
                        && solid.y + solid.h <= window.1 as f32
                );
            }
            for row in [0, 3, 4, 5, 6, 7] {
                // The scroll-bar spin stacks its up arrow over its down arrow.
                let down = win95_group_adjust_rect(page, row, false).unwrap();
                let up = win95_group_adjust_rect(page, row, true).unwrap();
                assert!(up.y + up.h <= down.y + 0.01 && (up.x - down.x).abs() < 0.01);
                assert!(down.x + down.w < page.x + page.w && down.y + down.h < page.y + page.h);
            }
        }
    }

    #[test]
    fn win95_budget_controls_follow_template_102_in_dialog_units() {
        // DIALOG 102: 240x251 DU; BOOK (193,y) and ADVICE (214,y) are 9x9, the
        // spin scroll bar is (90,y) 10x15, rows sit 20 DU apart from y=40, and
        // Done is (194,2) 44x14.
        let page = FloatRect {
            x: 0.0,
            y: 0.0,
            w: WIDTH,
            h: HEIGHT,
        };
        let du = WIDTH / 240.0;
        let close = close_rect(page);
        assert!((close.x - 194.0 * du).abs() < 0.01 && (close.w - 44.0 * du).abs() < 0.01);
        assert!((close.y - (TITLE + 2.0 * du)).abs() < 0.01 && (close.h - 14.0 * du).abs() < 0.01);
        for index in 0..8 {
            let top = TITLE + (40.0 + 20.0 * index as f32) * du;
            let book = win95_row_book_rect(page, index);
            let advice = win95_row_advice_rect(page, index);
            assert!((book.x - 193.0 * du).abs() < 0.01 && (book.y - top).abs() < 0.01);
            assert!((book.w - 9.0 * du).abs() < 0.01 && (book.h - 9.0 * du).abs() < 0.01);
            assert!((advice.x - 214.0 * du).abs() < 0.01 && (advice.y - top).abs() < 0.01);
        }
        for row in [0, 3, 4, 5, 6, 7] {
            let top = TITLE + (40.0 + 20.0 * row as f32) * du;
            let up = win95_group_adjust_rect(page, row, true).unwrap();
            let down = win95_group_adjust_rect(page, row, false).unwrap();
            assert!((up.x - 90.0 * du).abs() < 0.01 && (up.y - top).abs() < 0.01);
            assert!((down.y - (top + 7.5 * du)).abs() < 0.01);
            assert!((up.h + down.h - 15.0 * du).abs() < 0.01 && (up.w - 10.0 * du).abs() < 0.01);
        }
        // Ordinances and Bond Payments have no spin (no template control).
        assert!(win95_group_adjust_rect(page, 1, true).is_none());
        assert!(win95_group_adjust_rect(page, 2, true).is_none());
        // The page is the 240x251 DU client below the caption bar.
        assert!((HEIGHT - TITLE - 251.0 * du).abs() < 0.01);
    }

    #[test]
    fn mac_budget_window_uses_quadra_640_by_480_geometry() {
        let page = page_rect_for_engine((640, 480), EngineFidelity::Mac68k);
        assert!((page.x - 156.0).abs() < 0.01);
        assert!((page.y - 111.5).abs() < 0.01);
        assert!((page.w - 328.0).abs() < 0.01);
        assert!((page.h - 257.0).abs() < 0.01);
        assert!(point_in_float_rect(
            Vec2::new(458.0, 123.5),
            mac_close_rect(page)
        ));
        assert!(point_in_float_rect(
            Vec2::new(329.0, 228.0),
            mac_service_adjust_rect(page, 0, false).unwrap()
        ));
        assert!(!point_in_float_rect(
            Vec2::new(329.0, 228.0),
            win95_group_adjust_rect(page_rect((640, 480)), 3, false).unwrap()
        ));
    }

    #[test]
    #[ignore = "requires private R14 January 2030 RAM, CGMS, and XMIC captures"]
    fn mac_r14_january_2030_budget_review_matches_native_panel() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R14_BUDGET_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(root.join("r14-after-user-load-review-2030.cgms")).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let xmic = std::fs::read(root.join("r14-after-user-load-review-2030-xmic.bin")).unwrap();
        assert_eq!(xmic.len(), 150 * 8);
        for (i, row) in xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(i, row[0]);
            city.set_microsim_stat0(i, row[1]);
            city.set_microsim_stat1(i, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(i, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(i, u16::from_be_bytes([row[6], row[7]]));
        }

        // CGMS omits the active Mac budget book and does not hydrate all live
        // process caches. Restore them from the paired native RAM snapshot.
        let ram = std::fs::read(root.join("r14-after-user-load-review-2030.ram")).unwrap();
        assert_eq!(ram.len(), 16 * 1024 * 1024);
        let native_u32 =
            |address: usize| u32::from_be_bytes(ram[address..address + 4].try_into().unwrap());
        let a5 = native_u32(0x904) as usize;
        let at_a5 = |offset: usize| a5 + offset - 0x10000;
        let table = native_u32(at_a5(0xfd66)) as usize;
        assert!(table + 16 * 0x70 <= ram.len());
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        city.set_city_funds(native_u32(at_a5(0xefac)) as i32);
        city.name = "AutoDebt".to_owned();

        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2030,
                month: 1
            })
        );
        assert_eq!(city.city_funds(), -5_012);
        let entries = entries_for_city_for_month(&city, EngineFidelity::Mac68k, 1, true);
        let sum = |range: std::ops::Range<usize>, ytd: bool| {
            entries[range]
                .iter()
                .map(|entry| {
                    if ytd {
                        entry.year_to_date.unwrap()
                    } else {
                        entry.annual
                    }
                })
                .sum::<i64>()
        };
        assert_eq!((sum(0..3, true), sum(0..3, false)), (304, 310));
        assert_eq!((sum(3..4, true), sum(3..4, false)), (0, 0));
        assert_eq!((sum(4..5, true), sum(4..5, false)), (0, 0));
        assert_eq!((sum(5..6, true), sum(5..6, false)), (0, 0));
        assert_eq!((sum(6..7, true), sum(6..7, false)), (-100, -100));
        assert_eq!((sum(7..8, true), sum(7..8, false)), (0, 0));
        assert_eq!((sum(8..10, true), sum(8..10, false)), (-25, -25));
        assert_eq!((sum(10..16, true), sum(10..16, false)), (-17, -17));
        let cashflow = mac_cashflow_summary(&entries, i64::from(city.city_funds()));
        assert_eq!(cashflow.year_to_date, 162);
        assert_eq!(cashflow.estimated, 168);
        assert_eq!(cashflow.end_of_year_funds, -4_850);
    }

    #[test]
    #[ignore = "requires private R14 January 2031 RAM, CGMS, and XMIC captures"]
    fn mac_r14_january_2031_budget_review_matches_native_panel() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R14_BUDGET_2031_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(root.join("r14-january-2031-budget-review.cgms")).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let xmic = std::fs::read(root.join("r14-january-2031-budget-review-xmic.bin")).unwrap();
        assert_eq!(xmic.len(), 150 * 8);
        for (i, row) in xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(i, row[0]);
            city.set_microsim_stat0(i, row[1]);
            city.set_microsim_stat1(i, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(i, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(i, u16::from_be_bytes([row[6], row[7]]));
        }

        // The active Mac budget book lives outside the serialized city state.
        // Restore the live review inputs from the matching RAM capture.
        let ram = std::fs::read(root.join("r14-january-2031-budget-review.ram")).unwrap();
        assert_eq!(ram.len(), 16 * 1024 * 1024);
        let native_u32 =
            |address: usize| u32::from_be_bytes(ram[address..address + 4].try_into().unwrap());
        let a5 = native_u32(0x904) as usize;
        let at_a5 = |offset: usize| a5 + offset - 0x10000;
        let table = native_u32(at_a5(0xfd66)) as usize;
        assert!(table + 16 * 0x70 <= ram.len());
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        city.set_city_funds(native_u32(at_a5(0xefac)) as i32);
        city.name = "AutoDebt".to_owned();

        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2031,
                month: 1
            })
        );
        assert_eq!(city.city_funds(), -4_850);
        let entries = entries_for_city_for_month(&city, EngineFidelity::Mac68k, 1, true);
        let sum = |range: std::ops::Range<usize>, ytd: bool| {
            entries[range]
                .iter()
                .map(|entry| {
                    if ytd {
                        entry.year_to_date.unwrap()
                    } else {
                        entry.annual
                    }
                })
                .sum::<i64>()
        };
        assert_eq!((sum(0..3, true), sum(0..3, false)), (344, 350));
        assert_eq!((sum(3..4, true), sum(3..4, false)), (0, 0));
        assert_eq!((sum(4..5, true), sum(4..5, false)), (0, 0));
        assert_eq!((sum(5..6, true), sum(5..6, false)), (0, 0));
        assert_eq!((sum(6..7, true), sum(6..7, false)), (-100, -100));
        assert_eq!((sum(7..8, true), sum(7..8, false)), (0, 0));
        assert_eq!((sum(8..10, true), sum(8..10, false)), (-25, -25));
        assert_eq!((sum(10..16, true), sum(10..16, false)), (-17, -17));
        let cashflow = mac_cashflow_summary(&entries, i64::from(city.city_funds()));
        assert_eq!(cashflow.year_to_date, 202);
        assert_eq!(cashflow.estimated, 208);
        assert_eq!(cashflow.end_of_year_funds, -4_648);
    }

    #[test]
    #[ignore = "requires private R15 January 2011 RAM, CGMS, and XMIC captures"]
    fn mac_r15_january_2011_budget_review_matches_native_panel() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R15_BUDGET_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(root.join("jan2011-budget-entry.cgms")).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let xmic = std::fs::read(root.join("jan2011-budget-entry-xmic.bin")).unwrap();
        assert_eq!(xmic.len(), 150 * 8);
        for (i, row) in xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(i, row[0]);
            city.set_microsim_stat0(i, row[1]);
            city.set_microsim_stat1(i, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(i, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(i, u16::from_be_bytes([row[6], row[7]]));
        }

        let ram = std::fs::read(root.join("jan2011-budget-entry.ram")).unwrap();
        assert_eq!(ram.len(), 16 * 1024 * 1024);
        let native_u32 =
            |address: usize| u32::from_be_bytes(ram[address..address + 4].try_into().unwrap());
        let a5 = native_u32(0x904) as usize;
        let at_a5 = |offset: usize| a5 + offset - 0x10000;
        let table = native_u32(at_a5(0xfd66)) as usize;
        assert!(table + 16 * 0x70 <= ram.len());
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        city.set_city_funds(native_u32(at_a5(0xefac)) as i32);
        city.name = "AutoDebt".to_owned();

        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2011,
                month: 1
            })
        );
        assert_eq!(city.city_funds(), -5_815);
        let entries = entries_for_city_for_month(&city, EngineFidelity::Mac68k, 1, true);
        let sum = |range: std::ops::Range<usize>, ytd: bool| {
            entries[range]
                .iter()
                .map(|entry| {
                    if ytd {
                        entry.year_to_date.unwrap()
                    } else {
                        entry.annual
                    }
                })
                .sum::<i64>()
        };
        assert_eq!((sum(0..3, true), sum(0..3, false)), (480, 512));
        assert_eq!((sum(3..4, true), sum(3..4, false)), (0, 0));
        assert_eq!((sum(4..5, true), sum(4..5, false)), (0, 0));
        assert_eq!((sum(5..6, true), sum(5..6, false)), (-100, -100));
        assert_eq!((sum(6..7, true), sum(6..7, false)), (-100, -100));
        assert_eq!((sum(7..8, true), sum(7..8, false)), (0, 0));
        assert_eq!((sum(8..10, true), sum(8..10, false)), (-25, -25));
        assert_eq!((sum(10..16, true), sum(10..16, false)), (-23, -23));
        let cashflow = mac_cashflow_summary(&entries, i64::from(city.city_funds()));
        assert_eq!(cashflow.year_to_date, 233);
        assert_eq!(cashflow.estimated, 264);
        assert_eq!(cashflow.end_of_year_funds, -5_582);

        let mut annual_settlement = crate::app::tests::test_state(city.clone());
        annual_settlement.engine_fidelity = EngineFidelity::Mac68k;
        annual_settlement.apply_budget_year_end_settlement();
        let timeout_ram = std::fs::read(root.join("jan2011-review-timeout-return.ram")).unwrap();
        assert_eq!(timeout_ram.len(), 16 * 1024 * 1024);
        let timeout_u32 = |address: usize| {
            u32::from_be_bytes(timeout_ram[address..address + 4].try_into().unwrap())
        };
        // The RAM snapshot was taken after the event handler restored another
        // A5 context. The matching CODE 2 rows at TickCount 219991 retain the
        // live game A5 base 0x773758 for the funds field.
        let timeout_a5 = 0x0077_3758usize;
        let native_timeout_funds = timeout_u32(timeout_a5 + 0xefac - 0x10000) as i32;
        assert_eq!(native_timeout_funds, -5_583);
        assert_eq!(annual_settlement.city.city_funds(), native_timeout_funds);

        // The matching January 2010 review was closed in the same native
        // R15 session. Its next live boundary has funds -5815, a +218
        // row-by-row settlement from the January panel's -6033 balance.
        let before_snapshot = std::fs::read(root.join("jan2010-budget-entry.cgms")).unwrap();
        let mut before = crate::city::city_from_cgms_v4_for_test(&before_snapshot).unwrap();
        let before_xmic = std::fs::read(root.join("jan2010-budget-entry-xmic.bin")).unwrap();
        assert_eq!(before_xmic.len(), 150 * 8);
        for (i, row) in before_xmic.chunks_exact(8).enumerate() {
            before.set_microsim_tile_id(i, row[0]);
            before.set_microsim_stat0(i, row[1]);
            before.set_microsim_stat1(i, u16::from_be_bytes([row[2], row[3]]));
            before.set_microsim_stat2(i, u16::from_be_bytes([row[4], row[5]]));
            before.set_microsim_stat3(i, u16::from_be_bytes([row[6], row[7]]));
        }
        let before_ram = std::fs::read(root.join("jan2010-budget-entry.ram")).unwrap();
        assert_eq!(before_ram.len(), 16 * 1024 * 1024);
        let before_u32 = |address: usize| {
            u32::from_be_bytes(before_ram[address..address + 4].try_into().unwrap())
        };
        let before_a5 = before_u32(0x904) as usize;
        let before_at_a5 = |offset: usize| before_a5 + offset - 0x10000;
        let before_table = before_u32(before_at_a5(0xfd66)) as usize;
        assert!(before_table + 16 * 0x70 <= before_ram.len());
        for row in 0..16 {
            let start = before_table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = before_u32(start + offset);
            }
            before
                .set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        before.set_city_funds(before_u32(before_at_a5(0xefac)) as i32);
        let mut settlement = crate::app::tests::test_state(before);
        settlement.engine_fidelity = EngineFidelity::Mac68k;
        settlement.apply_budget_year_end_settlement();

        let after_ram = std::fs::read(root.join("feb2010-postreview-return.ram")).unwrap();
        assert_eq!(after_ram.len(), 16 * 1024 * 1024);
        let after_u32 = |address: usize| {
            u32::from_be_bytes(after_ram[address..address + 4].try_into().unwrap())
        };
        let after_a5 = after_u32(0x904) as usize;
        let native_funds = after_u32(after_a5 + 0xefac - 0x10000) as i32;
        assert_eq!(native_funds, -5_815);
        assert_eq!(settlement.city.city_funds(), native_funds);
    }

    #[test]
    #[ignore = "requires private R15 January 2012 RAM, CGMS, and XMIC captures"]
    fn mac_r15_january_2012_budget_review_matches_native_panel() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R15_BUDGET_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(root.join("jan2012-budget-entry.cgms")).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let xmic = std::fs::read(root.join("jan2012-budget-entry-xmic.bin")).unwrap();
        assert_eq!(xmic.len(), 150 * 8);
        for (i, row) in xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(i, row[0]);
            city.set_microsim_stat0(i, row[1]);
            city.set_microsim_stat1(i, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(i, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(i, u16::from_be_bytes([row[6], row[7]]));
        }

        let ram = std::fs::read(root.join("jan2012-budget-entry.ram")).unwrap();
        assert_eq!(ram.len(), 16 * 1024 * 1024);
        let native_u32 =
            |address: usize| u32::from_be_bytes(ram[address..address + 4].try_into().unwrap());
        let a5 = native_u32(0x904) as usize;
        let at_a5 = |offset: usize| a5 + offset - 0x10000;
        let table = native_u32(at_a5(0xfd66)) as usize;
        assert!(table + 16 * 0x70 <= ram.len());
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        city.set_city_funds(native_u32(at_a5(0xefac)) as i32);
        city.name = "AutoDebt".to_owned();

        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2012,
                month: 1
            })
        );
        assert_eq!(city.city_funds(), -5_583);
        let entries = entries_for_city_for_month(&city, EngineFidelity::Mac68k, 1, true);
        let sum = |range: std::ops::Range<usize>, ytd: bool| {
            entries[range]
                .iter()
                .map(|entry| {
                    if ytd {
                        entry.year_to_date.unwrap()
                    } else {
                        entry.annual
                    }
                })
                .sum::<i64>()
        };
        assert_eq!((sum(0..3, true), sum(0..3, false)), (535, 499));
        assert_eq!((sum(3..4, true), sum(3..4, false)), (0, 0));
        assert_eq!((sum(4..5, true), sum(4..5, false)), (0, 0));
        assert_eq!((sum(5..6, true), sum(5..6, false)), (-100, -100));
        assert_eq!((sum(6..7, true), sum(6..7, false)), (-100, -100));
        assert_eq!((sum(7..8, true), sum(7..8, false)), (0, 0));
        assert_eq!((sum(8..10, true), sum(8..10, false)), (-25, -25));
        assert_eq!((sum(10..16, true), sum(10..16, false)), (-23, -23));
        let cashflow = mac_cashflow_summary(&entries, i64::from(city.city_funds()));
        assert_eq!(cashflow.year_to_date, 287);
        assert_eq!(cashflow.estimated, 251);
        assert_eq!(cashflow.end_of_year_funds, -5_296);
        let mut annual_settlement = crate::app::tests::test_state(city);
        annual_settlement.engine_fidelity = EngineFidelity::Mac68k;
        annual_settlement.apply_budget_year_end_settlement();
        let return_ram = std::fs::read(root.join("jan2012-review-timeout-return.ram")).unwrap();
        assert_eq!(return_ram.len(), 16 * 1024 * 1024);
        let return_u32 = |address: usize| {
            u32::from_be_bytes(return_ram[address..address + 4].try_into().unwrap())
        };
        let return_a5 = return_u32(0x904) as usize;
        let native_funds = return_u32(return_a5 + 0xefac - 0x10000) as i32;
        assert_eq!(native_funds, -5_296);
        assert_eq!(annual_settlement.city.city_funds(), native_funds);
    }

    #[test]
    #[ignore = "requires private R15 January 2013 RAM, CGMS, and XMIC captures"]
    fn mac_r15_january_2013_budget_review_matches_native_panel() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R15_BUDGET_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(root.join("jan2013-budget-entry.cgms")).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let xmic = std::fs::read(root.join("jan2013-budget-entry-xmic.bin")).unwrap();
        assert_eq!(xmic.len(), 150 * 8);
        for (i, row) in xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(i, row[0]);
            city.set_microsim_stat0(i, row[1]);
            city.set_microsim_stat1(i, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(i, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(i, u16::from_be_bytes([row[6], row[7]]));
        }

        let ram = std::fs::read(root.join("jan2013-budget-entry.ram")).unwrap();
        assert_eq!(ram.len(), 16 * 1024 * 1024);
        let native_u32 =
            |address: usize| u32::from_be_bytes(ram[address..address + 4].try_into().unwrap());
        let a5 = native_u32(0x904) as usize;
        let at_a5 = |offset: usize| a5 + offset - 0x10000;
        let table = native_u32(at_a5(0xfd66)) as usize;
        assert!(table + 16 * 0x70 <= ram.len());
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        city.set_city_funds(native_u32(at_a5(0xefac)) as i32);
        city.name = "AutoDebt".to_owned();

        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2013,
                month: 1
            })
        );
        assert_eq!(city.city_funds(), -5_296);
        let entries = entries_for_city_for_month(&city, EngineFidelity::Mac68k, 1, true);
        let sum = |range: std::ops::Range<usize>, ytd: bool| {
            entries[range]
                .iter()
                .map(|entry| {
                    if ytd {
                        entry.year_to_date.unwrap()
                    } else {
                        entry.annual
                    }
                })
                .sum::<i64>()
        };
        assert_eq!((sum(0..3, true), sum(0..3, false)), (473, 451));
        assert_eq!((sum(3..4, true), sum(3..4, false)), (0, 0));
        assert_eq!((sum(4..5, true), sum(4..5, false)), (0, 0));
        assert_eq!((sum(5..6, true), sum(5..6, false)), (-100, -100));
        assert_eq!((sum(6..7, true), sum(6..7, false)), (-100, -100));
        assert_eq!((sum(7..8, true), sum(7..8, false)), (0, 0));
        assert_eq!((sum(8..10, true), sum(8..10, false)), (-25, -25));
        assert_eq!((sum(10..16, true), sum(10..16, false)), (-23, -23));
        let cashflow = mac_cashflow_summary(&entries, i64::from(city.city_funds()));
        assert_eq!(cashflow.year_to_date, 225);
        assert_eq!(cashflow.estimated, 203);
        assert_eq!(cashflow.end_of_year_funds, -5_071);
        let mut annual_settlement = crate::app::tests::test_state(city);
        annual_settlement.engine_fidelity = EngineFidelity::Mac68k;
        annual_settlement.apply_budget_year_end_settlement();
        let return_ram = std::fs::read(root.join("jan2013-review-timeout-return.ram")).unwrap();
        assert_eq!(return_ram.len(), 16 * 1024 * 1024);
        let return_u32 = |address: usize| {
            u32::from_be_bytes(return_ram[address..address + 4].try_into().unwrap())
        };
        let return_a5 = return_u32(0x904) as usize;
        let native_funds = return_u32(return_a5 + 0xefac - 0x10000) as i32;
        assert_eq!(native_funds, -5_071);
        assert_eq!(annual_settlement.city.city_funds(), native_funds);
    }

    #[test]
    #[ignore = "requires private R15 January 2014 RAM, CGMS, and XMIC captures"]
    fn mac_r15_january_2014_budget_review_matches_native_panel() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R15_BUDGET_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(root.join("jan2014-budget-entry.cgms")).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let xmic = std::fs::read(root.join("jan2014-budget-entry-xmic.bin")).unwrap();
        assert_eq!(xmic.len(), 150 * 8);
        for (i, row) in xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(i, row[0]);
            city.set_microsim_stat0(i, row[1]);
            city.set_microsim_stat1(i, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(i, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(i, u16::from_be_bytes([row[6], row[7]]));
        }

        let ram = std::fs::read(root.join("jan2014-budget-entry.ram")).unwrap();
        assert_eq!(ram.len(), 16 * 1024 * 1024);
        let native_u32 =
            |address: usize| u32::from_be_bytes(ram[address..address + 4].try_into().unwrap());
        let a5 = native_u32(0x904) as usize;
        let at_a5 = |offset: usize| a5 + offset - 0x10000;
        let table = native_u32(at_a5(0xfd66)) as usize;
        assert!(table + 16 * 0x70 <= ram.len());
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        city.set_city_funds(native_u32(at_a5(0xefac)) as i32);
        city.name = "AutoDebt".to_owned();

        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2014,
                month: 1
            })
        );
        assert_eq!(city.city_funds(), -5_071);
        let entries = entries_for_city_for_month(&city, EngineFidelity::Mac68k, 1, true);
        let sum = |range: std::ops::Range<usize>, ytd: bool| {
            entries[range]
                .iter()
                .map(|entry| {
                    if ytd {
                        entry.year_to_date.unwrap()
                    } else {
                        entry.annual
                    }
                })
                .sum::<i64>()
        };
        assert_eq!((sum(0..3, true), sum(0..3, false)), (483, 494));
        assert_eq!((sum(3..4, true), sum(3..4, false)), (0, 0));
        assert_eq!((sum(4..5, true), sum(4..5, false)), (0, 0));
        assert_eq!((sum(5..6, true), sum(5..6, false)), (-100, -100));
        assert_eq!((sum(6..7, true), sum(6..7, false)), (-100, -100));
        assert_eq!((sum(7..8, true), sum(7..8, false)), (0, 0));
        assert_eq!((sum(8..10, true), sum(8..10, false)), (-25, -25));
        assert_eq!((sum(10..16, true), sum(10..16, false)), (-23, -23));
        let cashflow = mac_cashflow_summary(&entries, i64::from(city.city_funds()));
        assert_eq!(cashflow.year_to_date, 235);
        assert_eq!(cashflow.estimated, 247);
        assert_eq!(cashflow.end_of_year_funds, -4_836);
        let mut annual_settlement = crate::app::tests::test_state(city);
        annual_settlement.engine_fidelity = EngineFidelity::Mac68k;
        annual_settlement.apply_budget_year_end_settlement();
        let return_ram = std::fs::read(root.join("jan2014-review-timeout-return.ram")).unwrap();
        assert_eq!(return_ram.len(), 16 * 1024 * 1024);
        let return_u32 = |address: usize| {
            u32::from_be_bytes(return_ram[address..address + 4].try_into().unwrap())
        };
        let return_a5 = return_u32(0x904) as usize;
        let native_funds = return_u32(return_a5 + 0xefac - 0x10000) as i32;
        assert_eq!(native_funds, -4_836);
        assert_eq!(annual_settlement.city.city_funds(), native_funds);
    }

    #[test]
    #[ignore = "requires private R15 January 2015 RAM, CGMS, and XMIC captures"]
    fn mac_r15_january_2015_budget_review_matches_native_panel() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R15_BUDGET_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(root.join("jan2015-budget-entry.cgms")).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let xmic = std::fs::read(root.join("jan2015-budget-entry-xmic.bin")).unwrap();
        assert_eq!(xmic.len(), 150 * 8);
        for (i, row) in xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(i, row[0]);
            city.set_microsim_stat0(i, row[1]);
            city.set_microsim_stat1(i, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(i, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(i, u16::from_be_bytes([row[6], row[7]]));
        }

        let ram = std::fs::read(root.join("jan2015-budget-entry.ram")).unwrap();
        assert_eq!(ram.len(), 16 * 1024 * 1024);
        let native_u32 =
            |address: usize| u32::from_be_bytes(ram[address..address + 4].try_into().unwrap());
        let a5 = native_u32(0x904) as usize;
        let at_a5 = |offset: usize| a5 + offset - 0x10000;
        let table = native_u32(at_a5(0xfd66)) as usize;
        assert!(table + 16 * 0x70 <= ram.len());
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        city.set_city_funds(native_u32(at_a5(0xefac)) as i32);
        city.name = "AutoDebt".to_owned();

        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2015,
                month: 1
            })
        );
        assert_eq!(city.city_funds(), -4_836);
        let entries = entries_for_city_for_month(&city, EngineFidelity::Mac68k, 1, true);
        let sum = |range: std::ops::Range<usize>, ytd: bool| {
            entries[range]
                .iter()
                .map(|entry| {
                    if ytd {
                        entry.year_to_date.unwrap()
                    } else {
                        entry.annual
                    }
                })
                .sum::<i64>()
        };
        assert_eq!((sum(0..3, true), sum(0..3, false)), (500, 485));
        assert_eq!((sum(3..4, true), sum(3..4, false)), (0, 0));
        assert_eq!((sum(4..5, true), sum(4..5, false)), (0, 0));
        assert_eq!((sum(5..6, true), sum(5..6, false)), (-100, -100));
        assert_eq!((sum(6..7, true), sum(6..7, false)), (-100, -100));
        assert_eq!((sum(7..8, true), sum(7..8, false)), (0, 0));
        assert_eq!((sum(8..10, true), sum(8..10, false)), (-25, -25));
        assert_eq!((sum(10..16, true), sum(10..16, false)), (-23, -23));
        let cashflow = mac_cashflow_summary(&entries, i64::from(city.city_funds()));
        assert_eq!(cashflow.year_to_date, 251);
        assert_eq!(cashflow.estimated, 237);
        assert_eq!(cashflow.end_of_year_funds, -4_585);
        let mut annual_settlement = crate::app::tests::test_state(city);
        annual_settlement.engine_fidelity = EngineFidelity::Mac68k;
        annual_settlement.apply_budget_year_end_settlement();
        let return_ram = std::fs::read(root.join("jan2015-review-timeout-return.ram")).unwrap();
        assert_eq!(return_ram.len(), 16 * 1024 * 1024);
        let return_u32 = |address: usize| {
            u32::from_be_bytes(return_ram[address..address + 4].try_into().unwrap())
        };
        let return_a5 = return_u32(0x904) as usize;
        let native_funds = return_u32(return_a5 + 0xefac - 0x10000) as i32;
        assert_eq!(native_funds, -4_584);
        assert_eq!(annual_settlement.city.city_funds(), native_funds);
    }

    #[test]
    #[ignore = "requires private R15 January 2016 RAM, CGMS, and XMIC captures"]
    fn mac_r15_january_2016_budget_review_matches_native_panel() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R15_BUDGET_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(root.join("jan2016-budget-entry.cgms")).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let xmic = std::fs::read(root.join("jan2016-budget-entry-xmic.bin")).unwrap();
        assert_eq!(xmic.len(), 150 * 8);
        for (i, row) in xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(i, row[0]);
            city.set_microsim_stat0(i, row[1]);
            city.set_microsim_stat1(i, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(i, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(i, u16::from_be_bytes([row[6], row[7]]));
        }

        let ram = std::fs::read(root.join("jan2016-budget-entry.ram")).unwrap();
        assert_eq!(ram.len(), 16 * 1024 * 1024);
        let native_u32 =
            |address: usize| u32::from_be_bytes(ram[address..address + 4].try_into().unwrap());
        let a5 = native_u32(0x904) as usize;
        let at_a5 = |offset: usize| a5 + offset - 0x10000;
        let table = native_u32(at_a5(0xfd66)) as usize;
        assert!(table + 16 * 0x70 <= ram.len());
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        city.set_city_funds(native_u32(at_a5(0xefac)) as i32);
        city.name = "AutoDebt".to_owned();

        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2016,
                month: 1
            })
        );
        assert_eq!(city.city_funds(), -4_584);
        let entries = entries_for_city_for_month(&city, EngineFidelity::Mac68k, 1, true);
        let sum = |range: std::ops::Range<usize>, ytd: bool| {
            entries[range]
                .iter()
                .map(|entry| {
                    if ytd {
                        entry.year_to_date.unwrap()
                    } else {
                        entry.annual
                    }
                })
                .sum::<i64>()
        };
        assert_eq!((sum(0..3, true), sum(0..3, false)), (488, 524));
        assert_eq!((sum(3..4, true), sum(3..4, false)), (0, 0));
        assert_eq!((sum(4..5, true), sum(4..5, false)), (0, 0));
        assert_eq!((sum(5..6, true), sum(5..6, false)), (-100, -100));
        assert_eq!((sum(6..7, true), sum(6..7, false)), (-100, -100));
        assert_eq!((sum(7..8, true), sum(7..8, false)), (0, 0));
        assert_eq!((sum(8..10, true), sum(8..10, false)), (-25, -25));
        assert_eq!((sum(10..16, true), sum(10..16, false)), (-23, -23));
        let cashflow = mac_cashflow_summary(&entries, i64::from(city.city_funds()));
        assert_eq!(cashflow.year_to_date, 240);
        assert_eq!(cashflow.estimated, 276);
        assert_eq!(cashflow.end_of_year_funds, -4_344);
    }

    #[test]
    #[ignore = "requires private R14 January 2032 RAM, CGMS, and XMIC captures"]
    fn mac_r14_january_2032_budget_review_matches_native_panel() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R14_BUDGET_2032_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(root.join("r14-january-2032-budget-review.cgms")).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let xmic = std::fs::read(root.join("r14-january-2032-budget-review-xmic.bin")).unwrap();
        assert_eq!(xmic.len(), 150 * 8);
        for (i, row) in xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(i, row[0]);
            city.set_microsim_stat0(i, row[1]);
            city.set_microsim_stat1(i, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(i, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(i, u16::from_be_bytes([row[6], row[7]]));
        }

        // The active Mac budget book lives outside the serialized city state.
        // Restore the live review inputs from the matching RAM capture.
        let ram = std::fs::read(root.join("r14-january-2032-budget-review.ram")).unwrap();
        assert_eq!(ram.len(), 16 * 1024 * 1024);
        let native_u32 =
            |address: usize| u32::from_be_bytes(ram[address..address + 4].try_into().unwrap());
        let a5 = native_u32(0x904) as usize;
        let at_a5 = |offset: usize| a5 + offset - 0x10000;
        let table = native_u32(at_a5(0xfd66)) as usize;
        assert!(table + 16 * 0x70 <= ram.len());
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        city.set_city_funds(native_u32(at_a5(0xefac)) as i32);
        city.name = "AutoDebt".to_owned();

        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2032,
                month: 1
            })
        );
        assert_eq!(city.city_funds(), -4_648);
        let entries = entries_for_city_for_month(&city, EngineFidelity::Mac68k, 1, true);
        let sum = |range: std::ops::Range<usize>, ytd: bool| {
            entries[range]
                .iter()
                .map(|entry| {
                    if ytd {
                        entry.year_to_date.unwrap()
                    } else {
                        entry.annual
                    }
                })
                .sum::<i64>()
        };
        assert_eq!((sum(0..3, true), sum(0..3, false)), (305, 317));
        assert_eq!((sum(3..4, true), sum(3..4, false)), (0, 0));
        assert_eq!((sum(4..5, true), sum(4..5, false)), (0, 0));
        assert_eq!((sum(5..6, true), sum(5..6, false)), (0, 0));
        assert_eq!((sum(6..7, true), sum(6..7, false)), (-100, -100));
        assert_eq!((sum(7..8, true), sum(7..8, false)), (0, 0));
        assert_eq!((sum(8..10, true), sum(8..10, false)), (-25, -25));
        assert_eq!((sum(10..16, true), sum(10..16, false)), (-17, -17));
        let cashflow = mac_cashflow_summary(&entries, i64::from(city.city_funds()));
        assert_eq!(cashflow.year_to_date, 163);
        assert_eq!(cashflow.estimated, 175);
        assert_eq!(cashflow.end_of_year_funds, -4_485);
    }

    #[test]
    #[ignore = "requires private R14 January 2038 RAM, CGMS, and XMIC captures"]
    fn mac_r14_january_2038_budget_review_matches_native_panel() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R14_BUDGET_2038_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(root.join("r14-current-budget-review.cgms")).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let xmic = std::fs::read(root.join("r14-current-budget-review-xmic.bin")).unwrap();
        assert_eq!(xmic.len(), 150 * 8);
        for (i, row) in xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(i, row[0]);
            city.set_microsim_stat0(i, row[1]);
            city.set_microsim_stat1(i, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(i, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(i, u16::from_be_bytes([row[6], row[7]]));
        }

        let ram = std::fs::read(root.join("r14-current-budget-review.ram")).unwrap();
        assert_eq!(ram.len(), 16 * 1024 * 1024);
        let native_u32 =
            |address: usize| u32::from_be_bytes(ram[address..address + 4].try_into().unwrap());
        let a5 = native_u32(0x904) as usize;
        let at_a5 = |offset: usize| a5 + offset - 0x10000;
        let table = native_u32(at_a5(0xfd66)) as usize;
        assert!(table + 16 * 0x70 <= ram.len());
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        city.set_city_funds(native_u32(at_a5(0xefac)) as i32);
        city.name = "AutoDebt".to_owned();

        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2038,
                month: 1
            })
        );
        assert_eq!(city.city_funds(), -3_657);
        let entries = entries_for_city_for_month(&city, EngineFidelity::Mac68k, 1, true);
        let sum = |range: std::ops::Range<usize>, ytd: bool| {
            entries[range]
                .iter()
                .map(|entry| {
                    if ytd {
                        entry.year_to_date.unwrap()
                    } else {
                        entry.annual
                    }
                })
                .sum::<i64>()
        };
        assert_eq!((sum(0..3, true), sum(0..3, false)), (244, 214));
        assert_eq!((sum(3..4, true), sum(3..4, false)), (0, 0));
        assert_eq!((sum(4..5, true), sum(4..5, false)), (0, 0));
        assert_eq!((sum(5..6, true), sum(5..6, false)), (0, 0));
        assert_eq!((sum(6..7, true), sum(6..7, false)), (-100, -100));
        assert_eq!((sum(7..8, true), sum(7..8, false)), (0, 0));
        assert_eq!((sum(8..10, true), sum(8..10, false)), (-25, -25));
        assert_eq!((sum(10..16, true), sum(10..16, false)), (-17, -17));
        let cashflow = mac_cashflow_summary(&entries, i64::from(city.city_funds()));
        assert_eq!(cashflow.year_to_date, 103);
        assert_eq!(cashflow.estimated, 73);
        assert_eq!(cashflow.end_of_year_funds, -3_554);
    }

    #[test]
    #[ignore = "requires private R14 January 2043 RAM, CGMS, and XMIC captures"]
    fn mac_r14_january_2043_budget_review_matches_native_panel() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R14_BUDGET_2043_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(root.join("r14-january-2043-budget-review.cgms")).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let xmic = std::fs::read(root.join("r14-january-2043-budget-review-xmic.bin")).unwrap();
        assert_eq!(xmic.len(), 150 * 8);
        for (i, row) in xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(i, row[0]);
            city.set_microsim_stat0(i, row[1]);
            city.set_microsim_stat1(i, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(i, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(i, u16::from_be_bytes([row[6], row[7]]));
        }

        let ram = std::fs::read(root.join("r14-january-2043-budget-review.ram")).unwrap();
        assert_eq!(ram.len(), 16 * 1024 * 1024);
        let native_u32 =
            |address: usize| u32::from_be_bytes(ram[address..address + 4].try_into().unwrap());
        let a5 = native_u32(0x904) as usize;
        let at_a5 = |offset: usize| a5 + offset - 0x10000;
        let table = native_u32(at_a5(0xfd66)) as usize;
        assert!(table + 16 * 0x70 <= ram.len());
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        city.set_city_funds(native_u32(at_a5(0xefac)) as i32);
        city.name = "AutoDebt".to_owned();

        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2043,
                month: 1
            })
        );
        assert_eq!(city.city_funds(), -3_534);
        let entries = entries_for_city_for_month(&city, EngineFidelity::Mac68k, 1, true);
        let sum = |range: std::ops::Range<usize>, ytd: bool| {
            entries[range]
                .iter()
                .map(|entry| {
                    if ytd {
                        entry.year_to_date.unwrap()
                    } else {
                        entry.annual
                    }
                })
                .sum::<i64>()
        };
        assert_eq!((sum(0..3, true), sum(0..3, false)), (37, 18));
        assert_eq!((sum(3..4, true), sum(3..4, false)), (0, 0));
        assert_eq!((sum(4..5, true), sum(4..5, false)), (0, 0));
        assert_eq!((sum(5..6, true), sum(5..6, false)), (0, 0));
        assert_eq!((sum(6..7, true), sum(6..7, false)), (-100, -100));
        assert_eq!((sum(7..8, true), sum(7..8, false)), (0, 0));
        assert_eq!((sum(8..10, true), sum(8..10, false)), (-25, -25));
        assert_eq!((sum(10..16, true), sum(10..16, false)), (-17, -17));
        let cashflow = mac_cashflow_summary(&entries, i64::from(city.city_funds()));
        assert_eq!(cashflow.year_to_date, -104);
        assert_eq!(cashflow.estimated, -122);
        assert_eq!(cashflow.end_of_year_funds, -3_638);
    }

    #[test]
    #[ignore = "requires private R14 January 2044 RAM, CGMS, and XMIC captures"]
    fn mac_r14_january_2044_budget_review_matches_native_panel() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R14_BUDGET_2044_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(root.join("r14-january-2044-budget-review.cgms")).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let xmic = std::fs::read(root.join("r14-january-2044-budget-review-xmic.bin")).unwrap();
        assert_eq!(xmic.len(), 150 * 8);
        for (i, row) in xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(i, row[0]);
            city.set_microsim_stat0(i, row[1]);
            city.set_microsim_stat1(i, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(i, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(i, u16::from_be_bytes([row[6], row[7]]));
        }

        let ram = std::fs::read(root.join("r14-january-2044-budget-review.ram")).unwrap();
        assert_eq!(ram.len(), 16 * 1024 * 1024);
        let native_u32 =
            |address: usize| u32::from_be_bytes(ram[address..address + 4].try_into().unwrap());
        let a5 = native_u32(0x904) as usize;
        let at_a5 = |offset: usize| a5 + offset - 0x10000;
        let table = native_u32(at_a5(0xfd66)) as usize;
        assert!(table + 16 * 0x70 <= ram.len());
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        city.set_city_funds(native_u32(at_a5(0xefac)) as i32);
        city.name = "AutoDebt".to_owned();

        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2044,
                month: 1
            })
        );
        assert_eq!(city.city_funds(), -3_639);
        let entries = entries_for_city_for_month(&city, EngineFidelity::Mac68k, 1, true);
        let sum = |range: std::ops::Range<usize>, ytd: bool| {
            entries[range]
                .iter()
                .map(|entry| {
                    if ytd {
                        entry.year_to_date.unwrap()
                    } else {
                        entry.annual
                    }
                })
                .sum::<i64>()
        };
        assert_eq!((sum(0..3, true), sum(0..3, false)), (16, 6));
        assert_eq!((sum(3..4, true), sum(3..4, false)), (0, 0));
        assert_eq!((sum(4..5, true), sum(4..5, false)), (0, 0));
        assert_eq!((sum(5..6, true), sum(5..6, false)), (0, 0));
        assert_eq!((sum(6..7, true), sum(6..7, false)), (-100, -100));
        assert_eq!((sum(7..8, true), sum(7..8, false)), (0, 0));
        assert_eq!((sum(8..10, true), sum(8..10, false)), (-25, -25));
        assert_eq!((sum(10..16, true), sum(10..16, false)), (-17, -17));
        assert_eq!(sum(0..BUDGET_TOTAL_COUNT, true), -126);
        let cashflow = mac_cashflow_summary(&entries, i64::from(city.city_funds()));
        assert_eq!(cashflow.year_to_date, -125);
        assert_eq!(cashflow.estimated, -134);
        assert_eq!(cashflow.end_of_year_funds, -3_764);

        // The native settlement is a row-by-row calculation; the panel's
        // aggregate YTD cashflow drops one additional fraction when it sums
        // the already-divided row totals. The captured after-Done funds are
        // therefore one dollar below the panel projection.
        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        state.apply_budget_year_end_settlement();
        assert_eq!(state.city.city_funds(), -3_765);
    }

    #[test]
    #[ignore = "requires private R14 January 2045 RAM, CGMS, and XMIC captures"]
    fn mac_r14_january_2045_budget_review_matches_native_panel() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R14_BUDGET_2045_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(root.join("r14-january-2045-budget-review.cgms")).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let xmic = std::fs::read(root.join("r14-january-2045-budget-review-xmic.bin")).unwrap();
        assert_eq!(xmic.len(), 150 * 8);
        for (i, row) in xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(i, row[0]);
            city.set_microsim_stat0(i, row[1]);
            city.set_microsim_stat1(i, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(i, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(i, u16::from_be_bytes([row[6], row[7]]));
        }

        let ram = std::fs::read(root.join("r14-january-2045-budget-review.ram")).unwrap();
        assert_eq!(ram.len(), 16 * 1024 * 1024);
        let native_u32 =
            |address: usize| u32::from_be_bytes(ram[address..address + 4].try_into().unwrap());
        let a5 = native_u32(0x904) as usize;
        let at_a5 = |offset: usize| a5 + offset - 0x10000;
        let table = native_u32(at_a5(0xfd66)) as usize;
        assert!(table + 16 * 0x70 <= ram.len());
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        city.set_city_funds(native_u32(at_a5(0xefac)) as i32);
        city.name = "AutoDebt".to_owned();

        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2045,
                month: 1
            })
        );
        assert_eq!(city.city_funds(), -3_765);
        let entries = entries_for_city_for_month(&city, EngineFidelity::Mac68k, 1, true);
        let sum = |range: std::ops::Range<usize>, ytd: bool| {
            entries[range]
                .iter()
                .map(|entry| {
                    if ytd {
                        entry.year_to_date.unwrap()
                    } else {
                        entry.annual
                    }
                })
                .sum::<i64>()
        };
        assert_eq!((sum(0..3, true), sum(0..3, false)), (4, 2));
        assert_eq!((sum(3..4, true), sum(3..4, false)), (0, 0));
        assert_eq!((sum(4..5, true), sum(4..5, false)), (0, 0));
        assert_eq!((sum(5..6, true), sum(5..6, false)), (0, 0));
        assert_eq!((sum(6..7, true), sum(6..7, false)), (-100, -100));
        assert_eq!((sum(7..8, true), sum(7..8, false)), (0, 0));
        assert_eq!((sum(8..10, true), sum(8..10, false)), (-25, -25));
        assert_eq!((sum(10..16, true), sum(10..16, false)), (-17, -17));
        assert_eq!(sum(0..BUDGET_TOTAL_COUNT, true), -138);
        let cashflow = mac_cashflow_summary(&entries, i64::from(city.city_funds()));
        assert_eq!(cashflow.year_to_date, -137);
        assert_eq!(cashflow.estimated, -139);
        assert_eq!(cashflow.end_of_year_funds, -3_902);

        // The native settlement is a row-by-row calculation; the panel's
        // aggregate YTD cashflow drops one additional fraction when it sums
        // the already-divided row totals. The captured after-Done funds are
        // therefore one dollar below the panel projection.
        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        state.apply_budget_year_end_settlement();
        assert_eq!(state.city.city_funds(), -3_903);
    }

    #[test]
    #[ignore = "requires private R14 January 2046 RAM, CGMS, and XMIC captures"]
    fn mac_r14_january_2046_budget_review_matches_native_panel() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R14_BUDGET_2046_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(root.join("r14-january-2046-budget-review.cgms")).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let xmic = std::fs::read(root.join("r14-january-2046-budget-review-xmic.bin")).unwrap();
        assert_eq!(xmic.len(), 150 * 8);
        for (i, row) in xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(i, row[0]);
            city.set_microsim_stat0(i, row[1]);
            city.set_microsim_stat1(i, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(i, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(i, u16::from_be_bytes([row[6], row[7]]));
        }

        let ram = std::fs::read(root.join("r14-january-2046-budget-review.ram")).unwrap();
        assert_eq!(ram.len(), 16 * 1024 * 1024);
        let native_u32 =
            |address: usize| u32::from_be_bytes(ram[address..address + 4].try_into().unwrap());
        let a5 = native_u32(0x904) as usize;
        let at_a5 = |offset: usize| a5 + offset - 0x10000;
        let table = native_u32(at_a5(0xfd66)) as usize;
        assert!(table + 16 * 0x70 <= ram.len());
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        city.set_city_funds(native_u32(at_a5(0xefac)) as i32);
        city.name = "AutoDebt".to_owned();

        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2046,
                month: 1
            })
        );
        assert_eq!(city.city_funds(), -3_903);
        let entries = entries_for_city_for_month(&city, EngineFidelity::Mac68k, 1, true);
        let sum = |range: std::ops::Range<usize>, ytd: bool| {
            entries[range]
                .iter()
                .map(|entry| {
                    if ytd {
                        entry.year_to_date.unwrap()
                    } else {
                        entry.annual
                    }
                })
                .sum::<i64>()
        };
        assert_eq!((sum(0..3, true), sum(0..3, false)), (1, 0));
        assert_eq!((sum(3..4, true), sum(3..4, false)), (0, 0));
        assert_eq!((sum(4..5, true), sum(4..5, false)), (0, 0));
        assert_eq!((sum(5..6, true), sum(5..6, false)), (0, 0));
        assert_eq!((sum(6..7, true), sum(6..7, false)), (-100, -100));
        assert_eq!((sum(7..8, true), sum(7..8, false)), (0, 0));
        assert_eq!((sum(8..10, true), sum(8..10, false)), (-25, -25));
        assert_eq!((sum(10..16, true), sum(10..16, false)), (-17, -17));
        assert_eq!(sum(0..BUDGET_TOTAL_COUNT, true), -141);
        let cashflow = mac_cashflow_summary(&entries, i64::from(city.city_funds()));
        assert_eq!(cashflow.year_to_date, -140);
        assert_eq!(cashflow.estimated, -141);
        assert_eq!(cashflow.end_of_year_funds, -4_043);

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        state.apply_budget_year_end_settlement();
        assert_eq!(state.city.city_funds(), -4_044);
    }

    #[test]
    #[ignore = "requires private R14 January 2047 RAM, CGMS, and XMIC captures"]
    fn mac_r14_january_2047_budget_review_matches_native_panel() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R14_BUDGET_2047_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(root.join("r14-january-2047-budget-review.cgms")).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let xmic = std::fs::read(root.join("r14-january-2047-budget-review-xmic.bin")).unwrap();
        assert_eq!(xmic.len(), 150 * 8);
        for (i, row) in xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(i, row[0]);
            city.set_microsim_stat0(i, row[1]);
            city.set_microsim_stat1(i, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(i, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(i, u16::from_be_bytes([row[6], row[7]]));
        }

        let ram = std::fs::read(root.join("r14-january-2047-budget-review.ram")).unwrap();
        assert_eq!(ram.len(), 16 * 1024 * 1024);
        let native_u32 =
            |address: usize| u32::from_be_bytes(ram[address..address + 4].try_into().unwrap());
        let a5 = native_u32(0x904) as usize;
        let at_a5 = |offset: usize| a5 + offset - 0x10000;
        let table = native_u32(at_a5(0xfd66)) as usize;
        assert!(table + 16 * 0x70 <= ram.len());
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        city.set_city_funds(native_u32(at_a5(0xefac)) as i32);
        city.name = "AutoDebt".to_owned();

        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2047,
                month: 1
            })
        );
        assert_eq!(city.city_funds(), -4_044);
        let entries = entries_for_city_for_month(&city, EngineFidelity::Mac68k, 1, true);
        let sum = |range: std::ops::Range<usize>, ytd: bool| {
            entries[range]
                .iter()
                .map(|entry| {
                    if ytd {
                        entry.year_to_date.unwrap()
                    } else {
                        entry.annual
                    }
                })
                .sum::<i64>()
        };
        assert_eq!((sum(0..3, true), sum(0..3, false)), (0, 0));
        assert_eq!((sum(3..4, true), sum(3..4, false)), (0, 0));
        assert_eq!((sum(4..5, true), sum(4..5, false)), (0, 0));
        assert_eq!((sum(5..6, true), sum(5..6, false)), (0, 0));
        assert_eq!((sum(6..7, true), sum(6..7, false)), (-100, -100));
        assert_eq!((sum(7..8, true), sum(7..8, false)), (0, 0));
        assert_eq!((sum(8..10, true), sum(8..10, false)), (-25, -25));
        assert_eq!((sum(10..16, true), sum(10..16, false)), (-17, -17));
        assert_eq!(sum(0..BUDGET_TOTAL_COUNT, true), -142);
        let cashflow = mac_cashflow_summary(&entries, i64::from(city.city_funds()));
        assert_eq!(cashflow.year_to_date, -141);
        assert_eq!(cashflow.estimated, -141);
        assert_eq!(cashflow.end_of_year_funds, -4_185);
        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        state.apply_budget_year_end_settlement();
        assert_eq!(state.city.city_funds(), -4_186);
    }

    #[test]
    #[ignore = "requires private R14 January 2150 RAM, CGMS, and XMIC captures"]
    fn mac_r14_january_2150_budget_review_matches_native_panel() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R14_BUDGET_2150_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(root.join("r14-january-2150-budget-review.cgms")).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let xmic = std::fs::read(root.join("r14-january-2150-budget-review-xmic.bin")).unwrap();
        assert_eq!(xmic.len(), 150 * 8);
        for (i, row) in xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(i, row[0]);
            city.set_microsim_stat0(i, row[1]);
            city.set_microsim_stat1(i, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(i, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(i, u16::from_be_bytes([row[6], row[7]]));
        }

        let ram = std::fs::read(root.join("r14-january-2150-budget-review-20261124.ram")).unwrap();
        assert_eq!(ram.len(), 16 * 1024 * 1024);
        let native_u32 =
            |address: usize| u32::from_be_bytes(ram[address..address + 4].try_into().unwrap());
        let a5 = native_u32(0x904) as usize;
        let at_a5 = |offset: usize| a5 + offset - 0x10000;
        let table = native_u32(at_a5(0xfd66)) as usize;
        assert!(table + 16 * 0x70 <= ram.len());
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        city.set_city_funds(native_u32(at_a5(0xefac)) as i32);
        city.name = "AutoDebt".to_owned();

        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2150,
                month: 1
            })
        );
        assert_eq!(city.city_funds(), -17_459);
        let entries = entries_for_city_for_month(&city, EngineFidelity::Mac68k, 1, true);
        let sum = |range: std::ops::Range<usize>, ytd: bool| {
            entries[range]
                .iter()
                .map(|entry| {
                    if ytd {
                        entry.year_to_date.unwrap()
                    } else {
                        entry.annual
                    }
                })
                .sum::<i64>()
        };
        assert_eq!((sum(0..3, true), sum(0..3, false)), (0, 0));
        assert_eq!((sum(3..4, true), sum(3..4, false)), (0, 0));
        assert_eq!((sum(4..5, true), sum(4..5, false)), (0, 0));
        assert_eq!((sum(5..6, true), sum(5..6, false)), (0, 0));
        assert_eq!((sum(6..7, true), sum(6..7, false)), (0, 0));
        assert_eq!((sum(7..8, true), sum(7..8, false)), (0, 0));
        assert_eq!((sum(8..10, true), sum(8..10, false)), (0, 0));
        assert_eq!((sum(10..16, true), sum(10..16, false)), (-5, -5));
        assert_eq!(sum(0..BUDGET_TOTAL_COUNT, true), -5);
        let cashflow = mac_cashflow_summary(&entries, i64::from(city.city_funds()));
        assert_eq!(cashflow.year_to_date, -5);
        assert_eq!(cashflow.estimated, -5);
        assert_eq!(cashflow.end_of_year_funds, -17_464);

        let annual_entry =
            std::fs::read(root.join("code3-export162-entry-age75000-tick2295719.ram")).unwrap();
        assert_eq!(annual_entry.len(), 16 * 1024 * 1024);
        let entry_a5 = u32::from_be_bytes(annual_entry[0x904..0x908].try_into().unwrap()) as usize;
        let funds_offset = entry_a5 + 0xefac - 0x10000;
        let native_funds = u32::from_be_bytes(
            annual_entry[funds_offset..funds_offset + 4]
                .try_into()
                .unwrap(),
        ) as i32;
        assert_eq!(native_funds, -17_464);
        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        state.apply_budget_year_end_settlement();
        assert_eq!(state.city.city_funds(), native_funds);
    }

    #[test]
    #[ignore = "requires private R14 January 2048 CODE 3 export-162 boundary captures"]
    fn mac_r14_january_2048_code3_annual_xmic_matches_native_worker() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R14_CODE3_2048_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(
            root.join("r14-january-code3-export162-entry-age44400-tick634349-budget-review.cgms"),
        )
        .unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let entry_xmic =
            std::fs::read(root.join(
                "r14-january-code3-export162-entry-age44400-tick634349-budget-review-xmic.bin",
            ))
            .unwrap();
        assert_eq!(entry_xmic.len(), 150 * 8);
        for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(slot, row[0]);
            city.set_microsim_stat0(slot, row[1]);
            city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
        }
        let entry_ram =
            std::fs::read(root.join("code3-export162-entry-age44400-tick634349.ram")).unwrap();
        assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
        let native_u32 = |address: usize| {
            u32::from_be_bytes(entry_ram[address..address + 4].try_into().unwrap())
        };
        let a5 = native_u32(0x904) as usize;
        let table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2048,
                month: 1
            })
        );

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        assert_eq!(state.city.microsim_at(11).unwrap().tile_id, 0xd3);
        // The native CODE 3 return copies each live transit accumulator into
        // its XMIC stat3 before clearing it. All three captured return values
        // are zero; the CGMS projection otherwise retains stale older values.
        for mode in 0..3 {
            state.city.set_mac_transit_accumulator(mode, 0);
        }
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(0x2fb8_0475);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0xc6d3_9797);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(0x7b12);
        let funding =
            std::array::from_fn(|row| mac_budget_service_funding_raw_for_city(&state.city, row));
        assert_eq!(funding, [100; 5]);
        let tax_rates =
            std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
        state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

        assert_eq!(state.mac_process_rng.seed(), 0x49ab_e00b);
        assert_eq!(state.mac_game_rng.state(), 0xc6d3_9797);
        assert_eq!(state.mac_app_lfsr.state(), 0xf624);
        let native_xmic =
            std::fs::read(root.join(
                "r14-january-code3-export162-return-age44400-tick634352-budget-review-xmic.bin",
            ))
            .unwrap();
        assert_eq!(native_xmic.len(), 150 * 8);
        for slot in 0..150 {
            let row = state.city.microsim_at(slot).unwrap();
            let citygame_row = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            assert_eq!(
                &citygame_row,
                &native_xmic[slot * 8..slot * 8 + 8],
                "annual CODE 3 export-162 XMIC slot {slot}"
            );
        }
    }

    #[test]
    #[ignore = "requires private R20 Flint January 1975 CODE 3 export-162 boundary captures"]
    fn mac_r20_flint_january_1975_code3_annual_xmic_matches_native_worker() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R20_FLINT_CODE3_CAPTURE_DIR").unwrap(),
        );
        let stem = |role: &str| format!("r20-live-inputs-code3-export162-{role}-age22500-tick5746");
        // The private extractor overlays live entry-state crime and transit
        // accumulators onto the saved-city MISC. These fields have advanced
        // since the source Flint save, and CODE 3 consumes/clears the transits.
        let snapshot = std::fs::read(root.join(format!("{}.cgms", stem("entry")))).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let entry_xmic = std::fs::read(root.join(format!("{}-xmic.bin", stem("entry")))).unwrap();
        assert_eq!(entry_xmic.len(), 150 * 8);
        for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(slot, row[0]);
            city.set_microsim_stat0(slot, row[1]);
            city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
        }

        let entry_ram =
            std::fs::read(root.join("code3-export162-entry-age22500-tick5746.ram")).unwrap();
        assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
        let native_u32 = |address: usize| {
            u32::from_be_bytes(entry_ram[address..address + 4].try_into().unwrap())
        };
        let a5 = native_u32(0x904) as usize;
        let table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 1975,
                month: 1
            })
        );
        assert_eq!(city.microsim_at(53).unwrap().tile_id, 0xdb);

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(0x7198_74de);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0xbd87_efc5);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(0xc867);
        let funding =
            std::array::from_fn(|row| mac_budget_service_funding_raw_for_city(&state.city, row));
        let tax_rates =
            std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
        state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

        assert_eq!(state.mac_process_rng.seed(), 0x3ffa_8d0e);
        assert_eq!(state.mac_game_rng.state(), 0xbd87_efc5);
        assert_eq!(state.mac_app_lfsr.state(), 0x8b3b);
        let native_xmic = std::fs::read(root.join(format!("{}-xmic.bin", stem("return")))).unwrap();
        assert_eq!(native_xmic.len(), 150 * 8);
        for slot in 0..150 {
            let row = state.city.microsim_at(slot).unwrap();
            let citygame_row = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            assert_eq!(
                &citygame_row,
                &native_xmic[slot * 8..slot * 8 + 8],
                "Flint annual CODE 3 export-162 XMIC slot {slot}"
            );
        }
    }

    #[test]
    #[ignore = "requires private R20 Flint January 1976 CODE 3 export-162 boundary captures"]
    fn mac_r20_flint_january_1976_code3_annual_xmic_matches_native_worker() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R20_FLINT_CODE3_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(
            root.join("r20-live-inputs-code3-export162-entry-age22800-tick18397.cgms"),
        )
        .unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let entry_xmic = std::fs::read(
            root.join("r20-live-inputs-code3-export162-entry-age22800-tick18397-xmic.bin"),
        )
        .unwrap();
        assert_eq!(entry_xmic.len(), 150 * 8);
        for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(slot, row[0]);
            city.set_microsim_stat0(slot, row[1]);
            city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
        }

        let entry_ram =
            std::fs::read(root.join("code3-export162-entry-age22800-tick18397.ram")).unwrap();
        assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
        let native_u32 = |address: usize| {
            u32::from_be_bytes(entry_ram[address..address + 4].try_into().unwrap())
        };
        let a5 = native_u32(0x904) as usize;
        let power_summary = native_u32(a5 + 0xf00a - 0x10000);
        city.set_mac_power_service_summary(power_summary);
        let table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        assert_eq!(city.mac_state_misc_u32_at(0x2c), Some(4_163));
        assert_eq!(city.mac_state_misc_u32_at(0x1038), Some(73));
        assert_eq!(city.mac_police_coverage_gate(), 0);
        city.set_saved_date(crate::city::CityDate {
            year: 1976,
            month: 1,
        });
        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 1976,
                month: 1
            })
        );

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(0x0e95_a5c8);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0xe629_1f75);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(0x91b5);
        let funding =
            std::array::from_fn(|row| mac_budget_service_funding_raw_for_city(&state.city, row));
        let tax_rates =
            std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
        state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

        assert_eq!(state.mac_process_rng.seed(), 0x0b5b_3b07);
        assert_eq!(state.mac_game_rng.state(), 0xe629_1f75);
        assert_eq!(state.mac_app_lfsr.state(), 0x389f);
        let native_xmic = std::fs::read(
            root.join("r20-live-inputs-code3-export162-return-age22800-tick18398-xmic.bin"),
        )
        .unwrap();
        assert_eq!(native_xmic.len(), 150 * 8);
        for slot in 0..150 {
            let row = state.city.microsim_at(slot).unwrap();
            let citygame_row = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            assert_eq!(
                &citygame_row,
                &native_xmic[slot * 8..slot * 8 + 8],
                "Flint January 1976 CODE 3 XMIC slot {slot}"
            );
        }
    }

    fn assert_mac_r19_annual_xmic_boundary(
        root: &std::path::Path,
        age: u32,
        year: u16,
        entry_tick: u32,
        entry_quickdraw: u32,
        entry_lfsr: u16,
        return_quickdraw: u32,
        return_lfsr: u16,
    ) {
        let stem = format!("r19-age{age}-code3");
        let mut city = crate::city::city_from_cgms_v4_for_test(
            &std::fs::read(root.join(format!("{stem}-entry.cgms"))).unwrap(),
        )
        .unwrap();
        let entry_xmic = std::fs::read(root.join(format!("{stem}-entry-xmic.bin"))).unwrap();
        assert_eq!(entry_xmic.len(), 150 * 8);
        for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(slot, row[0]);
            city.set_microsim_stat0(slot, row[1]);
            city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
        }

        let entry_ram = std::fs::read(root.join(format!(
            "qd-pointer-v2-code3-export162-entry-age{age}-tick{entry_tick}.ram"
        )))
        .unwrap();
        assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
        let native_u32 = |address: usize| {
            u32::from_be_bytes(entry_ram[address..address + 4].try_into().unwrap())
        };
        let a5 = native_u32(0x904) as usize;
        city.set_mac_power_service_summary(native_u32(a5 + 0xf00a - 0x10000));
        let budget_table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
        for row in 0..16 {
            let start = budget_table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            for field in 3..BUDGET_SERVICE_MISC_STRIDE {
                values[field] = native_u32(start + (field - 3) * 4);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        city.set_saved_date(crate::city::CityDate { year, month: 1 });

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(entry_quickdraw);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0x35fd_f4f1);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(entry_lfsr);
        let funding =
            std::array::from_fn(|row| mac_budget_service_funding_raw_for_city(&state.city, row));
        let tax_rates =
            std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
        state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

        assert_eq!(state.mac_process_rng.seed(), return_quickdraw);
        assert_eq!(state.mac_game_rng.state(), 0x35fd_f4f1);
        assert_eq!(state.mac_app_lfsr.state(), return_lfsr);
        let expected_xmic = std::fs::read(root.join(format!("{stem}-return-xmic.bin"))).unwrap();
        assert_eq!(expected_xmic.len(), 150 * 8);
        let mut mismatches = Vec::new();
        for slot in 0..150 {
            let row = state.city.microsim_at(slot).unwrap();
            let actual = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            let expected = &expected_xmic[slot * 8..slot * 8 + 8];
            if actual != expected {
                mismatches.push(format!(
                    "slot {slot} tile={} actual={} expected={}",
                    actual[0],
                    actual
                        .iter()
                        .map(|byte| format!("{byte:02x}"))
                        .collect::<String>(),
                    expected
                        .iter()
                        .map(|byte| format!("{byte:02x}"))
                        .collect::<String>()
                ));
            }
        }
        assert!(
            mismatches.is_empty(),
            "R19 AutoDebt January {year} CODE 3 XMIC mismatches:\n{}",
            mismatches.join("\n")
        );

        let native_return = crate::city::city_from_cgms_v4_for_test(
            &std::fs::read(root.join(format!("{stem}-return.cgms"))).unwrap(),
        )
        .unwrap();
        let actual_cgms = crate::city::cgms_v4_from_city_for_test(&state.city).unwrap();
        let native_cgms = crate::city::cgms_v4_from_city_for_test(&native_return).unwrap();
        assert_eq!(
            &actual_cgms[..20 + 12 * 128 * 128],
            &native_cgms[..20 + 12 * 128 * 128],
            "R19 January {year} CODE 3 map planes"
        );
        let misc_start = 20 + 12 * 128 * 128;
        let xthg_start = misc_start + 1_200 * 4;
        assert_eq!(
            &actual_cgms[misc_start..xthg_start],
            &native_cgms[misc_start..xthg_start],
            "R19 January {year} CODE 3 MISC"
        );
        assert_eq!(
            &actual_cgms[xthg_start..],
            &native_cgms[xthg_start..],
            "R19 January {year} CODE 3 XTHG"
        );

        let save_path = std::env::temp_dir().join(format!(
            "citygame-r19-annual-code3-{year}-{}.city",
            std::process::id()
        ));
        state.city.save(&save_path).unwrap();
        let reloaded = City::load(&save_path).unwrap();
        std::fs::remove_file(&save_path).unwrap();
        assert_eq!(reloaded.kind, CityFileKind::MacCity);
        for slot in 0..150 {
            let row = reloaded.microsim_at(slot).expect("reloaded XMIC row");
            let actual = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            assert_eq!(
                &actual,
                &expected_xmic[slot * 8..slot * 8 + 8],
                "R19 January {year} XMIC after CityGame save/reload, slot {slot}"
            );
        }
        let reloaded_cgms = crate::city::cgms_v4_from_city_for_test(&reloaded).unwrap();
        assert_eq!(
            &reloaded_cgms[..20 + 12 * 128 * 128],
            &native_cgms[..20 + 12 * 128 * 128],
            "R19 January {year} map planes after CityGame save/reload"
        );
        assert_eq!(
            &reloaded_cgms[misc_start..xthg_start],
            &native_cgms[misc_start..xthg_start],
            "R19 January {year} MISC after CityGame save/reload"
        );
        assert_eq!(
            &reloaded_cgms[xthg_start..],
            &native_cgms[xthg_start..],
            "R19 January {year} XTHG after CityGame save/reload"
        );
    }

    #[test]
    #[ignore = "requires private R19 AutoDebt age-32100 through age-33600 CODE 3 export-162 captures"]
    fn mac_r19_autodebt_annual_code3_xmic_matches_native_workers_2007_2012() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R19_AGE32100_CODE3_DIR")
                .expect("CITYGAME_MAC_R19_AGE32100_CODE3_DIR must point to R19 annual fixtures"),
        );
        assert_mac_r19_annual_xmic_boundary(
            &root,
            32100,
            2007,
            161_782,
            0x0f14_1a78,
            0x2b7f,
            0x0021_c250,
            0x56fe,
        );
        assert_mac_r19_annual_xmic_boundary(
            &root,
            32400,
            2008,
            170_831,
            0x203b_313e,
            0xa470,
            0x244c_4a83,
            0x5315,
        );
        assert_mac_r19_annual_xmic_boundary(
            &root,
            32700,
            2009,
            179_706,
            0x0277_5fd1,
            0xf149,
            0x726e_6f44,
            0xf967,
        );
        assert_mac_r19_annual_xmic_boundary(
            &root,
            33000,
            2010,
            188_582,
            0x1d00_932b,
            0xedbc,
            0x4a2d_0ad1,
            0xc08d,
        );
        assert_mac_r19_annual_xmic_boundary(
            &root,
            33300,
            2011,
            197_781,
            0x7117_b42c,
            0x4ae4,
            0x4881_7745,
            0x95c8,
        );
        assert_mac_r19_annual_xmic_boundary(
            &root,
            33600,
            2012,
            202_685,
            0x252d_2947,
            0xb360,
            0x7fd6_2591,
            0x7d35,
        );
    }

    #[test]
    #[ignore = "requires private R19 AutoDebt January 2013 and 2014 CODE 3 captures"]
    fn mac_r19_autodebt_annual_code3_xmic_matches_native_workers_2013_2014() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R19_AGE33900_CODE3_DIR")
                .expect("CITYGAME_MAC_R19_AGE33900_CODE3_DIR must point to R19 annual fixtures"),
        );
        assert_mac_r19_annual_xmic_boundary(
            &root,
            33900,
            2013,
            211_495,
            0x5f43_24fa,
            0xf9ef,
            0x0e22_28e0,
            0xe82b,
        );
        assert_mac_r19_annual_xmic_boundary(
            &root,
            34200,
            2014,
            219_181,
            0x27a5_dbf8,
            0x0a4f,
            0x420f_7f21,
            0x149e,
        );
    }

    #[test]
    #[ignore = "requires private R19 AutoDebt January 2015 CODE 3 capture"]
    fn mac_r19_autodebt_annual_code3_xmic_matches_native_worker_2015() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R19_AGE33900_CODE3_DIR")
                .expect("CITYGAME_MAC_R19_AGE33900_CODE3_DIR must point to R19 annual fixtures"),
        );
        assert_mac_r19_annual_xmic_boundary(
            &root,
            34500,
            2015,
            227_726,
            0x2b19_fc8c,
            0x5c66,
            0x147c_df00,
            0xb8cc,
        );
    }

    #[test]
    #[ignore = "requires private R19 AutoDebt January 2016 CODE 3 capture"]
    fn mac_r19_autodebt_annual_code3_xmic_matches_native_worker_2016() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R19_AGE33900_CODE3_DIR")
                .expect("CITYGAME_MAC_R19_AGE33900_CODE3_DIR must point to R19 annual fixtures"),
        );
        assert_mac_r19_annual_xmic_boundary(
            &root,
            34800,
            2016,
            236_950,
            0x0697_263c,
            0xd937,
            0x2a15_2a17,
            0xa99b,
        );
    }

    #[test]
    #[ignore = "requires private R19 AutoDebt January 2017 CODE 3 capture"]
    fn mac_r19_autodebt_annual_code3_xmic_matches_native_worker_2017() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R19_AGE33900_CODE3_DIR")
                .expect("CITYGAME_MAC_R19_AGE33900_CODE3_DIR must point to R19 annual fixtures"),
        );
        assert_mac_r19_annual_xmic_boundary(
            &root,
            35100,
            2017,
            245_753,
            0x0620_2dad,
            0x8fcd,
            0x525e_5637,
            0x046f,
        );
    }

    #[test]
    #[ignore = "requires private R19 AutoDebt January 2018 CODE 3 capture"]
    fn mac_r19_autodebt_annual_code3_xmic_matches_native_worker_2018() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R19_AGE33900_CODE3_DIR")
                .expect("CITYGAME_MAC_R19_AGE33900_CODE3_DIR must point to R19 annual fixtures"),
        );
        assert_mac_r19_annual_xmic_boundary(
            &root,
            35400,
            2018,
            254_483,
            0x5537_2192,
            0x983d,
            0x1156_cd40,
            0x2b8f,
        );
    }

    #[test]
    #[ignore = "requires private R19 AutoDebt January 2019 CODE 3 capture"]
    fn mac_r19_autodebt_annual_code3_xmic_matches_native_worker_2019() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R19_AGE33900_CODE3_DIR")
                .expect("CITYGAME_MAC_R19_AGE33900_CODE3_DIR must point to R19 annual fixtures"),
        );
        assert_mac_r19_annual_xmic_boundary(
            &root,
            35700,
            2019,
            263_292,
            0x6413_82b7,
            0xe2d5,
            0x1ab1_6e51,
            0xde5f,
        );
    }

    #[test]
    #[ignore = "requires private R19 AutoDebt January 2020 CODE 3 capture"]
    fn mac_r19_autodebt_annual_code3_xmic_matches_native_worker_2020() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R19_AGE33900_CODE3_DIR")
                .expect("CITYGAME_MAC_R19_AGE33900_CODE3_DIR must point to R19 annual fixtures"),
        );
        assert_mac_r19_annual_xmic_boundary(
            &root,
            36000,
            2020,
            272_195,
            0x22ad_5c65,
            0x4497,
            0x1ee3_af74,
            0x892e,
        );
    }

    #[test]
    #[ignore = "requires private R19 AutoDebt January 2021 CODE 3 capture"]
    fn mac_r19_autodebt_annual_code3_xmic_matches_native_worker_2021() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R19_AGE33900_CODE3_DIR")
                .expect("CITYGAME_MAC_R19_AGE33900_CODE3_DIR must point to R19 annual fixtures"),
        );
        assert_mac_r19_annual_xmic_boundary(
            &root,
            36300,
            2021,
            280_925,
            0x55d7_6928,
            0x1520,
            0x01f2_c5b5,
            0x2a40,
        );
    }

    #[test]
    #[ignore = "requires private R19 AutoDebt January 2022 CODE 3 capture"]
    fn mac_r19_autodebt_annual_code3_xmic_matches_native_worker_2022() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R19_AGE33900_CODE3_DIR")
                .expect("CITYGAME_MAC_R19_AGE33900_CODE3_DIR must point to R19 annual fixtures"),
        );
        assert_mac_r19_annual_xmic_boundary(
            &root,
            36600,
            2022,
            289_747,
            0x17b8_93c2,
            0x07d0,
            0x5a1f_fbad,
            0x0fa0,
        );
    }

    #[test]
    #[ignore = "requires private R19 AutoDebt January 2023 CODE 3 capture"]
    fn mac_r19_autodebt_annual_code3_xmic_matches_native_worker_2023() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R19_AGE33900_CODE3_DIR")
                .expect("CITYGAME_MAC_R19_AGE33900_CODE3_DIR must point to R19 annual fixtures"),
        );
        assert_mac_r19_annual_xmic_boundary(
            &root,
            36900,
            2023,
            298_913,
            0x2b06_75b2,
            0xd482,
            0x5d68_2712,
            0xb2f1,
        );
    }

    #[test]
    #[ignore = "requires private R19 AutoDebt January 2024 CODE 3 capture"]
    fn mac_r19_autodebt_annual_code3_xmic_matches_native_worker_2024() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R19_AGE33900_CODE3_DIR")
                .expect("CITYGAME_MAC_R19_AGE33900_CODE3_DIR must point to R19 annual fixtures"),
        );
        assert_mac_r19_annual_xmic_boundary(
            &root,
            37200,
            2024,
            307_694,
            0x1644_65c6,
            0x31a9,
            0x523f_34b8,
            0x6352,
        );
    }

    #[test]
    #[ignore = "requires private R19 AutoDebt January 2025 CODE 3 capture"]
    fn mac_r19_autodebt_annual_code3_xmic_matches_native_worker_2025() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R19_AGE33900_CODE3_DIR")
                .expect("CITYGAME_MAC_R19_AGE33900_CODE3_DIR must point to R19 annual fixtures"),
        );
        assert_mac_r19_annual_xmic_boundary(
            &root,
            37500,
            2025,
            313_090,
            0x39a1_1a54,
            0xd3d9,
            0x6669_62ef,
            0xbc47,
        );
    }

    #[test]
    #[ignore = "requires private R19 AutoDebt January 2026 CODE 3 capture"]
    fn mac_r19_autodebt_annual_code3_xmic_matches_native_worker_2026() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R19_AGE33900_CODE3_DIR")
                .expect("CITYGAME_MAC_R19_AGE33900_CODE3_DIR must point to R19 annual fixtures"),
        );
        assert_mac_r19_annual_xmic_boundary(
            &root,
            37800,
            2026,
            322_493,
            0x599a_a60d,
            0xd7a5,
            0x7975_937a,
            0xb4bf,
        );
    }

    #[test]
    #[ignore = "requires private R19 AutoDebt January 2027 CODE 3 capture"]
    fn mac_r19_autodebt_annual_code3_xmic_matches_native_worker_2027() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R19_AGE33900_CODE3_DIR")
                .expect("CITYGAME_MAC_R19_AGE33900_CODE3_DIR must point to R19 annual fixtures"),
        );
        assert_mac_r19_annual_xmic_boundary(
            &root,
            38100,
            2027,
            331_937,
            0x6a8b_f4de,
            0x0c07,
            0x365e_c726,
            0x180e,
        );
    }

    #[test]
    #[ignore = "requires private R19 AutoDebt January 2028 CODE 3 capture"]
    fn mac_r19_autodebt_annual_code3_xmic_matches_native_worker_2028() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R19_AGE33900_CODE3_DIR")
                .expect("CITYGAME_MAC_R19_AGE33900_CODE3_DIR must point to R19 annual fixtures"),
        );
        assert_mac_r19_annual_xmic_boundary(
            &root,
            38400,
            2028,
            341_833,
            0x0d74_755b,
            0xcc57,
            0x3e9d_bd6d,
            0x835b,
        );
    }

    #[test]
    #[ignore = "requires private R23 Flint annual CODE 3 export-162 boundary captures"]
    fn mac_r23_flint_annual_code3_xmic_matches_native_workers_1975_through_1978() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R23_FLINT_CODE3_CAPTURE_DIR").unwrap(),
        );
        let captures = [
            (
                22500,
                11247,
                11247,
                1975,
                [0x7ace_9c17, 0xe418_bdae, 0x5b16],
                [0x49a4_19c3, 0xe418_bdae, 0xb62c],
            ),
            (
                22800,
                26927,
                26929,
                1976,
                [0x24e0_c7c8, 0xa4b1_895c, 0x3675],
                [0x34d0_b7a0, 0xa4b1_895c, 0x6cea],
            ),
            (
                23100,
                45837,
                45839,
                1977,
                [0x6dc6_f736, 0x3a13_cfb3, 0xccec],
                [0x7083_3c86, 0x3a13_cfb3, 0x822d],
            ),
            (
                23400,
                65426,
                65426,
                1978,
                [0x3692_5e7f, 0xe017_a1ef, 0x627d],
                [0x78bb_e277, 0xe017_a1ef, 0xc4fa],
            ),
        ];
        for (age, entry_tick, return_tick, year, entry_rng, return_rng) in captures {
            let stem = |role: &str, tick| {
                format!("r23-live-inputs-code3-export162-{role}-age{age}-tick{tick}")
            };
            let entry_stem = stem("entry", entry_tick);
            let snapshot = std::fs::read(root.join(format!("{entry_stem}.cgms"))).unwrap();
            let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
            let entry_xmic = std::fs::read(root.join(format!("{entry_stem}-xmic.bin"))).unwrap();
            assert_eq!(entry_xmic.len(), 150 * 8);
            for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
                city.set_microsim_tile_id(slot, row[0]);
                city.set_microsim_stat0(slot, row[1]);
                city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
                city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
                city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
            }

            let entry_ram = std::fs::read(root.join(format!(
                "code3-export162-entry-age{age}-tick{entry_tick}.ram"
            )))
            .unwrap();
            assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
            let native_u32 = |address: usize| {
                u32::from_be_bytes(entry_ram[address..address + 4].try_into().unwrap())
            };
            let a5 = native_u32(0x904) as usize;
            city.set_mac_power_service_summary(native_u32(a5 + 0xf00a - 0x10000));
            let table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
            for row in 0..16 {
                let start = table + row * 0x70;
                let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
                for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                    values[field] = native_u32(start + offset);
                }
                city.set_budget_misc_u32_values(
                    0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4,
                    &values,
                );
            }
            city.set_saved_date(crate::city::CityDate { year, month: 1 });
            assert_eq!(
                city.saved_date(),
                Some(crate::city::CityDate { year, month: 1 })
            );

            let mut state = crate::app::tests::test_state(city);
            state.engine_fidelity = EngineFidelity::Mac68k;
            state.mac_process_rng = crate::mac_random::MacToolboxRng::new(entry_rng[0]);
            state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(entry_rng[1]);
            state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(entry_rng[2] as u16);
            let funding = std::array::from_fn(|row| {
                mac_budget_service_funding_raw_for_city(&state.city, row)
            });
            let tax_rates =
                std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
            state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

            assert_eq!(state.mac_process_rng.seed(), return_rng[0], "age {age}");
            assert_eq!(state.mac_game_rng.state(), return_rng[1], "age {age}");
            assert_eq!(
                state.mac_app_lfsr.state(),
                return_rng[2] as u16,
                "age {age}"
            );
            let native_xmic =
                std::fs::read(root.join(format!("{}-xmic.bin", stem("return", return_tick))))
                    .unwrap();
            assert_eq!(native_xmic.len(), 150 * 8);
            for slot in 0..150 {
                let row = state.city.microsim_at(slot).unwrap();
                let citygame_row = [
                    row.tile_id,
                    row.stat0,
                    (row.stat1 >> 8) as u8,
                    row.stat1 as u8,
                    (row.stat2 >> 8) as u8,
                    row.stat2 as u8,
                    (row.stat3 >> 8) as u8,
                    row.stat3 as u8,
                ];
                assert_eq!(
                    &citygame_row,
                    &native_xmic[slot * 8..slot * 8 + 8],
                    "Flint January {year} CODE 3 export-162 XMIC slot {slot}"
                );
            }
        }
    }

    #[test]
    #[ignore = "requires private R20 Flint January 1977 CODE 3 export-162 boundary captures"]
    fn mac_r20_flint_january_1977_code3_annual_xmic_matches_native_worker() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R20_FLINT_CODE3_CAPTURE_DIR").unwrap(),
        );
        let stem = |role: &str| {
            let tick = if role == "entry" { 18397 } else { 18398 };
            format!("r20-live-inputs-code3-export162-{role}-age22800-tick{tick}")
        };
        let snapshot = std::fs::read(root.join(format!("{}.cgms", stem("entry")))).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let entry_xmic = std::fs::read(root.join(format!("{}-xmic.bin", stem("entry")))).unwrap();
        assert_eq!(entry_xmic.len(), 150 * 8);
        for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(slot, row[0]);
            city.set_microsim_stat0(slot, row[1]);
            city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
        }

        let entry_ram =
            std::fs::read(root.join("code3-export162-entry-age22800-tick18397.ram")).unwrap();
        assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
        let native_u32 = |address: usize| {
            u32::from_be_bytes(entry_ram[address..address + 4].try_into().unwrap())
        };
        let a5 = native_u32(0x904) as usize;
        // CODE 3 reads the current QuickDraw power summary at A5-0x0ff6.
        // Take it from entry RAM so the replay is independent of which
        // extractor revision produced the save-derived fixture.
        let power_summary = native_u32(a5 + 0xf00a - 0x10000);
        city.set_mac_power_service_summary(power_summary);
        let table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        city.set_saved_date(crate::city::CityDate {
            year: 1977,
            month: 1,
        });
        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 1977,
                month: 1
            })
        );
        assert_eq!(city.microsim_at(53).unwrap().tile_id, 0xdb);

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(0x0e95_a5c8);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0xe629_1f75);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(0x91b5);
        let funding =
            std::array::from_fn(|row| mac_budget_service_funding_raw_for_city(&state.city, row));
        let tax_rates =
            std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
        state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

        assert_eq!(state.mac_process_rng.seed(), 0x0b5b_3b07);
        assert_eq!(state.mac_game_rng.state(), 0xe629_1f75);
        assert_eq!(state.mac_app_lfsr.state(), 0x389f);
        let native_xmic = std::fs::read(root.join(format!("{}-xmic.bin", stem("return")))).unwrap();
        assert_eq!(native_xmic.len(), 150 * 8);
        for slot in 0..150 {
            let row = state.city.microsim_at(slot).unwrap();
            let citygame_row = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            let native_row = &native_xmic[slot * 8..slot * 8 + 8];
            assert_eq!(
                &citygame_row, native_row,
                "Flint January 1977 CODE 3 XMIC slot {slot}"
            );
        }
    }

    #[test]
    #[ignore = "requires private R20 Flint follow-on CODE 3 export-162 boundary captures"]
    fn mac_r20_flint_follow_on_code3_annual_xmic_matches_native_worker() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R20_FLINT_CODE3_CAPTURE_DIR").unwrap(),
        );
        let stem = |role: &str| {
            let tick = if role == "entry" { 30595 } else { 30596 };
            format!("r20-live-inputs-code3-export162-{role}-age23100-tick{tick}")
        };
        let snapshot = std::fs::read(root.join(format!("{}.cgms", stem("entry")))).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let entry_xmic = std::fs::read(root.join(format!("{}-xmic.bin", stem("entry")))).unwrap();
        assert_eq!(entry_xmic.len(), 150 * 8);
        for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(slot, row[0]);
            city.set_microsim_stat0(slot, row[1]);
            city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
        }

        let entry_ram =
            std::fs::read(root.join("code3-export162-entry-age23100-tick30595.ram")).unwrap();
        assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
        let native_u32 = |address: usize| {
            u32::from_be_bytes(entry_ram[address..address + 4].try_into().unwrap())
        };
        let a5 = native_u32(0x904) as usize;
        // CODE 3 reads the current QuickDraw power summary at A5-0x0ff6.
        // Take it from entry RAM so the replay is independent of which
        // extractor revision produced the save-derived fixture.
        let power_summary = native_u32(a5 + 0xf00a - 0x10000);
        city.set_mac_power_service_summary(power_summary);
        let table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        city.set_saved_date(crate::city::CityDate {
            year: 1977,
            month: 1,
        });
        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 1977,
                month: 1
            })
        );
        assert_eq!(city.microsim_at(53).unwrap().tile_id, 0xdb);

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(0x3394_9ccd);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0x54de_87f9);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(0xbd89);
        let funding =
            std::array::from_fn(|row| mac_budget_service_funding_raw_for_city(&state.city, row));
        let tax_rates =
            std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
        state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

        assert_eq!(state.mac_process_rng.seed(), 0x2ab4_a0ac);
        assert_eq!(state.mac_game_rng.state(), 0x54de_87f9);
        assert_eq!(state.mac_app_lfsr.state(), 0x60e7);
        let native_xmic = std::fs::read(root.join(format!("{}-xmic.bin", stem("return")))).unwrap();
        assert_eq!(native_xmic.len(), 150 * 8);
        for slot in 0..150 {
            let row = state.city.microsim_at(slot).unwrap();
            let citygame_row = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            let native_row = &native_xmic[slot * 8..slot * 8 + 8];
            assert_eq!(
                &citygame_row, native_row,
                "Flint follow-on CODE 3 XMIC slot {slot}"
            );
        }
    }

    #[test]
    #[ignore = "requires private R20 Flint January 1978 CODE 3 export-162 boundary captures"]
    fn mac_r20_flint_january_1978_code3_annual_xmic_matches_native_worker() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R20_FLINT_CODE3_CAPTURE_DIR").unwrap(),
        );
        let stem = |role: &str| {
            let tick = if role == "entry" { 42602 } else { 42603 };
            format!("r20-live-inputs-code3-export162-{role}-age23400-tick{tick}")
        };
        let snapshot = std::fs::read(root.join(format!("{}.cgms", stem("entry")))).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let entry_xmic = std::fs::read(root.join(format!("{}-xmic.bin", stem("entry")))).unwrap();
        assert_eq!(entry_xmic.len(), 150 * 8);
        for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(slot, row[0]);
            city.set_microsim_stat0(slot, row[1]);
            city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
        }

        let entry_ram =
            std::fs::read(root.join("code3-export162-entry-age23400-tick42602.ram")).unwrap();
        assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
        let native_u32 = |address: usize| {
            u32::from_be_bytes(entry_ram[address..address + 4].try_into().unwrap())
        };
        let a5 = native_u32(0x904) as usize;
        // CODE 3 reads the current QuickDraw power summary at A5-0x0ff6.
        // Take it from entry RAM so the replay is independent of which
        // extractor revision produced the save-derived fixture.
        let power_summary = native_u32(a5 + 0xf00a - 0x10000);
        city.set_mac_power_service_summary(power_summary);
        let table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        city.set_saved_date(crate::city::CityDate {
            year: 1978,
            month: 1,
        });
        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 1978,
                month: 1
            })
        );
        assert_eq!(city.microsim_at(53).unwrap().tile_id, 0xdb);

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(0x1dac_8e9b);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0x864c_fc71);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(0x5205);
        let funding =
            std::array::from_fn(|row| mac_budget_service_funding_raw_for_city(&state.city, row));
        let tax_rates =
            std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
        state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

        assert_eq!(state.mac_process_rng.seed(), 0x557a_c775);
        assert_eq!(state.mac_game_rng.state(), 0x864c_fc71);
        assert_eq!(state.mac_app_lfsr.state(), 0xa40a);
        let native_xmic = std::fs::read(root.join(format!("{}-xmic.bin", stem("return")))).unwrap();
        assert_eq!(native_xmic.len(), 150 * 8);
        for slot in 0..150 {
            let row = state.city.microsim_at(slot).unwrap();
            let citygame_row = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            let native_row = &native_xmic[slot * 8..slot * 8 + 8];
            assert_eq!(
                &citygame_row, native_row,
                "Flint January 1978 CODE 3 XMIC slot {slot}"
            );
        }
    }

    #[test]
    #[ignore = "requires private R14 January 2049 CODE 3 export-162 boundary captures"]
    fn mac_r14_january_2049_code3_annual_xmic_matches_native_worker() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R14_CODE3_2049_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(
            root.join("r14-january-code3-export162-entry-age44700-tick643628-budget-review.cgms"),
        )
        .unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let entry_xmic =
            std::fs::read(root.join(
                "r14-january-code3-export162-entry-age44700-tick643628-budget-review-xmic.bin",
            ))
            .unwrap();
        assert_eq!(entry_xmic.len(), 150 * 8);
        for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(slot, row[0]);
            city.set_microsim_stat0(slot, row[1]);
            city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
        }
        let entry_ram =
            std::fs::read(root.join("code3-export162-entry-age44700-tick643628.ram")).unwrap();
        assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
        let native_u32 = |address: usize| {
            u32::from_be_bytes(entry_ram[address..address + 4].try_into().unwrap())
        };
        let a5 = native_u32(0x904) as usize;
        let table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2049,
                month: 1
            })
        );

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        assert_eq!(state.city.microsim_at(11).unwrap().tile_id, 0xd3);
        // Native return XMIC copies the three zero transit accumulators before
        // clearing them; the base CGMS projection carries stale older values.
        for mode in 0..3 {
            state.city.set_mac_transit_accumulator(mode, 0);
        }
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(0x3851_edca);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0xc6d3_9797);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(0x3054);
        let funding =
            std::array::from_fn(|row| mac_budget_service_funding_raw_for_city(&state.city, row));
        assert_eq!(funding, [100; 5]);
        let tax_rates =
            std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
        state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

        assert_eq!(state.mac_process_rng.seed(), 0x2f2a_8bc1);
        assert_eq!(state.mac_game_rng.state(), 0xc6d3_9797);
        assert_eq!(state.mac_app_lfsr.state(), 0x60a8);
        let native_xmic =
            std::fs::read(root.join(
                "r14-january-code3-export162-return-age44700-tick643630-budget-review-xmic.bin",
            ))
            .unwrap();
        assert_eq!(native_xmic.len(), 150 * 8);
        for slot in 0..150 {
            let row = state.city.microsim_at(slot).unwrap();
            let citygame_row = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            assert_eq!(
                &citygame_row,
                &native_xmic[slot * 8..slot * 8 + 8],
                "annual CODE 3 export-162 XMIC slot {slot}"
            );
        }
    }

    #[test]
    #[ignore = "requires private R14 January 2050 CODE 3 export-162 boundary captures"]
    fn mac_r14_january_2050_code3_annual_xmic_matches_native_worker() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R14_CODE3_2050_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(
            root.join("r14-january-code3-export162-entry-age45000-tick651802-budget-review.cgms"),
        )
        .unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let entry_xmic =
            std::fs::read(root.join(
                "r14-january-code3-export162-entry-age45000-tick651802-budget-review-xmic.bin",
            ))
            .unwrap();
        assert_eq!(entry_xmic.len(), 150 * 8);
        for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(slot, row[0]);
            city.set_microsim_stat0(slot, row[1]);
            city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
        }
        let entry_ram =
            std::fs::read(root.join("code3-export162-entry-age45000-tick651802.ram")).unwrap();
        assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
        let native_u32 = |address: usize| {
            u32::from_be_bytes(entry_ram[address..address + 4].try_into().unwrap())
        };
        let a5 = native_u32(0x904) as usize;
        let table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2050,
                month: 1
            })
        );

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        assert_eq!(state.city.microsim_at(11).unwrap().tile_id, 0xd3);
        // Native return XMIC copies the three zero transit accumulators before
        // clearing them; the base CGMS projection carries stale older values.
        for mode in 0..3 {
            state.city.set_mac_transit_accumulator(mode, 0);
        }
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(0x4144_f2ff);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0xc6d3_9797);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(0x7f1a);
        let funding =
            std::array::from_fn(|row| mac_budget_service_funding_raw_for_city(&state.city, row));
        assert_eq!(funding, [100; 5]);
        let tax_rates =
            std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
        state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

        assert_eq!(state.mac_process_rng.seed(), 0x2c4f_ad1d);
        assert_eq!(state.mac_game_rng.state(), 0xc6d3_9797);
        assert_eq!(state.mac_app_lfsr.state(), 0xfe34);
        let native_xmic =
            std::fs::read(root.join(
                "r14-january-code3-export162-return-age45000-tick651803-budget-review-xmic.bin",
            ))
            .unwrap();
        assert_eq!(native_xmic.len(), 150 * 8);
        for slot in 0..150 {
            let row = state.city.microsim_at(slot).unwrap();
            let citygame_row = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            assert_eq!(
                &citygame_row,
                &native_xmic[slot * 8..slot * 8 + 8],
                "annual CODE 3 export-162 XMIC slot {slot}"
            );
        }
    }

    #[test]
    #[ignore = "requires private R14 January 2051 CODE 3 export-162 boundary captures"]
    fn mac_r14_january_2051_code3_annual_xmic_matches_native_worker() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R14_CODE3_2051_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(
            root.join("r14-january-code3-export162-entry-age45300-tick661324-budget-review.cgms"),
        )
        .unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let entry_xmic =
            std::fs::read(root.join(
                "r14-january-code3-export162-entry-age45300-tick661324-budget-review-xmic.bin",
            ))
            .unwrap();
        assert_eq!(entry_xmic.len(), 150 * 8);
        for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(slot, row[0]);
            city.set_microsim_stat0(slot, row[1]);
            city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
        }
        let entry_ram =
            std::fs::read(root.join("code3-export162-entry-age45300-tick661324.ram")).unwrap();
        assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
        let native_u32 = |address: usize| {
            u32::from_be_bytes(entry_ram[address..address + 4].try_into().unwrap())
        };
        let a5 = native_u32(0x904) as usize;
        let table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2051,
                month: 1
            })
        );

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        assert_eq!(state.city.microsim_at(11).unwrap().tile_id, 0xd3);
        // Native return XMIC copies the three zero transit accumulators before
        // clearing them; the base CGMS projection carries stale older values.
        for mode in 0..3 {
            state.city.set_mac_transit_accumulator(mode, 0);
        }
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(0x070c_7a13);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0xc6d3_9797);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(0x6a92);
        let funding =
            std::array::from_fn(|row| mac_budget_service_funding_raw_for_city(&state.city, row));
        assert_eq!(funding, [100; 5]);
        let tax_rates =
            std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
        state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

        assert_eq!(state.mac_process_rng.seed(), 0x4480_b704);
        assert_eq!(state.mac_game_rng.state(), 0xc6d3_9797);
        assert_eq!(state.mac_app_lfsr.state(), 0xd524);
        let native_xmic =
            std::fs::read(root.join(
                "r14-january-code3-export162-return-age45300-tick661326-budget-review-xmic.bin",
            ))
            .unwrap();
        assert_eq!(native_xmic.len(), 150 * 8);
        for slot in 0..150 {
            let row = state.city.microsim_at(slot).unwrap();
            let citygame_row = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            assert_eq!(
                &citygame_row,
                &native_xmic[slot * 8..slot * 8 + 8],
                "annual CODE 3 export-162 XMIC slot {slot}"
            );
        }
    }

    #[test]
    #[ignore = "requires private R14 January 2052 CODE 3 export-162 boundary captures"]
    fn mac_r14_january_2052_code3_annual_xmic_matches_native_worker() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R14_CODE3_2052_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(
            root.join("r14-january-code3-export162-entry-age45600-tick668729-budget-review.cgms"),
        )
        .unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let entry_xmic =
            std::fs::read(root.join(
                "r14-january-code3-export162-entry-age45600-tick668729-budget-review-xmic.bin",
            ))
            .unwrap();
        assert_eq!(entry_xmic.len(), 150 * 8);
        for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(slot, row[0]);
            city.set_microsim_stat0(slot, row[1]);
            city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
        }
        let entry_ram =
            std::fs::read(root.join("code3-export162-entry-age45600-tick668729.ram")).unwrap();
        assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
        let native_u32 = |address: usize| {
            u32::from_be_bytes(entry_ram[address..address + 4].try_into().unwrap())
        };
        let a5 = native_u32(0x904) as usize;
        let table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2052,
                month: 1
            })
        );

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        assert_eq!(state.city.microsim_at(11).unwrap().tile_id, 0xd3);
        // Native return XMIC copies the three zero transit accumulators before
        // clearing them; the base CGMS projection carries stale older values.
        for mode in 0..3 {
            state.city.set_mac_transit_accumulator(mode, 0);
        }
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(0x264d_91bd);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0xc6d3_9797);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(0x721a);
        let funding =
            std::array::from_fn(|row| mac_budget_service_funding_raw_for_city(&state.city, row));
        assert_eq!(funding, [100; 5]);
        let tax_rates =
            std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
        state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

        assert_eq!(state.mac_process_rng.seed(), 0x40b7_a922);
        assert_eq!(state.mac_game_rng.state(), 0xc6d3_9797);
        assert_eq!(state.mac_app_lfsr.state(), 0xe434);
        let native_xmic =
            std::fs::read(root.join(
                "r14-january-code3-export162-return-age45600-tick668731-budget-review-xmic.bin",
            ))
            .unwrap();
        assert_eq!(native_xmic.len(), 150 * 8);
        for slot in 0..150 {
            let row = state.city.microsim_at(slot).unwrap();
            let citygame_row = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            assert_eq!(
                &citygame_row,
                &native_xmic[slot * 8..slot * 8 + 8],
                "annual CODE 3 export-162 XMIC slot {slot}"
            );
        }
    }

    #[test]
    #[ignore = "requires private R14 January 2053 CODE 3 export-162 boundary captures"]
    fn mac_r14_january_2053_code3_annual_xmic_matches_native_worker() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R14_CODE3_2053_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(
            root.join("r14-january-code3-export162-entry-age45900-tick680087-budget-review.cgms"),
        )
        .unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let entry_xmic =
            std::fs::read(root.join(
                "r14-january-code3-export162-entry-age45900-tick680087-budget-review-xmic.bin",
            ))
            .unwrap();
        assert_eq!(entry_xmic.len(), 150 * 8);
        for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(slot, row[0]);
            city.set_microsim_stat0(slot, row[1]);
            city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
        }
        let entry_ram =
            std::fs::read(root.join("code3-export162-entry-age45900-tick680087.ram")).unwrap();
        assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
        let native_u32 = |address: usize| {
            u32::from_be_bytes(entry_ram[address..address + 4].try_into().unwrap())
        };
        let a5 = native_u32(0x904) as usize;
        let table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2053,
                month: 1
            })
        );

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        assert_eq!(state.city.microsim_at(11).unwrap().tile_id, 0xd3);
        // Native return XMIC copies the three zero transit accumulators before
        // clearing them; the base CGMS projection carries stale older values.
        for mode in 0..3 {
            state.city.set_mac_transit_accumulator(mode, 0);
        }
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(0x08b2_30d2);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0xc6d3_9797);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(0xe47f);
        let funding =
            std::array::from_fn(|row| mac_budget_service_funding_raw_for_city(&state.city, row));
        assert_eq!(funding, [100; 5]);
        let tax_rates =
            std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
        state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

        assert_eq!(state.mac_process_rng.seed(), 0x4488_991f);
        assert_eq!(state.mac_game_rng.state(), 0xc6d3_9797);
        assert_eq!(state.mac_app_lfsr.state(), 0xd30b);
        let native_xmic =
            std::fs::read(root.join(
                "r14-january-code3-export162-return-age45900-tick680088-budget-review-xmic.bin",
            ))
            .unwrap();
        assert_eq!(native_xmic.len(), 150 * 8);
        for slot in 0..150 {
            let row = state.city.microsim_at(slot).unwrap();
            let citygame_row = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            assert_eq!(
                &citygame_row,
                &native_xmic[slot * 8..slot * 8 + 8],
                "annual CODE 3 export-162 XMIC slot {slot}"
            );
        }
    }

    #[test]
    #[ignore = "requires private R14 January 2054 CODE 3 export-162 boundary captures"]
    fn mac_r14_january_2054_code3_annual_xmic_matches_native_worker() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R14_CODE3_2054_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(
            root.join("r14-january-code3-export162-entry-age46200-tick695094-budget-review.cgms"),
        )
        .unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let entry_xmic =
            std::fs::read(root.join(
                "r14-january-code3-export162-entry-age46200-tick695094-budget-review-xmic.bin",
            ))
            .unwrap();
        assert_eq!(entry_xmic.len(), 150 * 8);
        for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(slot, row[0]);
            city.set_microsim_stat0(slot, row[1]);
            city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
        }
        let entry_ram =
            std::fs::read(root.join("code3-export162-entry-age46200-tick695094.ram")).unwrap();
        assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
        let native_u32 = |address: usize| {
            u32::from_be_bytes(entry_ram[address..address + 4].try_into().unwrap())
        };
        let a5 = native_u32(0x904) as usize;
        let table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2054,
                month: 1
            })
        );

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        assert_eq!(state.city.microsim_at(11).unwrap().tile_id, 0xd3);
        // Native return XMIC copies the three zero transit accumulators before
        // clearing them; the base CGMS projection carries stale older values.
        for mode in 0..3 {
            state.city.set_mac_transit_accumulator(mode, 0);
        }
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(0x17c3_3b91);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0xc6d3_9797);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(0xfa26);
        let funding =
            std::array::from_fn(|row| mac_budget_service_funding_raw_for_city(&state.city, row));
        assert_eq!(funding, [100; 5]);
        let tax_rates =
            std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
        state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

        assert_eq!(state.mac_process_rng.seed(), 0x571e_6fcb);
        assert_eq!(state.mac_game_rng.state(), 0xc6d3_9797);
        assert_eq!(state.mac_app_lfsr.state(), 0xefb9);
        let native_xmic =
            std::fs::read(root.join(
                "r14-january-code3-export162-return-age46200-tick695096-budget-review-xmic.bin",
            ))
            .unwrap();
        assert_eq!(native_xmic.len(), 150 * 8);
        for slot in 0..150 {
            let row = state.city.microsim_at(slot).unwrap();
            let citygame_row = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            assert_eq!(
                &citygame_row,
                &native_xmic[slot * 8..slot * 8 + 8],
                "annual CODE 3 export-162 XMIC slot {slot}"
            );
        }
    }

    #[test]
    #[ignore = "requires private R14 January 2055 CODE 3 export-162 boundary captures"]
    fn mac_r14_january_2055_code3_annual_xmic_matches_native_worker() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R14_CODE3_2055_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(
            root.join("r14-january-code3-export162-entry-age46500-tick706420-budget-review.cgms"),
        )
        .unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let entry_xmic =
            std::fs::read(root.join(
                "r14-january-code3-export162-entry-age46500-tick706420-budget-review-xmic.bin",
            ))
            .unwrap();
        assert_eq!(entry_xmic.len(), 150 * 8);
        for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(slot, row[0]);
            city.set_microsim_stat0(slot, row[1]);
            city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
        }
        let entry_ram =
            std::fs::read(root.join("code3-export162-entry-age46500-tick706420.ram")).unwrap();
        assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
        let native_u32 = |address: usize| {
            u32::from_be_bytes(entry_ram[address..address + 4].try_into().unwrap())
        };
        let a5 = native_u32(0x904) as usize;
        let table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2055,
                month: 1
            })
        );

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        assert_eq!(state.city.microsim_at(11).unwrap().tile_id, 0xd3);
        // Native return XMIC copies the three zero transit accumulators before
        // clearing them; the base CGMS projection carries stale older values.
        for mode in 0..3 {
            state.city.set_mac_transit_accumulator(mode, 0);
        }
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(0x2b73_e98d);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0xc6d3_9797);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(0x750e);
        let funding =
            std::array::from_fn(|row| mac_budget_service_funding_raw_for_city(&state.city, row));
        assert_eq!(funding, [100; 5]);
        let tax_rates =
            std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
        state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

        assert_eq!(state.mac_process_rng.seed(), 0x2acb_fe14);
        assert_eq!(state.mac_game_rng.state(), 0xc6d3_9797);
        assert_eq!(state.mac_app_lfsr.state(), 0xea1c);
        let native_xmic =
            std::fs::read(root.join(
                "r14-january-code3-export162-return-age46500-tick706422-budget-review-xmic.bin",
            ))
            .unwrap();
        assert_eq!(native_xmic.len(), 150 * 8);
        for slot in 0..150 {
            let row = state.city.microsim_at(slot).unwrap();
            let citygame_row = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            assert_eq!(
                &citygame_row,
                &native_xmic[slot * 8..slot * 8 + 8],
                "annual CODE 3 export-162 XMIC slot {slot}"
            );
        }
    }

    #[test]
    #[ignore = "requires private R14 January 2056 CODE 3 export-162 boundary captures"]
    fn mac_r14_january_2056_code3_annual_xmic_matches_native_worker() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R14_CODE3_2056_CAPTURE_DIR").unwrap(),
        );
        let snapshot = std::fs::read(
            root.join("r14-january-code3-export162-entry-age46800-tick716955-budget-review.cgms"),
        )
        .unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&snapshot).unwrap();
        let entry_xmic =
            std::fs::read(root.join(
                "r14-january-code3-export162-entry-age46800-tick716955-budget-review-xmic.bin",
            ))
            .unwrap();
        assert_eq!(entry_xmic.len(), 150 * 8);
        for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(slot, row[0]);
            city.set_microsim_stat0(slot, row[1]);
            city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
        }
        let entry_ram =
            std::fs::read(root.join("code3-export162-entry-age46800-tick716955.ram")).unwrap();
        assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
        let native_u32 = |address: usize| {
            u32::from_be_bytes(entry_ram[address..address + 4].try_into().unwrap())
        };
        let a5 = native_u32(0x904) as usize;
        let table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2056,
                month: 1
            })
        );

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        assert_eq!(state.city.microsim_at(11).unwrap().tile_id, 0xd3);
        // Native return XMIC copies the three zero transit accumulators before
        // clearing them; the base CGMS projection carries stale older values.
        for mode in 0..3 {
            state.city.set_mac_transit_accumulator(mode, 0);
        }
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(0x3532_e775);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0xc6d3_9797);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(0xf27d);
        let funding =
            std::array::from_fn(|row| mac_budget_service_funding_raw_for_city(&state.city, row));
        assert_eq!(funding, [100; 5]);
        let tax_rates =
            std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
        state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

        assert_eq!(state.mac_process_rng.seed(), 0x487e_5262);
        assert_eq!(state.mac_game_rng.state(), 0xc6d3_9797);
        assert_eq!(state.mac_app_lfsr.state(), 0xff0f);
        let native_xmic =
            std::fs::read(root.join(
                "r14-january-code3-export162-return-age46800-tick716957-budget-review-xmic.bin",
            ))
            .unwrap();
        assert_eq!(native_xmic.len(), 150 * 8);
        for slot in 0..150 {
            let row = state.city.microsim_at(slot).unwrap();
            let citygame_row = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            assert_eq!(
                &citygame_row,
                &native_xmic[slot * 8..slot * 8 + 8],
                "annual CODE 3 export-162 XMIC slot {slot}"
            );
        }
    }

    #[test]
    #[ignore = "requires private R14 January 2057–2158, 2162–2169, and 2182–2188 CODE 3 export-162 boundary captures"]
    fn mac_r14_january_2057_through_2188_code3_annual_xmic_matches_native_worker() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R14_CODE3_2057_2188_CAPTURE_DIR").unwrap(),
        );
        let cases = [
            (
                2057,
                47100,
                732039,
                732041,
                0x3dd4_d1c8,
                0x0b08_89a1,
                0xdd34,
                0xa19d,
            ),
            (
                2058,
                47400,
                743454,
                743456,
                0x60fe_5dab,
                0x7d13_3ed7,
                0x51b8,
                0xa370,
            ),
            (
                2059,
                47700,
                754928,
                754930,
                0x67ab_fad3,
                0x2878_20d9,
                0xc90b,
                0x89e3,
            ),
            (
                2060,
                48000,
                766369,
                766371,
                0x1047_92a1,
                0x2093_80c1,
                0xfc09,
                0xe3e7,
            ),
            (
                2061,
                48300,
                777804,
                777806,
                0x3ca5_1802,
                0x6b53_89a0,
                0x6b1c,
                0xd638,
            ),
            (
                2062,
                48600,
                789250,
                789251,
                0x2ec2_3db3,
                0x0264_57da,
                0x5478,
                0xa8f0,
            ),
            (
                2063,
                48900,
                798587,
                798588,
                0x5ba0_e6dd,
                0x73b7_5640,
                0x66c1,
                0xcd82,
            ),
            (
                2064,
                49200,
                807766,
                807767,
                0x1ce7_1a96,
                0x1cd3_1e86,
                0x3348,
                0x6690,
            ),
            (
                2065,
                49500,
                817075,
                817076,
                0x6735_0063,
                0x4cf0_b15a,
                0x33de,
                0x67bc,
            ),
            (
                2066,
                49800,
                826331,
                826332,
                0x7de0_367e,
                0x6ad9_a235,
                0x741b,
                0xe836,
            ),
            (
                2067,
                50100,
                835526,
                835527,
                0x0020_2640,
                0x0ccb_b712,
                0xeeac,
                0xc6ad,
            ),
            (
                2068,
                50400,
                844814,
                844815,
                0x4886_be9b,
                0x19e1_d6ec,
                0xf6cd,
                0xf66f,
            ),
            (
                2069,
                50700,
                854083,
                854084,
                0x1acd_2827,
                0x7702_90ac,
                0x6758,
                0xceb0,
            ),
            (
                2070,
                51000,
                863407,
                863407,
                0x484d_b4fb,
                0x3586_153b,
                0x92b0,
                0x3e95,
            ),
            (
                2071,
                51300,
                872588,
                872589,
                0x3c22_3804,
                0x2ef0_1f87,
                0x2a77,
                0x54ee,
            ),
            (
                2072,
                51600,
                881992,
                881993,
                0x1826_8d69,
                0x67fe_fbca,
                0x1082,
                0x2104,
            ),
            (
                2073,
                51900,
                891245,
                891246,
                0x4aad_b0d1,
                0x7ddb_baf0,
                0xd905,
                0xa9ff,
            ),
            (
                2074,
                52200,
                900470,
                900471,
                0x7d72_90cd,
                0x10bb_6991,
                0x9825,
                0x2bbf,
            ),
            (
                2075,
                52500,
                909730,
                909731,
                0x0afc_9b83,
                0x5b8e_0ea9,
                0x72c7,
                0xe58e,
            ),
            (
                2076,
                52800,
                918939,
                918940,
                0x0439_afe9,
                0x79d6_fc9d,
                0x0da2,
                0x1b44,
            ),
            (
                2077,
                53100,
                928146,
                928147,
                0x4b8f_ad6b,
                0x65e3_1336,
                0x2705,
                0x4e0a,
            ),
            (
                2078,
                53400,
                937376,
                937377,
                0x2c7f_3a82,
                0x67b5_360f,
                0xa32c,
                0x5dad,
            ),
            (
                2079,
                53700,
                946558,
                946559,
                0x7cd2_b49a,
                0x1859_b3cb,
                0xa061,
                0x5b37,
            ),
            (
                2080,
                54000,
                955733,
                955734,
                0x268a_66c8,
                0x3e76_9a88,
                0xb851,
                0x6b57,
            ),
            (
                2081,
                54300,
                964959,
                964960,
                0x5885_445f,
                0x55b2_c1df,
                0x7d30,
                0xfa60,
            ),
            (
                2082,
                54600,
                974263,
                974264,
                0x6e0d_6cf5,
                0x64e0_f533,
                0x5330,
                0xa660,
            ),
            (
                2083,
                54900,
                983520,
                983521,
                0x3f01_f690,
                0x2ade_a2e0,
                0x5941,
                0xb282,
            ),
            (
                2084,
                55200,
                992832,
                992833,
                0x4bbd_8b63,
                0x0a51_82ba,
                0x7b77,
                0xf6ee,
            ),
            (
                2085,
                55500,
                1002188,
                1002189,
                0x65a2_5735,
                0x3ce2_20ac,
                0x8a8d,
                0x0eef,
            ),
            (
                2086,
                55800,
                1011413,
                1011414,
                0x47a9_4f85,
                0x6e2a_9435,
                0x9260,
                0x3f35,
            ),
            (
                2087,
                56100,
                1020611,
                1020612,
                0x7224_234c,
                0x19eb_dfb2,
                0xbedc,
                0x664d,
            ),
            (
                2088,
                56400,
                1029801,
                1029801,
                0x6b70_8e97,
                0x1155_e8f2,
                0xcaca,
                0x8e61,
            ),
            (
                2089,
                56700,
                1038980,
                1038981,
                0x0d57_df11,
                0x3897_8e5b,
                0x5910,
                0xb220,
            ),
            (
                2090,
                57000,
                1048253,
                1048253,
                0x6a82_c622,
                0x58c1_b637,
                0x2f83,
                0x5f06,
            ),
            (
                2091,
                57300,
                1057304,
                1057305,
                0x152d_5583,
                0x3986_e396,
                0x5165,
                0xa2ca,
            ),
            (
                2092,
                57600,
                1065097,
                1065098,
                0x6a2e_8e86,
                0x3b3e_206d,
                0x20d6,
                0x41ac,
            ),
            (
                2093,
                57900,
                1074328,
                1074328,
                0x2f3c_2d04,
                0x49cd_c1f8,
                0xa61f,
                0x57cb,
            ),
            (
                2094,
                58200,
                1083525,
                1083525,
                0x0b4c_8489,
                0x2360_fe2f,
                0xf2b7,
                0xfe9b,
            ),
            (
                2095,
                58500,
                1092712,
                1092713,
                0x40ed_c83f,
                0x4231_9338,
                0x00dd,
                0x01ba,
            ),
            (
                2096,
                58800,
                1101892,
                1101893,
                0x4c24_bab9,
                0x4c5e_6231,
                0xe9dd,
                0xc84f,
            ),
            (
                2097,
                59100,
                1111541,
                1111543,
                0x4833_a5d8,
                0x2b2b_0bd1,
                0x5a16,
                0xb42c,
            ),
            (
                2098,
                59400,
                1312947,
                1312948,
                0x2d64_f246,
                0x5faf_3ea9,
                0x99ab,
                0x28a3,
            ),
            (
                2099,
                59700,
                1319066,
                1319067,
                0x78c3_b6aa,
                0x0b66_21fd,
                0x54a5,
                0xa94a,
            ),
            (
                2100,
                60000,
                1329510,
                1329512,
                0x70b0_bc0f,
                0x2808_be9c,
                0x05cd,
                0x0b9a,
            ),
            (
                2101,
                60300,
                1336408,
                1336410,
                0x74af_9a0f,
                0x7d3f_cee2,
                0xd2bc,
                0xbe8d,
            ),
            (
                2102,
                60600,
                1342525,
                1342526,
                0x347c_0c3d,
                0x1ca2_b51c,
                0x4f1f,
                0x9e3e,
            ),
            (
                2103,
                60900,
                1349888,
                1349889,
                0x71f1_2576,
                0x7806_65bf,
                0x417c,
                0x82f8,
            ),
            (
                2104,
                61200,
                1356971,
                1356972,
                0x39af_cc71,
                0x33bd_d85a,
                0xc360,
                0x9d35,
            ),
            (
                2105,
                61500,
                1362528,
                1362529,
                0x3032_0a3f,
                0x10c0_b3b6,
                0x24d3,
                0x49a6,
            ),
            (
                2106,
                61800,
                1371852,
                1371853,
                0x2ec5_4501,
                0x06a2_3acb,
                0x81af,
                0x18ab,
            ),
            (
                2107,
                62100,
                1381106,
                1381107,
                0x09d5_05ce,
                0x6328_33cd,
                0x7fe9,
                0xffd2,
            ),
            (
                2108,
                62400,
                1390476,
                1390476,
                0x397b_da62,
                0x7833_558d,
                0x978e,
                0x34e9,
            ),
            (
                2109,
                62700,
                1398249,
                1398250,
                0x1cb8_2dfe,
                0x4d4a_fce6,
                0x05d7,
                0x0bae,
            ),
            (
                2110,
                63000,
                1407901,
                1407902,
                0x4530_12a2,
                0x3859_f974,
                0x2850,
                0x50a0,
            ),
            (
                2111,
                63300,
                1417114,
                1417115,
                0x085f_bbd0,
                0x3359_c459,
                0x5456,
                0xa8ac,
            ),
            (
                2112,
                63600,
                1426348,
                1426348,
                0x5547_8a4f,
                0x197a_5823,
                0x7200,
                0xe400,
            ),
            (
                2113,
                63900,
                1436265,
                1436266,
                0x1f7b_6e92,
                0x0012_91ab,
                0x1e93,
                0x3d26,
            ),
            (
                2114,
                64200,
                1446493,
                1446494,
                0x5002_a30a,
                0x2061_b592,
                0x665a,
                0xccb4,
            ),
            (
                2115,
                64500,
                1456675,
                1456676,
                0x4a2e_8f9b,
                0x29ce_3cd5,
                0x09fb,
                0x13f6,
            ),
            (
                2116,
                64800,
                1938762,
                1938763,
                0x2207_726c,
                0x3e1a_f7f6,
                0x2937,
                0x526e,
            ),
            (
                2117,
                65100,
                1947953,
                1947954,
                0x3bfc_3729,
                0x497c_8ab7,
                0x75c4,
                0xeb88,
            ),
            (
                2118,
                65400,
                1957164,
                1957165,
                0x2b50_f6ff,
                0x6e98_93a5,
                0x9c3a,
                0x2381,
            ),
            (
                2119,
                65700,
                1966375,
                1966376,
                0x5494_4a7a,
                0x10db_af7f,
                0xaf9b,
                0x44c3,
            ),
            (
                2120,
                66000,
                1975575,
                1975575,
                0x4384_1a1f,
                0x7bb3_ede7,
                0x9bb5,
                0x2c9f,
            ),
            (
                2121,
                66300,
                1984800,
                1984801,
                0x2a9d_6bbf,
                0x2990_e052,
                0x832a,
                0x1da1,
            ),
            (
                2122,
                66600,
                1995402,
                1995404,
                0x702b_7fd9,
                0x67a5_c07d,
                0x92d5,
                0x3e5f,
            ),
            (
                2123,
                66900,
                2006809,
                2006810,
                0x23b4_3732,
                0x2890_c6a5,
                0x90ae,
                0x3aa9,
            ),
            (
                2124,
                67200,
                2018101,
                2018102,
                0x464c_688e,
                0x1fa4_36f4,
                0xfdf8,
                0xe005,
            ),
            (
                2125,
                67500,
                2027327,
                2027328,
                0x792e_ec4a,
                0x43ff_18ac,
                0x0d4b,
                0x1a96,
            ),
            (
                2126,
                67800,
                2036513,
                2036514,
                0x185b_757a,
                0x6512_182b,
                0x20f5,
                0x41ea,
            ),
            (
                2127,
                68100,
                2045710,
                2045710,
                0x336c_d8a2,
                0x7b79_e6da,
                0xcfa8,
                0x84a5,
            ),
            (
                2128,
                68400,
                2054919,
                2054920,
                0x73ba_e0c0,
                0x291b_bcc5,
                0x5f32,
                0xbe64,
            ),
            (
                2129,
                68700,
                2064151,
                2064151,
                0x2444_35d4,
                0x27ef_4391,
                0x4ce7,
                0x99ce,
            ),
            (
                2130,
                69000,
                2073328,
                2073328,
                0x0aea_f65a,
                0x0145_2db8,
                0x773e,
                0xee7c,
            ),
            (
                2131,
                69300,
                2082534,
                2082535,
                0x147a_c6de,
                0x51db_3284,
                0x3133,
                0x6266,
            ),
            (
                2132,
                69600,
                2091745,
                2091746,
                0x5fb4_96c8,
                0x06aa_f60b,
                0x5e88,
                0xbd10,
            ),
            (
                2133,
                69900,
                2098350,
                2098352,
                0x74d4_bb23,
                0x345a_56ed,
                0x84a8,
                0x12a5,
            ),
            (
                2134,
                70200,
                2105574,
                2105575,
                0x3b7e_7b69,
                0x2e24_63bb,
                0xc312,
                0x9dd1,
            ),
            (
                2135,
                70500,
                2113890,
                2113891,
                0x14aa_8b6a,
                0x129e_f525,
                0x1990,
                0x3320,
            ),
            (
                2136,
                70800,
                2122631,
                2122633,
                0x2b43_e047,
                0x5aaa_cddb,
                0xf7c2,
                0xf471,
            ),
            (
                2137,
                71100,
                2130036,
                2130037,
                0x71be_c3e8,
                0x771e_3aeb,
                0x8165,
                0x193f,
            ),
            (
                2138,
                71400,
                2137884,
                2137886,
                0x1b34_7f3e,
                0x1edd_ecc7,
                0x11ae,
                0x235c,
            ),
            (
                2139,
                71700,
                2149363,
                2149365,
                0x5906_16a7,
                0x2206_b778,
                0x568f,
                0xad1e,
            ),
            (
                2140,
                72000,
                2160156,
                2160157,
                0x37fd_4eca,
                0x635b_d413,
                0xb6be,
                0x7689,
            ),
            (
                2141,
                72300,
                2206997,
                2206999,
                0x3626_7470,
                0x3626_7470,
                0x1cae,
                0x395c,
            ),
            (
                2142,
                72600,
                2217277,
                2217278,
                0x1de8_090c,
                0x1de8_090c,
                0x01e6,
                0x03cc,
            ),
            (
                2143,
                72900,
                2227578,
                2227580,
                0x642a_41b0,
                0x642a_41b0,
                0x62ac,
                0xc558,
            ),
            (
                2144,
                73200,
                2237019,
                2237020,
                0x1339_4eb1,
                0x1339_4eb1,
                0xf982,
                0xe8f1,
            ),
            (
                2145,
                73500,
                2246321,
                2246322,
                0x5b3b_e045,
                0x5b3b_e045,
                0xb421,
                0x73b7,
            ),
            (
                2146,
                73800,
                2255715,
                2255717,
                0x22e8_d825,
                0x22e8_d825,
                0x76a7,
                0xed4e,
            ),
            (
                2147,
                74100,
                2265953,
                2265954,
                0x22b4_a502,
                0x22b4_a502,
                0x0cc8,
                0x1990,
            ),
            (
                2148,
                74400,
                2275967,
                2275968,
                0x7bf1_6668,
                0x7bf1_6668,
                0x958a,
                0x30e1,
            ),
            (
                2149,
                74700,
                2285732,
                2285733,
                0x0f84_aee7,
                0x0f84_aee7,
                0x7c06,
                0xf80c,
            ),
            (
                2150,
                75000,
                2295719,
                2295720,
                0x0114_0139,
                0x0114_0139,
                0x8f11,
                0x05d7,
            ),
            (
                2151,
                75300,
                2305819,
                2305820,
                0x2678_7a37,
                0x2678_7a37,
                0xd144,
                0xb97d,
            ),
            (
                2152,
                75600,
                2315941,
                2315942,
                0x682e_d10f,
                0x682e_d10f,
                0xf801,
                0xebf7,
            ),
            (
                2153,
                75900,
                2329873,
                2329874,
                0x6caa_c6c0,
                0x6caa_c6c0,
                0xb282,
                0x7ef1,
            ),
            (
                2154,
                76200,
                2339864,
                2339865,
                0x448e_4d67,
                0x448e_4d67,
                0x6499,
                0xc932,
            ),
            (
                2155,
                76500,
                2350122,
                2350123,
                0x67ac_1319,
                0x67ac_1319,
                0x5526,
                0xaa4c,
            ),
            (
                2156,
                76800,
                2360404,
                2360405,
                0x1b60_55eb,
                0x1b60_55eb,
                0xa19d,
                0x58cf,
            ),
            (
                2157,
                77100,
                2370428,
                2370429,
                0x23f3_3bd2,
                0x23f3_3bd2,
                0x0720,
                0x0e40,
            ),
            (
                2158,
                77400,
                2380664,
                2380665,
                0x1960_5137,
                0x1960_5137,
                0xff5e,
                0xe549,
            ),
            (
                2162,
                78600,
                2421327,
                2421328,
                0x1be0_9f67,
                0x1be0_9f67,
                0x0fd9,
                0x1fb2,
            ),
            (
                2163,
                78900,
                2431344,
                2431346,
                0x4b04_5223,
                0x4b04_5223,
                0xb105,
                0x79ff,
            ),
            (
                2164,
                79200,
                2441472,
                2441474,
                0x3186_28d0,
                0x3186_28d0,
                0xfe8c,
                0xe6ed,
            ),
            (
                2165,
                79500,
                2451660,
                2451661,
                0x2d6b_ac51,
                0x2d6b_ac51,
                0x9bfe,
                0x2c09,
            ),
            (
                2166,
                79800,
                2461606,
                2461607,
                0x1b5c_fc82,
                0x1b5c_fc82,
                0xf0e2,
                0xfa31,
            ),
            (
                2167,
                80100,
                2471833,
                2471834,
                0x607d_777b,
                0x607d_777b,
                0xae36,
                0x4799,
            ),
            (
                2169,
                80700,
                2491990,
                2491991,
                0x4ea8_4158,
                0x4ea8_4158,
                0x3a1c,
                0x7438,
            ),
            (
                2182,
                84600,
                2619773,
                2619774,
                0x3e99_cbf4,
                0x3e99_cbf4,
                0x49bc,
                0x9378,
            ),
            (
                2183,
                84900,
                2628970,
                2628971,
                0x0a44_f2ac,
                0x0a44_f2ac,
                0xc9d6,
                0x8859,
            ),
            (
                2184,
                85200,
                2638171,
                2638171,
                0x2a9d_2a7a,
                0x2a9d_2a7a,
                0x7ea0,
                0xfd40,
            ),
            (
                2185,
                85500,
                2647357,
                2647358,
                0x1391_ab77,
                0x1391_ab77,
                0x2f53,
                0x5ea6,
            ),
            (
                2186,
                85800,
                2656575,
                2656575,
                0x41ae_0d0c,
                0x41ae_0d0c,
                0x81f3,
                0x1813,
            ),
            (
                2187,
                86100,
                2665760,
                2665761,
                0x4d1a_fb00,
                0x4d1a_fb00,
                0xe33a,
                0xdd81,
            ),
            (
                2188,
                86400,
                2675055,
                2675057,
                0x2478_42ee,
                0x2478_42ee,
                0x9574,
                0x311d,
            ),
        ];

        for (
            year,
            age,
            entry_tick,
            return_tick,
            process_before,
            process_after,
            lfsr_before,
            lfsr_after,
        ) in cases
        {
            let stem = |role: &str, tick: u32| {
                format!("r14-january-code3-export162-{role}-age{age}-tick{tick}-budget-review")
            };
            let entry_cgms =
                std::fs::read(root.join(format!("{}.cgms", stem("entry", entry_tick)))).unwrap();
            let mut city = crate::city::city_from_cgms_v4_for_test(&entry_cgms).unwrap();
            let entry_xmic =
                std::fs::read(root.join(format!("{}-xmic.bin", stem("entry", entry_tick))))
                    .unwrap();
            assert_eq!(entry_xmic.len(), 150 * 8);
            for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
                city.set_microsim_tile_id(slot, row[0]);
                city.set_microsim_stat0(slot, row[1]);
                city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
                city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
                city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
            }
            let entry_ram = std::fs::read(root.join(format!(
                "code3-export162-entry-age{age}-tick{entry_tick}.ram"
            )))
            .unwrap();
            assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
            let native_u32 = |address: usize| {
                u32::from_be_bytes(entry_ram[address..address + 4].try_into().unwrap())
            };
            let a5 = native_u32(0x904) as usize;
            let table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
            for row in 0..16 {
                let start = table + row * 0x70;
                let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
                for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                    values[field] = native_u32(start + offset);
                }
                city.set_budget_misc_u32_values(
                    0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4,
                    &values,
                );
            }
            assert_eq!(
                city.saved_date(),
                Some(crate::city::CityDate { year, month: 1 })
            );

            let mut state = crate::app::tests::test_state(city);
            state.engine_fidelity = EngineFidelity::Mac68k;
            assert_eq!(
                state.city.microsim_at(11).unwrap().tile_id,
                entry_xmic[11 * 8],
                "native entry XMIC row 11 tile id for year {year}"
            );
            for mode in 0..3 {
                state.city.set_mac_transit_accumulator(mode, 0);
            }
            state.mac_process_rng = crate::mac_random::MacToolboxRng::new(process_before);
            state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0xc6d3_9797);
            state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(lfsr_before);
            let funding = std::array::from_fn(|row| {
                mac_budget_service_funding_raw_for_city(&state.city, row)
            });
            assert_eq!(funding, [100; 5]);
            let tax_rates =
                std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
            state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

            assert_eq!(state.mac_process_rng.seed(), process_after, "year {year}");
            assert_eq!(state.mac_game_rng.state(), 0xc6d3_9797, "year {year}");
            assert_eq!(state.mac_app_lfsr.state(), lfsr_after, "year {year}");
            let native_xmic =
                std::fs::read(root.join(format!("{}-xmic.bin", stem("return", return_tick))))
                    .unwrap();
            assert_eq!(native_xmic.len(), 150 * 8);
            for slot in 0..150 {
                let row = state.city.microsim_at(slot).unwrap();
                let citygame_row = [
                    row.tile_id,
                    row.stat0,
                    (row.stat1 >> 8) as u8,
                    row.stat1 as u8,
                    (row.stat2 >> 8) as u8,
                    row.stat2 as u8,
                    (row.stat3 >> 8) as u8,
                    row.stat3 as u8,
                ];
                assert_eq!(
                    &citygame_row,
                    &native_xmic[slot * 8..slot * 8 + 8],
                    "annual CODE 3 export-162 XMIC year {year}, slot {slot}"
                );
            }
        }
    }

    #[test]
    #[ignore = "requires private R15 January 2027 CODE 3 export-162 boundary captures"]
    fn mac_r15_january_2027_code3_annual_xmic_matches_native_worker() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R15_JAN2027_CODE3_CAPTURE_DIR").unwrap(),
        );
        let entry_tick = 364_945;
        let return_tick = 364_946;
        let stem = |role: &str, tick: u32| format!("code3-export162-{role}-age38100-tick{tick}");
        let entry_cgms =
            std::fs::read(root.join(format!("{}.cgms", stem("entry", entry_tick)))).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&entry_cgms).unwrap();
        let entry_xmic =
            std::fs::read(root.join(format!("{}-xmic.bin", stem("entry", entry_tick)))).unwrap();
        assert_eq!(entry_xmic.len(), 150 * 8);
        for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(slot, row[0]);
            city.set_microsim_stat0(slot, row[1]);
            city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
        }

        let entry_ram = std::fs::read(root.join(format!(
            "code3-export162-entry-age38100-tick{entry_tick}.ram"
        )))
        .unwrap();
        assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
        let native_u32 = |address: usize| {
            u32::from_be_bytes(entry_ram[address..address + 4].try_into().unwrap())
        };
        let a5 = native_u32(0x904) as usize;
        let table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2027,
                month: 1
            })
        );
        assert_eq!(city.microsim_at(11).unwrap().tile_id, 0xd3);
        assert_eq!(city.mac_state_misc_u32_at(0x002c), Some(3274));
        assert_eq!(city.mac_police_coverage_gate(), 0);
        assert_eq!(city.mac_power_service_summary(), 48);

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        for mode in 0..3 {
            state.city.set_mac_transit_accumulator(mode, 0);
        }
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(0x2bf0_36a5);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0xd214_deef);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(0x7445);
        let funding =
            std::array::from_fn(|row| mac_budget_service_funding_raw_for_city(&state.city, row));
        assert_eq!(funding, [100; 5]);
        let tax_rates =
            std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
        state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

        assert_eq!(state.mac_process_rng.seed(), 0x6809_60c4);
        assert_eq!(state.mac_game_rng.state(), 0xd214_deef);
        assert_eq!(state.mac_app_lfsr.state(), 0xe88a);
        let native_xmic =
            std::fs::read(root.join(format!("{}-xmic.bin", stem("return", return_tick)))).unwrap();
        assert_eq!(native_xmic.len(), 150 * 8);
        for slot in 0..150 {
            let row = state.city.microsim_at(slot).unwrap();
            let citygame_row = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            assert_eq!(
                &citygame_row,
                &native_xmic[slot * 8..slot * 8 + 8],
                "annual CODE 3 export-162 XMIC year 2027, slot {slot}"
            );
        }
    }

    #[test]
    #[ignore = "requires private R15 January 2028 CODE 3 worker captures"]
    fn mac_r15_january_2028_code3_annual_xmic_matches_native_worker() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R15_JAN2028_CODE3_CAPTURE_DIR").unwrap(),
        );
        let entry_tick = 373_702;
        let return_tick = 373_704;
        let stem = |role: &str, tick: u32| format!("code3-export162-{role}-age38400-tick{tick}");
        let entry_cgms =
            std::fs::read(root.join(format!("{}.cgms", stem("entry", entry_tick)))).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&entry_cgms).unwrap();
        let entry_xmic =
            std::fs::read(root.join(format!("{}-xmic.bin", stem("entry", entry_tick)))).unwrap();
        assert_eq!(entry_xmic.len(), 150 * 8);
        for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(slot, row[0]);
            city.set_microsim_stat0(slot, row[1]);
            city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
        }

        let entry_ram = std::fs::read(root.join(format!(
            "code3-export162-entry-age38400-tick{entry_tick}.ram"
        )))
        .unwrap();
        assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
        let native_u32 = |address: usize| {
            u32::from_be_bytes(entry_ram[address..address + 4].try_into().unwrap())
        };
        let a5 = native_u32(0x904) as usize;
        let table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2028,
                month: 1
            })
        );
        assert_eq!(city.mac_state_misc_u32_at(0x002c), Some(3684));
        assert_eq!(city.mac_police_coverage_gate(), 0);
        assert_eq!(city.mac_power_service_summary(), 48);

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        for mode in 0..3 {
            state.city.set_mac_transit_accumulator(mode, 0);
        }
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(0x5b30_9c8c);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0xd214_deef);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(0x0848);
        let funding =
            std::array::from_fn(|row| mac_budget_service_funding_raw_for_city(&state.city, row));
        assert_eq!(funding, [100; 5]);
        let tax_rates =
            std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
        state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

        assert_eq!(state.mac_process_rng.seed(), 0x65f8_d19a);
        assert_eq!(state.mac_game_rng.state(), 0xd214_deef);
        assert_eq!(state.mac_app_lfsr.state(), 0x1090);
        let native_xmic =
            std::fs::read(root.join(format!("{}-xmic.bin", stem("return", return_tick)))).unwrap();
        assert_eq!(native_xmic.len(), 150 * 8);
        for slot in 0..150 {
            let row = state.city.microsim_at(slot).unwrap();
            let citygame_row = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            assert_eq!(
                &citygame_row,
                &native_xmic[slot * 8..slot * 8 + 8],
                "annual CODE 3 export-162 XMIC year 2028, slot {slot}"
            );
        }
    }

    #[test]
    #[ignore = "requires private R15 January 2029 CODE 3 worker captures"]
    fn mac_r15_january_2029_code3_annual_xmic_matches_native_worker() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R15_JAN2029_CODE3_CAPTURE_DIR").unwrap(),
        );
        let entry_tick = 382_044;
        let return_tick = 382_045;
        let stem = |role: &str, tick: u32| format!("code3-export162-{role}-age38700-tick{tick}");
        let entry_cgms =
            std::fs::read(root.join(format!("{}.cgms", stem("entry", entry_tick)))).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&entry_cgms).unwrap();
        let entry_xmic =
            std::fs::read(root.join(format!("{}-xmic.bin", stem("entry", entry_tick)))).unwrap();
        assert_eq!(entry_xmic.len(), 150 * 8);
        for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(slot, row[0]);
            city.set_microsim_stat0(slot, row[1]);
            city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
        }

        let entry_ram = std::fs::read(root.join(format!(
            "code3-export162-entry-age38700-tick{entry_tick}.ram"
        )))
        .unwrap();
        assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
        let native_u32 = |address: usize| {
            u32::from_be_bytes(entry_ram[address..address + 4].try_into().unwrap())
        };
        let a5 = native_u32(0x904) as usize;
        let table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2029,
                month: 1
            })
        );
        assert_eq!(city.mac_state_misc_u32_at(0x002c), Some(3346));
        assert_eq!(city.mac_police_coverage_gate(), 0);
        assert_eq!(city.mac_power_service_summary(), 48);

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        for mode in 0..3 {
            state.city.set_mac_transit_accumulator(mode, 0);
        }
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(0x7506_f211);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0xd214_deef);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(0xf71a);
        let funding =
            std::array::from_fn(|row| mac_budget_service_funding_raw_for_city(&state.city, row));
        assert_eq!(funding, [100; 5]);
        let tax_rates =
            std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
        state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

        assert_eq!(state.mac_process_rng.seed(), 0x7c2b_38aa);
        assert_eq!(state.mac_game_rng.state(), 0xd214_deef);
        assert_eq!(state.mac_app_lfsr.state(), 0xf5c1);
        let native_xmic =
            std::fs::read(root.join(format!("{}-xmic.bin", stem("return", return_tick)))).unwrap();
        assert_eq!(native_xmic.len(), 150 * 8);
        for slot in 0..150 {
            let row = state.city.microsim_at(slot).unwrap();
            let citygame_row = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            assert_eq!(
                &citygame_row,
                &native_xmic[slot * 8..slot * 8 + 8],
                "annual CODE 3 export-162 XMIC year 2029, slot {slot}"
            );
        }
    }

    #[test]
    #[ignore = "requires private R15 selected CODE 3 worker captures"]
    fn mac_r15_selected_code3_annual_xmic_matches_native_workers() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R15_CODE3_CAPTURE_DIR").unwrap(),
        );
        let selected_year = std::env::var("CITYGAME_MAC_R15_CODE3_ONLY_YEAR")
            .ok()
            .map(|year| year.parse::<u16>().expect("valid selected CODE 3 year"));
        let cases = [
            (
                2031,
                39_300,
                401_142,
                401_143,
                0x3594_93f3,
                0x6544_94b0,
                0x715c,
                0xe2b8,
                3_972,
                48,
            ),
            (
                2032,
                39_600,
                409_956,
                409_958,
                0x1215_eb90,
                0x3ab8_3a96,
                0x779d,
                0xef3a,
                3_092,
                48,
            ),
            (
                2033,
                39_900,
                422_620,
                422_621,
                0x72a0_85c1,
                0x1023_afda,
                0xf554,
                0xf15d,
                3_417,
                48,
            ),
            (
                2034,
                40_200,
                431_614,
                435_271,
                0x2e2f_70af,
                0x775a_6adf,
                0x509c,
                0x5985,
                5_157,
                48,
            ),
            (
                2035,
                40_500,
                444_987,
                448_647,
                0x7167_d0e0,
                0x2985_910f,
                0xf0bd,
                0xeeeb,
                5_136,
                48,
            ),
            (
                2036,
                40_800,
                458_680,
                462_522,
                0x4ae0_8a30,
                0x15fa_a5b4,
                0xaacc,
                0x9cda,
                4_646,
                48,
            ),
            (
                2037,
                41_100,
                475_154,
                475_156,
                0x1315_7e33,
                0x7440_d3c1,
                0x33d8,
                0x67b0,
                4_243,
                100,
            ),
            (
                2038,
                41_400,
                487_604,
                487_607,
                0x1927_2b95,
                0x145a_75f9,
                0x8e5f,
                0x074b,
                3_336,
                100,
            ),
            (
                2039,
                41_700,
                500_172,
                500_174,
                0x3afa_7c7a,
                0x2c3d_103a,
                0x9a1c,
                0x2fcd,
                2_467,
                100,
            ),
            (
                2040,
                42_000,
                512_394,
                512_396,
                0x5a72_6d56,
                0x272f_c00e,
                0x2b87,
                0x570e,
                1_287,
                100,
            ),
            (
                2041,
                42_300,
                524_770,
                524_772,
                0x01fc_22fd,
                0x34cb_a816,
                0xf917,
                0xe9db,
                696,
                100,
            ),
            (
                2042,
                42_600,
                537_279,
                537_281,
                0x73ad_c168,
                0x2328_f565,
                0xeab6,
                0xce99,
                661,
                100,
            ),
            (
                2043,
                42_900,
                549_980,
                549_982,
                0x711d_aee4,
                0x7626_d360,
                0x4c38,
                0x9870,
                140,
                100,
            ),
            (
                2044,
                43_200,
                562_191,
                562_192,
                0x39de_953b,
                0x68c4_f58b,
                0xb8db,
                0x6a43,
                137,
                100,
            ),
            (
                2045,
                43_500,
                574_594,
                574_596,
                0x2d73_a40f,
                0x5a1d_4ea4,
                0xc9d1,
                0x8857,
                117,
                100,
            ),
            (
                2046,
                43_800,
                586_915,
                586_917,
                0x539e_9fd0,
                0x6bee_1eca,
                0x07f4,
                0x0fe8,
                117,
                100,
            ),
            (
                2047,
                44_100,
                599_603,
                599_605,
                0x70e9_4e6b,
                0x5964_4dba,
                0xc83c,
                0x8b8d,
                112,
                100,
            ),
            (
                2048,
                44_400,
                612_184,
                612_187,
                0x7b05_51b7,
                0x6383_6643,
                0x91b5,
                0x389f,
                112,
                100,
            ),
            (
                2049,
                44_700,
                624_495,
                624_497,
                0x3e87_2484,
                0x6de3_db3e,
                0xec7d,
                0xc30f,
                112,
                100,
            ),
            (
                2050,
                45_000,
                637_079,
                637_081,
                0x42e2_837c,
                0x44ac_a095,
                0x9906,
                0x29f9,
                112,
                100,
            ),
            (
                2051,
                45_300,
                648_099,
                648_101,
                0x6612_8655,
                0x083f_cab6,
                0xec73,
                0xc313,
                112,
                100,
            ),
            (
                2052,
                45_600,
                658_465,
                658_467,
                0x4560_ed2b,
                0x7a3d_fa2c,
                0xb046,
                0x7b79,
                112,
                100,
            ),
            (
                2053,
                45_900,
                668_953,
                668_955,
                0x3d64_3385,
                0x700b_ecb0,
                0xb3f6,
                0x7c19,
                112,
                100,
            ),
            (
                2054,
                46_200,
                679_014,
                679_016,
                0x581f_c2fd,
                0x49a5_e326,
                0xfc93,
                0xe2d3,
                112,
                100,
            ),
            (
                2055,
                46_500,
                689_074,
                689_076,
                0x1419_daf4,
                0x223d_81b7,
                0x31ce,
                0x639c,
                112,
                100,
            ),
            (
                2056,
                46_800,
                699_327,
                699_328,
                0x0e29_a941,
                0x3238_b99d,
                0x13c7,
                0x278e,
                112,
                100,
            ),
            (
                2057,
                47_100,
                716_919,
                716_920,
                0x74ab_9c98,
                0x0c79_99a7,
                0xa148,
                0x5965,
                112,
                100,
            ),
            (
                2058,
                47_400,
                727_687,
                727_689,
                0x4575_7079,
                0x75f2_957b,
                0x1476,
                0x28ec,
                112,
                100,
            ),
            (
                2059,
                47_700,
                738_083,
                738_085,
                0x320d_f444,
                0x10c6_6254,
                0x8d92,
                0x00d1,
                112,
                100,
            ),
            (
                2060,
                48_000,
                749_487,
                749_489,
                0x3342_833d,
                0x3ab4_0866,
                0x1d85,
                0x3b0a,
                112,
                100,
            ),
            (
                2061,
                48_300,
                760_922,
                760_925,
                0x0de7_236b,
                0x6c9c_39c4,
                0x87ec,
                0x142d,
                112,
                100,
            ),
            (
                2062,
                48_600,
                768_344,
                768_346,
                0x463f_8401,
                0x2f88_d878,
                0x36b0,
                0x6d60,
                112,
                100,
            ),
            (
                2063,
                48_900,
                775_093,
                775_094,
                0x1425_4eda,
                0x3b30_8e2a,
                0x0003,
                0x0006,
                112,
                100,
            ),
        ];

        for (year, age, entry_tick, return_tick, qd_in, qd_out, lfsr_in, lfsr_out, crime, power) in
            cases
        {
            if selected_year.is_some_and(|selected| selected != year) {
                continue;
            }
            let stem =
                |role: &str, tick: u32| format!("code3-export162-{role}-age{age}-tick{tick}");
            let entry_cgms =
                std::fs::read(root.join(format!("{}.cgms", stem("entry", entry_tick)))).unwrap();
            let mut city = crate::city::city_from_cgms_v4_for_test(&entry_cgms).unwrap();
            let entry_xmic =
                std::fs::read(root.join(format!("{}-xmic.bin", stem("entry", entry_tick))))
                    .unwrap();
            assert_eq!(entry_xmic.len(), 150 * 8);
            for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
                city.set_microsim_tile_id(slot, row[0]);
                city.set_microsim_stat0(slot, row[1]);
                city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
                city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
                city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
            }

            let entry_ram = std::fs::read(root.join(format!(
                "code3-export162-entry-age{age}-tick{entry_tick}.ram"
            )))
            .unwrap();
            assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
            let native_u32 = |address: usize| {
                u32::from_be_bytes(entry_ram[address..address + 4].try_into().unwrap())
            };
            let a5 = native_u32(0x904) as usize;
            let worker_game_lcg = if year >= 2058 {
                let captured = native_u32(a5 - 8);
                assert_eq!(captured, 0xeaa9_edfc, "year {year} native game LCG");
                captured
            } else {
                0xd214_deef
            };
            let table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
            for row in 0..16 {
                let start = table + row * 0x70;
                let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
                for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                    values[field] = native_u32(start + offset);
                }
                city.set_budget_misc_u32_values(
                    0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4,
                    &values,
                );
            }
            assert_eq!(
                city.saved_date(),
                Some(crate::city::CityDate { year, month: 1 })
            );
            assert_eq!(city.mac_state_misc_u32_at(0x0010), Some(age));
            assert_eq!(city.mac_state_misc_u32_at(0x002c), Some(crime));
            assert_eq!(city.mac_police_coverage_gate(), 0);
            assert_eq!(city.mac_power_service_summary(), power);

            let mut state = crate::app::tests::test_state(city);
            state.engine_fidelity = EngineFidelity::Mac68k;
            for mode in 0..3 {
                state.city.set_mac_transit_accumulator(mode, 0);
            }
            state.mac_process_rng = crate::mac_random::MacToolboxRng::new(qd_in);
            state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(worker_game_lcg);
            state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(lfsr_in);
            let funding = std::array::from_fn(|row| {
                mac_budget_service_funding_raw_for_city(&state.city, row)
            });
            let tax_rates =
                std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
            state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

            // Aged-plant story boundaries keep CODE 3 open while the native
            // CODE 7 popup renders. This worker-only replay intentionally
            // excludes that presentation path, so compare its RNG endpoints
            // only on boundaries where the native export returned promptly.
            let native_story_popup = return_tick - entry_tick > 100;
            if !native_story_popup {
                assert_eq!(
                    state.mac_process_rng.seed(),
                    qd_out,
                    "year {year} QuickDraw"
                );
                assert_eq!(state.mac_app_lfsr.state(), lfsr_out, "year {year} app LFSR");
            }
            assert_eq!(
                state.mac_game_rng.state(),
                worker_game_lcg,
                "year {year} game LCG"
            );
            let native_xmic =
                std::fs::read(root.join(format!("{}-xmic.bin", stem("return", return_tick))))
                    .unwrap();
            assert_eq!(native_xmic.len(), 150 * 8);
            for slot in 0..150 {
                let row = state.city.microsim_at(slot).unwrap();
                let citygame_row = [
                    row.tile_id,
                    row.stat0,
                    (row.stat1 >> 8) as u8,
                    row.stat1 as u8,
                    (row.stat2 >> 8) as u8,
                    row.stat2 as u8,
                    (row.stat3 >> 8) as u8,
                    row.stat3 as u8,
                ];
                assert_eq!(
                    &citygame_row,
                    &native_xmic[slot * 8..slot * 8 + 8],
                    "annual CODE 3 export-162 XMIC year {year}, slot {slot}"
                );
            }
        }
    }

    #[test]
    #[ignore = "requires private R26 Flint January 1978 CODE 3 capture fixtures"]
    fn mac_r26_flint_january_1978_code3_annual_xmic_matches_native_worker_and_save_reload() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R26_FLINT_CODE3_DIR")
                .expect("CITYGAME_MAC_R26_FLINT_CODE3_DIR must point to extracted R26 fixtures"),
        );
        let age = 23_400;
        let entry_tick = 96_149;
        let return_tick = 96_150;
        let stem = |role: &str, tick: u32| {
            format!("r26-live-inputs-code3-export162-{role}-age{age}-tick{tick}")
        };
        let entry_stem = stem("entry", entry_tick);
        let return_stem = stem("return", return_tick);
        let entry_cgms = std::fs::read(root.join(format!("{entry_stem}.cgms")))
            .expect("R26 native January 1978 CODE 3 entry CGMS");
        let mut city = crate::city::city_from_cgms_v4_for_test(&entry_cgms).unwrap();
        let entry_xmic = std::fs::read(root.join(format!("{entry_stem}-xmic.bin")))
            .expect("R26 native January 1978 entry XMIC");
        assert_eq!(entry_xmic.len(), 150 * 8);
        for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(slot, row[0]);
            city.set_microsim_stat0(slot, row[1]);
            city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
        }

        let budget_rows =
            std::fs::read_to_string(root.join(format!("{entry_stem}-budget-rows.csv")))
                .expect("R26 native January 1978 budget rows");
        let mut lines = budget_rows.lines();
        assert_eq!(lines.next(), Some("row,field_60,field_64,field_68"));
        let mut seen_budget_rows = [false; 16];
        for line in lines {
            let fields: Vec<_> = line.split(',').collect();
            assert_eq!(fields.len(), 4);
            let row: usize = fields[0].parse().unwrap();
            assert!(row < seen_budget_rows.len() && !seen_budget_rows[row]);
            seen_budget_rows[row] = true;
            let offset = 0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4;
            let mut values = city.budget_misc_u32_values(offset, BUDGET_SERVICE_MISC_STRIDE);
            values[BUDGET_SERVICE_FUNDING_FIELD] = fields[2].parse::<i32>().unwrap() as u32;
            city.set_budget_misc_u32_values(offset, &values);
        }
        assert!(seen_budget_rows.into_iter().all(|seen| seen));

        let entry_ram = std::fs::read(root.join(format!(
            "code3-export162-entry-age{age}-tick{entry_tick}.ram"
        )))
        .expect("R26 native January 1978 entry RAM");
        assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
        let read_global = |ram: &[u8], relative: usize, size: usize| {
            let a5 = u32::from_be_bytes(ram[0x904..0x908].try_into().unwrap()) as usize;
            let offset = a5 + relative - 0x1_0000;
            match size {
                2 => u16::from_be_bytes(ram[offset..offset + 2].try_into().unwrap()) as u32,
                4 => u32::from_be_bytes(ram[offset..offset + 4].try_into().unwrap()),
                _ => panic!("unexpected Mac global width {size}"),
            }
        };
        city.set_mac_power_service_summary(read_global(&entry_ram, 0xf00a, 4));
        city.set_mac_monthly_arrest_total_for_test(read_global(&entry_ram, 0xfe04, 2) as u16);
        city.set_saved_date(crate::city::CityDate {
            year: 1978,
            month: 1,
        });
        assert_eq!(city.mac_state_misc_u32_at(0x0010), Some(age));
        assert_eq!(
            crate::city::cgms_v4_from_city_for_test(&city).unwrap(),
            entry_cgms,
            "rehydrated R26 native January 1978 entry CGMS"
        );

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(0x3baa_40fe);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0x0f78_c3f5);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(0xdeae);
        let funding =
            std::array::from_fn(|row| mac_budget_service_funding_raw_for_city(&state.city, row));
        let tax_rates =
            std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
        state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

        assert_eq!(state.mac_process_rng.seed(), 0x5f36_0800, "QuickDraw");
        assert_eq!(state.mac_game_rng.state(), 0x0f78_c3f5, "game LCG");
        assert_eq!(state.mac_app_lfsr.state(), 0xa6a9, "app LFSR");
        let native_xmic = std::fs::read(root.join(format!("{return_stem}-xmic.bin")))
            .expect("R26 native January 1978 return XMIC");
        assert_eq!(native_xmic.len(), 150 * 8);
        for slot in 0..150 {
            let row = state.city.microsim_at(slot).unwrap();
            let citygame_row = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            assert_eq!(
                &citygame_row,
                &native_xmic[slot * 8..slot * 8 + 8],
                "R26 Flint January 1978 CODE 3 XMIC slot {slot}"
            );
        }

        let native_return_cgms = std::fs::read(root.join(format!("{return_stem}.cgms")))
            .expect("R26 native January 1978 return CGMS");
        let citygame_return_cgms = crate::city::cgms_v4_from_city_for_test(&state.city).unwrap();
        assert_eq!(
            citygame_return_cgms, native_return_cgms,
            "R26 native January 1978 CODE 3 return CGMS"
        );

        let return_ram = std::fs::read(root.join(format!(
            "code3-export162-return-age{age}-tick{return_tick}.ram"
        )))
        .expect("R26 native January 1978 return RAM");
        let return_arrest = read_global(&return_ram, 0xfe04, 2) as u16;
        let save_path = std::env::temp_dir().join(format!(
            "citygame-r26-flint-annual-code3-1978-{}.city",
            std::process::id()
        ));
        state.city.save(&save_path).unwrap();
        let reloaded = City::load(&save_path).unwrap();
        std::fs::remove_file(&save_path).unwrap();
        assert_eq!(reloaded.kind, CityFileKind::MacCity);
        assert_eq!(reloaded.mac_monthly_arrest_total(), return_arrest);
        assert_eq!(
            crate::city::cgms_v4_from_city_for_test(&reloaded).unwrap(),
            native_return_cgms,
            "R26 native January 1978 return state after Mac save/reload"
        );
    }

    #[test]
    #[ignore = "requires private R26 Flint January 1975 CODE 3 capture fixtures"]
    fn mac_r26_flint_january_1975_code3_annual_xmic_matches_native_worker() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R26_FLINT_CODE3_DIR")
                .expect("CITYGAME_MAC_R26_FLINT_CODE3_DIR must point to extracted R26 fixtures"),
        );
        let stem = |role: &str, tick: u32| {
            format!("r20-live-inputs-code3-export162-{role}-age22500-tick{tick}")
        };
        let entry_tick = 51_237;
        let return_tick = 51_238;
        let entry_cgms = std::fs::read(root.join(format!("{}.cgms", stem("entry", entry_tick))))
            .expect("R26 native January 1975 CODE 3 entry CGMS");
        let mut city = crate::city::city_from_cgms_v4_for_test(&entry_cgms).unwrap();
        let entry_xmic =
            std::fs::read(root.join(format!("{}-xmic.bin", stem("entry", entry_tick))))
                .expect("R26 native CODE 3 entry XMIC");
        assert_eq!(entry_xmic.len(), 150 * 8);
        for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(slot, row[0]);
            city.set_microsim_stat0(slot, row[1]);
            city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
        }

        let budget_rows = std::fs::read_to_string(
            root.join(format!("{}-budget-rows.csv", stem("entry", entry_tick))),
        )
        .expect("R26 native January 1975 budget rows");
        let mut lines = budget_rows.lines();
        assert_eq!(lines.next(), Some("row,field_60,field_64,field_68"));
        let mut seen_budget_rows = [false; 16];
        for line in lines {
            let fields: Vec<_> = line.split(',').collect();
            assert_eq!(fields.len(), 4);
            let row: usize = fields[0].parse().unwrap();
            assert!(row < seen_budget_rows.len() && !seen_budget_rows[row]);
            seen_budget_rows[row] = true;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, raw) in fields[1..].iter().enumerate() {
                values[field] = raw.parse::<i32>().unwrap() as u32;
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        assert!(seen_budget_rows.into_iter().all(|seen| seen));
        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 1975,
                month: 1
            })
        );
        assert_eq!(city.mac_state_misc_u32_at(0x0010), Some(22_500));

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(0x6ef7_2df6);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0xb7c8_1769);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(0x72dc);
        let funding =
            std::array::from_fn(|row| mac_budget_service_funding_raw_for_city(&state.city, row));
        let tax_rates =
            std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
        state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

        assert_eq!(state.mac_process_rng.seed(), 0x2407_b227, "QuickDraw");
        assert_eq!(state.mac_game_rng.state(), 0xb7c8_1769, "game LCG");
        assert_eq!(state.mac_app_lfsr.state(), 0xe5b8, "app LFSR");
        let native_xmic =
            std::fs::read(root.join(format!("{}-xmic.bin", stem("return", return_tick))))
                .expect("R26 native CODE 3 return XMIC");
        assert_eq!(native_xmic.len(), 150 * 8);
        for slot in 0..150 {
            let row = state.city.microsim_at(slot).unwrap();
            let citygame_row = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            assert_eq!(
                &citygame_row,
                &native_xmic[slot * 8..slot * 8 + 8],
                "Flint annual CODE 3 export-162 XMIC slot {slot}"
            );
        }
    }

    #[test]
    #[ignore = "requires private R29 Flint January 1975 CODE 3 capture fixtures"]
    fn mac_r29_flint_january_1975_code3_annual_xmic_matches_native_worker() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R29_FLINT_CODE3_DIR")
                .expect("CITYGAME_MAC_R29_FLINT_CODE3_DIR must point to extracted R29 fixtures"),
        );
        let stem = |role: &str, tick: u32| {
            format!("r20-live-inputs-code3-export162-{role}-age22500-tick{tick}")
        };
        let entry_tick = 55_510;
        let return_tick = 55_512;
        let entry_cgms = std::fs::read(root.join(format!("{}.cgms", stem("entry", entry_tick))))
            .expect("R29 native January 1975 CODE 3 entry CGMS");
        let mut city = crate::city::city_from_cgms_v4_for_test(&entry_cgms).unwrap();
        let entry_xmic =
            std::fs::read(root.join(format!("{}-xmic.bin", stem("entry", entry_tick))))
                .expect("R29 native CODE 3 entry XMIC");
        assert_eq!(entry_xmic.len(), 150 * 8);
        for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(slot, row[0]);
            city.set_microsim_stat0(slot, row[1]);
            city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
        }

        let budget_rows = std::fs::read_to_string(
            root.join(format!("{}-budget-rows.csv", stem("entry", entry_tick))),
        )
        .expect("R29 native January 1975 budget rows");
        let mut lines = budget_rows.lines();
        assert_eq!(lines.next(), Some("row,field_60,field_64,field_68"));
        let mut seen_budget_rows = [false; 16];
        for line in lines {
            let fields: Vec<_> = line.split(',').collect();
            assert_eq!(fields.len(), 4);
            let row: usize = fields[0].parse().unwrap();
            assert!(row < seen_budget_rows.len() && !seen_budget_rows[row]);
            seen_budget_rows[row] = true;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, raw) in fields[1..].iter().enumerate() {
                values[field] = raw.parse::<i32>().unwrap() as u32;
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        assert!(seen_budget_rows.into_iter().all(|seen| seen));
        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 1975,
                month: 1
            })
        );
        assert_eq!(city.mac_state_misc_u32_at(0x0010), Some(22_500));

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(0x7854_dccb);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0x1deb_3497);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(0x1cfe);
        let funding =
            std::array::from_fn(|row| mac_budget_service_funding_raw_for_city(&state.city, row));
        let tax_rates =
            std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
        state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

        assert_eq!(state.mac_process_rng.seed(), 0x34a7_55a0, "QuickDraw");
        assert_eq!(state.mac_game_rng.state(), 0x1deb_3497, "game LCG");
        assert_eq!(state.mac_app_lfsr.state(), 0x39fc, "app LFSR");
        let native_xmic =
            std::fs::read(root.join(format!("{}-xmic.bin", stem("return", return_tick))))
                .expect("R29 native CODE 3 return XMIC");
        assert_eq!(native_xmic.len(), 150 * 8);
        for slot in 0..150 {
            let row = state.city.microsim_at(slot).unwrap();
            let citygame_row = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            assert_eq!(
                &citygame_row,
                &native_xmic[slot * 8..slot * 8 + 8],
                "Flint annual CODE 3 export-162 XMIC slot {slot}"
            );
        }
    }

    #[test]
    #[ignore = "requires private R26 Flint January 1977 CODE 3 capture fixtures"]
    fn mac_r26_flint_january_1977_code3_annual_xmic_matches_native_worker() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R26_FLINT_CODE3_DIR")
                .expect("CITYGAME_MAC_R26_FLINT_CODE3_DIR must point to extracted R26 fixtures"),
        );
        let stem = |role: &str, tick: u32| {
            format!("r26-live-inputs-code3-export162-{role}-age23100-tick{tick}")
        };
        let entry_tick = 81_003;
        let return_tick = 81_004;
        let entry_stem = stem("entry", entry_tick);
        let return_stem = stem("return", return_tick);
        let entry_cgms = std::fs::read(root.join(format!("{entry_stem}.cgms")))
            .expect("R26 native January 1977 CODE 3 entry CGMS");
        let mut city = crate::city::city_from_cgms_v4_for_test(&entry_cgms).unwrap();

        let entry_xmic = std::fs::read(root.join(format!("{entry_stem}-xmic.bin")))
            .expect("R26 native January 1977 entry XMIC");
        assert_eq!(entry_xmic.len(), 150 * 8);
        for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(slot, row[0]);
            city.set_microsim_stat0(slot, row[1]);
            city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
        }

        let budget_rows =
            std::fs::read_to_string(root.join(format!("{entry_stem}-budget-rows.csv")))
                .expect("R26 native January 1977 budget rows");
        let mut lines = budget_rows.lines();
        assert_eq!(lines.next(), Some("row,field_60,field_64,field_68"));
        let mut seen_budget_rows = [false; 16];
        for line in lines {
            let fields: Vec<_> = line.split(',').collect();
            assert_eq!(fields.len(), 4);
            let row: usize = fields[0].parse().unwrap();
            assert!(row < seen_budget_rows.len() && !seen_budget_rows[row]);
            seen_budget_rows[row] = true;
            let offset = 0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4;
            let mut values = city.budget_misc_u32_values(offset, BUDGET_SERVICE_MISC_STRIDE);
            values[BUDGET_SERVICE_FUNDING_FIELD] = fields[2].parse::<i32>().unwrap() as u32;
            city.set_budget_misc_u32_values(offset, &values);
        }
        assert!(seen_budget_rows.into_iter().all(|seen| seen));
        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 1977,
                month: 1
            })
        );
        assert_eq!(city.mac_state_misc_u32_at(0x0010), Some(23_100));

        let entry_ram = std::fs::read(root.join("code3-export162-entry-age23100-tick81003.ram"))
            .expect("R26 native January 1977 entry RAM");
        assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
        let a5 = u32::from_be_bytes(entry_ram[0x904..0x908].try_into().unwrap()) as usize;
        let power_offset = a5 + 0xf00a - 0x10000;
        let power_summary = u32::from_be_bytes(
            entry_ram[power_offset..power_offset + 4]
                .try_into()
                .unwrap(),
        );
        city.set_mac_power_service_summary(power_summary);
        let arrest_offset = a5 + 0xfe04 - 0x10000;
        let live_arrest = u16::from_be_bytes(
            entry_ram[arrest_offset..arrest_offset + 2]
                .try_into()
                .unwrap(),
        );
        city.set_mac_monthly_arrest_total_for_test(live_arrest);
        let entry_reencoded = crate::city::cgms_v4_from_city_for_test(&city).unwrap();
        assert_eq!(entry_reencoded, entry_cgms, "native entry CGMS inputs");

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(0x749e_d81e);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0xac86_e602);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(0x9e26);
        let funding =
            std::array::from_fn(|row| mac_budget_service_funding_raw_for_city(&state.city, row));
        let tax_rates =
            std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
        state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

        assert_eq!(state.mac_process_rng.seed(), 0x53b7_e7ff, "QuickDraw");
        assert_eq!(state.mac_game_rng.state(), 0xac86_e602, "game LCG");
        assert_eq!(state.mac_app_lfsr.state(), 0x27b9, "app LFSR");
        let native_xmic = std::fs::read(root.join(format!("{return_stem}-xmic.bin")))
            .expect("R26 native January 1977 return XMIC");
        assert_eq!(native_xmic.len(), 150 * 8);
        for slot in 0..150 {
            let row = state.city.microsim_at(slot).unwrap();
            let citygame_row = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            assert_eq!(
                &citygame_row,
                &native_xmic[slot * 8..slot * 8 + 8],
                "Flint January 1977 CODE 3 XMIC slot {slot}"
            );
        }

        let native_return_cgms = std::fs::read(root.join(format!("{return_stem}.cgms")))
            .expect("R26 native January 1977 return CGMS");
        let citygame_return_cgms = crate::city::cgms_v4_from_city_for_test(&state.city).unwrap();
        assert_eq!(
            citygame_return_cgms, native_return_cgms,
            "native return CGMS"
        );

        let save_path = std::env::temp_dir().join(format!(
            "citygame-r26-flint-annual-code3-1977-{}.city",
            std::process::id()
        ));
        state.city.save(&save_path).unwrap();
        let reloaded = City::load(&save_path).unwrap();
        std::fs::remove_file(&save_path).unwrap();
        assert_eq!(reloaded.kind, CityFileKind::MacCity);
        assert_eq!(reloaded.mac_monthly_arrest_total(), 0x022f);
        let reloaded_cgms = crate::city::cgms_v4_from_city_for_test(&reloaded).unwrap();
        let reload_differences = reloaded_cgms
            .iter()
            .zip(&native_return_cgms)
            .enumerate()
            .filter_map(|(offset, (local, native))| (local != native).then_some(offset))
            .collect::<Vec<_>>();
        assert!(
            reload_differences.is_empty(),
            "native return state after Mac save/reload differs at {} CGMS bytes; first={:?}",
            reload_differences.len(),
            reload_differences
                .iter()
                .take(40)
                .map(|&offset| (offset, reloaded_cgms[offset], native_return_cgms[offset]))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    #[ignore = "requires private R26 Flint January 1976 CODE 3 capture fixtures"]
    fn mac_r26_flint_january_1976_code3_annual_xmic_matches_native_worker_and_save_reload() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R26_FLINT_CODE3_DIR")
                .expect("CITYGAME_MAC_R26_FLINT_CODE3_DIR must point to extracted R26 fixtures"),
        );
        let entry_tick = 67_746;
        let return_tick = 67_747;
        let entry_stem = format!("r26-live-inputs-code3-export162-entry-age22800-tick{entry_tick}");
        let return_stem =
            format!("r26-live-inputs-code3-export162-return-age22800-tick{return_tick}");
        let entry_cgms = std::fs::read(root.join(format!("{entry_stem}.cgms")))
            .expect("R26 native January 1976 CODE 3 entry CGMS");
        let mut city = crate::city::city_from_cgms_v4_for_test(&entry_cgms).unwrap();

        let entry_xmic = std::fs::read(root.join(format!("{entry_stem}-xmic.bin")))
            .expect("R26 native January 1976 entry XMIC");
        assert_eq!(entry_xmic.len(), 150 * 8);
        for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(slot, row[0]);
            city.set_microsim_stat0(slot, row[1]);
            city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
        }

        let budget_rows =
            std::fs::read_to_string(root.join(format!("{entry_stem}-budget-rows.csv")))
                .expect("R26 native January 1976 budget rows");
        let mut lines = budget_rows.lines();
        assert_eq!(lines.next(), Some("row,field_60,field_64,field_68"));
        let mut seen_budget_rows = [false; 16];
        for line in lines {
            let fields: Vec<_> = line.split(',').collect();
            assert_eq!(fields.len(), 4);
            let row: usize = fields[0].parse().unwrap();
            assert!(row < seen_budget_rows.len() && !seen_budget_rows[row]);
            seen_budget_rows[row] = true;
            let offset = 0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4;
            let mut values = city.budget_misc_u32_values(offset, BUDGET_SERVICE_MISC_STRIDE);
            values[BUDGET_SERVICE_FUNDING_FIELD] = fields[2].parse::<i32>().unwrap() as u32;
            city.set_budget_misc_u32_values(offset, &values);
        }
        assert!(seen_budget_rows.into_iter().all(|seen| seen));
        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 1976,
                month: 1
            })
        );
        assert_eq!(city.mac_state_misc_u32_at(0x0010), Some(22_800));

        let entry_ram = std::fs::read(root.join(format!(
            "code3-export162-entry-age22800-tick{entry_tick}.ram"
        )))
        .expect("R26 native January 1976 entry RAM");
        assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
        let read_global = |ram: &[u8], relative: usize, size: usize| {
            let a5 = u32::from_be_bytes(ram[0x904..0x908].try_into().unwrap()) as usize;
            let offset = a5 + relative - 0x1_0000;
            match size {
                2 => u16::from_be_bytes(ram[offset..offset + 2].try_into().unwrap()) as u32,
                4 => u32::from_be_bytes(ram[offset..offset + 4].try_into().unwrap()),
                _ => panic!("unexpected Mac global width {size}"),
            }
        };
        city.set_mac_power_service_summary(read_global(&entry_ram, 0xf00a, 4));
        city.set_mac_monthly_arrest_total_for_test(read_global(&entry_ram, 0xfe04, 2) as u16);
        assert_eq!(
            crate::city::cgms_v4_from_city_for_test(&city).unwrap(),
            entry_cgms,
            "rehydrated native entry CGMS"
        );

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(0x07cd_e8d8);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0x7b8c_6177);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(0x4042);
        let funding =
            std::array::from_fn(|row| mac_budget_service_funding_raw_for_city(&state.city, row));
        let tax_rates =
            std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
        state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

        assert_eq!(state.mac_process_rng.seed(), 0x1aba_417a, "QuickDraw");
        assert_eq!(state.mac_game_rng.state(), 0x7b8c_6177, "game LCG");
        assert_eq!(state.mac_app_lfsr.state(), 0x8084, "app LFSR");
        let native_xmic = std::fs::read(root.join(format!("{return_stem}-xmic.bin")))
            .expect("R26 native January 1976 return XMIC");
        assert_eq!(native_xmic.len(), 150 * 8);
        for slot in 0..150 {
            let row = state.city.microsim_at(slot).unwrap();
            let citygame_row = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            assert_eq!(
                &citygame_row,
                &native_xmic[slot * 8..slot * 8 + 8],
                "Flint January 1976 CODE 3 XMIC slot {slot}"
            );
        }

        let native_return_cgms = std::fs::read(root.join(format!("{return_stem}.cgms")))
            .expect("R26 native January 1976 return CGMS");
        let citygame_return_cgms = crate::city::cgms_v4_from_city_for_test(&state.city).unwrap();
        assert_eq!(
            citygame_return_cgms, native_return_cgms,
            "native CODE 3 return CGMS"
        );

        let return_ram = std::fs::read(root.join(format!(
            "code3-export162-return-age22800-tick{return_tick}.ram"
        )))
        .expect("R26 native January 1976 return RAM");
        let return_arrest = read_global(&return_ram, 0xfe04, 2) as u16;
        let save_path = std::env::temp_dir().join(format!(
            "citygame-r26-flint-annual-code3-1976-{}.city",
            std::process::id()
        ));
        state.city.save(&save_path).unwrap();
        let reloaded = City::load(&save_path).unwrap();
        std::fs::remove_file(&save_path).unwrap();
        assert_eq!(reloaded.kind, CityFileKind::MacCity);
        assert_eq!(reloaded.mac_monthly_arrest_total(), return_arrest);
        assert_eq!(
            crate::city::cgms_v4_from_city_for_test(&reloaded).unwrap(),
            native_return_cgms,
            "native CODE 3 return state after Mac save/reload"
        );
    }

    #[test]
    #[ignore = "requires private R26 Flint January 1976 CODE 14 capture fixtures"]
    fn mac_r26_flint_january_1976_code14_day_dispatch_matches_native_return() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R26_FLINT_CODE3_DIR")
                .expect("CITYGAME_MAC_R26_FLINT_CODE3_DIR must point to extracted R26 fixtures"),
        );
        let entry = std::fs::read(root.join("code14-r26-jan1976-dispatch-entry-live-state.cgms"))
            .expect("R26 native January 1976 CODE 14 entry CGMS");
        let native_return =
            std::fs::read(root.join("code14-r26-jan1976-dispatch-return-live-state.cgms"))
                .expect("R26 native January 1976 CODE 14 return CGMS");
        let city = crate::city::city_from_cgms_v4_for_test(&entry).unwrap();
        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 1976,
                month: 1
            })
        );
        assert_eq!(city.mac_state_misc_u32_at(0x0010), Some(22_800));

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        state.mode = AppMode::CityView;
        state.traffic.set_speed(GameSpeed::Cheetah);
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(0x3bad_4bbd);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(0x7a0d_5a49);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(0x73bf);

        state.handle_simulation_day_advanced(1976, 1, 1);

        assert_eq!(state.mac_process_rng.seed(), 0x3bad_4bbd, "QuickDraw");
        assert_eq!(state.mac_game_rng.state(), 0x7a0d_5a49, "game LCG");
        assert_eq!(state.mac_app_lfsr.state(), 0x73bf, "app LFSR");
        let citygame_return = crate::city::cgms_v4_from_city_for_test(&state.city).unwrap();
        assert_eq!(
            citygame_return, native_return,
            "R26 January 1976 CODE 14 day-dispatch return CGMS"
        );
    }

    #[test]
    #[ignore = "requires private R21 generated-New-City CODE 3 capture fixtures"]
    fn mac_r21_generated_new_city_code3_annual_xmic_matches_native_workers() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R21_NEW_CITY_CODE3_DIR")
                .expect("CITYGAME_MAC_R21_NEW_CITY_CODE3_DIR must point to extracted fixtures"),
        );
        let cases = [
            (
                1901,
                300,
                83_683,
                83_684,
                0x5efa_f433,
                0x5efa_f433,
                0x6e69,
                0xdcd2,
                0x4ed9_4644,
            ),
            (
                1902,
                600,
                92_523,
                92_523,
                0x2cad_f1ca,
                0x2cad_f1ca,
                0x7de0,
                0xfbc0,
                0x4ed9_4644,
            ),
            (
                1903,
                900,
                101_353,
                101_354,
                0x0b78_d87e,
                0x0b78_d87e,
                0x03cc,
                0x0798,
                0x4ed9_4644,
            ),
            (
                1904,
                1200,
                110_256,
                110_257,
                0x3499_a82d,
                0x3499_a82d,
                0x5a9a,
                0xb534,
                0x4ed9_4644,
            ),
            (
                1905,
                1500,
                119_081,
                119_081,
                0x4c0a_a9df,
                0x4c0a_a9df,
                0x66be,
                0xcd7c,
                0x4ed9_4644,
            ),
            (
                1906,
                1800,
                127_850,
                127_851,
                0x46a9_a229,
                0x46a9_a229,
                0xde0b,
                0xa7e3,
                0x4ed9_4644,
            ),
            (
                1907,
                2100,
                136_684,
                136_685,
                0x7536_8457,
                0x7536_8457,
                0x174b,
                0x2e96,
                0x4ed9_4644,
            ),
            (
                1908,
                2400,
                145_749,
                145_749,
                0x35c3_d0e3,
                0x35c3_d0e3,
                0xc62c,
                0x97ad,
                0x4ed9_4644,
            ),
            (
                1909,
                2700,
                154_668,
                154_670,
                0x560c_14f6,
                0x560c_14f6,
                0x7545,
                0xea8a,
                0x4ed9_4644,
            ),
            (
                1910,
                3000,
                163_567,
                163_568,
                0x1fe9_0161,
                0x1fe9_0161,
                0x92bd,
                0x3e8f,
                0x4ed9_4644,
            ),
            (
                1911,
                3300,
                172_363,
                172_364,
                0x2911_0ef2,
                0x2911_0ef2,
                0x3352,
                0x66a4,
                0x4ed9_4644,
            ),
            (
                1912,
                3600,
                181_144,
                181_145,
                0x7034_49c2,
                0x7034_49c2,
                0xb727,
                0x75bb,
                0x4ed9_4644,
            ),
            (
                1913,
                3900,
                189_897,
                189_898,
                0x276e_ab48,
                0x276e_ab48,
                0xa3e6,
                0x5c39,
                0x4ed9_4644,
            ),
            (
                1914,
                4200,
                198_641,
                198_642,
                0x5b84_b772,
                0x5b84_b772,
                0x415f,
                0x82be,
                0x4ed9_4644,
            ),
            (
                1915,
                4500,
                207_384,
                207_385,
                0x7867_c01b,
                0x7867_c01b,
                0xb90f,
                0x69eb,
                0x4ed9_4644,
            ),
            (
                1916,
                4800,
                216_125,
                216_126,
                0x3a30_84d1,
                0x3a30_84d1,
                0x31b2,
                0x6364,
                0x4ed9_4644,
            ),
            (
                1917,
                5100,
                224_862,
                224_864,
                0x3b14_7611,
                0x3b14_7611,
                0x42e1,
                0x85c2,
                0x4ed9_4644,
            ),
            (
                1918,
                5400,
                233_599,
                233_600,
                0x175f_3a8f,
                0x175f_3a8f,
                0xd10f,
                0xb9eb,
                0x4ed9_4644,
            ),
            (
                1919,
                5700,
                242_345,
                242_346,
                0x638d_a021,
                0x638d_a021,
                0x2a43,
                0x5486,
                0x4ed9_4644,
            ),
            (
                1920,
                6000,
                254_697,
                254_698,
                0x4b82_ce0f,
                0x4b82_ce0f,
                0xb87f,
                0x6b0b,
                0x4ed9_4644,
            ),
            (
                1921,
                6300,
                263_448,
                263_448,
                0x7237_14ff,
                0x7237_14ff,
                0x4b51,
                0x96a2,
                0x4ed9_4644,
            ),
            (
                1922,
                6600,
                272_186,
                272_187,
                0x48b2_90ae,
                0x48b2_90ae,
                0xf66f,
                0xf72b,
                0x4ed9_4644,
            ),
            (
                1923,
                6900,
                280_927,
                280_928,
                0x47da_b4c3,
                0x47da_b4c3,
                0xe481,
                0xd2f7,
                0x4ed9_4644,
            ),
            (
                1924,
                7200,
                289_662,
                289_664,
                0x58c3_2ada,
                0x58c3_2ada,
                0x1e26,
                0x3c4c,
                0x4ed9_4644,
            ),
            (
                1925,
                7500,
                298_400,
                298_402,
                0x34d4_9673,
                0x34d4_9673,
                0x9d35,
                0x219f,
                0x4ed9_4644,
            ),
            (
                1926,
                7800,
                307_138,
                307_140,
                0x2455_1a96,
                0x2455_1a96,
                0xf244,
                0xff7d,
                0x4ed9_4644,
            ),
            (
                1927,
                8100,
                315_884,
                315_885,
                0x2f03_3c3f,
                0x2f03_3c3f,
                0x6c6d,
                0xd8da,
                0x4ed9_4644,
            ),
            (
                1928,
                8400,
                324_618,
                324_619,
                0x765f_14a8,
                0x765f_14a8,
                0xed12,
                0xc1d1,
                0x4ed9_4644,
            ),
            (
                1929,
                8700,
                333_358,
                333_359,
                0x3f87_8a82,
                0x3f87_8a82,
                0x8bbb,
                0x0c83,
                0x4ed9_4644,
            ),
            (
                1930,
                9000,
                345_025,
                345_026,
                0x47e7_7efb,
                0x47e7_7efb,
                0x4c45,
                0x988a,
                0x4ed9_4644,
            ),
            (
                1933,
                9900,
                370_216,
                370_217,
                0x3b76_c487,
                0x3b76_c487,
                0x544c,
                0xa898,
                0x4ed9_4644,
            ),
            (
                1934,
                10200,
                378_953,
                378_954,
                0x0c8c_abfd,
                0x0c8c_abfd,
                0x3a6e,
                0x74dc,
                0x4ed9_4644,
            ),
        ];

        for (year, age, entry_tick, return_tick, qd_in, qd_out, lfsr_in, lfsr_out, game_lcg) in
            cases
        {
            let stem =
                |role: &str, tick: u32| format!("code3-export162-{role}-age{age}-tick{tick}");
            let entry_cgms =
                std::fs::read(root.join(format!("{}.cgms", stem("entry", entry_tick)))).unwrap();
            let mut city = crate::city::city_from_cgms_v4_for_test(&entry_cgms).unwrap();
            let entry_xmic =
                std::fs::read(root.join(format!("{}-xmic.bin", stem("entry", entry_tick))))
                    .unwrap();
            assert_eq!(entry_xmic.len(), 150 * 8);
            for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
                city.set_microsim_tile_id(slot, row[0]);
                city.set_microsim_stat0(slot, row[1]);
                city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
                city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
                city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
            }

            let native_budget_rows = std::fs::read_to_string(
                root.join(format!("{}-budget-rows.csv", stem("entry", entry_tick))),
            )
            .unwrap();
            let mut lines = native_budget_rows.lines();
            assert_eq!(lines.next(), Some("row,field_60,field_64,field_68"));
            let mut seen_budget_rows = [false; 16];
            for line in lines {
                let fields: Vec<_> = line.split(',').collect();
                assert_eq!(fields.len(), 4);
                let row: usize = fields[0].parse().unwrap();
                assert!(row < seen_budget_rows.len() && !seen_budget_rows[row]);
                seen_budget_rows[row] = true;
                let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
                for (field, raw) in fields[1..].iter().enumerate() {
                    values[field] = raw.parse::<i32>().unwrap() as u32;
                }
                city.set_budget_misc_u32_values(
                    0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4,
                    &values,
                );
            }
            assert!(seen_budget_rows.into_iter().all(|seen| seen));
            assert_eq!(
                city.saved_date(),
                Some(crate::city::CityDate { year, month: 1 })
            );
            assert_eq!(city.mac_state_misc_u32_at(0x0010), Some(age));

            let mut state = crate::app::tests::test_state(city);
            state.engine_fidelity = EngineFidelity::Mac68k;
            for mode in 0..3 {
                state.city.set_mac_transit_accumulator(mode, 0);
            }
            state.mac_process_rng = crate::mac_random::MacToolboxRng::new(qd_in);
            state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(game_lcg);
            state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(lfsr_in);
            let funding = std::array::from_fn(|row| {
                mac_budget_service_funding_raw_for_city(&state.city, row)
            });
            let tax_rates =
                std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
            state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

            assert_eq!(
                state.mac_process_rng.seed(),
                qd_out,
                "year {year} QuickDraw"
            );
            assert_eq!(state.mac_game_rng.state(), game_lcg, "year {year} game LCG");
            assert_eq!(state.mac_app_lfsr.state(), lfsr_out, "year {year} app LFSR");
            let native_xmic =
                std::fs::read(root.join(format!("{}-xmic.bin", stem("return", return_tick))))
                    .unwrap();
            assert_eq!(native_xmic.len(), 150 * 8);
            for slot in 0..150 {
                let row = state.city.microsim_at(slot).unwrap();
                let citygame_row = [
                    row.tile_id,
                    row.stat0,
                    (row.stat1 >> 8) as u8,
                    row.stat1 as u8,
                    (row.stat2 >> 8) as u8,
                    row.stat2 as u8,
                    (row.stat3 >> 8) as u8,
                    row.stat3 as u8,
                ];
                assert_eq!(
                    &citygame_row,
                    &native_xmic[slot * 8..slot * 8 + 8],
                    "annual CODE 3 export-162 generated New City year {year}, slot {slot}"
                );
            }
        }
    }

    #[test]
    #[ignore = "requires private R15 2034 CODE 3 capture and Mac paper resources"]
    fn mac_r15_january_2034_aged_plant_opens_native_story_path() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R15_2031_2033_CODE3_CAPTURE_DIR").unwrap(),
        );
        let paper_pack =
            std::path::PathBuf::from(std::env::var_os("CITYGAME_MAC_PAPER_PACK").unwrap());
        let stem = |role: &str, tick: u32| format!("code3-export162-{role}-age40200-tick{tick}");
        let entry_tick = 431_614;
        let return_tick = 435_271;
        let entry_cgms =
            std::fs::read(root.join(format!("{}.cgms", stem("entry", entry_tick)))).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&entry_cgms).unwrap();
        city.name = "AutoDebt".to_owned();
        city.kind = crate::city::CityFileKind::MacCity;
        let entry_xmic =
            std::fs::read(root.join(format!("{}-xmic.bin", stem("entry", entry_tick)))).unwrap();
        assert_eq!(entry_xmic.len(), 150 * 8);
        for (slot, row) in entry_xmic.chunks_exact(8).enumerate() {
            city.set_microsim_tile_id(slot, row[0]);
            city.set_microsim_stat0(slot, row[1]);
            city.set_microsim_stat1(slot, u16::from_be_bytes([row[2], row[3]]));
            city.set_microsim_stat2(slot, u16::from_be_bytes([row[4], row[5]]));
            city.set_microsim_stat3(slot, u16::from_be_bytes([row[6], row[7]]));
        }

        let entry_ram = std::fs::read(root.join(format!(
            "code3-export162-entry-age40200-tick{entry_tick}.ram"
        )))
        .unwrap();
        assert_eq!(entry_ram.len(), 16 * 1024 * 1024);
        let native_u32 = |address: usize| {
            u32::from_be_bytes(entry_ram[address..address + 4].try_into().unwrap())
        };
        let native_u16 = |address: usize| {
            u16::from_be_bytes(entry_ram[address..address + 2].try_into().unwrap())
        };
        let a5 = native_u32(0x904) as usize;
        let qd_port = native_u32(a5) as usize;
        let qd_seed = native_u32(qd_port - 126);
        let game_lcg = native_u32(a5 - 8);
        let app_lfsr = native_u16(a5 - 2);
        let budget_table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
        for row in 0..16 {
            let start = budget_table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }

        let settings = std::env::temp_dir().join(format!(
            "citygame-r15-2034-paper-settings-{}.json",
            std::process::id()
        ));
        std::fs::write(
            &settings,
            serde_json::json!({"schema_version": 1, "original_graphics": paper_pack}).to_string(),
        )
        .unwrap();
        let profile = crate::asset_profile::AssetProfile::load_from(settings.clone()).unwrap();
        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        state.mode = AppMode::CityView;
        state.mac_process_rng = crate::mac_random::MacToolboxRng::new(qd_seed);
        state.mac_game_rng = crate::mac_random::MacGameLcgRng::new(game_lcg);
        state.mac_app_lfsr = crate::mac_random::MacAppLfsrRng::new(app_lfsr);
        state.mac_newspaper.tick_word = Some(entry_tick as u16 as i16);
        // The CGMS fixture retains the native game's unrelated option word at
        // 0x100c; this capture's visible newspaper is the AutoDebt Picayune.
        state
            .city
            .set_mac_state_misc_u32_at(MISC_NEWSPAPER_CHOICE_OFFSET, 0);
        // CGMS MISC carries stale route totals (including 330 bus passengers),
        // while the native CODE 3 entry XMIC shows all three transit words at
        // zero. Restore the worker input from the paired entry boundary.
        for mode in 0..3 {
            state.city.set_mac_transit_accumulator(mode, 0);
        }
        state.configure_original_newspaper_data(&profile);

        let funding =
            std::array::from_fn(|row| mac_budget_service_funding_raw_for_city(&state.city, row));
        let tax_rates =
            std::array::from_fn(|row| mac_budget_tax_rate_raw_for_city(&state.city, row));
        state.refresh_mac_xmic_with_arcologies(funding, tax_rates);

        assert!(
            (0..7).any(|slot| {
                let row = state.city.mac_story_record(slot);
                row[0] == 0x24 && row[2] == 6
            }),
            "the coal-plant story is priority-inserted into the live queue"
        );
        // The CGMS fixture preserves annual XMIC and city bookkeeping but not
        // a usable Mac story queue; its queue dwords decode as native pointer
        // fragments. The separate production regression covers first paint.

        let native_xmic =
            std::fs::read(root.join(format!("{}-xmic.bin", stem("return", return_tick)))).unwrap();
        for slot in 0..150 {
            let row = state.city.microsim_at(slot).unwrap();
            let citygame_row = [
                row.tile_id,
                row.stat0,
                (row.stat1 >> 8) as u8,
                row.stat1 as u8,
                (row.stat2 >> 8) as u8,
                row.stat2 as u8,
                (row.stat3 >> 8) as u8,
                row.stat3 as u8,
            ];
            assert_eq!(
                &citygame_row,
                &native_xmic[slot * 8..slot * 8 + 8],
                "annual plant story XMIC slot {slot}"
            );
        }
        std::fs::remove_file(settings).unwrap();
    }

    #[test]
    #[ignore = "requires private R14 and R15 January budget-panel RAM and CGMS captures"]
    fn mac_captured_annual_budget_panel_projection_matches_and_survives_save_reload() {
        let cases = [
            (
                "CITYGAME_MAC_R14_JAN2116_BUDGET_CAPTURE_DIR",
                "budget-review-age64800-current",
                2116,
                64_800,
                -13_842,
                -142,
                -142,
                -13_984,
            ),
            (
                "CITYGAME_MAC_R15_JAN2025_BUDGET_CAPTURE_DIR",
                "r15-budget-review-jan2025-current",
                2025,
                37_500,
                -2_269,
                238,
                236,
                -2_031,
            ),
            (
                "CITYGAME_MAC_R15_JAN2026_BUDGET_CAPTURE_DIR",
                "r15-jan2026-current",
                2026,
                37_800,
                -2_031,
                250,
                249,
                -1_781,
            ),
            (
                "CITYGAME_MAC_R15_JAN2027_BUDGET_CAPTURE_DIR",
                "r15-jan2027-entry",
                2027,
                38_100,
                -1_780,
                220,
                232,
                -1_560,
            ),
            (
                "CITYGAME_MAC_R15_JAN2028_BUDGET_CAPTURE_DIR",
                "r15-jan2028-review-entry",
                2028,
                38_400,
                -1_559,
                236,
                241,
                -1_323,
            ),
            (
                "CITYGAME_MAC_R15_JAN2029_BUDGET_CAPTURE_DIR",
                "r15-jan2029-review-entry",
                2029,
                38_700,
                -1_322,
                232,
                222,
                -1_090,
            ),
            (
                "CITYGAME_MAC_R15_JAN2030_BUDGET_CAPTURE_DIR",
                "r15-jan2030-review-entry",
                2030,
                39_000,
                -1_090,
                231,
                286,
                -859,
            ),
            (
                "CITYGAME_MAC_R15_JAN2045_BUDGET_CAPTURE_DIR",
                "r15-jan2045-review-entry",
                2045,
                43_500,
                271,
                -224,
                -230,
                47,
            ),
            (
                "CITYGAME_MAC_R15_JAN2046_BUDGET_CAPTURE_DIR",
                "current-jan2046-20261124",
                2046,
                43_800,
                44,
                -231,
                -231,
                -187,
            ),
            (
                "CITYGAME_MAC_R15_JAN2047_BUDGET_CAPTURE_DIR",
                "r15-jan2047-review-readonly-20261124",
                2047,
                44_100,
                -188,
                -235,
                -241,
                -423,
            ),
            (
                "CITYGAME_MAC_R15_JAN2048_BUDGET_CAPTURE_DIR",
                "r15-jan2048-review-readonly-20261124",
                2048,
                44_400,
                -424,
                -241,
                -248,
                -665,
            ),
            (
                "CITYGAME_MAC_R15_JAN2049_BUDGET_CAPTURE_DIR",
                "r15-jan2049-review-readonly-20261124",
                2049,
                44_700,
                -666,
                -248,
                -248,
                -914,
            ),
            (
                "CITYGAME_MAC_R15_JAN2050_BUDGET_CAPTURE_DIR",
                "r15-jan2050-review-readonly-20261124",
                2050,
                45_000,
                -914,
                -248,
                -248,
                -1_162,
            ),
            (
                "CITYGAME_MAC_R15_JAN2058_BUDGET_CAPTURE_DIR",
                "r15-jan2058-review-readonly-20261124",
                2058,
                47_400,
                -2_898,
                -248,
                -248,
                -3_146,
            ),
            (
                "CITYGAME_MAC_R15_JAN2059_BUDGET_CAPTURE_DIR",
                "r15-jan2059-review-readonly-20261124",
                2059,
                47_700,
                -3_146,
                -248,
                -248,
                -3_394,
            ),
            (
                "CITYGAME_MAC_R15_JAN2063_BUDGET_CAPTURE_DIR",
                "jan2063-budget-review-before-done-20261124",
                2063,
                48_900,
                -4_138,
                -248,
                -248,
                -4_386,
            ),
            (
                "CITYGAME_MAC_R14_JAN2162_BUDGET_CAPTURE_DIR",
                "current-jan2162-20261124",
                2162,
                78_600,
                -17_519,
                -5,
                -5,
                -17_524,
            ),
            (
                "CITYGAME_MAC_R14_JAN2163_BUDGET_CAPTURE_DIR",
                "current-jan2163-20261124",
                2163,
                78_900,
                -17_524,
                -5,
                -5,
                -17_529,
            ),
            (
                "CITYGAME_MAC_R14_JAN2164_BUDGET_CAPTURE_DIR",
                "current-jan2164-20261124",
                2164,
                79_200,
                -17_529,
                -5,
                -5,
                -17_534,
            ),
            (
                "CITYGAME_MAC_R14_JAN2165_BUDGET_CAPTURE_DIR",
                "r14-jan2165-review-readonly-20261124",
                2165,
                79_500,
                -17_534,
                -5,
                -5,
                -17_539,
            ),
        ];

        for (dir_env, stem, year, age, funds, ytd, estimate, end_of_year) in cases {
            let root = std::path::PathBuf::from(std::env::var_os(dir_env).unwrap());
            let cgms = std::fs::read(root.join(format!("{stem}.cgms"))).unwrap();
            let mut city = crate::city::city_from_cgms_v4_for_test(&cgms).unwrap();
            city.kind = CityFileKind::MacCity;
            city.name = "AutoDebt".to_owned();
            assert_eq!(
                city.saved_date(),
                Some(crate::city::CityDate { year, month: 1 }),
                "year {year} date from captured CGMS state"
            );

            let ram = std::fs::read(root.join(format!("{stem}.ram"))).unwrap();
            let native_u32 =
                |address: usize| u32::from_be_bytes(ram[address..address + 4].try_into().unwrap());
            let a5 = native_u32(0x904) as usize;
            assert_eq!(native_u32(a5 + 0xefa4 - 0x10000), age, "year {year} age");
            let native_funds = native_u32(a5 + 0xefac - 0x10000) as i32;
            assert_eq!(native_funds, funds, "year {year} funds");
            city.set_city_funds(native_funds);
            let table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
            assert!(table + 16 * 0x70 <= ram.len());
            for row in 0..16 {
                let start = table + row * 0x70;
                let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
                for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                    values[field] = native_u32(start + offset);
                }
                city.set_budget_misc_u32_values(
                    0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4,
                    &values,
                );
            }

            assert_eq!(
                city.saved_date(),
                Some(crate::city::CityDate { year, month: 1 })
            );
            assert_eq!(city.city_funds(), funds);
            let entries = entries_for_city_for_month(&city, EngineFidelity::Mac68k, 1, true);
            let summary = mac_cashflow_summary(&entries, i64::from(city.city_funds()));
            assert_eq!(
                summary,
                MacCashflowSummary {
                    year_to_date: ytd,
                    estimated: estimate,
                    end_of_year_funds: end_of_year,
                },
                "captured January {year} AutoDebt review"
            );

            let save_path = std::env::temp_dir().join(format!(
                "citygame-mac-annual-budget-{year}-{}.city",
                std::process::id()
            ));
            city.save(&save_path).unwrap();
            let reloaded = City::load(&save_path).unwrap();
            std::fs::remove_file(&save_path).unwrap();
            assert_eq!(reloaded.kind, CityFileKind::MacCity);
            assert_eq!(
                reloaded.saved_date(),
                Some(crate::city::CityDate { year, month: 1 })
            );
            assert_eq!(reloaded.city_funds(), funds);
            let reloaded_entries =
                entries_for_city_for_month(&reloaded, EngineFidelity::Mac68k, 1, true);
            assert_eq!(
                mac_cashflow_summary(&reloaded_entries, i64::from(reloaded.city_funds())),
                summary,
                "captured January {year} projection must persist through Mac save/reload"
            );
        }
    }

    #[test]
    #[ignore = "requires private R15 January 2060 review RAM and CGMS capture"]
    fn mac_r15_january_2060_budget_review_matches_native_panel_and_survives_save_reload() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R15_JAN2060_BUDGET_CAPTURE_DIR").unwrap(),
        );
        let stem = "r15-jan2060-review-readonly-20261124";
        let cgms = std::fs::read(root.join(format!("{stem}.cgms"))).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&cgms).unwrap();
        city.kind = CityFileKind::MacCity;
        city.name = "AutoDebt".to_owned();
        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2060,
                month: 1
            })
        );

        let ram = std::fs::read(root.join(format!("{stem}.ram"))).unwrap();
        assert_eq!(ram.len(), 16 * 1024 * 1024);
        let native_u32 =
            |address: usize| u32::from_be_bytes(ram[address..address + 4].try_into().unwrap());
        let a5 = native_u32(0x904) as usize;
        let age_address = a5 + 0xefa4 - 0x10000;
        let funds_address = a5 + 0xefac - 0x10000;
        assert_eq!(native_u32(age_address), 48_000);
        let funds = native_u32(funds_address) as i32;
        assert_eq!(funds, -3_394);
        city.set_city_funds(funds);

        let table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
        assert!(table + 16 * 0x70 <= ram.len());
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }

        let entries = entries_for_city_for_month(&city, EngineFidelity::Mac68k, 1, true);
        let summary = mac_cashflow_summary(&entries, i64::from(funds));
        assert_eq!(
            summary,
            MacCashflowSummary {
                year_to_date: -248,
                estimated: -248,
                end_of_year_funds: -3_642,
            }
        );

        let save_path = std::env::temp_dir().join(format!(
            "citygame-mac-annual-budget-2060-{}.city",
            std::process::id()
        ));
        city.save(&save_path).unwrap();
        let reloaded = City::load(&save_path).unwrap();
        std::fs::remove_file(&save_path).unwrap();
        assert_eq!(reloaded.kind, CityFileKind::MacCity);
        assert_eq!(
            reloaded.saved_date(),
            Some(crate::city::CityDate {
                year: 2060,
                month: 1
            })
        );
        assert_eq!(reloaded.city_funds(), funds);
        let reloaded_entries =
            entries_for_city_for_month(&reloaded, EngineFidelity::Mac68k, 1, true);
        assert_eq!(
            mac_cashflow_summary(&reloaded_entries, i64::from(reloaded.city_funds())),
            summary
        );
    }

    #[test]
    #[ignore = "requires private R15 January 2063 review RAM and CGMS capture"]
    fn mac_r15_january_2063_budget_review_matches_native_panel_and_survives_save_reload() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R15_JAN2063_BUDGET_CAPTURE_DIR").unwrap(),
        );
        let stem = "jan2063-budget-review-before-done-20261124";
        let cgms = std::fs::read(root.join(format!("{stem}.cgms"))).unwrap();
        let mut city = crate::city::city_from_cgms_v4_for_test(&cgms).unwrap();
        city.kind = CityFileKind::MacCity;
        city.name = "AutoDebt".to_owned();
        assert_eq!(
            city.saved_date(),
            Some(crate::city::CityDate {
                year: 2063,
                month: 1
            })
        );

        let ram = std::fs::read(root.join(format!("{stem}.ram"))).unwrap();
        assert_eq!(ram.len(), 16 * 1024 * 1024);
        let native_u32 =
            |address: usize| u32::from_be_bytes(ram[address..address + 4].try_into().unwrap());
        let a5 = native_u32(0x904) as usize;
        let age_address = a5 + 0xefa4 - 0x10000;
        let funds_address = a5 + 0xefac - 0x10000;
        assert_eq!(native_u32(age_address), 48_900);
        let funds = native_u32(funds_address) as i32;
        assert_eq!(funds, -4_138);
        city.set_city_funds(funds);

        let table = native_u32(a5 + 0xfd66 - 0x10000) as usize;
        assert!(table + 16 * 0x70 <= ram.len());
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }

        let entries = entries_for_city_for_month(&city, EngineFidelity::Mac68k, 1, true);
        let summary = mac_cashflow_summary(&entries, i64::from(funds));
        assert_eq!(
            summary,
            MacCashflowSummary {
                year_to_date: -248,
                estimated: -248,
                end_of_year_funds: -4_386,
            }
        );

        let save_path = std::env::temp_dir().join(format!(
            "citygame-mac-annual-budget-2063-{}.city",
            std::process::id()
        ));
        city.save(&save_path).unwrap();
        let reloaded = City::load(&save_path).unwrap();
        std::fs::remove_file(&save_path).unwrap();
        assert_eq!(reloaded.kind, CityFileKind::MacCity);
        assert_eq!(
            reloaded.saved_date(),
            Some(crate::city::CityDate {
                year: 2063,
                month: 1
            })
        );
        assert_eq!(reloaded.city_funds(), funds);
        let reloaded_entries =
            entries_for_city_for_month(&reloaded, EngineFidelity::Mac68k, 1, true);
        assert_eq!(
            mac_cashflow_summary(&reloaded_entries, i64::from(reloaded.city_funds())),
            summary
        );
    }

    #[test]
    #[ignore = "requires private R38 November 1975 mid-year Police edit RAM captures and Flint.city"]
    fn mac_r38_november_1975_midyear_police_decrease_matches_native_budget_window() {
        let root =
            std::path::PathBuf::from(std::env::var_os("CITYGAME_MAC_R38_CAPTURE_DIR").unwrap());
        let read = |name: &str| std::fs::read(root.join(name)).unwrap();
        let (pre, edit) = (read("pre.ram"), read("edit.ram"));
        let u32_at = |ram: &[u8], address: usize| {
            u32::from_be_bytes(ram[address..address + 4].try_into().unwrap())
        };
        let a5 = u32_at(&pre, 0x904) as usize;
        let at_a5 = |offset: usize| a5 + offset - 0x10000;
        assert_eq!(
            pre[at_a5(0xe4ae)],
            0,
            "mid-year window, not the annual review"
        );
        let table = u32_at(&pre, at_a5(0xfd66)) as usize;

        let mut city = City::load(std::env::var("CITYGAME_MAC_R31_FLINT_CITY").unwrap()).unwrap();
        city.set_saved_date(crate::city::CityDate {
            year: 1975,
            month: 11,
        });
        city.set_city_funds(u32_at(&pre, at_a5(0xefac)) as i32);
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = u32_at(&pre, start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }
        assert_eq!(city.city_funds(), 19_587);
        let before = entries_for_city_for_month(&city, EngineFidelity::Mac68k, 11, false);
        // Native panel (06-budget-open.png): YTD 425, estimate 466, year end 20,053.
        assert_eq!(
            mac_cashflow_summary(&before, i64::from(city.city_funds())),
            MacCashflowSummary {
                year_to_date: 425,
                estimated: 466,
                end_of_year_funds: 20_053,
            }
        );

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        state.game_clock = crate::app::GameClock::new(1975, 11);
        state
            .city
            .set_mac_state_misc_u32_at(AUTO_BUDGET_MISC_OFFSET, u32::from(pre[a5 - 0x29fa]));
        assert!(state.adjust_budget_service_funding_from_dialog(0, -5));
        let edit_table = u32_at(&edit, at_a5(0xfd66)) as usize;
        for row in 0..16 {
            let native = |offset: usize| u32_at(&edit, edit_table + row * 0x70 + offset);
            let base = 0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4;
            assert_eq!(
                state.city.budget_misc_u32_at(base),
                Some(native(96)),
                "row {row} current"
            );
            assert_eq!(
                state.city.budget_misc_u32_at(base + 4),
                Some(native(100)),
                "row {row} funding"
            );
            assert_eq!(
                state.city.budget_misc_u32_at(base + 8),
                Some(native(104)),
                "row {row} YTD"
            );
        }
        let after = entries_for_city_for_month(&state.city, EngineFidelity::Mac68k, 11, false);
        // Police projection: 8800 + 8 * 95 * 1 = 9560 (native +0x6c), divided by
        // the expense row's -1 divisor and shown as 796.
        assert_eq!(
            after[5].mac_estimate_pre_month_division,
            Some(-i64::from(u32_at(&edit, edit_table + 5 * 0x70 + 108) as i32))
        );
        // Native panel (07-after-police-down.png): estimate 470, year end 20,057.
        assert_eq!(
            mac_cashflow_summary(&after, i64::from(state.city.city_funds())),
            MacCashflowSummary {
                year_to_date: 425,
                estimated: 470,
                end_of_year_funds: 20_057,
            }
        );
    }

    #[test]
    #[ignore = "requires private R10 January 1996 before/after Police edit RAM captures"]
    fn mac_r10_january_1996_police_decrease_matches_native_budget_edit() {
        let root = std::path::PathBuf::from(
            std::env::var_os("CITYGAME_MAC_R10_BUDGET_CAPTURE_DIR").unwrap(),
        );
        let ram = std::fs::read(root.join("jan1996-budget-panel-ram.bin")).unwrap();
        let native_u32 =
            |address: usize| u32::from_be_bytes(ram[address..address + 4].try_into().unwrap());
        let a5 = native_u32(0x904) as usize;
        let at_a5 = |offset: usize| a5 + offset - 0x10000;
        let native_auto_budget = ram[a5 - 0x29fa];
        assert_eq!(native_auto_budget, 0);
        let table = native_u32(at_a5(0xfd66)) as usize;
        let native_annual_flag = ram[at_a5(0xe4ae)];
        assert_eq!(native_annual_flag, 0xff);
        assert!(table + 16 * 0x70 <= ram.len());

        let source_city = root
            .parent()
            .unwrap()
            .join("mac68k-story-window-r13-20261121")
            .join("AutoDebt.city");
        let mut city = City::load(source_city.clone()).unwrap();
        assert_eq!(city.kind, CityFileKind::MacCity);
        // The source file lacks CNAM, so City::load falls back to the filename.
        city.name = "AutoDebt".to_owned();
        city.set_saved_date(crate::city::CityDate {
            year: 1996,
            month: 1,
        });
        city.set_city_funds(native_u32(at_a5(0xefac)) as i32);
        for row in 0..16 {
            let start = table + row * 0x70;
            let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
            for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                values[field] = native_u32(start + offset);
            }
            city.set_budget_misc_u32_values(0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4, &values);
        }

        assert_eq!(city.city_funds(), -9_549);
        let before = entries_for_city_for_month(&city, EngineFidelity::Mac68k, 1, true);
        assert_eq!(
            mac_cashflow_summary(&before, i64::from(city.city_funds())),
            MacCashflowSummary {
                year_to_date: 346,
                estimated: 323,
                end_of_year_funds: -9_203,
            }
        );

        let mut state = crate::app::tests::test_state(city);
        state.engine_fidelity = EngineFidelity::Mac68k;
        state.game_clock = crate::app::GameClock::new(1996, 1);
        // The source save predates this captured session. Restore the option
        // byte from the paired live panel RAM rather than inheriting a stale
        // Auto-Budget setting from the older AutoDebt file.
        state
            .city
            .set_mac_state_misc_u32_at(AUTO_BUDGET_MISC_OFFSET, u32::from(native_auto_budget));
        assert!(!crate::app::budget::mac_auto_budget_enabled_for_city(
            &state.city
        ));
        assert_eq!(
            crate::app::dialog_input::city_info_dialog_hit_test_for_engine(
                Vec2::new(329.0, 228.0),
                (640, 480),
                CityInfoDialog::Budget,
                EngineFidelity::Mac68k,
            ),
            Some(CityInfoDialogAction::AdjustBudgetFunding {
                service_index: 0,
                delta: -5,
            })
        );
        assert!(state.adjust_budget_service_funding_from_dialog(0, -5));
        assert_eq!(
            state
                .city
                .budget_misc_u32_at(0x077c + 5 * BUDGET_SERVICE_MISC_STRIDE * 4 + 4),
            Some(95)
        );

        let after = entries_for_city_for_month(&state.city, EngineFidelity::Mac68k, 1, true);
        assert_eq!(
            mac_cashflow_summary(&after, i64::from(state.city.city_funds())),
            MacCashflowSummary {
                year_to_date: 346,
                estimated: 328,
                end_of_year_funds: -9_203,
            }
        );

        let save_path = std::env::temp_dir().join(format!(
            "citygame-r10-budget-edit-{}.city",
            std::process::id()
        ));
        state.city.save(&save_path).unwrap();
        let reloaded = City::load(&save_path).unwrap();
        std::fs::remove_file(&save_path).unwrap();
        assert_eq!(reloaded.kind, CityFileKind::MacCity);
        assert_eq!(reloaded.name, "AutoDebt");
        assert_eq!(reloaded.city_funds(), -9_549);
        assert_eq!(
            reloaded.budget_misc_u32_at(0x077c + 5 * BUDGET_SERVICE_MISC_STRIDE * 4 + 4),
            Some(95)
        );
        let reloaded_entries =
            entries_for_city_for_month(&reloaded, EngineFidelity::Mac68k, 1, true);
        assert_eq!(
            mac_cashflow_summary(&reloaded_entries, i64::from(reloaded.city_funds())),
            MacCashflowSummary {
                year_to_date: 346,
                estimated: 328,
                end_of_year_funds: -9_203,
            }
        );

        let after_done_ram = std::fs::read(root.join("jan1996-after-done-ram.bin")).unwrap();
        let after_done_u32 = |address: usize| {
            u32::from_be_bytes(after_done_ram[address..address + 4].try_into().unwrap())
        };
        let after_done_a5 = after_done_u32(0x904) as usize;
        assert_eq!(after_done_ram[after_done_a5 - 0x29fa], native_auto_budget);
        let native_settled_funds = after_done_u32(after_done_a5 + 0xefac - 0x10000) as i32;
        assert_eq!(native_settled_funds, -9_203);
        let after_done_table = after_done_u32(after_done_a5 + 0xfd66 - 0x10000) as usize;
        assert!(after_done_table + BUDGET_TOTAL_COUNT * 0x70 <= after_done_ram.len());

        // Follow CityGame's complete January review close, including the
        // annual worker and the CODE 4 monthly budget tail. The native paired
        // capture is three age units later, after this publication boundary.
        // Restore the captured armed annual flag because the older source save
        // predates the 1996 review boundary.
        state
            .city
            .set_mac_state_misc_low_byte_at(MISC_YEAR_END_OFFSET, native_annual_flag);
        assert!(state.mac_annual_budget_due(1996, 1));
        state.finish_mac_january_budget_review();
        assert_eq!(state.city.city_funds(), native_settled_funds);
        assert_eq!(state.city_info_dialog, None);
        for row in 0..BUDGET_TOTAL_COUNT {
            let native_start = after_done_table + row * 0x70 + 0x60;
            let native: [i32; 3] =
                std::array::from_fn(|field| after_done_u32(native_start + field * 4) as i32);
            let offset = 0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4;
            let values = state.city.budget_misc_u32_values(offset, 3);
            let local: [i32; 3] = std::array::from_fn(|field| values[field] as i32);
            assert_eq!(
                local, native,
                "Mac budget current/funding/YTD after the native January 1996 Done path, row {row}"
            );
        }

        let settled_path = std::env::temp_dir().join(format!(
            "citygame-r10-budget-settlement-{}.city",
            std::process::id()
        ));
        state.city.save(&settled_path).unwrap();
        let settled_reload = City::load(&settled_path).unwrap();
        std::fs::remove_file(&settled_path).unwrap();
        assert_eq!(settled_reload.city_funds(), native_settled_funds);
        for row in 0..BUDGET_TOTAL_COUNT {
            let native_start = after_done_table + row * 0x70 + 0x60;
            let offset = 0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4;
            let values = settled_reload.budget_misc_u32_values(offset, 3);
            let local: [i32; 3] = std::array::from_fn(|field| values[field] as i32);
            let native: [i32; 3] =
                std::array::from_fn(|field| after_done_u32(native_start + field * 4) as i32);
            assert_eq!(
                local, native,
                "Mac post-Done budget row survives save/reload, row {row}"
            );
        }

        let after_ram = std::fs::read(root.join("jan1996-budget-panel-police-95-ram.bin")).unwrap();
        let after_native_u32 = |address: usize| {
            u32::from_be_bytes(after_ram[address..address + 4].try_into().unwrap())
        };
        let after_a5 = after_native_u32(0x904) as usize;
        let after_table = after_native_u32(after_a5 + 0xfd66 - 0x10000) as usize;
        let police = after_table + 5 * 0x70;
        assert_eq!(after_native_u32(police + 96), 1);
        assert_eq!(after_native_u32(police + 100), 95);
        assert_eq!(after_native_u32(police + 104), 1200);

        // The same native run retained the 95% Police setting through later
        // January reviews. Compare the budget projection from each live
        // accumulator table, then check the 2001 row-wise settlement against
        // the native post-calendar snapshot.
        for (stem, year, age, tick, funds, ytd, estimate, end_of_year, settled) in [
            (
                "jan1998-budget-panel-live-stop",
                1998,
                29_400,
                101_264,
                -8_908,
                268,
                258,
                -8_640,
                -8_641,
            ),
            (
                "jan2001-budget-panel-live-stop",
                2001,
                30_300,
                128_529,
                -8_204,
                268,
                282,
                -7_936,
                -7_937,
            ),
        ] {
            let later_ram = std::fs::read(root.join(format!("{stem}-ram.bin"))).unwrap();
            assert_eq!(later_ram.len(), 10 * 1024 * 1024);
            let later_u32 = |address: usize| {
                u32::from_be_bytes(later_ram[address..address + 4].try_into().unwrap())
            };
            let later_a5 = later_u32(0x904) as usize;
            let later_at_a5 = |offset: usize| later_a5 + offset - 0x10000;
            assert_eq!(later_u32(later_a5 - 0x105c), age, "{year} captured age");
            assert_eq!(later_u32(0x16a), tick, "{year} captured TickCount");
            assert_eq!(later_u32(later_at_a5(0xefac)) as i32, funds, "{year} funds");
            let later_table = later_u32(later_at_a5(0xfd66)) as usize;
            assert!(later_table + 16 * 0x70 <= later_ram.len());

            let mut later_city = City::load(source_city.clone()).unwrap();
            later_city.name = "AutoDebt".to_owned();
            later_city.set_saved_date(crate::city::CityDate { year, month: 1 });
            later_city.set_city_funds(funds);
            for row in 0..16 {
                let start = later_table + row * 0x70;
                let mut values = vec![0; BUDGET_SERVICE_MISC_STRIDE];
                for (field, offset) in [96usize, 100, 104].into_iter().enumerate() {
                    values[field] = later_u32(start + offset);
                }
                later_city.set_budget_misc_u32_values(
                    0x077c + row * BUDGET_SERVICE_MISC_STRIDE * 4,
                    &values,
                );
            }
            assert_eq!(
                later_city.budget_misc_u32_at(0x077c + 5 * BUDGET_SERVICE_MISC_STRIDE * 4 + 4),
                Some(95),
                "{year} native Police funding remains at 95%"
            );

            let later_entries =
                entries_for_city_for_month(&later_city, EngineFidelity::Mac68k, 1, true);
            let later_summary = mac_cashflow_summary(&later_entries, i64::from(funds));
            assert_eq!(
                later_summary,
                MacCashflowSummary {
                    year_to_date: ytd,
                    estimated: estimate,
                    end_of_year_funds: end_of_year,
                },
                "captured January {year} review after the native Police edit"
            );

            let save_path = std::env::temp_dir().join(format!(
                "citygame-r10-budget-continuation-{year}-{}.city",
                std::process::id()
            ));
            later_city.save(&save_path).unwrap();
            let reloaded = City::load(&save_path).unwrap();
            std::fs::remove_file(&save_path).unwrap();
            assert_eq!(reloaded.kind, CityFileKind::MacCity);
            assert_eq!(
                reloaded.saved_date(),
                Some(crate::city::CityDate { year, month: 1 })
            );
            assert_eq!(reloaded.city_funds(), funds);
            let reloaded_entries =
                entries_for_city_for_month(&reloaded, EngineFidelity::Mac68k, 1, true);
            assert_eq!(
                mac_cashflow_summary(&reloaded_entries, i64::from(funds)),
                later_summary,
                "captured January {year} budget survives Mac save/reload"
            );

            let mut settled_state = crate::app::tests::test_state(reloaded);
            settled_state.engine_fidelity = EngineFidelity::Mac68k;
            settled_state.apply_budget_year_end_settlement();
            assert_eq!(
                settled_state.city.city_funds(),
                settled,
                "{year} settlement"
            );
            if year == 2001 {
                let after_calendar =
                    std::fs::read(root.join("jan2001-post-calendar-phase-ram.bin")).unwrap();
                let after_a5 =
                    u32::from_be_bytes(after_calendar[0x904..0x908].try_into().unwrap()) as usize;
                let native_settled = u32::from_be_bytes(
                    after_calendar[after_a5 + 0xefac - 0x10000..after_a5 + 0xefac - 0x10000 + 4]
                        .try_into()
                        .unwrap(),
                ) as i32;
                assert_eq!(native_settled, settled);
            }
        }
    }
}
