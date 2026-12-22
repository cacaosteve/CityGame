//! Win95 `About SimCity 2000` dialog: template `0x64` (vtable `0x4d2610`).
//!
//! Help `0xe140` reaches `0x408200`, which runs `DoModal` through the
//! speed-pausing `0x4815e0` wrapper. `OnInitDialog` `0x4076e0` loads `TEXT`
//! record `0x80`, moves IDOK below the 480x300 picture area, inflates the
//! window by the dialog frame and caption metrics, and arms timer `0x8097`
//! (50 ms). `OnTimer` `0x4080d0` scrolls the credits one pixel per tick and
//! replays cue `0x2711` after 100 silent ticks; `OnShowWindow` `0x4081a0`
//! plays it once. `OnPaint` `0x407c80` blits `GRAPHICS\about.bmp`, the
//! credits viewport, and "Honorable Mayor " + XLAB row 0.

use super::dialogs::push_dialog_button;
use super::*;

const FRAME: f32 = 3.0;
const CAPTION_H: f32 = 19.0;
/// `SetRect(+0x7c, 0, 0, 0x1e0, max(0x12c, button bottom + h/2))` inflated by
/// `(2*SM_CXDLGFRAME, SM_CYCAPTION + 2*SM_CYDLGFRAME)`.
const CLIENT_W: f32 = 480.0;
const CLIENT_H: f32 = 366.0;
const WINDOW_W: f32 = CLIENT_W + 4.0 * FRAME;
const WINDOW_H: f32 = CLIENT_H + 2.0 * (CAPTION_H + 2.0 * FRAME);
/// `SetRect(+0x8c, 0xe1, 0x5f, 0x1d4, 0x11e)`.
const VIEW: FloatRect = FloatRect {
    x: 225.0,
    y: 95.0,
    w: 243.0,
    h: 191.0,
};
/// MS Sans Serif 8 IDOK (50x12 DLU = 75x20 px) centered on x `0xf3`.
const OK: FloatRect = FloatRect {
    x: 206.0,
    y: 336.0,
    w: 75.0,
    h: 20.0,
};
const MAYOR_CENTER_X: f32 = 243.0;
const MAYOR_TOP: f32 = 316.0;
const PICTURE_H: f32 = 300.0;
/// `PALETTEINDEX(0x9e)` erase and credits background in the master palette.
const BACKGROUND: [f32; 4] = [
    0xbb as f32 / 255.0,
    0xbb as f32 / 255.0,
    0xbb as f32 / 255.0,
    1.0,
];
pub(super) const PE_ABOUT_TIMER: Duration = Duration::from_millis(50);
pub(super) const PE_ABOUT_MUSIC: u16 = 0x2711;
const TEXT_SCALE: f32 = 2.0;

#[derive(Clone, Debug, Default)]
pub(super) struct PeAboutState {
    pub(super) credits: Option<std::sync::Arc<Vec<String>>>,
    pub(super) dialog: Option<PeAboutDialog>,
    /// `[0x4e60c8]` is a static; it survives across About sessions.
    pub(super) silent_ticks: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct PeAboutDialog {
    /// `+0x70`, the credits viewport's source row.
    pub(super) scroll: i32,
    timer: Duration,
}

/// Fonts `[0x4c7c8c]`/`[0x4c7c90]`: "Ariel" `lfHeight` 14, or 16 above 800 px.
pub(super) fn pe_about_line_height(screen_width: u32) -> i32 {
    if screen_width > 800 { 16 } else { 14 }
}

pub(super) fn pe_about_dialog_rect(window_size: (u32, u32)) -> FloatRect {
    FloatRect {
        x: ((window_size.0 as f32 - WINDOW_W) * 0.5).max(0.0),
        y: ((window_size.1 as f32 - WINDOW_H) * 0.5).max(0.0),
        w: WINDOW_W,
        h: WINDOW_H,
    }
}

fn client_origin(dialog: FloatRect) -> Vec2 {
    Vec2::new(dialog.x + FRAME, dialog.y + FRAME + CAPTION_H)
}

fn offset(rect: FloatRect, origin: Vec2) -> FloatRect {
    FloatRect {
        x: rect.x + origin.x,
        y: rect.y + origin.y,
        ..rect
    }
}

pub(super) fn pe_about_ok_rect(window_size: (u32, u32)) -> FloatRect {
    offset(OK, client_origin(pe_about_dialog_rect(window_size)))
}

impl ViewerState {
    pub(super) fn open_pe_about_dialog(&mut self) {
        if !self.engine_fidelity.uses_win95()
            || self.pe_about.dialog.is_some()
            || self.pe_dialog_owns_input()
        {
            return;
        }
        self.pe_about.dialog = Some(PeAboutDialog::default());
        self.pending_newspaper_music = Some(PE_ABOUT_MUSIC);
        self.sync_pe_city_info_modal_state();
    }

    pub(super) fn close_pe_about_dialog(&mut self) {
        if self.pe_about.dialog.take().is_some() {
            self.sync_pe_city_info_modal_state();
        }
    }

