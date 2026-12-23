//! Bond rate storage, issue pricing, and budget-row synchronization.
//!
//! This is the shared bond data model used by budget controls, scenario cash
//! checks, city valuation, and annual budget settlement.

use super::*;

pub(in crate::app) fn outstanding_bond_count_for_city(city: &City) -> u32 {
    city.pe_dw_city_bonds.min(BOND_DATA_MAX_COUNT as u32)
}

/// PE scenario cash check: `dwCityFunds - dwCityBonds` (`0x4CA444 - 0x4CC4E8`).
///
/// `dwCityBonds` / MISC `0x0018` is the outstanding bond *count* (incremented on
/// issue, decremented on repay), not principal dollars. PE still subtracts that
/// count from funds before comparing `dwScenarioCashGoal` (`0x413968`).
pub(in crate::app) fn scenario_net_city_funds(city: &City) -> i32 {
    // The goal evaluator subtracts the raw DWORD; the separate 50-entry
    // clamp is only for safely indexing the bond-rate table.
    city.city_funds().wrapping_sub(city.pe_dw_city_bonds as i32)
}

pub(in crate::app) fn bond_rates_scaled_for_city(city: &City) -> Vec<u32> {
    let count = outstanding_bond_count_for_city(city) as usize;
    if count == 0 {
        return Vec::new();
    }
    // Both native loaders copy each MISC dword's low WORD into a 50-entry
    // WORD table. Scale only in memory so budget/cashflow arithmetic can
    // retain its fractional-percent units.
    let mut rates: Vec<u32> = city
        .misc_u32_values(BOND_DATA_MISC_OFFSET, count)
        .into_iter()
        .map(|rate| u32::from(rate as u16).saturating_mul(BOND_RATE_SCALE))
        .collect();
    if rates.len() < count {
        rates.resize(count, bond_issue_rate_scaled_for_city(city));
    }
    rates.truncate(count);
    rates
}

/// In-memory budget scale for a Win95 whole-percent rate (4% → 40_000).
pub(in crate::app) fn bond_issue_rate_scaled_for_city(city: &City) -> u32 {
    bond_issue_rate_percent_for_city(city).saturating_mul(BOND_RATE_SCALE)
}

/// PE `0x41b29e..0x41b2a7`: pass the national-tax WORD plus one to
/// `FUN_00473A40`, with 16-bit increment wrap.
pub(in crate::app) fn bond_issue_rate_percent_for_city(city: &City) -> u32 {
    u32::from(city.pe_w_national_tax.wrapping_add(1))
}

/// Annual interest dollars for outstanding bonds (`rate_scaled / 100` each).
pub(in crate::app) fn annual_bond_interest_for_city(city: &City) -> i64 {
    bond_rates_scaled_for_city(city)
        .into_iter()
        .fold(0_i64, |total, rate_scaled| {
            total.saturating_add(i64::from(rate_scaled / 100))
        })
}

pub(in crate::app) fn sync_bond_budget_row_for_city(city: &mut City, _month_index: usize) {
    let rates = bond_rates_scaled_for_city(city);
    let count = rates.len() as u32;
    let sum_rate = rates
        .iter()
        .fold(0_u64, |total, rate| total.saturating_add(u64::from(*rate)));
    let average_rate = if count == 0 {
        0
    } else {
        (sum_rate / u64::from(count)).min(u64::from(u32::MAX)) as u32
    };
    let Some(offset) = budget_row_misc_offset_for_city(city, BUDGET_BOND_ROW, 0) else {
        return;
    };
    let mut values = city.budget_misc_u32_values(offset, BUDGET_SERVICE_MISC_STRIDE);
    if values.len() < BUDGET_SERVICE_MISC_STRIDE {
        values.resize(BUDGET_SERVICE_MISC_STRIDE, 0);
    }
    values[BUDGET_SERVICE_CURRENT_FIELD] = count;
    values[BUDGET_SERVICE_FUNDING_FIELD] = average_rate;
    city.set_budget_misc_u32_values(offset, &values);
}

