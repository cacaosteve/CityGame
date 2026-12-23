//! Win95 budget `ADVICE` dialog (DIALOG 127, class vtable `0x4d6cd8`).
//!
//! `OnInitDialog` (`0x41a490`) switches on the advisor index (the row the button
//! sits on, 0..7) and picks a message index that `0x41aca0` turns into string
//! `294 + index`. Every branch below is a first-match priority list.

use super::*;

/// String resources `294..=326`.
pub(super) const PE_ADVICE_STRINGS: [&str; 33] = [
    "I have no advice at this time.",
    "We should float a bond to pay for city expansion.",
    "Rates are good right now.  Float a bond to take advantage.",
    "These outstanding bonds are killing us.  Raise taxes to pay them off.",
    "Cut back on City Services to cover the budget deficit.",
    "I'm proud to report that crime is at an all time low.",
    "Our crime rate is comparable to the national average.",
    "Crime is out of control.  We need more police stations.",
    "Our fire coverage is excellent.",
    "Our fire response is adequate.",
    "This city needs more firemen.",
    "You should lower taxes to encourage growth.",
    "Let's raise taxes to increase total funds.",
    "Cut back on services until our funds increase.",
    "The people are asking for a pollution ordinance.",
    "The power plants are overworked.  Let's push energy conservation.",
    "A neighborhood watch program would take a bite out of crime.",
    "We need an Anti-Drug campaign to help our kids.",
    "Legalized Gambling has attracted an upleasant element.",
    "You should drop the 1% income tax to give Residents a break.",
    "You should drop the 1% sales tax to give Commerce a break.",
    "Hospital services are trim, efficient and responsive.",
    "We could use more hospitals.",
    "A public smoking ban would benefit everyone.",
    "General CPR training will assuredly save lives.",
    "While expensive, Free Clinics will make you popular.",
    "Current health care is adequate to our needs.",
    "Educational services are adequate to our city's need.",
    "We need more adequately funded grade schools.",
    "We need more adequately funded colleges.",
    "YOU CAN'T CUT BACK ON FUNDING!  YOU WILL REGRET THIS!",
    "The transit lanes are inadequate.  Float a bond and build more.",
    "We have too many roads.  Remove some to save on maintenance.",
];

fn row_field(city: &City, row: usize, field: usize) -> i32 {
    budget_row_misc_offset_for_city(city, row, field)
        .and_then(|offset| city.budget_misc_u32_at(offset))
        .unwrap_or(0) as i32
}

/// `0x4189c0`: row `+0x6c` = `12 * cur * funding` once the year-end flag is set,
/// otherwise `(11 - month) * cur * funding + ytd` (32-bit wrapping).
fn row_projection(city: &City, row: usize, month_index: usize) -> i32 {
    let product = row_field(city, row, 0).wrapping_mul(row_field(city, row, 1));
    if city.misc_u32_at(MISC_YEAR_END_OFFSET).unwrap_or(0) != 0 {
        product.wrapping_mul(12)
    } else {
        (11 - month_index.min(11) as i32)
            .wrapping_mul(product)
            .wrapping_add(row_field(city, row, 2))
    }
}

fn tile_word(city: &City, index: usize) -> i32 {
    i32::from(city.pe_dw_tile_count[index] as i16)
}

