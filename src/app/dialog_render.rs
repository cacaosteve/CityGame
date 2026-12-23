//! Drawing routines for modal dialogs.

use super::dialog_content::*;
use super::dialog_layout::*;
use super::*;

impl ViewerState {
    pub(super) fn push_sign_labels(
        &self,
        window_size: (u32, u32),
        pixel_scale: f32,
        solids: &mut Vec<UiSolid>,
    ) {
        if !self.show_signs || self.show_underground || self.power_plant_dialog.is_some() {
            return;
        }
        let screen_w = window_size.0 as f32;
        let screen_h = window_size.1 as f32;
        let scale = (2.0 * pixel_scale).round().max(2.0);
        let padding_x = 3.0 * scale;
        let padding_y = 2.0 * scale;
        let text_h = 5.0 * scale;
        let depth = ui::UI_DEPTH + 20.0;

        for x in 0..CITY_WIDTH {
            for y in 0..CITY_HEIGHT {
                let Some(sign_id) = self.city.text_overlay_at(x, y) else {
                    continue;
                };
                if !is_user_sign(sign_id) {
                    continue;
                }
                let Some(label) = self.city.label_at(sign_id) else {
                    continue;
                };
                if label.is_empty() {
                    continue;
                }

                let width = ui::pixel_text_width(label, scale) + padding_x * 2.0;
                let height = text_h + padding_y * 2.0;
                let (anchor, _, _, _) = self.structure_anchor(window_size, pixel_scale, x, y);
                let label_x = (anchor.x - width * 0.5).clamp(0.0, (screen_w - width).max(0.0));
                let label_y = (anchor.y - height - 10.0 * pixel_scale)
                    .clamp(0.0, (screen_h - height).max(0.0));
                let rect = FloatRect {
                    x: label_x,
                    y: label_y,
                    w: width,
                    h: height,
                };
                push_ui_rect(solids, rect, [0.68, 0.68, 0.68, 1.0], depth);
                push_ui_bevel(solids, rect, scale, false, depth + 0.1);
                let draw_text =
                    if self.engine_fidelity == crate::engine_fidelity::EngineFidelity::Mac68k {
                        ui::push_pixel_text_preserving_case
                    } else {
                        ui::push_pixel_text
                    };
                draw_text(
                    solids,
                    label,
                    label_x + padding_x,
                    label_y + padding_y,
                    scale,
                    [0.0, 0.0, 0.0, 1.0],
                    depth + 0.2,
                );
            }
        }
    }

    /// DIALOG 190 `Pick a Team and Name It` (`0x47c970`).
    fn push_win95_team_dialog(
        &self,
        dialog: &SignDialogState,
        team: Win95TeamPick,
        window_size: (u32, u32),
        solids: &mut Vec<UiSolid>,
    ) {
        const SPORTS: [&str; 5] = ["Football", "Baseball", "Soccer", "Cricket", "Rugby"];
        let rect = win95_team_dialog_rect(window_size);
        let depth = ui::UI_DEPTH + 250.0;
        let scale = 2.0;
        let black = [0.0, 0.0, 0.0, 1.0];
        push_ui_rect(solids, rect, [0.66, 0.66, 0.66, 1.0], depth);
        push_ui_bevel(solids, rect, 3.0, false, depth + 0.1);
        let edit = win95_team_edit_rect(rect);
        let list = win95_team_list_rect(rect);
        ui::push_pixel_text(
            solids,
            "Team Name",
            rect.x + 6.0,
            edit.y + 6.0,
            scale,
            black,
            depth + 0.2,
        );
        ui::push_pixel_text(
            solids,
            "Team Sport",
            rect.x + 6.0,
            list.y + 6.0,
            scale,
            black,
            depth + 0.2,
        );
        for field in [edit, list] {
            push_ui_rect(solids, field, [1.0, 1.0, 1.0, 1.0], depth + 0.2);
            push_ui_bevel(solids, field, 2.0, true, depth + 0.3);
        }
        ui::push_pixel_text(
            solids,
            &format!("{}_", dialog.text),
            edit.x + 4.0,
            edit.y + 4.0,
            scale,
            black,
            depth + 0.4,
        );
        let sports = (0..5u8).filter(|sport| team.listed & (1 << sport) != 0);
        for (row, sport) in sports.enumerate() {
            let row_rect = win95_team_row_rect(rect, row);
            let selected = team.selected == Some(sport);
            if selected {
                push_ui_rect(solids, row_rect, [0.0, 0.0, 0.5, 1.0], depth + 0.35);
            }
            ui::push_pixel_text(
                solids,
                SPORTS[usize::from(sport)],
                row_rect.x + 4.0,
                row_rect.y + 2.0,
                scale,
                if selected {
                    [1.0, 1.0, 1.0, 1.0]
                } else {
                    black
                },
                depth + 0.4,
            );
        }
        push_dialog_button(
            solids,
            win95_team_done_rect(rect),
            "Done",
            false,
            depth + 0.5,
        );
    }