pub(in crate::app) fn append_bond_rate_for_city(city: &mut City, rate_scaled: u32) -> bool {
    let current = outstanding_bond_count_for_city(city) as usize;
    if current >= BOND_DATA_MAX_COUNT {
        return false;
    }
    city.set_misc_u32_at(
        BOND_DATA_MISC_OFFSET + current * 4,
        rate_scaled / BOND_RATE_SCALE,
    );
    city.set_misc_u32_at(BUDGET_BONDS_MISC_OFFSET, (current + 1) as u32);
    true
}

/// PE `FUN_0042E460`: Hard starts with one $10,000 bond at the national rate
/// (3%). The base city setup already supplies the $10,000 starting funds.
pub(in crate::app) fn initialize_hard_start_bond(city: &mut City, fidelity: EngineFidelity) {
    if city.pe_w_city_difficulty == 3 && append_bond_rate_for_city(city, 3 * BOND_RATE_SCALE) {
        sync_bond_budget_row_for_city(city, 0);
        if fidelity.uses_win95() {
            // PE 0x42e662 / 0x42e68d also seed the first historical
            // count/rate pair when Hard issues its founding bond.
            if let Some(offset) = budget_row_misc_offset_for_city(city, BUDGET_BOND_ROW, 3) {
                city.set_budget_misc_u32_values(offset, &[1, 3 * BOND_RATE_SCALE]);
            }
        }
        // PE Hard setup seeds row `+0x68` with count × average rate (one month).
        if let Some(offset) = budget_row_misc_offset_for_city(
            city,
            BUDGET_BOND_ROW,
            BUDGET_SERVICE_YEAR_TO_DATE_FIELD,
        ) {
            city.set_misc_u32_at(offset, 3 * BOND_RATE_SCALE);
        }
    }
}

pub(in crate::app) fn remove_oldest_bond_rate_for_city(city: &mut City) -> bool {
    let current = outstanding_bond_count_for_city(city) as usize;
    if current == 0 {
        return false;
    }
    let mut rates = bond_rates_scaled_for_city(city);
    if rates.len() < current {
        rates.resize(current, bond_issue_rate_scaled_for_city(city));
    }
    rates.remove(0);
    if rates.is_empty() {
        city.set_misc_u32_at(BOND_DATA_MISC_OFFSET, 0);
    } else {
        let raw_rates: Vec<u32> = rates.iter().map(|rate| rate / BOND_RATE_SCALE).collect();
        city.set_misc_u32_values(BOND_DATA_MISC_OFFSET, &raw_rates);
    }
    city.set_misc_u32_at(BUDGET_BONDS_MISC_OFFSET, rates.len() as u32);
    true
}

/// One row of the Win95 bonds history list (`0x41b030`, format `0x4e6df8`:
/// `"\t%3s\t%-5ld\t%3.1ld%%\t%-5ld\t%4ld"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) struct Win95BondBookRow {
    /// Zero-based month; the row for the current month is highlighted.
    pub(in crate::app) month: usize,
    /// `count * 10000`.
    pub(in crate::app) bond_dollars: i32,
    /// `rate / 10000`.
    pub(in crate::app) rate_percent: i32,
    /// `(rate*count + acc % 1200) / -1200`.
    pub(in crate::app) cost: i32,
    /// `acc / -1200`, with `acc` the running sum of `rate*count`.
    pub(in crate::app) total: i32,
}