/// Message index (`0..=32`) for `advisor` (budget row 0..7). `rand` is the CRT
/// `rand()` used only by the Health advisor's last branch (`0x48cdd8`).
pub(super) fn pe_advice_message(
    city: &City,
    advisor: usize,
    month_index: usize,
    mut rand: impl FnMut() -> u16,
) -> usize {
    let flags = ordinance_flags_for_city(city);
    let funds = city.city_funds();
    let population = city.pe_dw_city_population();
    let crime = city.pe_attitude_score_at(3) as i32;
    let demand = |slot: usize| {
        i32::from(
            city.misc_u32_at(RCI_DEMAND_MISC_OFFSET + 4 * slot)
                .unwrap_or(0) as u16 as i16,
        )
    };
    match advisor {
        0 => {
            let sum = demand(0).wrapping_add(demand(1)).wrapping_add(demand(2));
            if sum < -666 {
                0x0b
            } else if (funds as u32) < population {
                if sum > 0x29a { 0x0c } else { 0x0d }
            } else {
                0
            }
        }
        1 => {
            let pollution = city.pe_attitude_score_at(1) as i32;
            if flags & 0x8_0000 == 0 && pollution > 0x1e {
                0x0e
            } else if flags & 0x1_0000 == 0 && city.pe_power_used_percent() > 0x62 {
                0x0f
            } else if crime > 0x1e {
                if flags & 0x800 == 0 {
                    0x10
                } else if flags & 0x200 == 0 {
                    0x11
                } else if flags & 0x4 != 0 {
                    0x12
                } else {
                    0
                }
            } else if flags & 0x2 != 0 && demand(0) < -666 {
                0x13
            } else if flags & 0x1 != 0 && demand(1) < -666 {
                0x14
            } else {
                0
            }
        }
        2 => {
            if funds < -1000 {
                return 1;
            }
            if funds < 0 {
                return 4;
            }
            let value = crate::app::city_valuation::sc2kfix_pe_city_value_total(city) as u32;
            let bonds = outstanding_bond_count_for_city(city);
            let ratio = (bonds.wrapping_mul(25_000) / value.wrapping_add(1)) as u16 as i16;
            if i32::from(ratio) + i32::from(city.pe_w_national_tax as i16) + 1 < 4 {
                return 2;
            }
            let taxes = row_projection(city, 0, month_index)
                .wrapping_add(row_projection(city, 2, month_index))
                .wrapping_add(row_projection(city, 1, month_index));
            if taxes < row_projection(city, BUDGET_BOND_ROW, month_index) {
                3
            } else {
                0
            }
        }
        3 => {
            if crime > 0x28 {
                7
            } else if crime > 0x1e && flags & 0x800 == 0 {
                0x10
            } else if crime < 0x14 {
                5
            } else {
                6
            }
        }
        4 => {
            // Fire: `150 * stations / 9 * funding` against the population.
            let capacity = (tile_word(city, 211).wrapping_mul(150) / 9)
                .wrapping_mul(row_field(city, 6, 1)) as u32;
            if capacity < population {
                return 0x0a;
            }
            let two_thirds = ((capacity as i32).wrapping_mul(2) / 3) as u32;
            if two_thirds > population { 8 } else { 9 }
        }
        5 => {
            let capacity = (tile_word(city, 209).wrapping_mul(250) / 9)
                .wrapping_mul(row_field(city, 7, 1)) as u32;
            if capacity < population {
                return 0x16;
            }
            let two_thirds = ((capacity as i32).wrapping_mul(2) / 3) as u32;
            if two_thirds > population {
                return 0x15;
            }
            match rand() % 3 {
                0 if flags & 0x20 == 0 => 0x17,
                1 if flags & 0x400 == 0 => 0x18,
                2 if flags & 0x40 == 0 => 0x19,
                0..=2 => 0x1a,
                _ => 0x1a,
            }
        }
        6 => {
            let schools = (tile_word(city, 214).wrapping_mul(15) / 9)
                .wrapping_mul(row_field(city, 8, 1)) as u32;
            let children = city
                .pe_age_cohort_at(1)
                .wrapping_add(city.pe_age_cohort_at(2));
            if schools < children {
                return 0x1c;
            }
            // `(50 * colleges)` shifted right four with round-toward-zero.
            let colleges = (tile_word(city, 217).wrapping_mul(50) / 16)
                .wrapping_mul(row_field(city, 9, 1)) as u32;
            if colleges < city.pe_age_cohort_at(3) {
                0x1d
            } else {
                0x1b
            }
        }
        7 => {
            let (current, funding) = (10..=15).fold((0_i32, 0_i32), |(c, f), row| {
                (
                    c.wrapping_add(row_field(city, row, 0)),
                    f.wrapping_add(row_field(city, row, 1)),
                )
            });
            let current = current as u32;
            if funding < 0x258 {
                0x1e
            } else if population / 100 > current {
                0x1f
            } else if population / 10 < current {
                0x20
            } else {
                0
            }
        }
        _ => 0,
    }
}
