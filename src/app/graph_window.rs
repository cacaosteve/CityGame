//! Graphs window: Win95 dialog `0x98` (constructor `0x46ebf0`, paint
//! `0x46f486`) and Mac window `0x82` (CODE 15 `initGrap`, CODE 11 `DrawGrap`).
//!
//! Win95 coordinates are dialog-client pixels at MS Sans Serif 8 base units
//! (6x13), mapped from DLUs with `MapDialogRect`'s rounding `MulDiv`; Mac
//! coordinates are window-local QuickDraw pixels.

use super::graph_history::{GraphScale, XGRP_SAMPLES_PER_SERIES};

pub(super) const WIN95_GRAPH_SERIES: usize = 16;
/// Dialog `0x98` client, 275x178 DLU.
pub(super) const WIN95_GRAPH_CLIENT: (f32, f32) = (413.0, 289.0);
/// Checkboxes 264..279, one per XGRP series (mask bit `1 << (id - 264)` at `0x470400`).
pub(super) const WIN95_GRAPH_LABELS: [&str; WIN95_GRAPH_SERIES] = [
    "City Size",
    "Residents",
    "Commerce",
    "Industry",
    "Traffic",
    "Pollution",
    "Value",
    "Crime",
    "Power %",
    "Water %",
    "Health",
    "Education",
    "Unemployment",
    "GNP",
    "Nat'n Pop.",
    "Fed Rate",
];
const WIN95_GRAPH_CHECKBOX_WIDTHS: [i32; WIN95_GRAPH_SERIES] = [
    40, 44, 45, 37, 33, 40, 30, 29, 39, 38, 33, 44, 58, 26, 46, 41,
];
/// Radios 280..282 (`DDX_Radio` into `[this+0xc0]`).
pub(super) const WIN95_GRAPH_SCALE_LABELS: [&str; 3] = ["1 Year", "10 Years", "100 Yrs"];
const WIN95_GRAPH_SCALE_RADIOS: [(i32, i32, i32, i32); 3] =
    [(216, 132, 33, 10), (216, 144, 40, 10), (216, 154, 36, 10)];
/// `0x46ed05`: each label's first letter, upper-cased for 0..7 and lower-cased
/// for 8..14; entry 15 keeps the static `%`.
pub(super) const WIN95_GRAPH_MNEMONICS: &[u8; WIN95_GRAPH_SERIES] = b"CRCITPVCpwheugn%";
/// `0x46f91c`: per-series pen COLORREFs (`0x00bbggrr`).
pub(super) const WIN95_GRAPH_COLORS: [u32; WIN95_GRAPH_SERIES] = [
    0x000000, 0x00b000, 0xb00000, 0x00a0a0, 0x808080, 0x404040, 0x008000, 0x005050, 0x0000b0,
    0xb06000, 0x808080, 0xb000b0, 0xff00ff, 0xff0000, 0x000000, 0xffff00,
];
/// Constructor `0x46ed4c`: only City Size, Residents, Commerce and Industry.
pub(super) const WIN95_GRAPH_DEFAULT_VISIBLE: [bool; WIN95_GRAPH_SERIES] = [
    true, true, true, true, false, false, false, false, false, false, false, false, false, false,
    false, false,
];
const MONTH_LABELS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

pub(super) type PixelRect = (i32, i32, i32, i32);

fn dialog_rect((x, y, w, h): (i32, i32, i32, i32)) -> PixelRect {
    let px = |dlu: i32| (dlu * 6 + 2) / 4;
    let py = |dlu: i32| (dlu * 13 + 4) / 8;
    (px(x), py(y), px(x + w), py(y + h))
}

/// Static 283; the paint's offscreen bitmap covers its whole window rect.
pub(super) fn win95_graph_frame() -> PixelRect {
    dialog_rect((4, 4, 264, 104))
}