    /// Timer `0x8097` is a wall-clock `SetTimer`; late ticks coalesce into one
    /// `WM_TIMER`, as in the message queue.
    pub(super) fn advance_pe_about_dialog(
        &mut self,
        elapsed: Duration,
        screen_width: u32,
        music_playing: bool,
    ) {
        let Some(dialog) = self.pe_about.dialog.as_mut() else {
            return;
        };
        dialog.timer += elapsed;
        if dialog.timer < PE_ABOUT_TIMER {
            return;
        }
        let period = PE_ABOUT_TIMER.as_nanos();
        dialog.timer = Duration::from_nanos((dialog.timer.as_nanos() % period) as u64);
        let lines = self
            .pe_about
            .credits
            .as_ref()
            .map_or(0, |lines| lines.len());
        let text_h = lines as i32 * pe_about_line_height(screen_width);
        dialog.scroll = if VIEW.h as i32 + dialog.scroll >= text_h {
            0
        } else {
            dialog.scroll + 1
        };
        if !music_playing {
            self.pe_about.silent_ticks += 1;
            if self.pe_about.silent_ticks > 100 {
                self.pending_newspaper_music = Some(PE_ABOUT_MUSIC);
                self.pe_about.silent_ticks = 0;
            }
        }
    }

    /// Modal: only IDOK reacts; every click is consumed.
    pub(super) fn pe_about_dialog_pointer_down(
        &mut self,
        screen: Vec2,
        window_size: (u32, u32),
    ) -> bool {
        if self.pe_about.dialog.is_none() {
            return false;
        }
        if point_in_float_rect(screen, pe_about_ok_rect(window_size)) {
            self.close_pe_about_dialog();
        }
        true
    }

    pub(super) fn push_pe_about_dialog(
        &self,
        renderer: Option<&Renderer<'_>>,
        window_size: (u32, u32),
        solids: &mut Vec<UiSolid>,
        images: &mut Vec<UiImage>,
    ) {
        let Some(dialog) = self.pe_about.dialog else {
            return;
        };
        let rect = pe_about_dialog_rect(window_size);
        let depth = ui::UI_DEPTH + 272.0;
        push_ui_rect(solids, rect, [0.75, 0.75, 0.75, 1.0], depth);
        push_ui_bevel(solids, rect, 2.0, false, depth + 0.1);
        let caption = FloatRect {
            x: rect.x + FRAME,
            y: rect.y + FRAME,
            w: rect.w - 2.0 * FRAME,
            h: CAPTION_H - 1.0,
        };
        push_ui_rect(solids, caption, [0.0, 0.0, 0.5, 1.0], depth + 0.2);
        ui::push_pixel_text_preserving_case(
            solids,
            "About SimCity 2000",
            caption.x + 4.0,
            caption.y + 5.0,
            1.0,
            [1.0, 1.0, 1.0, 1.0],
            depth + 0.3,
        );
        let origin = client_origin(rect);
        let client = FloatRect {
            x: origin.x,
            y: origin.y,
            w: rect.w - 2.0 * FRAME,
            h: rect.h - 2.0 * FRAME - CAPTION_H,
        };
        push_ui_rect(solids, client, BACKGROUND, depth + 0.2);
        if let Some((atlas, [src_x, src_y, src_w, src_h])) = renderer.and_then(|renderer| {
            let picture = crate::assets::WIN95_ABOUT_PICTURE_ID;
            let atlas = renderer.atlas_for_sprite(picture)?;
            Some((atlas, renderer.sprite_frame_rect(atlas, picture)?))
        }) {
            images.push(UiImage {
                atlas,
                src_x,
                src_y,
                src_w,
                src_h,
                x: origin.x,
                y: origin.y,
                w: (src_w as f32).min(CLIENT_W),
                h: (src_h as f32).min(PICTURE_H),
                depth: depth + 0.3,
                tint: [1.0; 4],
            });
        }
        let view = offset(VIEW, origin);
        push_ui_rect(solids, view, BACKGROUND, depth + 0.4);
        let line_h = pe_about_line_height(window_size.0) as f32;
        let glyph_h = 5.0 * TEXT_SCALE;
        if let Some(lines) = &self.pe_about.credits {
            for (row, line) in lines.iter().enumerate() {
                let top = view.y + row as f32 * line_h - dialog.scroll as f32;
                if top < view.y || top + glyph_h > view.y + view.h || line.is_empty() {
                    continue;
                }
                let width = ui::pixel_text_width(line, TEXT_SCALE).min(view.w);
                ui::push_pixel_text_preserving_case(
                    solids,
                    line,
                    view.x + (view.w - width) * 0.5,
                    top,
                    TEXT_SCALE,
                    [0.0, 0.0, 0.0, 1.0],
                    depth + 0.5,
                );
            }
        }
        let mayor = format!(
            "Honorable Mayor {}",
            self.city.label_at(0).unwrap_or_default()
        );
        let width = ui::pixel_text_width(&mayor, TEXT_SCALE);
        ui::push_pixel_text_preserving_case(
            solids,
            &mayor,
            origin.x + MAYOR_CENTER_X - width * 0.5,
            origin.y + MAYOR_TOP,
            TEXT_SCALE,
            [0.0, 0.0, 0.0, 1.0],
            depth + 0.5,
        );
        push_dialog_button(solids, offset(OK, origin), "OK", false, depth + 0.5);
    }
}