    pub(super) fn push_sign_dialog(&self, window_size: (u32, u32), solids: &mut Vec<UiSolid>) {
        let Some(dialog) = &self.sign_dialog else {
            return;
        };
        if let Some(team) = dialog.team {
            self.push_win95_team_dialog(dialog, team, window_size, solids);
            return;
        }
        let rect = sign_dialog_rect(window_size);
        let field = sign_dialog_field_rect(rect);
        let win95 = self.engine_fidelity.uses_win95();
        let ok = sign_dialog_ok_rect(rect, win95);
        let cancel = sign_dialog_cancel_rect(rect, win95);
        let depth = ui::UI_DEPTH + 250.0;
        let scale = 3.0;

        push_ui_rect(solids, rect, [0.66, 0.66, 0.66, 1.0], depth);
        push_ui_bevel(solids, rect, 3.0, false, depth + 0.1);
        let title = if dialog.building_name {
            "Name"
        } else if win95 {
            "Enter Sign Text"
        } else {
            "Sign"
        };
        ui::push_pixel_text(
            solids,
            title,
            rect.x + (rect.w - ui::pixel_text_width(title, scale)) * 0.5,
            rect.y + 12.0,
            scale,
            [0.0, 0.0, 0.0, 1.0],
            depth + 0.2,
        );

        push_ui_rect(solids, field, [0.88, 0.88, 0.88, 1.0], depth + 0.2);
        push_ui_bevel(solids, field, 2.0, true, depth + 0.3);
        let is_mac = self.engine_fidelity == crate::engine_fidelity::EngineFidelity::Mac68k;
        let text = if dialog.select_all || is_mac {
            dialog.text.clone()
        } else {
            format!("{}_", dialog.text)
        };
        if dialog.select_all {
            push_ui_rect(
                solids,
                FloatRect {
                    x: field.x + 8.0,
                    y: field.y + 8.0,
                    w: ui::pixel_text_width(&text, scale),
                    h: 8.0 * scale,
                },
                [0.0, 0.0, 0.0, 1.0],
                depth + 0.35,
            );
        }
        let draw_text = if self.engine_fidelity == crate::engine_fidelity::EngineFidelity::Mac68k {
            ui::push_pixel_text_preserving_case
        } else {
            ui::push_pixel_text
        };
        draw_text(
            solids,
            &text,
            field.x + 8.0,
            field.y + 8.0,
            scale,
            if dialog.select_all {
                [1.0, 1.0, 1.0, 1.0]
            } else {
                [0.0, 0.0, 0.0, 1.0]
            },
            depth + 0.4,
        );
        if is_mac && !dialog.select_all {
            let prefix: String = dialog.text.chars().take(dialog.caret).collect();
            push_ui_rect(
                solids,
                FloatRect {
                    x: field.x + 8.0 + ui::pixel_text_width(&prefix, scale),
                    y: field.y + 8.0,
                    w: 1.0,
                    h: 8.0 * scale,
                },
                [0.0, 0.0, 0.0, 1.0],
                depth + 0.45,
            );
        }

        push_dialog_button(solids, ok, "OK", false, depth + 0.5);
        push_dialog_button(solids, cancel, "Cancel", false, depth + 0.5);
        if win95 {
            push_dialog_button(
                solids,
                sign_dialog_delete_rect(rect),
                "Delete",
                false,
                depth + 0.5,
            );
        }
    }

