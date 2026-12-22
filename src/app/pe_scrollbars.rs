//! Win95 city-view scrollbars. The view owns two `CScrollBar` children
//! (`[+0x4c]` vertical, `[+0x50]` horizontal) plus a size box (`[+0x54]`),
//! created by layout `0x411010` with range 0..100. City open `0x434ee0` sets
//! `[0x4e62b4]` and shows all three; `WM_SHOWWINDOW` `0x40efe0` re-shows them.
//! Every `0x411770` scroll ends in `0x4119f0`, which moves both thumbs.
//!
//! Mac CODE 15 `FUN_00030f60` creates the same pair as `scrollBarProc`
//! controls (value 50, range 0..100; refCon 1 is horizontal) along the map
//! window's right and bottom edges (`FUN_000006e2`). Tracker `FUN_000061c2`
//! scrolls by fixed steps through export 87, export 88 sets the thumbs with
//! the `0x4119f0` formulas, and a thumb drop runs `FUN_0000678a`.

use super::ViewerState;
use super::view_navigation::{
    mac_masked_scroll_x, pe_saved_view_mode, pe_saved_view_zoom, pe_scroll_camera, pe_view_doubled,
    pe_view_scroll,
};
use crate::city::AppMode;
use crate::menubar::MenubarUi;
use crate::renderer::UiSolid;
use glam::Vec2;
use std::time::Duration;