/// PE `0x41b030`: twelve rows read the bond row's month history (count at
/// `book+0x1c0+4*m`, rate at `book+0x1f0+4*m`). Months after the current one
/// read the live pair (`+0x220/+0x224`) while the year-end flag `0x4cad2c`
/// is clear. 32-bit wrap matches the PE arithmetic.
pub(in crate::app) fn win95_bond_book_rows(
    city: &City,
    current_month: usize,
) -> [Win95BondBookRow; 12] {
    let values = budget_row_misc_offset_for_city(city, BUDGET_BOND_ROW, 0)
        .map(|offset| city.budget_misc_u32_values(offset, BUDGET_SERVICE_MISC_STRIDE))
        .unwrap_or_default();
    let field = |index: usize| values.get(index).copied().unwrap_or(0) as i32;
    let year_end = city.misc_u32_at(MISC_YEAR_END_OFFSET).unwrap_or(0) != 0;
    let mut acc = 0_i32;
    std::array::from_fn(|month| {
        let (count, rate) = if !year_end && month > current_month {
            (
                field(BUDGET_SERVICE_CURRENT_FIELD),
                field(BUDGET_SERVICE_FUNDING_FIELD),
            )
        } else {
            let (count_field, rate_field) = pe_budget_month_history_fields(month);
            (field(count_field), field(rate_field))
        };
        let product = rate.wrapping_mul(count);
        acc = acc.wrapping_add(product);
        Win95BondBookRow {
            month,
            bond_dollars: count.wrapping_mul(10_000),
            rate_percent: rate / 10_000,
            cost: product.wrapping_add(acc % 1200) / -1200,
            total: acc / -1200,
        }
    })
}

/// One row of the Win95 Police/Fire/Health history list (`0x41ede0`, format
/// `0x4e6ee8`: `"\t%3s\t%6ld\t%-3.1ld%%\t%-5ld\t%-4ld"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) struct Win95ServiceBookRow {
    pub(in crate::app) month: usize,
    /// Row `current` (count) for the month.
    pub(in crate::app) count: i32,
    /// Row funding percent for the month.
    pub(in crate::app) funding: i32,
    /// `(product + acc % 12) / -12`.
    pub(in crate::app) cost: i32,
    /// `acc / -12`.
    pub(in crate::app) total: i32,
}

/// PE `0x41ede0` for service index `service` (0 Police, 1 Fire, 2 Health &
/// Welfare = budget rows 5..7). Rows after the current month read the live
/// `+0x60/+0x64` pair while the year-end flag is clear; Health halves each
/// `count * funding` product (`sar`).
pub(in crate::app) fn win95_service_book_rows(
    city: &City,
    service: usize,
    current_month: usize,
) -> [Win95ServiceBookRow; 12] {
    let row = BUDGET_SERVICE_ROW_START + service.min(2);
    let values = budget_row_misc_offset_for_city(city, row, 0)
        .map(|offset| city.budget_misc_u32_values(offset, BUDGET_SERVICE_MISC_STRIDE))
        .unwrap_or_default();
    let field = |index: usize| values.get(index).copied().unwrap_or(0) as i32;
    let year_end = city.misc_u32_at(MISC_YEAR_END_OFFSET).unwrap_or(0) != 0;
    let mut acc = 0_i32;
    std::array::from_fn(|month| {
        let (count, funding) = if !year_end && month > current_month {
            (
                field(BUDGET_SERVICE_CURRENT_FIELD),
                field(BUDGET_SERVICE_FUNDING_FIELD),
            )
        } else {
            let (count_field, funding_field) = pe_budget_month_history_fields(month);
            (field(count_field), field(funding_field))
        };
        let mut product = funding.wrapping_mul(count);
        if service == 2 {
            product /= 2;
        }
        acc = acc.wrapping_add(product);
        Win95ServiceBookRow {
            month,
            count,
            funding,
            cost: product.wrapping_add(acc % 12) / -12,
            total: acc / -12,
        }
    })
}

/// Per-month `(count, funding)` for budget `row`, with the live pair standing
/// in for months after the current one while the year-end flag is clear
/// (the shared branch in every `BOOK` list paint routine).
fn win95_book_month_pair(
    city: &City,
    values: &[u32],
    month: usize,
    current_month: usize,
) -> (i32, i32) {
    let field = |index: usize| values.get(index).copied().unwrap_or(0) as i32;
    let year_end = city.misc_u32_at(MISC_YEAR_END_OFFSET).unwrap_or(0) != 0;
    if !year_end && month > current_month {
        (
            field(BUDGET_SERVICE_CURRENT_FIELD),
            field(BUDGET_SERVICE_FUNDING_FIELD),
        )
    } else {
        let (count_field, funding_field) = pe_budget_month_history_fields(month);
        (field(count_field), field(funding_field))
    }
}