    pub(super) fn push_military_base_dialog(
        &self,
        window_size: (u32, u32),
        solids: &mut Vec<UiSolid>,
    ) {
        let Some(dialog) = &self.military_base_dialog else {
            return;
        };
        let rect = military_base_dialog_rect(window_size);
        let accept = military_base_accept_rect(rect);
        let decline = military_base_decline_rect(rect);
        let depth = ui::UI_DEPTH + 260.0;
        let scale = 3.0;
        let title = "Military Base";
        let body = "The military wants a base in your city.";

        push_ui_rect(solids, rect, [0.66, 0.66, 0.66, 1.0], depth);
        push_ui_bevel(solids, rect, 3.0, false, depth + 0.1);
        ui::push_pixel_text(
            solids,
            title,
            rect.x + (rect.w - ui::pixel_text_width(title, scale)) * 0.5,
            rect.y + 16.0,
            scale,
            [0.0, 0.0, 0.0, 1.0],
            depth + 0.2,
        );
        ui::push_pixel_text(
            solids,
            body,
            rect.x + (rect.w - ui::pixel_text_width(body, 2.0)) * 0.5,
            rect.y + 56.0,
            2.0,
            [0.0, 0.0, 0.0, 1.0],
            depth + 0.2,
        );
        push_dialog_button(
            solids,
            accept,
            "Accept",
            dialog.pressed == Some(MilitaryBaseDialogAction::Accept),
            depth + 0.5,
        );
        push_dialog_button(
            solids,
            decline,
            "Decline",
            dialog.pressed == Some(MilitaryBaseDialogAction::Decline),
            depth + 0.5,
        );
    }

    pub(super) fn push_power_plant_dialog(
        &self,
        renderer: &Renderer<'_>,
        window_size: (u32, u32),
        images: &mut Vec<UiImage>,
        solids: &mut Vec<UiSolid>,
    ) {
        let Some(dialog) = self.power_plant_dialog else {
            return;
        };
        let mac_slots = self.mac_power_plant_slots();
        let mac_cards = mac_slots.as_ref().map(Vec::len);
        let dialog_rect = power_plant_dialog_rect(window_size, mac_cards);
        let layout_scale = power_plant_dialog_scale(dialog_rect, mac_cards);
        let text_scale = POWER_PLANT_UI_SCALE * layout_scale;
        let depth = ui::UI_DEPTH + 300.0;
        push_ui_rect(solids, dialog_rect, [0.62, 0.62, 0.62, 1.0], depth);
        push_ui_bevel(solids, dialog_rect, 3.0, false, depth + 0.1);

        let title = "Select Power Plant";
        // Mac `0x84c` centers the title at baseline 15.
        let title_x = if mac_cards.is_some() {
            (dialog_rect.w - ui::pixel_text_width(title, text_scale)) * 0.5
        } else {
            10.0 * layout_scale
        };
        ui::push_pixel_text(
            solids,
            title,
            dialog_rect.x + title_x,
            dialog_rect.y + if mac_cards.is_some() { 18.0 } else { 10.0 } * layout_scale,
            text_scale,
            [0.0, 0.0, 0.0, 1.0],
            depth + 0.4,
        );
        let cancel_rect = power_plant_cancel_rect(dialog_rect, mac_cards);
        push_dialog_button(solids, cancel_rect, "Cancel", false, depth + 0.2);

        for (index, choice) in power_plant_slot_choices(mac_slots.as_deref()) {
            let card = power_plant_card_rect(dialog_rect, index, mac_cards);
            let info = power_plant_info_rect(dialog_rect, index, mac_cards);
            push_dialog_button(solids, info, "INFO", false, depth + 0.2);
            let enabled = self.chooser_tool_enabled(choice.tool);
            let pressed = enabled && dialog.pressed_tool == Some(choice.tool);
            push_ui_rect(
                solids,
                card,
                if !enabled {
                    [0.56, 0.56, 0.56, 1.0]
                } else if pressed {
                    [0.44, 0.44, 0.44, 1.0]
                } else {
                    [0.64, 0.64, 0.64, 1.0]
                },
                depth + 0.1,
            );
            push_ui_bevel(solids, card, 3.0, pressed, depth + 0.2);

            if let Some(sprite_id) = building_sprite_id(choice.building)
                && let Some(atlas) = renderer.atlas_for_sprite(sprite_id)
                && let (resolved_atlas, resolved_id) =
                    renderer.resolve_sprite_frame(atlas, sprite_id, self.animation_frame())
                && let Some([src_x, src_y, src_w, src_h]) =
                    renderer.sprite_frame_rect(resolved_atlas, resolved_id)
            {
                let scale = ((card.w - 28.0 * layout_scale) / src_w as f32)
                    .min((card.h - 62.0 * layout_scale) / src_h as f32)
                    .min(1.25 * layout_scale);
                let w = src_w as f32 * scale;
                let h = src_h as f32 * scale;
                images.push(UiImage {
                    atlas: resolved_atlas,
                    src_x,
                    src_y,
                    src_w,
                    src_h,
                    x: card.x + (card.w - w) * 0.5,
                    y: card.y + 8.0 * layout_scale,
                    w,
                    h,
                    depth: depth + 1.0 + index as f32 * 0.01,
                    tint: if enabled {
                        [1.0, 1.0, 1.0, 1.0]
                    } else {
                        [0.55, 0.55, 0.55, 1.0]
                    },
                });
            }

            let mw = format!("{} Mw", choice.megawatts);
            let cost = format!("${}", format_number(choice.cost));
            let text_color = if enabled {
                [0.0, 0.0, 0.0, 1.0]
            } else {
                [0.24, 0.24, 0.24, 1.0]
            };
            ui::push_pixel_text(
                solids,
                &mw,
                card.x + 22.0 * layout_scale,
                card.y + card.h - 40.0 * layout_scale,
                text_scale,
                text_color,
                depth + 0.4,
            );
            ui::push_pixel_text(
                solids,
                &cost,
                card.x + card.w - ui::pixel_text_width(&cost, text_scale) - 18.0 * layout_scale,
                card.y + card.h - 40.0 * layout_scale,
                text_scale,
                text_color,
                depth + 0.4,
            );
            ui::push_pixel_text(
                solids,
                choice.label,
                card.x + (card.w - ui::pixel_text_width(choice.label, text_scale)) * 0.5,
                card.y + card.h - 18.0 * layout_scale,
                text_scale,
                text_color,
                depth + 0.4,
            );
        }

        if let Some(tool) = dialog.info_tool
            && let Some(choice) = power_plant_choice_for_tool(tool)
        {
            let info_rect = power_plant_info_panel_rect(dialog_rect, mac_cards);
            push_ui_rect(solids, info_rect, [0.70, 0.70, 0.70, 1.0], depth + 30.0);
            push_ui_bevel(solids, info_rect, 4.0, false, depth + 30.1);
            let mut y = info_rect.y + 24.0 * layout_scale;
            for line in wrap_dialog_text(choice.info, 58) {
                ui::push_pixel_text(
                    solids,
                    &line,
                    info_rect.x + 16.0 * layout_scale,
                    y,
                    text_scale,
                    [0.0, 0.0, 0.0, 1.0],
                    depth + 30.3,
                );
                y += 18.0 * layout_scale;
            }
        }
    }

