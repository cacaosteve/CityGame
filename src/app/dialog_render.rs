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

    /// Mac: CODE 2 `0xf10` YesNoDialog with template `ffffb9ba`. Win95: the
    /// `AfxMessageBox(0xf0, MB_YESNO)` box captioned with the app name.
    pub(super) fn push_military_base_dialog(
        &self,
        window_size: (u32, u32),
        solids: &mut Vec<UiSolid>,
    ) {
        if self.military_base_dialog.is_none() {
            return;
        }
        let fidelity = self.engine_fidelity;
        let rect = military_base_dialog_rect(window_size, fidelity);
        let depth = ui::UI_DEPTH + 260.0;
        if !fidelity.uses_win95() {
            self.push_mac_yes_no_dialog(rect, solids, depth, &mac_military_offer_lines());
            return;
        }
        let ((w, _), lines) = win95_military_offer_layout();
        let u = rect.w / w;
        let black = [0.0, 0.0, 0.0, 1.0];
        push_ui_rect(solids, rect, [0.75, 0.75, 0.75, 1.0], depth);
        push_ui_bevel(solids, rect, 3.0 * u, false, depth + 0.1);
        let caption = FloatRect {
            h: 18.0 * u,
            ..rect
        };
        push_ui_rect(solids, caption, [0.0, 0.0, 0.5, 1.0], depth + 0.2);
        ui::push_pixel_text_preserving_case(
            solids,
            "SimCity 2000",
            rect.x + 4.0 * u,
            rect.y + 4.0 * u,
            1.75 * u,
            [1.0, 1.0, 1.0, 1.0],
            depth + 0.3,
        );
        for (index, line) in lines.iter().enumerate() {
            ui::push_pixel_text_preserving_case(
                solids,
                line,
                rect.x + 12.0 * u,
                rect.y + (18.0 + 12.0 + 16.0 * index as f32 + 4.0) * u,
                1.75 * u,
                black,
                depth + 0.3,
            );
        }
        for (yes, label) in [(true, "Yes"), (false, "No")] {
            push_win95_bridge_button(
                solids,
                military_base_button_rect(rect, fidelity, yes),
                label,
                u,
                depth + 0.3,
            );
        }
    }

    /// Mac pickers draw the `SPRT` 130 sprite `500 + building` (`[d40e]`,
    /// `[d432]`); otherwise, or without a Mac pack, the `1000 + building` one.
    fn picker_sprite_frame(
        &self,
        renderer: &Renderer<'_>,
        building: u8,
        mac: bool,
    ) -> Option<(usize, [u32; 4])> {
        let mac_id = (mac && building != 0).then_some(500 + u32::from(building));
        mac_id
            .into_iter()
            .chain(building_sprite_id(building))
            .find_map(|sprite_id| {
                let atlas = renderer.atlas_for_sprite(sprite_id)?;
                let (resolved_atlas, resolved_id) =
                    renderer.resolve_sprite_frame(atlas, sprite_id, self.animation_frame());
                Some((
                    resolved_atlas,
                    renderer.sprite_frame_rect(resolved_atlas, resolved_id)?,
                ))
            })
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
        let slots = self.power_plant_picker_slots();
        let cards = self.power_plant_picker_cards();
        let dialog_rect = power_plant_dialog_rect(window_size, cards);
        let layout_scale = power_plant_dialog_scale(dialog_rect, cards);
        let text_scale = POWER_PLANT_UI_SCALE * layout_scale;
        let depth = ui::UI_DEPTH + 300.0;
        push_ui_rect(solids, dialog_rect, [0.62, 0.62, 0.62, 1.0], depth);
        push_ui_bevel(solids, dialog_rect, 3.0, false, depth + 0.1);

        let title = "Select Power Plant";
        // Mac `0x84c` centers the title at baseline 15.
        let title_x = if cards.mac {
            (dialog_rect.w - ui::pixel_text_width(title, text_scale)) * 0.5
        } else {
            10.0 * layout_scale
        };
        ui::push_pixel_text(
            solids,
            title,
            dialog_rect.x + title_x,
            dialog_rect.y + if cards.mac { 18.0 } else { 10.0 } * layout_scale,
            text_scale,
            [0.0, 0.0, 0.0, 1.0],
            depth + 0.4,
        );
        let cancel_rect = power_plant_cancel_rect(dialog_rect, cards);
        push_dialog_button(solids, cancel_rect, "Cancel", false, depth + 0.2);

        for (index, choice) in power_plant_slot_choices(&slots) {
            let card = power_plant_card_rect(dialog_rect, index, cards);
            let info = power_plant_info_rect(dialog_rect, index, cards);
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

            if let Some((resolved_atlas, [src_x, src_y, src_w, src_h])) =
                self.picker_sprite_frame(renderer, choice.building, cards.mac)
            {
                let (x, y, w, h) = if cards.mac {
                    // `0x84c` draws sprite `[d40e]` at (60 - w/2, 28 - h/2)
                    // in a 112x77 GWorld copied onto the card.
                    mac_picker_sprite_rect(
                        card,
                        layout_scale * MAC_PICKER_PX,
                        (60.0, 28.0),
                        (src_w, src_h),
                    )
                } else {
                    let scale = ((card.w - 28.0 * layout_scale) / src_w as f32)
                        .min((card.h - 62.0 * layout_scale) / src_h as f32)
                        .min(1.25 * layout_scale);
                    let w = src_w as f32 * scale;
                    let h = src_h as f32 * scale;
                    (
                        card.x + (card.w - w) * 0.5,
                        card.y + 8.0 * layout_scale,
                        w,
                        h,
                    )
                };
                images.push(UiImage {
                    atlas: resolved_atlas,
                    src_x,
                    src_y,
                    src_w,
                    src_h,
                    x,
                    y,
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
            if cards.mac {
                // `0x84c`: MW centred 24 left of the card centre and cost 24
                // right, both on baseline bottom-14; the name on bottom-4.
                let u = layout_scale * MAC_PICKER_PX;
                for (text, dx, rise) in [
                    (mw.as_str(), -24.0, 14.0),
                    (cost.as_str(), 24.0, 14.0),
                    (choice.label, 0.0, 4.0),
                ] {
                    push_mac_picker_card_text(
                        solids,
                        self.mac_picker_font.as_deref(),
                        card,
                        u,
                        text_scale,
                        text,
                        dx,
                        rise,
                        text_color,
                        depth,
                    );
                }
            } else {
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
        }

        if let Some(tool) = dialog.info_tool
            && let Some(info) = self.picker_help.text(cards.mac, tool)
        {
            let info_rect = power_plant_info_panel_rect(dialog_rect, cards);
            push_ui_rect(solids, info_rect, [0.70, 0.70, 0.70, 1.0], depth + 30.0);
            push_ui_bevel(solids, info_rect, 4.0, false, depth + 30.1);
            let mut y = info_rect.y + 24.0 * layout_scale;
            for line in wrap_dialog_paragraphs(info, 58) {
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
        let cards = self.arcology_picker_cards();
        let dialog_rect = arcology_dialog_rect(window_size, cards);
        let layout_scale = arcology_dialog_scale(dialog_rect, cards);
        let text_scale = ARCOLOGY_UI_SCALE * layout_scale;
        let depth = ui::UI_DEPTH + 300.0;
        push_ui_rect(solids, dialog_rect, [0.62, 0.62, 0.62, 1.0], depth);
        push_ui_bevel(solids, dialog_rect, 3.0, false, depth + 0.1);

        // Mac `0xdec` draws STRS 0 `0x3544` at (10, 15) only when more than
        // one card is shown.
        let title_origin = match (cards.mac, cards.count) {
            (true, count) if count > 1 => Some((20.0, 18.0)),
            (true, _) => None,
            (false, _) => Some((10.0, 391.0)),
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
            arcology_cancel_rect(dialog_rect, cards),
            "Cancel",
            false,
            depth + 0.2,
        );

        for (index, choice) in ARCOLOGY_CHOICES.iter().enumerate().take(cards.count) {
            let card = arcology_card_rect(dialog_rect, index, cards);
            push_dialog_button(
                solids,
                arcology_info_rect(dialog_rect, index, cards),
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

            if let Some((resolved_atlas, [src_x, src_y, src_w, src_h])) =
                self.picker_sprite_frame(renderer, choice.building, cards.mac)
            {
                let (x, y, w, h) = if cards.mac {
                    // `0xdec` draws sprite `[d432]` at (50 - w/2, 62 - h/2)
                    // in a 92x155 GWorld copied onto the card.
                    mac_picker_sprite_rect(
                        card,
                        layout_scale * MAC_PICKER_PX,
                        (50.0, 62.0),
                        (src_w, src_h),
                    )
                } else {
                    let scale = ((card.w - 24.0 * layout_scale) / src_w as f32)
                        .min((card.h - 100.0 * layout_scale) / src_h as f32)
                        .min(1.25 * layout_scale);
                    let w = src_w as f32 * scale;
                    let h = src_h as f32 * scale;
                    (
                        card.x + (card.w - w) * 0.5,
                        card.y + 8.0 * layout_scale,
                        w,
                        h,
                    )
                };
                images.push(UiImage {
                    atlas: resolved_atlas,
                    src_x,
                    src_y,
                    src_w,
                    src_h,
                    x,
                    y,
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

            let capacity = if cards.mac {
                format!("pop - {}", format_number(choice.capacity))
            } else {
                format!("{} people", format_number(choice.capacity))
            };
            let cost = format!("${}", format_number(choice.cost));
            let text_color = if enabled {
                [0.0, 0.0, 0.0, 1.0]
            } else {
                [0.24, 0.24, 0.24, 1.0]
            };
            if cards.mac {
                // `0xdec`: name, cost and STRS 0 "pop - N" on baselines
                // bottom-24, bottom-14 and bottom-4, centred on the card.
                let u = layout_scale * MAC_PICKER_PX;
                for (text, rise) in [
                    (choice.label, 24.0),
                    (cost.as_str(), 14.0),
                    (capacity.as_str(), 4.0),
                ] {
                    push_mac_picker_card_text(
                        solids,
                        self.mac_picker_font.as_deref(),
                        card,
                        u,
                        text_scale,
                        text,
                        0.0,
                        rise,
                        text_color,
                        depth,
                    );
                }
                continue;
            }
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
            && let Some(info) = self.picker_help.text(cards.mac, tool)
        {
            let info_rect = arcology_info_panel_rect(dialog_rect, cards);
            push_ui_rect(solids, info_rect, [0.70, 0.70, 0.70, 1.0], depth + 30.0);
            push_ui_bevel(solids, info_rect, 4.0, false, depth + 30.1);
            let mut y = info_rect.y + 22.0 * layout_scale;
            for line in wrap_dialog_paragraphs(info, 52) {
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

impl ViewerState {
    /// Win95 DIALOG 153 `Select Bridge` (`0x4263c0` init, `0x426c80` paint).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn push_win95_bridge_dialog(
        &self,
        renderer: Option<&Renderer<'_>>,
        rect: FloatRect,
        solids: &mut Vec<UiSolid>,
        images: &mut Vec<UiImage>,
        depth: f32,
        span_count: usize,
        types: &[u8],
    ) {
        let count = types.len();
        let s = win95_bridge_dialog_scale(rect, count);
        let black = [0.0, 0.0, 0.0, 1.0];
        push_ui_rect(solids, rect, [0.75, 0.75, 0.75, 1.0], depth);
        push_ui_bevel(solids, rect, 3.0 * s, false, depth + 0.1);
        let caption = FloatRect {
            h: win95_bridge_info_panel_rect(rect, count).y - rect.y,
            ..rect
        };
        push_ui_rect(solids, caption, [0.0, 0.0, 0.5, 1.0], depth + 0.2);
        let title_scale = 2.0 * s;
        ui::push_pixel_text(
            solids,
            "Select Bridge",
            caption.x + 6.0 * s,
            caption.y + (caption.h - 5.0 * title_scale) * 0.5,
            title_scale,
            [1.0, 1.0, 1.0, 1.0],
            depth + 0.3,
        );
        push_win95_bridge_button(
            solids,
            win95_bridge_cancel_rect(rect, count),
            "Cancel",
            s,
            depth + 0.2,
        );
        for (slot, &bridge_type) in types.iter().enumerate() {
            let kind = usize::from(bridge_type).min(6);
            let group = win95_bridge_group_rect(rect, count, slot);
            push_ui_bevel(solids, group, 1.0 * s, true, depth + 0.2);
            if let Some(renderer) = renderer {
                // A 72 x 85 DU group is a 108 x 138 px bitmap rounded up to
                // 112 x 144; `0x4263c0` anchors at (bw/2 + 12, bh - 0x46).
                self.push_bridge_preview(
                    renderer,
                    |x, y| win95_bridge_group_point(rect, count, slot, (56.0 + 12.0 + x, 74.0 + y)),
                    s,
                    bridge_type,
                    images,
                    depth + 1.0,
                );
            }
            let cost = PE_BRIDGE_TYPE_COSTS[kind] as usize * span_count;
            let cost_at = win95_bridge_group_point(rect, count, slot, (8.0, 40.0));
            ui::push_pixel_text(
                solids,
                &format!("${}", format_number(cost as u32)),
                cost_at.x,
                cost_at.y,
                2.0 * s,
                black,
                depth + 2.0,
            );
            push_win95_bridge_button(
                solids,
                win95_bridge_info_rect(rect, count, slot),
                "Info",
                s,
                depth + 2.0,
            );
            push_win95_bridge_button(
                solids,
                win95_bridge_choose_rect(rect, count, slot),
                PE_BRIDGE_TYPE_NAMES[kind],
                s,
                depth + 2.0,
            );
        }

        if let Some(bridge_type) = self.bridge_info {
            let panel = win95_bridge_info_panel_rect(rect, count);
            push_ui_rect(solids, panel, [1.0, 1.0, 0.88, 1.0], depth + 30.0);
            push_ui_bevel(solids, panel, 2.0 * s, false, depth + 30.1);
            let name = PE_BRIDGE_TYPE_NAMES[usize::from(bridge_type).min(6)];
            let text_scale = 2.0 * s;
            let max_chars = ((panel.w - 24.0 * s) / (6.0 * text_scale)).max(1.0) as usize;
            let mut y = panel.y + 10.0 * s;
            let text = self
                .picker_help
                .bridge_text(false, bridge_type)
                .unwrap_or(name);
            for line in wrap_dialog_paragraphs(text, max_chars) {
                ui::push_pixel_text(
                    solids,
                    &line,
                    panel.x + 12.0 * s,
                    y,
                    text_scale,
                    black,
                    depth + 30.3,
                );
                y += 9.0 * text_scale;
            }
        }
    }

    /// Mac CODE 13 `0xae`: "Select " (one card) or a centred "Select Bridge"
    /// in Chicago 12 on baseline 20, then Geneva 9 cards. Each 100 x 115 cell
    /// is a `0x40a` frame with Info at the top, the span total through
    /// DrawDollars at (10, 35), the preview anchored at (centre + 12,
    /// bottom - 47) and the name button at the bottom; "None" is the default
    /// button at the top right.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn push_mac_bridge_dialog(
        &self,
        renderer: Option<&Renderer<'_>>,
        rect: FloatRect,
        solids: &mut Vec<UiSolid>,
        images: &mut Vec<UiImage>,
        depth: f32,
        span_count: usize,
        types: &[u8],
    ) {
        let count = types.len();
        let u = mac_bridge_unit(rect, count);
        let black = [0.0, 0.0, 0.0, 1.0];
        push_ui_rect(solids, rect, [0.80, 0.80, 0.80, 1.0], depth);
        push_ui_bevel(solids, rect, 2.0 * u, false, depth + 0.1);
        let title_scale = 1.5 * u;
        let (title, title_x) = if count == 1 {
            ("Select ", 10.0 * u)
        } else {
            let title = "Select Bridge";
            (
                title,
                (rect.w - ui::pixel_text_width(title, title_scale)) * 0.5,
            )
        };
        ui::push_pixel_text(
            solids,
            title,
            rect.x + title_x,
            rect.y + 20.0 * u - 5.0 * title_scale,
            title_scale,
            black,
            depth + 0.3,
        );
        push_mac_bridge_button(
            solids,
            mac_bridge_cancel_rect(rect, count),
            MAC_BRIDGE_CANCEL_LABEL,
            true,
            u,
            depth + 0.2,
        );
        for (slot, &bridge_type) in types.iter().enumerate() {
            let kind = usize::from(bridge_type).min(6);
            let cell = mac_bridge_cell_rect(rect, count, slot);
            // CODE 6 `0x2bc`: a raised frame with a sunken face inset 6 px.
            push_ui_bevel(solids, cell, 2.0 * u, false, depth + 0.2);
            let inset = 6.0 * u;
            push_ui_bevel(
                solids,
                FloatRect {
                    x: cell.x + inset,
                    y: cell.y + inset,
                    w: cell.w - 2.0 * inset,
                    h: cell.h - 2.0 * inset,
                },
                u,
                true,
                depth + 0.25,
            );
            if let Some(renderer) = renderer {
                self.push_bridge_preview(
                    renderer,
                    |x, y| mac_bridge_cell_point(rect, count, slot, (62.0 + x, 68.0 + y)),
                    u * 0.5,
                    bridge_type,
                    images,
                    depth + 1.0,
                );
            }
            let cost = PE_BRIDGE_TYPE_COSTS[kind] * span_count as u32;
            let cost_at = mac_bridge_cell_point(rect, count, slot, (10.0, 35.0));
            ui::push_pixel_text(
                solids,
                &format!(" ${}", format_number(cost)),
                cost_at.x,
                cost_at.y - 5.0 * u,
                u,
                black,
                depth + 2.0,
            );
            push_mac_bridge_button(
                solids,
                mac_bridge_info_rect(rect, count, slot),
                "Info",
                false,
                u,
                depth + 2.0,
            );
            push_mac_bridge_button(
                solids,
                mac_bridge_choose_rect(rect, count, slot, bridge_type),
                PE_BRIDGE_TYPE_NAMES[kind],
                false,
                u,
                depth + 2.0,
            );
        }

        if let Some(bridge_type) = self.bridge_info {
            push_ui_rect(solids, rect, [1.0, 1.0, 1.0, 1.0], depth + 30.0);
            push_ui_bevel(solids, rect, 2.0 * u, false, depth + 30.1);
            let name = PE_BRIDGE_TYPE_NAMES[usize::from(bridge_type).min(6)];
            let text = self
                .picker_help
                .bridge_text(true, bridge_type)
                .or_else(|| self.picker_help.bridge_text(false, bridge_type))
                .unwrap_or(name);
            let max_chars = ((rect.w - 20.0 * u) / (4.0 * u)).max(1.0) as usize;
            let mut y = rect.y + 8.0 * u;
            for line in wrap_dialog_paragraphs(text, max_chars) {
                ui::push_pixel_text(solids, &line, rect.x + 10.0 * u, y, u, black, depth + 30.3);
                y += 8.0 * u;
            }
        }
    }

    /// Mac CODE 2 `0x1412`: the `0x40a` frame, each line centred in Chicago
    /// 12, then the PICT. Without the PICT the native routine falls back to
    /// the CODE 2 `0x12fe` text box; CityGame keeps the frame and leaves the
    /// picture area empty.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn push_mac_picture_dialog(
        &self,
        renderer: Option<&Renderer<'_>>,
        rect: FloatRect,
        solids: &mut Vec<UiSolid>,
        images: &mut Vec<UiImage>,
        depth: f32,
        pict: u16,
        picture: (f32, f32),
        lines: &[&str],
    ) {
        let (w, _) = mac_picture_dialog_base_size(lines, picture);
        let u = rect.w / w;
        push_ui_rect(solids, rect, [0.80, 0.80, 0.80, 1.0], depth);
        push_ui_bevel(solids, rect, 2.0 * u, false, depth + 0.1);
        let scale = 1.75 * u;
        for index in 0..lines.len() {
            let origin = mac_picture_dialog_line_origin(rect, lines, picture, index);
            ui::push_pixel_text_preserving_case(
                solids,
                lines[index],
                origin.x,
                origin.y - 5.0 * scale,
                scale,
                [0.0, 0.0, 0.0, 1.0],
                depth + 0.3,
            );
        }
        let Some((atlas, [src_x, src_y, src_w, src_h])) = renderer.and_then(|renderer| {
            let atlas = renderer.mac_outcome_picture_atlas()?;
            Some((atlas, renderer.sprite_frame_rect(atlas, u32::from(pict))?))
        }) else {
            return;
        };
        let target = mac_picture_dialog_picture_rect(rect, lines, picture);
        images.push(UiImage {
            atlas,
            src_x,
            src_y,
            src_w,
            src_h,
            x: target.x,
            y: target.y,
            w: target.w,
            h: target.h,
            depth: depth + 0.4,
            tint: [1.0, 1.0, 1.0, 1.0],
        });
    }

    /// PE DIALOG 163: SS_BLACKFRAME controls 328 (picture) and 152 (text),
    /// the bitmap at native size from `0x40180c`, the text in the System font
    /// with `DT_CENTER | DT_WORDBREAK` from `0x429fb0`, and OK.
    pub(super) fn push_win95_game_over_dialog(
        &self,
        renderer: Option<&Renderer<'_>>,
        rect: FloatRect,
        solids: &mut Vec<UiSolid>,
        images: &mut Vec<UiImage>,
        depth: f32,
        picture_id: u16,
        layout: &Win95GameOverLayout,
    ) {
        let u = rect.w / layout.client.0 as f32;
        let black = [0.0, 0.0, 0.0, 1.0];
        push_ui_rect(solids, rect, [0.75, 0.75, 0.75, 1.0], depth);
        push_ui_bevel(solids, rect, 3.0 * u, false, depth + 0.1);
        for frame in [layout.picture, layout.text_frame] {
            let r = win95_game_over_rect(rect, layout.client, frame);
            for edge in [
                FloatRect { h: u, ..r },
                FloatRect {
                    y: r.y + r.h - u,
                    h: u,
                    ..r
                },
                FloatRect { w: u, ..r },
                FloatRect {
                    x: r.x + r.w - u,
                    w: u,
                    ..r
                },
            ] {
                push_ui_rect(solids, edge, black, depth + 0.2);
            }
        }
        let text = win95_game_over_rect(rect, layout.client, layout.text);
        let scale = 1.75 * u;
        for (index, line) in layout.lines.iter().enumerate() {
            let width = ui::pixel_text_width(line, scale);
            ui::push_pixel_text_preserving_case(
                solids,
                line,
                text.x + (text.w - width) * 0.5,
                text.y + (index as f32 * 16.0 + 4.0) * u,
                scale,
                black,
                depth + 0.3,
            );
        }
        push_win95_bridge_button(
            solids,
            win95_game_over_rect(rect, layout.client, layout.ok),
            "OK",
            u,
            depth + 0.3,
        );
        let Some((atlas, [src_x, src_y, src_w, src_h])) = renderer.and_then(|renderer| {
            let atlas = renderer.win95_outcome_picture_atlas()?;
            Some((
                atlas,
                renderer.sprite_frame_rect(atlas, u32::from(picture_id))?,
            ))
        }) else {
            return;
        };
        let target = win95_game_over_rect(rect, layout.client, layout.picture);
        images.push(UiImage {
            atlas,
            src_x,
            src_y,
            src_w,
            src_h,
            x: target.x,
            y: target.y,
            w: target.w,
            h: target.h,
            depth: depth + 0.4,
            tint: [1.0, 1.0, 1.0, 1.0],
        });
    }

    /// Mac CODE 2 `0xf10`: the `0x40a` frame, Yes (default, `0x422` flag
    /// `0xff`) and No buttons, then each line centred in Chicago 12.
    pub(super) fn push_mac_yes_no_dialog(
        &self,
        rect: FloatRect,
        solids: &mut Vec<UiSolid>,
        depth: f32,
        lines: &[String],
    ) {
        let u = mac_yes_no_unit(rect, lines);
        let black = [0.0, 0.0, 0.0, 1.0];
        push_ui_rect(solids, rect, [0.80, 0.80, 0.80, 1.0], depth);
        push_ui_bevel(solids, rect, 2.0 * u, false, depth + 0.1);
        for (yes, label) in [(true, "Yes"), (false, "No")] {
            push_mac_bridge_button(
                solids,
                mac_yes_no_button_rect(rect, lines, yes),
                label,
                yes,
                u,
                depth + 0.2,
            );
        }
        let scale = 1.75 * u;
        for (index, line) in lines.iter().enumerate() {
            let origin = mac_yes_no_line_origin(rect, lines, index);
            ui::push_pixel_text_preserving_case(
                solids,
                line,
                origin.x,
                origin.y - 5.0 * scale,
                scale,
                black,
                depth + 0.3,
            );
        }
    }

    /// Win95 `0x426f00(x, y, sprite)` and Mac CODE 13 `0x8b2` draw water
    /// sprite `0x302` and then `sprite`, both bottom-aligned on `y`; native
    /// sprite `n` is atlas id `n + 500`. The previews use the half-size
    /// tiles, so pieces step by (8, 4) px. `point` maps a native-pixel offset
    /// from the anchor to the screen; `sprite_scale` is half a native pixel.
    fn push_bridge_preview(
        &self,
        renderer: &Renderer<'_>,
        point: impl Fn(f32, f32) -> Vec2,
        sprite_scale: f32,
        bridge_type: u8,
        images: &mut Vec<UiImage>,
        depth: f32,
    ) {
        const WATER_SPRITE: u32 = 0x302 + 500;
        let s = sprite_scale;
        let (pieces, over_water) = win95_bridge_preview_pieces(bridge_type);
        let mut order = 0.0;
        for &(dx, dy, building) in pieces {
            let sprites = over_water
                .then_some(WATER_SPRITE)
                .into_iter()
                .chain(building_sprite_id(building));
            for sprite_id in sprites {
                let Some(atlas) = renderer.atlas_for_sprite(sprite_id) else {
                    continue;
                };
                let (atlas, id) =
                    renderer.resolve_sprite_frame(atlas, sprite_id, self.animation_frame());
                let Some([src_x, src_y, src_w, src_h]) = renderer.sprite_frame_rect(atlas, id)
                else {
                    continue;
                };
                let origin = point(f32::from(dx), f32::from(dy));
                let (w, h) = (src_w as f32 * s, src_h as f32 * s);
                images.push(UiImage {
                    atlas,
                    src_x,
                    src_y,
                    src_w,
                    src_h,
                    x: origin.x,
                    y: origin.y - h,
                    w,
                    h,
                    depth: depth + order,
                    tint: [1.0, 1.0, 1.0, 1.0],
                });
                order += 0.001;
            }
        }
    }
}

/// `0x4263c0` per-type compositions as `(dx, dy, building)` tile origins from
/// the preview anchor; all but the Reinforced girders sit on water.
pub(super) fn win95_bridge_preview_pieces(bridge_type: u8) -> (&'static [(i8, i8, u8)], bool) {
    const fn diagonal(buildings: [u8; 5]) -> [(i8, i8, u8); 5] {
        [
            (0, 0, buildings[0]),
            (-8, 4, buildings[1]),
            (-16, 8, buildings[2]),
            (-24, 12, buildings[3]),
            (-32, 16, buildings[4]),
        ]
    }
    const WIRES: [(i8, i8, u8); 5] = diagonal([20, 92, 92, 92, 17]);
    const RAIL: [(i8, i8, u8); 5] = diagonal([91, 90, 91, 90, 91]);
    const CAUSEWAY: [(i8, i8, u8); 5] = diagonal([88, 87, 88, 87, 88]);
    const RAISING: [(i8, i8, u8); 5] = diagonal([88, 86, 89, 86, 88]);
    const SUSPENSION: [(i8, i8, u8); 5] = diagonal([85, 84, 83, 82, 81]);
    const HIWAY: [(i8, i8, u8); 8] = [
        (0, 0, 73),
        (8, 4, 73),
        (-8, 4, 73),
        (0, 8, 73),
        (-16, 8, 73),
        (-8, 12, 73),
        (-24, 12, 73),
        (-16, 16, 73),
    ];
    const GIRDERS: [(i8, i8, u8); 3] = [(-8, 0, 106), (-24, 8, 107), (-40, 16, 106)];
    match bridge_type {
        0 => (&WIRES, true),
        1 => (&RAIL, true),
        2 => (&CAUSEWAY, true),
        3 => (&RAISING, true),
        4 => (&SUSPENSION, true),
        5 => (&HIWAY, true),
        _ => (&GIRDERS, false),
    }
}

fn push_win95_bridge_button(
    solids: &mut Vec<UiSolid>,
    rect: FloatRect,
    label: &str,
    s: f32,
    depth: f32,
) {
    push_ui_rect(solids, rect, [0.75, 0.75, 0.75, 1.0], depth);
    push_ui_bevel(solids, rect, 1.5 * s, false, depth + 0.1);
    let scale = (2.0 * s).min((rect.w - 4.0 * s) / (ui::pixel_text_width(label, 1.0)).max(1.0));
    ui::push_pixel_text(
        solids,
        label,
        rect.x + (rect.w - ui::pixel_text_width(label, scale)) * 0.5,
        rect.y + (rect.h - 5.0 * scale) * 0.5,
        scale,
        [0.0, 0.0, 0.0, 1.0],
        depth + 0.2,
    );
}

/// Mac CODE 6 `0x30a`: a raised button with its label centred on baseline
/// `top + 2 + (h - 4) * 5 / 6`; the default button gets a 1 px outline.
fn push_mac_bridge_button(
    solids: &mut Vec<UiSolid>,
    rect: FloatRect,
    label: &str,
    default: bool,
    u: f32,
    depth: f32,
) {
    push_ui_rect(solids, rect, [0.86, 0.86, 0.86, 1.0], depth);
    push_ui_bevel(solids, rect, u, false, depth + 0.1);
    if default {
        let (x, y, w, h) = (rect.x - u, rect.y - u, rect.w + 2.0 * u, rect.h + 2.0 * u);
        for edge in [
            FloatRect { x, y, w, h: u },
            FloatRect {
                x,
                y: y + h - u,
                w,
                h: u,
            },
            FloatRect { x, y, w: u, h },
            FloatRect {
                x: x + w - u,
                y,
                w: u,
                h,
            },
        ] {
            push_ui_rect(solids, edge, [0.0, 0.0, 0.0, 1.0], depth + 0.15);
        }
    }
    let h = rect.h / u;
    let baseline = (2.0 + ((h - 4.0) * 5.0 / 6.0).trunc()) * u;
    ui::push_pixel_text(
        solids,
        label,
        rect.x + (rect.w - ui::pixel_text_width(label, u)) * 0.5,
        rect.y + baseline - 5.0 * u,
        u,
        [0.0, 0.0, 0.0, 1.0],
        depth + 0.2,
    );
}

/// Centres `text` at `dx` Mac pixels from the card centre with its baseline
/// `rise` Mac pixels above the card bottom; capitals fill five glyph rows.
#[allow(clippy::too_many_arguments)]
pub(super) fn push_mac_picker_card_text(
    solids: &mut Vec<UiSolid>,
    font: Option<&crate::mac_font_metrics::MacBitmapFontMetrics>,
    card: FloatRect,
    u: f32,
    text_scale: f32,
    text: &str,
    dx: f32,
    rise: f32,
    color: [f32; 4],
    depth: f32,
) {
    if let Some(font) = font {
        let glyphs = text
            .bytes()
            .map(|byte| font.glyph(byte))
            .collect::<Result<Vec<_>, _>>();
        if let (Ok(glyphs), Some(width)) = (glyphs, font.width(text.as_bytes())) {
            let mut x = card.x + card.w * 0.5 + dx * u - width as f32 * u * 0.5;
            let baseline = card.y + card.h - rise * u;
            for glyph in glyphs {
                let top = baseline - f32::from(font.ascent()) * u;
                for row in 0..glyph.height {
                    for col in 0..glyph.width {
                        if glyph.pixels[row * glyph.width + col] != 0 {
                            push_ui_rect(
                                solids,
                                FloatRect {
                                    x: x + f32::from(glyph.left_bearing) * u + col as f32 * u,
                                    y: top + row as f32 * u,
                                    w: u,
                                    h: u,
                                },
                                color,
                                depth + 0.4,
                            );
                        }
                    }
                }
                x += f32::from(glyph.advance) * u;
            }
            return;
        }
    }
    ui::push_pixel_text(
        solids,
        text,
        card.x + card.w * 0.5 + dx * u - ui::pixel_text_width(text, text_scale) * 0.5,
        card.y + card.h - rise * u - 5.0 * text_scale,
        text_scale,
        color,
        depth + 0.4,
    );
}

/// Native-size sprite centred on `center` (Mac pixels from the card origin).
pub(super) fn mac_picker_sprite_rect(
    card: FloatRect,
    u: f32,
    center: (f32, f32),
    (w, h): (u32, u32),
) -> (f32, f32, f32, f32) {
    let (w, h) = (w as f32, h as f32);
    (
        card.x + (center.0 - (w / 2.0).floor()) * u,
        card.y + (center.1 - (h / 2.0).floor()) * u,
        w * u,
        h * u,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_picker_cards_place_sprites_and_text_like_84c_and_dec() {
        let card = FloatRect {
            x: 8.0,
            y: 78.0,
            w: 224.0,
            h: 154.0,
        };
        // Coal sprite 707 is 64x55: (60 - 32, 28 - 27) in Mac pixels.
        assert_eq!(
            mac_picker_sprite_rect(card, 2.0, (60.0, 28.0), (64, 55)),
            (8.0 + 56.0, 78.0 + 2.0, 128.0, 110.0)
        );
        // Darco sprite 753 is 64x106: (50 - 32, 62 - 53).
        assert_eq!(
            mac_picker_sprite_rect(card, 2.0, (50.0, 62.0), (64, 106)),
            (8.0 + 36.0, 78.0 + 18.0, 128.0, 212.0)
        );

        let mut solids = Vec::new();
        push_mac_picker_card_text(
            &mut solids,
            None,
            card,
            2.0,
            3.0,
            "I",
            -24.0,
            14.0,
            [0.0; 4],
            0.0,
        );
        let top = solids.iter().map(|solid| solid.y).fold(f32::MAX, f32::min);
        let bottom = solids
            .iter()
            .map(|solid| solid.y + solid.h)
            .fold(f32::MIN, f32::max);
        let left = solids.iter().map(|solid| solid.x).fold(f32::MAX, f32::min);
        assert_eq!(bottom, card.y + card.h - 14.0 * 2.0);
        assert_eq!(top, bottom - 15.0);
        assert_eq!(
            left,
            card.x + card.w * 0.5 - 48.0 - ui::pixel_text_width("I", 3.0) * 0.5
        );
    }
}