fn win95_book_row_values(city: &City, row: usize) -> Vec<u32> {
    budget_row_misc_offset_for_city(city, row, 0)
        .map(|offset| city.budget_misc_u32_values(offset, BUDGET_SERVICE_MISC_STRIDE))
        .unwrap_or_default()
}

/// One row of the Win95 Schools/Colleges list (`0x41bae0`, format `0x4e6e20`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) struct Win95EducationBookRow {
    pub(in crate::app) month: usize,
    pub(in crate::app) school_count: i32,
    pub(in crate::app) school_funding: i32,
    pub(in crate::app) school_cost: i32,
    pub(in crate::app) college_count: i32,
    pub(in crate::app) college_funding: i32,
    pub(in crate::app) college_cost: i32,
    pub(in crate::app) total: i32,
}

/// PE `0x41bae0` over budget rows 8 (Schools) and 9 (Colleges). With
/// `S`/`C` the school/college `count*funding` products and `accS`/`accC`
/// their running sums: school cost `(S + accS % 48) / -48`, college cost
/// `(C + accC % 12) / -12`, total `accS / -48 - accC / 12`.
pub(in crate::app) fn win95_education_book_rows(
    city: &City,
    current_month: usize,
) -> [Win95EducationBookRow; 12] {
    let school = win95_book_row_values(city, 8);
    let college = win95_book_row_values(city, 9);
    let (mut acc_school, mut acc_college) = (0_i32, 0_i32);
    std::array::from_fn(|month| {
        let (school_count, school_funding) =
            win95_book_month_pair(city, &school, month, current_month);
        let (college_count, college_funding) =
            win95_book_month_pair(city, &college, month, current_month);
        let school_product = school_funding.wrapping_mul(school_count);
        let college_product = college_count.wrapping_mul(college_funding);
        acc_school = acc_school.wrapping_add(school_product);
        acc_college = acc_college.wrapping_add(college_product);
        Win95EducationBookRow {
            month,
            school_count,
            school_funding,
            school_cost: school_product.wrapping_add(acc_school % 48) / -48,
            college_count,
            college_funding,
            college_cost: college_product.wrapping_add(acc_college % 12) / -12,
            total: (acc_school / -48).wrapping_sub(acc_college / 12),
        }
    })
}

/// One row of the Win95 Roads/Rail list (`0x41ca60`, format `0x4e6e5c`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) struct Win95TransitBookRow {
    pub(in crate::app) month: usize,
    /// Road, Hwy, Brdg., Rail, Sub., Tunnel (budget rows 10..15).
    pub(in crate::app) costs: [i32; 6],
    pub(in crate::app) total: i32,
}

/// PE `0x41ca60`: each item divides by `12 * divisor[i]` (`0x4e6aac`:
/// -1000, -500, -400, -250, -250, -250); `cost = (product + acc % d) / d`
/// and the total sums `acc / d` over the items.
pub(in crate::app) fn win95_transit_book_rows(
    city: &City,
    current_month: usize,
) -> [Win95TransitBookRow; 12] {
    const DIVISORS: [i32; 6] = [-1000, -500, -400, -250, -250, -250];
    let rows: Vec<Vec<u32>> = (0..6)
        .map(|item| win95_book_row_values(city, 10 + item))
        .collect();
    let mut acc = [0_i32; 6];
    std::array::from_fn(|month| {
        let mut costs = [0_i32; 6];
        let mut total = 0_i32;
        for item in 0..6 {
            let (count, funding) = win95_book_month_pair(city, &rows[item], month, current_month);
            let product = funding.wrapping_mul(count);
            let divisor = DIVISORS[item] * 12;
            costs[item] = product.wrapping_add(acc[item] % divisor) / divisor;
            acc[item] = acc[item].wrapping_add(product);
            total = total.wrapping_add(acc[item] / divisor);
        }
        Win95TransitBookRow {
            month,
            costs,
            total,
        }
    })
}