    pub(super) fn push_arcology_dialog(
        &self,
        renderer: &Renderer<'_>,
        window_size: (u32, u32),
        images: &mut Vec<UiImage>,
        solids: &mut Vec<UiSolid>,
    ) {
        let Some(dialog) = self.arcology_dialog else {
            return;
        };
        let mac_cards = self.mac_arcology_cards();
        let dialog_rect = arcology_dialog_rect(window_size, mac_cards);
        let layout_scale = arcology_dialog_scale(dialog_rect, mac_cards);
        let text_scale = ARCOLOGY_UI_SCALE * layout_scale;
        let depth = ui::UI_DEPTH + 300.0;
        push_ui_rect(solids, dialog_rect, [0.62, 0.62, 0.62, 1.0], depth);
        push_ui_bevel(solids, dialog_rect, 3.0, false, depth + 0.1);

        // Mac `0xdec` draws STRS 0 `0x3544` at (10, 15) only when more than
        // one card is shown.
        let title_origin = match mac_cards {
            Some(cards) if cards > 1 => Some((20.0, 18.0)),
            Some(_) => None,
            None => Some((10.0, 391.0)),
        };
        if let Some((title_x, title_y)) = title_origin {
            ui::push_pixel_text(
                solids,
                "Select Arcology",
                dialog_rect.x + title_x * layout_scale,
                dialog_rect.y + title_y * layout_scale,
                text_scale,
                [0.0, 0.0, 0.0, 1.0],
                depth + 0.4,
            );
        }
        push_dialog_button(
            solids,
            arcology_cancel_rect(dialog_rect, mac_cards),
            "Cancel",
            false,
            depth + 0.2,
        );

        let shown = mac_cards.unwrap_or(ARCOLOGY_CHOICES.len());
        for (index, choice) in ARCOLOGY_CHOICES.iter().enumerate().take(shown) {
            let card = arcology_card_rect(dialog_rect, index, mac_cards);
            push_dialog_button(
                solids,
                arcology_info_rect(dialog_rect, index, mac_cards),
                "INFO",
                false,
                depth + 0.2,
            );
            let enabled = self.chooser_tool_enabled(choice.tool);
            let pressed = enabled && dialog.pressed_tool == Some(choice.tool);
            push_ui_rect(
                solids,
                card,
                if !enabled {
                    [0.56, 0.56, 0.56, 1.0]
                } else if pressed {
                    [0.44, 0.44, 0.44, 1.0]
                } else {
                    [0.64, 0.64, 0.64, 1.0]
                },
                depth + 0.1,
            );
            push_ui_bevel(solids, card, 3.0 * layout_scale, pressed, depth + 0.2);

            if let Some(sprite_id) = building_sprite_id(choice.building)
                && let Some(atlas) = renderer.atlas_for_sprite(sprite_id)
                && let (resolved_atlas, resolved_id) =
                    renderer.resolve_sprite_frame(atlas, sprite_id, self.animation_frame())
                && let Some([src_x, src_y, src_w, src_h]) =
                    renderer.sprite_frame_rect(resolved_atlas, resolved_id)
            {
                let scale = ((card.w - 24.0 * layout_scale) / src_w as f32)
                    .min((card.h - 100.0 * layout_scale) / src_h as f32)
                    .min(1.25 * layout_scale);
                let w = src_w as f32 * scale;
                let h = src_h as f32 * scale;
                images.push(UiImage {
                    atlas: resolved_atlas,
                    src_x,
                    src_y,
                    src_w,
                    src_h,
                    x: card.x + (card.w - w) * 0.5,
                    y: card.y + 8.0 * layout_scale,
                    w,
                    h,
                    depth: depth + 1.0 + index as f32 * 0.01,
                    tint: if enabled {
                        [1.0, 1.0, 1.0, 1.0]
                    } else {
                        [0.55, 0.55, 0.55, 1.0]
                    },
                });
            }

            let capacity = format!("{} people", format_number(choice.capacity));
            let cost = format!("${}", format_number(choice.cost));
            let text_color = if enabled {
                [0.0, 0.0, 0.0, 1.0]
            } else {
                [0.24, 0.24, 0.24, 1.0]
            };
            ui::push_pixel_text(
                solids,
                &capacity,
                card.x + (card.w - ui::pixel_text_width(&capacity, text_scale)) * 0.5,
                card.y + card.h - 72.0 * layout_scale,
                text_scale,
                text_color,
                depth + 0.4,
            );
            ui::push_pixel_text(
                solids,
                &cost,
                card.x + (card.w - ui::pixel_text_width(&cost, text_scale)) * 0.5,
                card.y + card.h - 46.0 * layout_scale,
                text_scale,
                text_color,
                depth + 0.4,
            );
            ui::push_pixel_text(
                solids,
                choice.label,
                card.x + (card.w - ui::pixel_text_width(choice.label, text_scale)) * 0.5,
                card.y + card.h - 17.0 * layout_scale,
                text_scale,
                text_color,
                depth + 0.4,
            );
        }

        if let Some(tool) = dialog.info_tool
            && let Some(choice) = arcology_choice_for_tool(tool)
        {
            let info_rect = arcology_info_panel_rect(dialog_rect, mac_cards);
            push_ui_rect(solids, info_rect, [0.70, 0.70, 0.70, 1.0], depth + 30.0);
            push_ui_bevel(solids, info_rect, 4.0, false, depth + 30.1);
            let mut y = info_rect.y + 22.0 * layout_scale;
            for line in wrap_dialog_text(choice.info, 52) {
                ui::push_pixel_text(
                    solids,
                    &line,
                    info_rect.x + 18.0 * layout_scale,
                    y,
                    text_scale,
                    [0.0, 0.0, 0.0, 1.0],
                    depth + 30.3,
                );
                y += 18.0 * layout_scale;
            }
        }
    }
}