/// Static 284, the time-axis strip.
pub(super) fn win95_graph_axis_frame() -> PixelRect {
    dialog_rect((4, 108, 264, 12))
}

pub(super) fn win95_graph_checkbox(series: usize) -> PixelRect {
    let series = series.min(WIN95_GRAPH_SERIES - 1);
    let x = [4, 52, 96, 148][series / 4];
    let y = 132 + 10 * (series % 4) as i32;
    dialog_rect((x, y, WIN95_GRAPH_CHECKBOX_WIDTHS[series], 10))
}

pub(super) fn win95_graph_scale_radio(index: usize) -> PixelRect {
    dialog_rect(WIN95_GRAPH_SCALE_RADIOS[index.min(2)])
}

/// `0x46f5f9`/`0x46fad1`: the x step `(W-1)*5*(1/66)` for one year (12 points)
/// or `(W-1)*5*(1/114)` otherwise (20 points) is a float accumulated from 0;
/// each position is the `_ftol` truncation of the running sum.
pub(super) fn win95_graph_xs(width: i32, scale: GraphScale) -> Vec<i32> {
    let (count, divisor) = match scale {
        GraphScale::Year1 => (12, 66.0),
        GraphScale::Years10 | GraphScale::Years100 => (20, 114.0),
    };
    let step = (f64::from(width - 1) * 5.0 * (1.0 / divisor)) as f32;
    let mut sum = 0.0_f32;
    let mut xs = vec![0];
    for _ in 1..count {
        let next = f64::from(sum) + f64::from(step);
        xs.push(next as i32 as i16 as i32);
        sum = next as f32;
    }
    xs
}

/// `0x46fb07`: `y = (H-1) - v*(H-3)/max - 1` in a WORD, with a signed DWORD
/// product and quotient.
pub(super) fn win95_graph_y(value: u32, max: i32, height: i32) -> i32 {
    let quotient = (value as i32)
        .wrapping_mul(height - 3)
        .wrapping_div(max.max(1));
    ((height - 1) as i16)
        .wrapping_sub(quotient as i16)
        .wrapping_sub(1) as i32
}