/// One row of the Win95 Property Taxes list (`0x41a050`, format `0x4e6dbc`:
/// `"\t%3s\t%2ld%%\t%-5ld\t%2ld%%\t%-5ld\t%2ld%%\t%-5ld\t%4ld"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) struct Win95TaxBookRow {
    pub(in crate::app) month: usize,
    /// Residential, Commercial, Industrial tax rate percent.
    pub(in crate::app) rates: [i32; 3],
    /// `(rate*base + acc % 900) / 900` per sector.
    pub(in crate::app) revenue: [i32; 3],
    /// Sum over sectors of `acc / 900`.
    pub(in crate::app) total: i32,
}

/// PE `0x41a050` over budget rows 0..2 with divisor `12 * 75` (`0x4e6a98`);
/// the running sums are added before the divisions.
pub(in crate::app) fn win95_tax_book_rows(
    city: &City,
    current_month: usize,
) -> [Win95TaxBookRow; 12] {
    let rows: Vec<Vec<u32>> = (0..3).map(|row| win95_book_row_values(city, row)).collect();
    let mut acc = [0_i32; 3];
    std::array::from_fn(|month| {
        let mut rates = [0_i32; 3];
        let mut revenue = [0_i32; 3];
        let mut total = 0_i32;
        for sector in 0..3 {
            let (base, rate) = win95_book_month_pair(city, &rows[sector], month, current_month);
            let product = base.wrapping_mul(rate);
            acc[sector] = acc[sector].wrapping_add(product);
            rates[sector] = rate;
            revenue[sector] = product.wrapping_add(acc[sector] % 900) / 900;
            total = total.wrapping_add(acc[sector] / 900);
        }
        Win95TaxBookRow {
            month,
            rates,
            revenue,
            total,
        }
    })
}

/// PE Loan Rating dialog (template 183, class vtable `0x4d7500`, paint `0x41e540`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::app) struct Win95LoanRating {
    /// Caption `0x4e6a78[min(25000 * bonds / (value + 1), 6)]`.
    pub(in crate::app) rating: &'static str,
    /// `[0x4cc4e8] * 10000.0`.
    pub(in crate::app) total_bonds: i64,
    /// `movsx` of the national-tax word `[0x4ca938]`, printed `%d%%`.
    pub(in crate::app) bank_rate: i32,
    /// `bank + score + 1`, or `--` (`None`) when the score is 6.
    pub(in crate::app) next_rate: Option<i32>,
    /// `[0x4ca4d0] * 1000.0`.
    pub(in crate::app) city_value: i64,
    /// Four columns of up to twelve bond rates (the loop drops bonds 48 and 49).
    pub(in crate::app) rate_columns: [Vec<i32>; 4],
}

pub(in crate::app) fn win95_loan_rating(city: &City) -> Win95LoanRating {
    let count = outstanding_bond_count_for_city(city) as usize;
    let score = pe_bond_city_value_ratio_score_would_41e580(city);
    let bank_rate = i32::from(city.pe_w_national_tax as i16);
    let mut rate_columns: [Vec<i32>; 4] = Default::default();
    for (index, rate) in city
        .misc_u32_values(BOND_DATA_MISC_OFFSET, count)
        .into_iter()
        .enumerate()
    {
        // `movsx` of the stored WORD, one 12-row column at a time.
        if let Some(column) = rate_columns.get_mut(index / 12) {
            column.push(i32::from(rate as u16 as i16));
        }
    }
    Win95LoanRating {
        rating: pe_bond_credit_rating_caption_4e6a78(score),
        total_bonds: i64::from(count as u32) * 10_000,
        bank_rate,
        next_rate: (score != 6).then(|| bank_rate + i32::from(score) + 1),
        city_value: i64::from(crate::app::city_valuation::sc2kfix_pe_city_value_total(
            city,
        )) * 1000,
        rate_columns,
    }
}
