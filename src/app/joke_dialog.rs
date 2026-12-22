//! Win95 `joke` cheat dialog: template `0xe8` "A Joke" (vtable `0x4de6a0`).
//!
//! `OnInitDialog` `0x484f00` sizes the client to 374x331 and arms timer
//! `0x80a5` for 5000 ms; `OnPaint` `0x484fc0` blits `GRAPHICS\2000win.bmp` at
//! the client origin; `OnTimer` `0x485130` calls `OnCancel`. The arm calls
//! `CDialog::DoModal` directly, without the speed-pausing `0x4815e0` wrapper.

use super::dialogs::push_dialog_button;
use super::*;

pub(super) const PE_JOKE_DIALOG_DURATION: Duration = Duration::from_millis(5000);
const CLIENT_W: f32 = 374.0;
const CLIENT_H: f32 = 331.0;
const PICTURE_W: f32 = 371.0;
const FRAME: f32 = 3.0;
const CAPTION_H: f32 = 18.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PeJokeDialog {
    pub(super) remaining: Duration,
}

pub(super) fn pe_joke_dialog_rect(window_size: (u32, u32)) -> FloatRect {
    let w = CLIENT_W + 2.0 * FRAME;
    let h = CLIENT_H + CAPTION_H + 2.0 * FRAME;
    FloatRect {
        x: ((window_size.0 as f32 - w) * 0.5).max(0.0),
        y: ((window_size.1 as f32 - h) * 0.5).max(0.0),
        w,
        h,
    }
}

fn client_rect(dialog: FloatRect) -> FloatRect {
    FloatRect {
        x: dialog.x + FRAME,
        y: dialog.y + FRAME + CAPTION_H,
        w: CLIENT_W,
        h: CLIENT_H,
    }
}

pub(super) fn pe_joke_close_rect(dialog: FloatRect) -> FloatRect {
    FloatRect {
        x: dialog.x + dialog.w - FRAME - 2.0 - 16.0,
        y: dialog.y + FRAME + 2.0,
        w: 16.0,
        h: 14.0,
    }
}

impl ViewerState {
    pub(super) fn open_pe_joke_dialog(&mut self) {
        self.pe_joke_dialog = Some(PeJokeDialog {
            remaining: PE_JOKE_DIALOG_DURATION,
        });
    }

    pub(super) fn close_pe_joke_dialog(&mut self) {
        self.pe_joke_dialog = None;
    }

    /// Timer `0x80a5` is a wall-clock `SetTimer`, independent of game speed.
    pub(super) fn advance_pe_joke_dialog(&mut self, elapsed: Duration) {
        if let Some(dialog) = self.pe_joke_dialog.as_mut() {
            dialog.remaining = dialog.remaining.saturating_sub(elapsed);
            if dialog.remaining.is_zero() {
                self.close_pe_joke_dialog();
            }
        }
    }

    /// Modal: only the caption close box reacts; every click is consumed.
    pub(super) fn pe_joke_dialog_pointer_down(
        &mut self,
        screen: Vec2,
        window_size: (u32, u32),
    ) -> bool {
        if self.pe_joke_dialog.is_none() {
            return false;
        }
        if point_in_float_rect(screen, pe_joke_close_rect(pe_joke_dialog_rect(window_size))) {
            self.close_pe_joke_dialog();
        }
        true
    }

    pub(super) fn push_pe_joke_dialog(
        &self,
        renderer: Option<&Renderer<'_>>,
        window_size: (u32, u32),
        solids: &mut Vec<UiSolid>,
        images: &mut Vec<UiImage>,
    ) {
        if self.pe_joke_dialog.is_none() {
            return;
        }
        let rect = pe_joke_dialog_rect(window_size);
        let depth = ui::UI_DEPTH + 270.0;
        push_ui_rect(solids, rect, [0.75, 0.75, 0.75, 1.0], depth);
        push_ui_bevel(solids, rect, 2.0, false, depth + 0.1);
        let caption = FloatRect {
            x: rect.x + FRAME,
            y: rect.y + FRAME,
            w: rect.w - 2.0 * FRAME,
            h: CAPTION_H,
        };
        push_ui_rect(solids, caption, [0.0, 0.0, 0.5, 1.0], depth + 0.2);
        ui::push_pixel_text_preserving_case(
            solids,
            "A Joke",
            caption.x + 4.0,
            caption.y + 5.0,
            1.0,
            [1.0, 1.0, 1.0, 1.0],
            depth + 0.3,
        );
        let close = pe_joke_close_rect(rect);
        push_dialog_button(solids, close, "x", false, depth + 0.3);
        let client = client_rect(rect);
        if let Some((atlas, [src_x, src_y, src_w, src_h])) = renderer.and_then(|renderer| {
            let picture = crate::assets::WIN95_JOKE_PICTURE_ID;
            let atlas = renderer.atlas_for_sprite(picture)?;
            Some((atlas, renderer.sprite_frame_rect(atlas, picture)?))
        }) {
            images.push(UiImage {
                atlas,
                src_x,
                src_y,
                src_w,
                src_h,
                x: client.x,
                y: client.y,
                w: (src_w as f32).min(PICTURE_W),
                h: (src_h as f32).min(CLIENT_H),
                depth: depth + 0.4,
                tint: [1.0; 4],
            });
        }
    }
}