/// `0x46fd69`: the end label, unsigned thresholds; Nat'n Pop. is stored in
/// thousands.
pub(super) fn win95_graph_label(series: usize, value: u32) -> String {
    let c = char::from(WIN95_GRAPH_MNEMONICS[series.min(WIN95_GRAPH_SERIES - 1)]);
    if series == 14 {
        if value < 1000 {
            format!("{c}:{value}k")
        } else if value < 1_000_000 {
            format!("{c}:{}m", value / 1000)
        } else {
            format!("{c}:{}b", value / 1_000_000)
        }
    } else if value < 10_000 {
        format!("{c}:{value}")
    } else if value < 1_000_000 {
        format!("{c}:{}k", value / 1000)
    } else {
        format!("{c}:{}m", value / 1_000_000)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct GraphLine {
    pub(super) series: usize,
    pub(super) points: Vec<(i32, i32)>,
    pub(super) label: String,
    /// Baseline-left origin (`SetTextAlign(TA_BASELINE)`), in the series colour.
    pub(super) label_origin: (i32, i32),
}

/// `0x46fa37..0x46fe78`: one polyline per visible series from the oldest
/// sample of the selected section to its newest, then the end label at
/// `x+3`, dropped by `tmHeight-2` when `2v/max` is nonzero.
pub(super) fn win95_graph_lines(
    xgrp: &[u32],
    maxima: [i32; WIN95_GRAPH_SERIES],
    visible: [bool; WIN95_GRAPH_SERIES],
    scale: GraphScale,
    (width, height): (i32, i32),
    text_height: i32,
) -> Vec<GraphLine> {
    let xs = win95_graph_xs(width, scale);
    let offset = scale.xgrp_offset();
    let mut lines = Vec::new();
    for series in (0..WIN95_GRAPH_SERIES).filter(|&series| visible[series]) {
        let max = maxima[series];
        let sample = |index: usize| {
            xgrp.get(series * XGRP_SAMPLES_PER_SERIES + offset + index)
                .copied()
                .unwrap_or(0)
        };
        let points: Vec<(i32, i32)> = xs
            .iter()
            .enumerate()
            .map(|(step, &x)| (x, win95_graph_y(sample(xs.len() - 1 - step), max, height)))
            .collect();
        let newest = sample(0);
        let (x, mut y) = *points.last().unwrap_or(&(0, 0));
        if (newest as i32).wrapping_mul(2).wrapping_div(max.max(1)) != 0 {
            y = (y as i16).wrapping_add((text_height - 2) as i16) as i32;
        }
        lines.push(GraphLine {
            series,
            points,
            label: win95_graph_label(series, newest),
            label_origin: ((x as i16).wrapping_add(3) as i32, y),
        });
    }
    lines
}

/// `0x46fe7e`: the black `PS_DOT` divider at `(W-1)*5/6`, top to `H-1`.
pub(super) fn win95_graph_divider_x(width: i32) -> i32 {
    ((width - 1) * 5 / 6) as i16 as i32
}

/// `0x46f63c..0x46f8bd`: axis ticks (`top..top+2`) and labels centred at
/// `top+4`. Months start after `[0x4cb01c]`; ten-year labels are the last
/// two digits of `[0x4cb020]+[0x4ca5f4]-9+k/2`, on odd ticks before July and
/// even ticks after; century labels step by ten from
/// `((year-90)/10)*10`, on even ticks once `[0x4cb020]%10 >= 5`.
pub(super) fn win95_graph_axis(
    width: i32,
    scale: GraphScale,
    month_mod: u16,
    years_elapsed: u16,
    year_founded: u16,
) -> Vec<(i32, Option<String>)> {
    let xs = win95_graph_xs(width, scale);
    let year = i32::from(years_elapsed as i16) + i32::from(year_founded as i16);
    let month = i32::from(month_mod as i16);
    xs.into_iter()
        .enumerate()
        .map(|(tick, x)| {
            let k = tick as i32;
            let label = match scale {
                GraphScale::Year1 => {
                    Some(MONTH_LABELS[(month + k + 1).rem_euclid(12) as usize].to_owned())
                }
                GraphScale::Years10 => {
                    ((k & 1 == 0) == (month >= 6)).then(|| ((k / 2 + year - 9) % 100).to_string())
                }
                GraphScale::Years100 => {
                    let late = (years_elapsed as i16) % 10 >= 5;
                    ((k & 1 == 0) == late)
                        .then(|| (((year - 90) / 10 * 10 + (k / 2) * 10) % 100).to_string())
                }
            };
            (x, label)
        })
        .collect()
}

/// GDI-style polyline pixels: each segment omits its end point, so only the
/// last vertex of the whole line is never painted. QuickDraw's 1x1 pen also
/// paints that last vertex.
pub(super) fn polyline_pixels(points: &[(i32, i32)], include_last: bool) -> Vec<(i32, i32)> {
    let mut pixels = Vec::new();
    for pair in points.windows(2) {
        let ((mut x, mut y), (x1, y1)) = (pair[0], pair[1]);
        let dx = (x1 - x).abs();
        let dy = -(y1 - y).abs();
        let sx = if x < x1 { 1 } else { -1 };
        let sy = if y < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        while (x, y) != (x1, y1) {
            pixels.push((x, y));
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }
    if include_last && let Some(&last) = points.last() {
        pixels.push(last);
    }
    pixels
}

/// Mac window `0x82` port rect (`[A5-0x3cb8]`).
pub(super) const MAC_GRAPH_CLIENT: (f32, f32) = (259.0, 218.0);
/// `[A5-0x3cc8]` graph and `[A5-0x3cc0]` axis rects, as (left, top, right, bottom).
pub(super) const MAC_GRAPH_FRAME: PixelRect = (3, 3, 256, 134);
pub(super) const MAC_GRAPH_AXIS: PixelRect = (3, 138, 256, 150);
/// Button titles `[A5-0x3cb0]` / `[A5-0x3ca4]`.
pub(super) const MAC_GRAPH_LABELS: [&str; WIN95_GRAPH_SERIES] = [
    "City Size",
    "Residents",
    "Commerce",
    "Industry",
    "Traffic",
    "Pollution",
    "Value",
    "Crime",
    "Power%",
    "Water%",
    "Health",
    "Education",
    "Unemp.",
    "GNP",
    "Nat'l Pop",
    "Fed Rate",
];
pub(super) const MAC_GRAPH_SCALE_LABELS: [&str; 3] = ["1yr", "10yr", "100yr"];
/// Mac `TEXT` resources 1600..=1618, opened by the Graphs window's Shift-click help.
pub(super) fn mac_graph_help_topic(selector: u16) -> Option<(&'static str, &'static str)> {
    Some(match selector {
        0x640 => (
            MAC_GRAPH_SCALE_LABELS[0],
            "This button displays the graph data for a one-year period.  The time chart shows the months displayed.  The current month is farthest to the right.",
        ),
        0x641 => (
            MAC_GRAPH_SCALE_LABELS[1],
            "This button displays the graph data for a ten-year period.  The time chart shows the years displayed.  The current year is farthest to the right.",
        ),
        0x642 => (
            MAC_GRAPH_SCALE_LABELS[2],
            "This button displays the graph data for a hundred-year period.  The time chart shows the decades displayed.  The current decade is farthest to the right.",
        ),
        0x643 => (
            MAC_GRAPH_LABELS[0],
            "City Size is your city's total population.  It is the sum of commercial laborers, industrial laborers, and their families.  \"Residents,\" \"Commerce,\" and \"Industry\" are all scaled according to \"City Size.\"",
        ),
        0x644 => (
            MAC_GRAPH_LABELS[1],
            "Residents are the children, parents and home-spouses of the work force.  It is scaled against the \"City Size.\"",
        ),
        0x645 => (
            MAC_GRAPH_LABELS[2],
            "Commerce indicates the number of laborers working for local services.  Their jobs produce for the local market only.  It is scaled against the \"City Size.\"",
        ),
        0x646 => (
            MAC_GRAPH_LABELS[3],
            "Industry are the laborers working for local industry.  Their jobs produce for the external markets.  It is scaled against the \"City Size.\"",
        ),
        0x647 => (
            MAC_GRAPH_LABELS[4],
            "Traffic measures the average cars per minute of all city roads, highways and bridges.",
        ),
        0x648 => (
            MAC_GRAPH_LABELS[5],
            "Pollution indicates the amount of air pollution.  It is measured in PPM (parts per million).",
        ),
        0x649 => (
            MAC_GRAPH_LABELS[6],
            "Value is an average of your city block value.  It is measured in thousands of dollars per lot.",
        ),
        0x64a => (
            MAC_GRAPH_LABELS[7],
            "Crime is an average measure of criminal activity.  It is measured in annual incidents per thousand citizens.",
        ),
        0x64b => (
            MAC_GRAPH_LABELS[8],
            "Power% indicates your power surplus.  It is measured as an INVERSE percent of usage.  The percentage indicates how much power is left.",
        ),
        0x64c => (
            MAC_GRAPH_LABELS[9],
            "Water% indicates your water surplus.  It is measured as an INVERSE percent of usage.  The percentage indicates how much pumped water goes unused.",
        ),
        0x64d => (
            MAC_GRAPH_LABELS[10],
            "Health is an average measure of your citizens' health.  It is measured in Life Expectancy (LE), which is the number of years a laborer is expected to live.",
        ),
        0x64e => (
            MAC_GRAPH_LABELS[11],
            "Education is a measure of your citizens' educational level.  It is measured using an Educational Quotient (EQ).  The average national citizen has an EQ of 100.",
        ),
        0x64f => (
            MAC_GRAPH_LABELS[12],
            "The unemp. graph shows the percentage of people in your city who want to find work but cannot.",
        ),
        0x650 => (
            MAC_GRAPH_LABELS[13],
            "GNP is the Gross National Product of the SimNation your city is in.  It is a general measure of external demand for your industrial production.",
        ),
        0x651 => (
            MAC_GRAPH_LABELS[14],
            "\"Nat'l Pop\" is your national population.  It has little relevance to your city except for how it influences GNP, the Fed Rate and the current industrial demands, as indicated in the Industry window.",
        ),
        0x652 => (
            MAC_GRAPH_LABELS[15],
            "The \"Fed Rate\" is the percentage paid for bonds by the national government.  The rate your city pays for bonds is closely related to this number.  Fed Rate is influenced by both GNP and Nat'l Pop. You cannot control this, but by watching GNP and Nat'l Pop., you might predict it.",
        ),
        _ => return None,
    })
}
/// `[A5-0x4e88]`, the static DrawChar mnemonics.
pub(super) const MAC_GRAPH_MNEMONICS: &[u8; WIN95_GRAPH_SERIES] = b"SRCITPVXpwheugn%";
/// `[A5-0x4e78 + 6i]` RGBColors.
pub(super) const MAC_GRAPH_COLORS: [[u16; 3]; WIN95_GRAPH_SERIES] = [
    [0, 0, 0],
    [0, 0xb000, 0],
    [0, 0, 0xb000],
    [0xa000, 0xa000, 0],
    [0x8000, 0x8000, 0x8000],
    [0x4000, 0x4000, 0x4000],
    [0, 0x8000, 0],
    [0x5000, 0x5000, 0],
    [0xb000, 0, 0],
    [0, 0x6000, 0xb000],
    [0xffff, 0xffff, 0xffff],
    [0xb000, 0, 0xb000],
    [0xffff, 0, 0xffff],
    [0, 0, 0xffff],
    [0xffff, 0xffff, 0xffff],
    [0, 0xffff, 0xffff],
];
/// `[A5-0x5fd0]`: both offscreen rects are filled with this gray.
pub(super) const MAC_GRAPH_FILL: u16 = 0xbbbb;
const MAC_GRAPH_HEIGHT: u32 = 130;
/// `DrawGrap` 50% `PenPat` divider at `left+210`.
pub(super) const MAC_GRAPH_DIVIDER_X: i32 = 210;

/// `[A5-0x1c46 + 8i]`: four columns of 51x15 series buttons.
pub(super) fn mac_graph_series_button(series: usize) -> PixelRect {
    let series = series.min(WIN95_GRAPH_SERIES - 1) as i32;
    let left = 2 + 51 * (series / 4);
    let top = 154 + 15 * (series % 4);
    (left, top, left + 51, top + 15)
}

/// `[A5-0x1c5e + 8i]`.
pub(super) fn mac_graph_scale_button(index: usize) -> PixelRect {
    [
        (211, 153, 253, 172),
        (211, 174, 253, 193),
        (211, 195, 253, 214),
    ][index.min(2)]
}

/// `DrawGrap` `0x3898..0x39f0`: `v = bottom - s*130/max - 1` with unsigned
/// long math; h steps 19 px (one year, samples 11..0) or 11 px (samples
/// 31..12 / 51..32) from the rect's left.
fn mac_graph_point(value: u32, max: i32, frame: PixelRect) -> i32 {
    let scaled = value.wrapping_mul(MAC_GRAPH_HEIGHT) / (max as u32).max(1);
    (frame.3 as i16).wrapping_sub(scaled as i16).wrapping_sub(1) as i32
}

/// `DrawUBud` (CODE 3) and `DrawGrap`'s `0x3ae2` for Nat'l Pop.
pub(super) fn mac_graph_label(series: usize, value: u32) -> String {
    let c = char::from(MAC_GRAPH_MNEMONICS[series.min(WIN95_GRAPH_SERIES - 1)]);
    if series == 14 {
        if value < 1000 {
            format!("{c}:{value}k")
        } else if value < 1_000_000 {
            format!("{c}:{}m", value / 1000)
        } else {
            format!("{c}:{}b", value / 1_000_000)
        }
    } else if value < 10_000 {
        format!("{c}:{value}")
    } else if value < 10_000_000 {
        format!("{c}:{}k", value / 1000)
    } else {
        format!("{c}:{}m", value / 1_000_000)
    }
}

/// `DrawGrap` `0x385e..0x3a66`: visible series (`[A5-0x252]` mask) from the
/// oldest sample to the newest; then `Move(3, 8)` when `2v/max` is nonzero
/// (else `Move(3, 0)`) and the label at that baseline.
pub(super) fn mac_graph_lines(
    xgrp: &[u32],
    maxima: [i32; WIN95_GRAPH_SERIES],
    visible: [bool; WIN95_GRAPH_SERIES],
    scale: GraphScale,
    frame: PixelRect,
) -> Vec<GraphLine> {
    let (count, step) = match scale {
        GraphScale::Year1 => (12, 19),
        GraphScale::Years10 | GraphScale::Years100 => (20, 11),
    };
    let offset = scale.xgrp_offset();
    let mut lines = Vec::new();
    for series in (0..WIN95_GRAPH_SERIES).filter(|&series| visible[series]) {
        let max = maxima[series];
        let sample = |index: usize| {
            xgrp.get(series * XGRP_SAMPLES_PER_SERIES + offset + index)
                .copied()
                .unwrap_or(0)
        };
        let points: Vec<(i32, i32)> = (0..count)
            .map(|k| {
                let x = frame.0 + step * k as i32;
                (x, mac_graph_point(sample(count - 1 - k), max, frame))
            })
            .collect();
        let newest = sample(0);
        let (x, y) = *points.last().unwrap_or(&(0, 0));
        let drop = if newest.wrapping_mul(2) / (max as u32).max(1) != 0 {
            8
        } else {
            0
        };
        lines.push(GraphLine {
            series,
            points,
            label: mac_graph_label(series, newest),
            label_origin: (x + 3, y + drop),
        });
    }
    lines
}

/// `DrawGrap` `0x3666..0x3844`: ticks `Line(0, 2)` from the axis top and
/// labels centred on each tick at baseline `top+10`. The label rules match
/// Win95; the month is CODE 14's `(age/25)%12` and the year `age/300`.
pub(super) fn mac_graph_axis(
    scale: GraphScale,
    month_index: u16,
    years_elapsed: u16,
    year_founded: u16,
) -> Vec<(i32, Option<String>)> {
    let (count, step) = match scale {
        GraphScale::Year1 => (12, 19),
        GraphScale::Years10 | GraphScale::Years100 => (20, 11),
    };
    let year = i32::from(years_elapsed as i16) + i32::from(year_founded as i16);
    let month = i32::from(month_index as i16);
    (0..count)
        .map(|k| {
            let x = MAC_GRAPH_AXIS.0 + step * k;
            let label = match scale {
                GraphScale::Year1 => {
                    Some(MONTH_LABELS[(month + k + 1).rem_euclid(12) as usize].to_owned())
                }
                GraphScale::Years10 => ((k & 1 == 0) == (month >= 6))
                    .then(|| ((k / 2 + year - 9) as u32 % 100).to_string()),
                GraphScale::Years100 => {
                    let late = (years_elapsed as i16) % 10 >= 5;
                    ((k & 1 == 0) == late)
                        .then(|| (((year - 90) / 10 * 10 + (k / 2) * 10) as u32 % 100).to_string())
                }
            };
            (x, label)
        })
        .collect()
}