/// `SM_CXVSCROLL`/`SM_CYHSCROLL`/arrow and `SM_CYVTHUMB` on a standard Win95 desktop.
const BAR: f32 = 16.0;
/// USER32 scrollbar auto-repeat: first delay, then repeat period.
const REPEAT_FIRST: Duration = Duration::from_millis(200);
const REPEAT_NEXT: Duration = Duration::from_millis(50);
/// Mac `TrackControl` calls the action procedure for as long as the button
/// is held over the part, with no initial delay; one call per 60 Hz tick.
const MAC_REPEAT: Duration = Duration::from_micros(16_667);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PeScrollBar {
    Vertical,
    Horizontal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PeScrollPart {
    /// `SB_LINEUP` / `SB_LINELEFT`.
    LineBack,
    /// `SB_LINEDOWN` / `SB_LINERIGHT`.
    LineForward,
    PageBack,
    PageForward,
    Thumb,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PeScrollbarPress {
    bar: PeScrollBar,
    part: PeScrollPart,
    /// Pointer offset into the thumb when it was grabbed (native px).
    grab: f32,
    /// Thumb position tracked while dragging (0..=100).
    track_pos: Option<u16>,
    /// Time until the next auto-repeat of an arrow or page press.
    repeat_in: Duration,
}

/// Native-pixel geometry of one bar: its cross-axis span and the track
/// between the arrows, along the bar's axis.
#[derive(Clone, Copy, Debug, PartialEq)]
struct BarGeometry {
    /// Start of the bar along its axis (top or left edge).
    start: f32,
    /// End of the bar along its axis (exclusive).
    end: f32,
    /// Cross-axis start (left of the vertical bar, top of the horizontal bar).
    cross: f32,
}

impl BarGeometry {
    fn track(self) -> (f32, f32) {
        (self.start + BAR, self.end - BAR)
    }

    fn thumb_start(self, pos: u16) -> f32 {
        let (track_start, track_end) = self.track();
        let room = (track_end - track_start - BAR).max(0.0);
        track_start + (room * f32::from(pos.min(100)) / 100.0).trunc()
    }

    fn part_at(self, along: f32, pos: u16) -> PeScrollPart {
        let (track_start, track_end) = self.track();
        let thumb = self.thumb_start(pos);
        if along < track_start {
            PeScrollPart::LineBack
        } else if along >= track_end {
            PeScrollPart::LineForward
        } else if along < thumb {
            PeScrollPart::PageBack
        } else if along < thumb + BAR {
            PeScrollPart::Thumb
        } else {
            PeScrollPart::PageForward
        }
    }

    /// USER32 thumb value for a thumb whose leading edge is at `thumb_start`.
    fn pos_for_thumb(self, thumb_start: f32) -> u16 {
        let (track_start, track_end) = self.track();
        let room = track_end - track_start - BAR;
        if room <= 0.0 {
            return 0;
        }
        let offset = (thumb_start - track_start).clamp(0.0, room);
        ((offset * 100.0 + room / 2.0) / room).trunc().min(100.0) as u16
    }
}

/// Client geometry in native pixels: width, height, and the menubar band that
/// CityGame overlays on top of the view.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ViewClient {
    w: f32,
    h: f32,
    top: f32,
    scale: f32,
}

impl ViewClient {
    fn new(window_size: (u32, u32), pixel_scale: f32) -> Self {
        let scale = pixel_scale.max(1.0);
        Self {
            w: window_size.0 as f32 / scale,
            h: window_size.1 as f32 / scale,
            top: MenubarUi::occupied_top(pixel_scale) / scale,
            scale,
        }
    }

    fn bar(self, bar: PeScrollBar) -> BarGeometry {
        match bar {
            PeScrollBar::Vertical => BarGeometry {
                start: self.top,
                end: self.h - BAR,
                cross: self.w - BAR,
            },
            PeScrollBar::Horizontal => BarGeometry {
                start: 0.0,
                end: self.w - BAR,
                cross: self.h - BAR,
            },
        }
    }

    /// Which bar (or the size box, `None` inside `Some`) the point is over.
    fn hit(self, point: Vec2) -> Option<Option<(PeScrollBar, f32)>> {
        let right = point.x >= self.w - BAR && point.x < self.w;
        let bottom = point.y >= self.h - BAR && point.y < self.h;
        if right && bottom {
            return Some(None);
        }
        if right && point.y >= self.top && point.y < self.h - BAR {
            return Some(Some((PeScrollBar::Vertical, point.y)));
        }
        if bottom && point.x >= 0.0 && point.x < self.w - BAR {
            return Some(Some((PeScrollBar::Horizontal, point.x)));
        }
        None
    }
}

/// Per-mode constants shared by `0x4118d0` and `0x4119f0`:
/// (x step, y step, y bias, x span, y span).
fn mode_steps(mode: u32) -> Option<(i32, i32, i32, i32, i32)> {
    match mode {
        0 => Some((10, 5, 220, 500, 250)),
        1 => Some((20, 10, 440, 1000, 500)),
        2 => Some((40, 20, 880, 2000, 1000)),
        _ => None,
    }
}

/// `0x4119f0`: thumb positions from the scroll, as `SetScrollPos` clamps them.
fn thumb_positions(mode: u32, center: (i16, i16), scroll: (i16, i16)) -> Option<(u16, u16)> {
    let (dx, dy, bias, x_span, y_span) = mode_steps(mode)?;
    let x = (i32::from(center.0) - i32::from(scroll.0) - x_span) / dx + 100;
    let y = (i32::from(center.1) - i32::from(scroll.1) - y_span - bias) / dy + 100;
    Some((x.clamp(0, 100) as u16, y.clamp(0, 100) as u16))
}

/// `0x4118d0`: absolute scroll for thumb positions (`None` = -1, keep).
fn scroll_for_thumbs(
    mode: u32,
    center: (i16, i16),
    scroll: (i16, i16),
    x: Option<u16>,
    y: Option<u16>,
) -> Option<(i16, i16)> {
    let (dx, dy, bias, _, _) = mode_steps(mode)?;
    let sx = x.map_or(scroll.0, |x| {
        ((50 - i32::from(x)) * dx + i32::from(center.0)) as i16
    });
    let sy = y.map_or(scroll.1, |y| {
        ((50 - i32::from(y)) * dy - bias + i32::from(center.1)) as i16
    });
    Some((sx, sy))
}

impl ViewerState {
    fn pe_scrollbars_visible(&self) -> bool {
        matches!(self.mode, AppMode::CityView | AppMode::EditNewMap)
    }

    fn scrollbar_repeat(&self, first: bool) -> Duration {
        match (self.engine_fidelity.uses_win95(), first) {
            (false, _) => MAC_REPEAT,
            (true, true) => REPEAT_FIRST,
            (true, false) => REPEAT_NEXT,
        }
    }

    /// Current thumb positions (horizontal, vertical).
    pub(super) fn pe_thumb_positions(
        &self,
        window_size: (u32, u32),
        pixel_scale: f32,
    ) -> Option<(u16, u16)> {
        let mode = pe_saved_view_mode(self.zoom);
        let (center, scroll) = pe_view_scroll(
            self.camera,
            self.zoom,
            pixel_scale.max(1.0),
            window_size,
            mode,
        )?;
        thumb_positions(mode, center, scroll)
    }

    fn pe_thumb_pos(&self, bar: PeScrollBar, window_size: (u32, u32), pixel_scale: f32) -> u16 {
        let (x, y) = self
            .pe_thumb_positions(window_size, pixel_scale)
            .unwrap_or((50, 50));
        match bar {
            PeScrollBar::Horizontal => x,
            PeScrollBar::Vertical => y,
        }
    }

    /// Whether the pointer is over a scrollbar or the size box (child windows
    /// of the view, so `WM_SETCURSOR` gives them the arrow).
    pub(super) fn pe_point_over_scrollbars(
        &self,
        screen: Vec2,
        window_size: (u32, u32),
        pixel_scale: f32,
    ) -> bool {
        let client = ViewClient::new(window_size, pixel_scale);
        self.pe_scrollbars_visible() && client.hit(screen / client.scale).is_some()
    }

    /// Left press on a scrollbar: send the part's first scroll message and
    /// keep the press for auto-repeat or thumb tracking. The size box takes
    /// the press without effect. Returns whether the scrollbars took it.
    pub(super) fn begin_pe_scrollbar_press(
        &mut self,
        screen: Vec2,
        window_size: (u32, u32),
        pixel_scale: f32,
    ) -> bool {
        if !self.pe_scrollbars_visible() {
            return false;
        }
        let client = ViewClient::new(window_size, pixel_scale);
        let Some(hit) = client.hit(screen / client.scale) else {
            return false;
        };
        self.pe_scrollbar_press = None;
        let Some((bar, along)) = hit else {
            return true;
        };
        let geometry = client.bar(bar);
        let pos = self.pe_thumb_pos(bar, window_size, pixel_scale);
        let part = geometry.part_at(along, pos);
        let grab = along - geometry.thumb_start(pos);
        if part == PeScrollPart::Thumb {
            self.pe_scrollbar_press = Some(PeScrollbarPress {
                bar,
                part,
                grab,
                track_pos: Some(pos),
                repeat_in: Duration::ZERO,
            });
            return true;
        }
        self.pe_scroll_part(bar, part, window_size, pixel_scale);
        self.pe_scrollbar_press = Some(PeScrollbarPress {
            bar,
            part,
            grab,
            track_pos: None,
            repeat_in: self.scrollbar_repeat(true),
        });
        true
    }

    /// Held button: repeat arrows and page presses while the pointer stays
    /// on the pressed part; a dragged thumb only tracks (`SB_THUMBTRACK` is
    /// ignored by `0x411560`/`0x411650`). Returns whether the view scrolled.
    pub(super) fn tick_pe_scrollbar_press(
        &mut self,
        screen: Vec2,
        elapsed: Duration,
        window_size: (u32, u32),
        pixel_scale: f32,
    ) -> bool {
        let Some(mut press) = self.pe_scrollbar_press else {
            return false;
        };
        let client = ViewClient::new(window_size, pixel_scale);
        let geometry = client.bar(press.bar);
        let point = screen / client.scale;
        let along = match press.bar {
            PeScrollBar::Vertical => point.y,
            PeScrollBar::Horizontal => point.x,
        };
        if press.part == PeScrollPart::Thumb {
            press.track_pos = Some(geometry.pos_for_thumb(along - press.grab));
            self.pe_scrollbar_press = Some(press);
            return false;
        }
        let mut scrolled = false;
        let mut elapsed = elapsed;
        while elapsed >= press.repeat_in {
            elapsed -= press.repeat_in;
            press.repeat_in = self.scrollbar_repeat(false);
            let pos = self.pe_thumb_pos(press.bar, window_size, pixel_scale);
            let over = client.hit(point) == Some(Some((press.bar, along)))
                && geometry.part_at(along, pos) == press.part;
            if !over {
                continue;
            }
            let before = self.camera;
            self.pe_scroll_part(press.bar, press.part, window_size, pixel_scale);
            scrolled |= self.camera != before;
        }
        press.repeat_in -= elapsed;
        self.pe_scrollbar_press = Some(press);
        scrolled
    }

    /// Button up: a dragged thumb sends `SB_THUMBPOSITION`, which
    /// `0x411560`/`0x411650` pass to `0x4118d0`. Mac `FUN_000061c2` instead
    /// reads both control values into `FUN_0000678a`, re-deriving both axes.
    /// Returns whether a press ended.
    pub(super) fn end_pe_scrollbar_press(
        &mut self,
        window_size: (u32, u32),
        pixel_scale: f32,
    ) -> bool {
        let Some(press) = self.pe_scrollbar_press.take() else {
            return false;
        };
        if let Some(pos) = press.track_pos {
            let mac = !self.engine_fidelity.uses_win95();
            let other = |bar| mac.then(|| self.pe_thumb_pos(bar, window_size, pixel_scale));
            let (x, y) = match press.bar {
                PeScrollBar::Horizontal => (Some(pos), other(PeScrollBar::Vertical)),
                PeScrollBar::Vertical => (other(PeScrollBar::Horizontal), Some(pos)),
            };
            self.pe_set_scroll_thumbs(x, y, window_size, pixel_scale);
        }
        true
    }

    pub(super) fn pe_scrollbar_press_active(&self) -> bool {
        self.pe_scrollbar_press.is_some()
    }

    /// `0x411560` (vertical) / `0x411650` (horizontal): lines are a quarter
    /// and pages a whole client extent (`[0x4cad34]`/`[0x4cad30]` are the
    /// half extents), applied through `0x411770`. At the doubled level those
    /// words are halved again (`0x43ff20`), so the on-screen step is unchanged.
    /// Mac exports 90/91/94/95 step x by ±32/±128 and 92/93/96/97 step y by
    /// ±20/±64, through export 87.
    fn pe_scroll_part(
        &mut self,
        bar: PeScrollBar,
        part: PeScrollPart,
        window_size: (u32, u32),
        pixel_scale: f32,
    ) {
        if !self.engine_fidelity.uses_win95() {
            let (line, page) = match bar {
                PeScrollBar::Vertical => (20, 64),
                PeScrollBar::Horizontal => (32, 128),
            };
            let step = match part {
                PeScrollPart::LineBack => line,
                PeScrollPart::LineForward => -line,
                PeScrollPart::PageBack => page,
                PeScrollPart::PageForward => -page,
                PeScrollPart::Thumb => return,
            };
            let delta = match bar {
                PeScrollBar::Vertical => (0, step),
                PeScrollBar::Horizontal => (step, 0),
            };
            self.native_scroll_view_by(delta, window_size, pixel_scale);
            return;
        }
        let client = ViewClient::new(window_size, pixel_scale);
        let mut half = match bar {
            PeScrollBar::Vertical => client.h as i16 / 2,
            PeScrollBar::Horizontal => client.w as i16 / 2,
        };
        if pe_view_doubled(self.zoom) {
            half >>= 1;
        }
        let step = match part {
            PeScrollPart::LineBack => half >> 1,
            PeScrollPart::LineForward => -(half >> 1),
            PeScrollPart::PageBack => half.wrapping_mul(2),
            PeScrollPart::PageForward => -half.wrapping_mul(2),
            PeScrollPart::Thumb => return,
        };
        let delta = match bar {
            PeScrollBar::Vertical => (0, step),
            PeScrollBar::Horizontal => (step, 0),
        };
        self.native_scroll_view_by(delta, window_size, pixel_scale);
    }

    fn pe_set_scroll_thumbs(
        &mut self,
        x: Option<u16>,
        y: Option<u16>,
        window_size: (u32, u32),
        pixel_scale: f32,
    ) {
        let mode = pe_saved_view_mode(self.zoom);
        let Some(native_zoom) = pe_saved_view_zoom(mode) else {
            return;
        };
        let display_scale = pixel_scale.max(1.0);
        let Some((center, scroll)) =
            pe_view_scroll(self.camera, self.zoom, display_scale, window_size, mode)
        else {
            return;
        };
        let Some(mut scroll) = scroll_for_thumbs(mode, center, scroll, x, y) else {
            return;
        };
        if !self.engine_fidelity.uses_win95() {
            scroll.0 = mac_masked_scroll_x(mode, center.0, scroll.0, window_size, display_scale);
        }
        self.viewport_pixel_scale = pixel_scale;
        self.camera = pe_scroll_camera(center, scroll, self.zoom, native_zoom, display_scale);
    }

    pub(super) fn push_pe_scrollbars(
        &self,
        window_size: (u32, u32),
        pixel_scale: f32,
        solids: &mut Vec<UiSolid>,
    ) {
        if !self.pe_scrollbars_visible() {
            return;
        }
        let mac = !self.engine_fidelity.uses_win95();
        let client = ViewClient::new(window_size, pixel_scale);
        let paint = Paint {
            scale: client.scale,
            depth: crate::ui::UI_DEPTH + 5.0,
        };
        let (hpos, vpos) = self
            .pe_thumb_positions(window_size, pixel_scale)
            .unwrap_or((50, 50));
        let tracked = |bar: PeScrollBar, pos: u16| match self.pe_scrollbar_press {
            Some(press) if press.bar == bar => press.track_pos.unwrap_or(pos),
            _ => pos,
        };
        for (bar, pos) in [
            (PeScrollBar::Vertical, tracked(PeScrollBar::Vertical, vpos)),
            (
                PeScrollBar::Horizontal,
                tracked(PeScrollBar::Horizontal, hpos),
            ),
        ] {
            let g = client.bar(bar);
            let (track_start, track_end) = g.track();
            let thumb = g.thumb_start(pos);
            let along_rect = |start: f32, len: f32| match bar {
                PeScrollBar::Vertical => (g.cross, start, BAR, len),
                PeScrollBar::Horizontal => (start, g.cross, len, BAR),
            };
            let (x, y, w, h) = along_rect(track_start, (track_end - track_start).max(0.0));
            if mac {
                let (bx, by, bw, bh) = along_rect(g.start, g.end - g.start);
                paint.rect(solids, bx, by, bw, bh, DARK, 0.0);
                paint.rect(solids, x + 1.0, y + 1.0, w - 2.0, h - 2.0, MAC_TRACK, 0.1);
                for start in [g.start, track_end - 1.0, thumb] {
                    let (x, y, w, h) = along_rect(start, BAR + 1.0);
                    paint.mac_box(solids, x, y, w, h);
                }
                continue;
            }
            paint.rect(solids, x, y, w, h, TRACK, 0.0);
            for start in [g.start, track_end, thumb] {
                let (x, y, w, h) = along_rect(start, BAR);
                paint.button(solids, x, y, w, h);
            }
        }
        if mac {
            paint.mac_box(solids, client.w - BAR, client.h - BAR, BAR, BAR);
        } else {
            paint.rect(solids, client.w - BAR, client.h - BAR, BAR, BAR, FACE, 0.1);
        }
    }
}

const FACE: [f32; 4] = [0.753, 0.753, 0.753, 1.0];
const TRACK: [f32; 4] = [0.878, 0.878, 0.878, 1.0];
const LIGHT: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const SHADOW: [f32; 4] = [0.502, 0.502, 0.502, 1.0];
const DARK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
/// System 7 scroll bar: black frame, 50% gray track, white arrow and thumb
/// boxes outlined in black.
const MAC_TRACK: [f32; 4] = [0.5, 0.5, 0.5, 1.0];

/// Native-pixel rectangles scaled to backing pixels.
struct Paint {
    scale: f32,
    depth: f32,
}

impl Paint {
    fn mac_box(&self, solids: &mut Vec<UiSolid>, x: f32, y: f32, w: f32, h: f32) {
        self.rect(solids, x, y, w, h, DARK, 0.2);
        self.rect(solids, x + 1.0, y + 1.0, w - 2.0, h - 2.0, LIGHT, 0.3);
    }

    #[allow(clippy::too_many_arguments)]
    fn rect(
        &self,
        solids: &mut Vec<UiSolid>,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: [f32; 4],
        z: f32,
    ) {
        solids.push(UiSolid {
            x: x * self.scale,
            y: y * self.scale,
            w: (w * self.scale).max(1.0),
            h: (h * self.scale).max(1.0),
            color,
            depth: self.depth + z,
        });
    }

    /// Win95 raised push-button bevel.
    fn button(&self, solids: &mut Vec<UiSolid>, x: f32, y: f32, w: f32, h: f32) {
        self.rect(solids, x, y, w, h, FACE, 0.1);
        self.rect(solids, x, y, w, 1.0, LIGHT, 0.2);
        self.rect(solids, x, y, 1.0, h, LIGHT, 0.2);
        self.rect(solids, x, y + h - 1.0, w, 1.0, DARK, 0.2);
        self.rect(solids, x + w - 1.0, y, 1.0, h, DARK, 0.2);
        self.rect(solids, x + 1.0, y + h - 2.0, w - 2.0, 1.0, SHADOW, 0.3);
        self.rect(solids, x + w - 2.0, y + 1.0, 1.0, h - 2.0, SHADOW, 0.3);
    }
}

#[cfg(test)]
pub(super) mod geometry {
    use super::*;

    pub(in crate::app) fn thumb_positions_for_test(
        mode: u32,
        center: (i16, i16),
        scroll: (i16, i16),
    ) -> Option<(u16, u16)> {
        thumb_positions(mode, center, scroll)
    }

    pub(in crate::app) fn scroll_for_thumbs_for_test(
        mode: u32,
        center: (i16, i16),
        x: Option<u16>,
        y: Option<u16>,
    ) -> Option<(i16, i16)> {
        scroll_for_thumbs(mode, center, center, x, y)
    }

    pub(in crate::app) const BAR_FOR_TEST: f32 = BAR;
}
