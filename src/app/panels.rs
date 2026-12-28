//! City information, query, and reference panels.

use super::dialogs::*;
use super::*;

fn draw_mac_notice(
    solids: &mut Vec<UiSolid>,
    window_size: (u32, u32),
    font: Option<&crate::mac_font_metrics::MacBitmapFontMetrics>,
    output_is_srgb: bool,
    depth: f32,
    text: super::mac_loop_scheduler::MacNoticeText,
) {
    let lines = text.lines();
    let line_width = |line: &str| {
        font.and_then(|font| font.width(line.as_bytes()))
            .map(|width| width as f32)
            .unwrap_or_else(|| ui::pixel_text_width(line, 1.75))
    };
    let natural_w = match text {
        super::mac_loop_scheduler::MacNoticeText::FiscalCrisis => 226.0,
        super::mac_loop_scheduler::MacNoticeText::EngineersReport(_)
        | super::mac_loop_scheduler::MacNoticeText::Military(_)
        | super::mac_loop_scheduler::MacNoticeText::Template(_) => {
            lines
                .iter()
                .map(|line| line_width(line))
                .fold(0.0, f32::max)
                .ceil()
                + 22.0
        }
    };
    let w = natural_w.min(window_size.0 as f32);
    let h = (lines.len() as f32 * 15.0 + 22.0).min(window_size.1 as f32);
    let rect = FloatRect {
        x: ((window_size.0 as f32 - w) * 0.5).floor(),
        y: ((window_size.1 as f32 - h) * 0.5).floor(),
        w,
        h,
    };
    let color = |v: u8| {
        let encoded = f32::from(v) / 255.0;
        let linear = if output_is_srgb {
            if encoded <= 0.04045 {
                encoded / 12.92
            } else {
                ((encoded + 0.055) / 1.055).powf(2.4)
            }
        } else {
            encoded
        };
        [linear, linear, linear, 1.0]
    };
    push_ui_rect(solids, rect, color(0), depth);
    if w < 16.0 || h < 16.0 {
        return;
    }
    let inner = FloatRect {
        x: rect.x + 1.0,
        y: rect.y + 1.0,
        w: w - 2.0,
        h: h - 2.0,
    };
    push_ui_rect(solids, inner, color(205), depth + 1.0);
    for (i, (top, bottom)) in [(235, 121), (184, 184), (121, 235)].into_iter().enumerate() {
        let inset = 1.0 + 2.0 * i as f32;
        let r = FloatRect {
            x: rect.x + inset,
            y: rect.y + inset,
            w: w - 2.0 * inset,
            h: h - 2.0 * inset,
        };
        let z = depth + 2.0 + i as f32 * 2.0;
        push_ui_rect(
            solids,
            FloatRect {
                x: r.x,
                y: r.y,
                w: r.w,
                h: 2.0,
            },
            color(top),
            z,
        );
        push_ui_rect(
            solids,
            FloatRect {
                x: r.x,
                y: r.y,
                w: 2.0,
                h: r.h,
            },
            color(top),
            z,
        );
        push_ui_rect(
            solids,
            FloatRect {
                x: r.x,
                y: r.y + r.h - 2.0,
                w: r.w,
                h: 2.0,
            },
            color(bottom),
            z,
        );
        push_ui_rect(
            solids,
            FloatRect {
                x: r.x + r.w - 2.0,
                y: r.y,
                w: 2.0,
                h: r.h,
            },
            color(bottom),
            z,
        );
        if top != bottom {
            for (x, y) in [(r.x + r.w - 2.0, r.y), (r.x, r.y + r.h - 2.0)] {
                push_ui_rect(
                    solids,
                    FloatRect {
                        x,
                        y,
                        w: 1.0,
                        h: 1.0,
                    },
                    color(top),
                    z + 1.0,
                );
                push_ui_rect(
                    solids,
                    FloatRect {
                        x: x + 1.0,
                        y,
                        w: 1.0,
                        h: 1.0,
                    },
                    color(161),
                    z + 1.0,
                );
                push_ui_rect(
                    solids,
                    FloatRect {
                        x,
                        y: y + 1.0,
                        w: 1.0,
                        h: 1.0,
                    },
                    color(161),
                    z + 1.0,
                );
            }
        }
    }
    for (index, line) in lines.iter().enumerate() {
        let y = rect.y + 11.0 + index as f32 * 15.0;
        let glyphs = font.and_then(|font| {
            let glyphs: Vec<_> = line
                .bytes()
                .map(|ch| font.glyph(ch))
                .collect::<Result<_, _>>()
                .ok()?;
            Some((font.width(line.as_bytes())?, glyphs))
        });
        if let Some((width, glyphs)) = glyphs {
            let mut x = (rect.x + (rect.w - width as f32) * 0.5).floor();
            for glyph in glyphs {
                for row in 0..glyph.height {
                    for col in 0..glyph.width {
                        if glyph.pixels[row * glyph.width + col] != 0 {
                            push_ui_rect(
                                solids,
                                FloatRect {
                                    x: x + f32::from(glyph.left_bearing) + col as f32,
                                    y: y + row as f32,
                                    w: 1.0,
                                    h: 1.0,
                                },
                                color(0),
                                depth + 9.0,
                            );
                        }
                    }
                }
                x += f32::from(glyph.advance);
            }
        } else {
            let scale = 1.75;
            ui::push_pixel_text_preserving_case(
                solids,
                line,
                rect.x + (rect.w - ui::pixel_text_width(line, scale)) * 0.5,
                y,
                scale,
                color(0),
                depth + 9.0,
            );
        }
    }
}

/// `0x4caa48` = CreateSolidBrush(GetSysColor(COLOR_BTNFACE)) (`0x42bfc7`,
/// `0x42c0b7`), the Win95 Population (`0x46de0c`) and City Industry
/// (`0x470d69`) graph fill.
const WIN95_GRAPH_FACE: [f32; 4] = [0.75, 0.75, 0.75, 1.0];

impl ViewerState {
    pub(super) fn push_city_info_dialog(
        &self,
        renderer: Option<&Renderer<'_>>,
        window_size: (u32, u32),
        pixel_scale: f32,
        solids: &mut Vec<UiSolid>,
        images: &mut Vec<UiImage>,
    ) {
        let depth = ui::UI_DEPTH + 300.0;
        if let Some(notice) = self.mac_loop_scheduler.notice
            && (notice.text != super::mac_loop_scheduler::MacNoticeText::FiscalCrisis
                || self.city_info_dialog == Some(CityInfoDialog::FiscalCrisis))
        {
            draw_mac_notice(
                solids,
                window_size,
                self.mac_system_font.as_deref(),
                renderer.is_some_and(Renderer::output_is_srgb),
                depth,
                notice.text,
            );
            return;
        }
        let Some(dialog) = self.city_info_dialog else {
            return;
        };
        let rect = city_info_dialog_rect_for_engine(dialog, window_size, self.engine_fidelity);
        if let CityInfoDialog::Newspaper(edition) = dialog {
            self.push_newspaper_panel(renderer, rect, solids, images, depth, edition);
            return;
        }
        if dialog == CityInfoDialog::Budget {
            self.push_budget_panel(renderer, rect, solids, images, depth);
            return;
        }
        if let Some((span_count, types)) = bridge_dialog_offer(dialog) {
            if self.engine_fidelity.uses_win95() {
                self.push_win95_bridge_dialog(
                    renderer, rect, solids, images, depth, span_count, &types,
                );
            } else {
                self.push_mac_bridge_dialog(
                    renderer, rect, solids, images, depth, span_count, &types,
                );
            }
            return;
        }
        if dialog == CityInfoDialog::Ordinances {
            if self.engine_fidelity.uses_win95() {
                self.push_win95_ordinances_panel(rect, solids, depth);
            } else {
                self.push_mac_ordinances_panel(rect, solids, depth);
            }
            return;
        }
        if let Some((picture_id, bitmap, text)) =
            win95_game_over_dialog(dialog).filter(|_| self.engine_fidelity.uses_win95())
        {
            let layout = win95_game_over_layout(text, bitmap);
            self.push_win95_game_over_dialog(
                renderer, rect, solids, images, depth, picture_id, &layout,
            );
            return;
        }
        if let Some((pict, picture, lines)) = mac_picture_dialog(dialog) {
            self.push_mac_picture_dialog(
                renderer, rect, solids, images, depth, pict, picture, lines,
            );
            return;
        }
        if let Some(lines) = mac_yes_no_dialog_lines(dialog) {
            self.push_mac_yes_no_dialog(rect, solids, depth, &lines);
            return;
        }
        if let CityInfoDialog::MacMicrosimQuery { x, y } = dialog {
            self.push_mac_microsim_query_panel(renderer, rect, solids, images, depth, x, y);
            return;
        }
        push_ui_rect(solids, rect, [0.64, 0.64, 0.64, 1.0], depth);
        push_ui_bevel(solids, rect, 3.0, false, depth + 0.1);
        ui::push_pixel_text(
            solids,
            dialog.title(),
            rect.x + (rect.w - ui::pixel_text_width(dialog.title(), CITY_INFO_UI_SCALE)) * 0.5,
            rect.y + 16.0,
            CITY_INFO_UI_SCALE,
            [0.0, 0.0, 0.0, 1.0],
            depth + 0.4,
        );
        if !matches!(dialog, CityInfoDialog::StadiumTeam { .. }) {
            push_dialog_button(
                solids,
                city_info_close_rect(rect),
                "Close",
                false,
                depth + 0.2,
            );
        }

        match dialog {
            CityInfoDialog::Map => {
                self.push_city_map_panel(rect, window_size, pixel_scale, solids, depth + 1.0)
            }
            CityInfoDialog::Population => self.push_population_panel(rect, solids, depth + 1.0),
            CityInfoDialog::Neighbors => {
                self.push_neighbors_panel(renderer, rect, solids, images, depth + 1.0)
            }
            CityInfoDialog::Graphs => self.push_graphs_panel(rect, solids, depth + 1.0),
            CityInfoDialog::Industry => {
                self.push_industry_panel(renderer, rect, solids, images, depth + 1.0)
            }
            CityInfoDialog::Budget => unreachable!("budget drawn above"),
            CityInfoDialog::FiscalCrisis => {
                let mut y = rect.y + 70.0;
                let body_scale = 2.0;
                for line in wrap_dialog_text(
                    PE_FISCAL_CRISIS_TEXT,
                    ((rect.w - 48.0) / (6.0 * body_scale)).max(1.0) as usize,
                ) {
                    ui::push_pixel_text(
                        solids,
                        &line,
                        rect.x + 24.0,
                        y,
                        body_scale,
                        [0.0, 0.0, 0.0, 1.0],
                        depth + 1.0,
                    );
                    y += 18.0 * body_scale;
                }
            }
            CityInfoDialog::ScenarioFailed
            | CityInfoDialog::ScenarioWon
            | CityInfoDialog::Bankruptcy
            | CityInfoDialog::NimbyProtest
            | CityInfoDialog::NationalGuard
            | CityInfoDialog::ForestProtest
            | CityInfoDialog::Parade => unreachable!("picture dialog drawn above"),
            CityInfoDialog::Ordinances => unreachable!("ordinances drawn above"),
            CityInfoDialog::Newspaper(edition) => {
                unreachable!("newspaper edition {edition:?} drawn above")
            }
            CityInfoDialog::Scenario => self.push_scenario_panel(rect, solids, depth + 1.0),
            CityInfoDialog::Help => self.push_help_panel(rect, solids, depth + 1.0),
            CityInfoDialog::Query { x, y } => {
                self.push_query_panel(rect, solids, depth + 1.0, x, y)
            }
            CityInfoDialog::MacMicrosimQuery { .. } => {
                unreachable!("Mac special query window drawn above")
            }
            CityInfoDialog::TunnelQuote { .. }
            | CityInfoDialog::MacNeighborLink(_)
            | CityInfoDialog::MacBondOffer { .. } => {
                unreachable!("Yes/No dialog drawn above")
            }
            CityInfoDialog::StadiumTeam { available, .. } => {
                for team in 0..5 {
                    if available & (1 << team) != 0 {
                        let fallback = format!("Team {}", team + 1);
                        let label = self
                            .city
                            .label_at(0xfb + team)
                            .filter(|name| !name.is_empty())
                            .unwrap_or(&fallback);
                        push_dialog_button(
                            solids,
                            stadium_team_choice_rect(rect, team),
                            label,
                            false,
                            depth + 0.2,
                        );
                    }
                }
            }
            CityInfoDialog::RoadBridge { .. } => unreachable!("bridge choosers drawn above"),
            CityInfoDialog::RailBridge { .. } => unreachable!("bridge choosers drawn above"),
            CityInfoDialog::PowerBridge { .. } => unreachable!("bridge choosers drawn above"),
            CityInfoDialog::HighwayWaterBridge { .. } => {
                unreachable!("highway water chooser drawn above")
            }
        }
    }

    pub(super) fn push_query_panel(
        &self,
        rect: FloatRect,
        solids: &mut Vec<UiSolid>,
        depth: f32,
        x: usize,
        y: usize,
    ) {
        let label = query_tile_label(&self.city, x, y, self.engine_fidelity);
        ui::push_pixel_text(
            solids,
            &label,
            rect.x + 48.0,
            rect.y + 58.0,
            2.5,
            [0.0, 0.0, 0.0, 1.0],
            depth,
        );

        let (general, specific) = query_dialog_row_groups(
            &self.city,
            x,
            y,
            self.show_underground,
            self.transit_passenger_stats(),
            self.engine_fidelity,
        );
        let left = rect.x + 48.0;
        let right = rect.x + rect.w * 0.52;
        let mut y_pos = rect.y + 96.0;
        for (row_label, value) in &general {
            match query_general_value_color(row_label, value, self.engine_fidelity) {
                Some(color) => push_compact_info_text_colored(
                    solids, row_label, value, color, left, y_pos, depth,
                ),
                None => push_compact_info_text(solids, row_label, value, left, y_pos, depth),
            }
            y_pos += 28.0;
        }
        y_pos = rect.y + 96.0;
        for (row_label, value) in &specific {
            push_compact_info_text(solids, row_label, value, right, y_pos, depth);
            y_pos += 28.0;
        }
        if self.query_shows_debug_coordinates {
            ui::push_pixel_text(
                solids,
                &query_debug_coordinate_line(&self.city, x, y),
                rect.x + 10.0,
                rect.y + rect.h - 30.0,
                2.0,
                [0.0, 0.0, 0.0, 1.0],
                depth,
            );
        }
    }

    fn push_mac_microsim_query_panel(
        &self,
        renderer: Option<&Renderer<'_>>,
        rect: FloatRect,
        solids: &mut Vec<UiSolid>,
        images: &mut Vec<UiImage>,
        depth: f32,
        x: usize,
        y: usize,
    ) {
        let scale = rect.w / 320.0;
        let px = |value: f32| value * scale;
        let black = [0.0, 0.0, 0.0, 1.0];
        let white = [1.0, 1.0, 1.0, 1.0];
        let face = [0.82, 0.82, 0.82, 1.0];

        // Native NewCWindow is 320×150. Its title bar and one-pixel frame
        // surround a light QuickDraw client area.
        push_ui_rect(solids, rect, black, depth);
        push_ui_rect(
            solids,
            FloatRect {
                x: rect.x + px(1.0),
                y: rect.y + px(1.0),
                w: rect.w - px(2.0),
                h: rect.h - px(2.0),
            },
            face,
            depth + 0.1,
        );
        push_ui_rect(
            solids,
            FloatRect {
                x: rect.x + px(1.0),
                y: rect.y + px(1.0),
                w: rect.w - px(2.0),
                h: px(21.0),
            },
            [0.72, 0.72, 0.72, 1.0],
            depth + 0.2,
        );
        push_ui_rect(
            solids,
            FloatRect {
                x: rect.x + px(1.0),
                y: rect.y + px(21.0),
                w: rect.w - px(2.0),
                h: px(1.0),
            },
            black,
            depth + 0.3,
        );

        let close = mac_microsim_query_close_rect(rect);
        push_ui_rect(solids, close, black, depth + 0.4);
        push_ui_rect(
            solids,
            FloatRect {
                x: close.x + px(1.0),
                y: close.y + px(1.0),
                w: close.w - px(2.0),
                h: close.h - px(2.0),
            },
            white,
            depth + 0.5,
        );
        push_ui_rect(
            solids,
            FloatRect {
                x: close.x + px(4.0),
                y: close.y + px(6.0),
                w: close.w - px(8.0),
                h: px(2.0),
            },
            black,
            depth + 0.6,
        );

        let title = query_tile_label(&self.city, x, y, self.engine_fidelity);
        let title_scale = 1.5 * scale;
        ui::push_pixel_text(
            solids,
            &title,
            rect.x + (rect.w - ui::pixel_text_width(&title, title_scale)) * 0.5,
            rect.y + px(5.0),
            title_scale,
            black,
            depth + 0.7,
        );

        if let Some(record) = microsim_query_record(&self.city, x, y) {
            if let Some(renderer) = renderer {
                let sprite_id = if record.tile_id < 0xfb {
                    1000 + u32::from(record.tile_id)
                } else {
                    500 + u32::from(record.tile_id)
                };
                if let Some(atlas) = renderer.atlas_for_sprite(sprite_id)
                    && let Some([src_x, src_y, src_w, src_h]) =
                        renderer.sprite_frame_rect(atlas, sprite_id)
                {
                    let (w, h) = renderer
                        .sprite_size(atlas, sprite_id)
                        .unwrap_or((src_w, src_h));
                    let w = w as f32 * scale;
                    let h = h as f32 * scale;
                    images.push(UiImage {
                        atlas,
                        src_x,
                        src_y,
                        src_w,
                        src_h,
                        x: rect.x + rect.w - w - px(10.0),
                        y: rect.y + (rect.h - h) * 0.5,
                        w,
                        h,
                        depth: depth + 0.8,
                        tint: [1.0; 4],
                    });
                }
            }
            for (index, line) in microsim_query_lines(&self.city, record, self.engine_fidelity)
                .iter()
                .enumerate()
            {
                ui::push_pixel_text(
                    solids,
                    line,
                    rect.x + px(10.0),
                    rect.y + px(31.0 + index as f32 * 21.0),
                    1.35 * scale,
                    black,
                    depth + 0.9,
                );
            }
        }
    }

    pub(super) fn push_city_map_panel(
        &self,
        rect: FloatRect,
        window_size: (u32, u32),
        pixel_scale: f32,
        solids: &mut Vec<UiSolid>,
        depth: f32,
    ) {
        let client = win95_population_client_rect(rect);
        let mac = !self.engine_fidelity.uses_win95();
        let (center_x, center_y) = self
            .tile_at_screen(viewport_center(window_size), window_size, pixel_scale)
            .map(|(x, y)| (x as i32, y as i32))
            .unwrap_or((64, 64));
        let zoom_level = view_navigation::pe_saved_view_mode(self.zoom) as u32;
        let view_w = (window_size.0 as f32 / pixel_scale.max(1.0)).round() as i32;
        let view_h = (window_size.1 as f32 / pixel_scale.max(1.0)).round() as i32;
        let tab = self.city_map_window.tab.min(CITY_MAP_TAB_COUNT - 1);
        let sub = self.city_map_window.sub_mode();

        if mac {
            self.push_mac_city_map_panel(
                client, tab, sub, center_x, center_y, view_w, view_h, zoom_level, solids, depth,
            );
        } else {
            self.push_win95_city_map_panel(
                client, tab, sub, center_x, center_y, view_w, view_h, zoom_level, solids, depth,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push_city_map_canvas(
        &self,
        canvas: FloatRect,
        tab: usize,
        sub: usize,
        mac: bool,
        center_x: i32,
        center_y: i32,
        view_w: i32,
        view_h: i32,
        zoom_level: u32,
        solids: &mut Vec<UiSolid>,
        depth: f32,
    ) {
        let px_w = canvas.w / CITY_WIDTH as f32;
        let px_h = canvas.h / CITY_HEIGHT as f32;
        for y in 0..CITY_HEIGHT {
            let mut x = 0;
            while x < CITY_WIDTH {
                let idx = city_map_tile_palette_index(&self.city, x, y, tab, sub, mac);
                let run_start = x;
                x += 1;
                while x < CITY_WIDTH
                    && city_map_tile_palette_index(&self.city, x, y, tab, sub, mac) == idx
                {
                    x += 1;
                }
                push_ui_rect(
                    solids,
                    FloatRect {
                        x: canvas.x + run_start as f32 * px_w,
                        y: canvas.y + y as f32 * px_h,
                        w: (x - run_start) as f32 * px_w,
                        h: px_h.max(1.0),
                    },
                    city_map_palette_rgba(idx, mac),
                    depth,
                );
            }
        }

        // Viewport isometric diamond (`0x487d90` Win95 / `CODE 11 0x4966` Mac).
        let diamond = city_map_viewport_diamond(
            (center_x, center_y),
            (view_w.max(0) as u32, view_h.max(0) as u32),
            zoom_level,
        );
        for (px, py) in polyline_pixels(&diamond, true) {
            if (0..CITY_WIDTH as i32).contains(&px) && (0..CITY_HEIGHT as i32).contains(&py) {
                push_ui_rect(
                    solids,
                    FloatRect {
                        x: canvas.x + px as f32 * px_w,
                        y: canvas.y + py as f32 * px_h,
                        w: px_w.max(1.0),
                        h: px_h.max(1.0),
                    },
                    [1.0, 1.0, 1.0, 1.0],
                    depth + 0.25,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push_win95_city_map_panel(
        &self,
        client: FloatRect,
        tab: usize,
        sub: usize,
        center_x: i32,
        center_y: i32,
        view_w: i32,
        view_h: i32,
        zoom_level: u32,
        solids: &mut Vec<UiSolid>,
        depth: f32,
    ) {
        let face = [0.753, 0.753, 0.753, 1.0];
        let black = [0.0, 0.0, 0.0, 1.0];
        let white = [1.0, 1.0, 1.0, 1.0];
        let navy = [0.0, 0.0, 0.5, 1.0];

        push_ui_rect(solids, client, face, depth);

        let scale = (client.w / WIN95_CITY_MAP_CLIENT.0).min(client.h / WIN95_CITY_MAP_CLIENT.1);
        let text_scale = (scale * 0.65).clamp(1.0, 2.0);

        // `id=448` SysTabControl32 body pane below the 2-row tab strip.
        let tab_frame = win95_city_map_tab_frame_rect(client);
        let strip_h = tab_frame.h * (46.0 / 230.0);
        let tab_body = FloatRect {
            x: tab_frame.x,
            y: tab_frame.y + strip_h,
            w: tab_frame.w,
            h: (tab_frame.h - strip_h).max(1.0),
        };
        push_ui_rect(solids, tab_body, face, depth + 0.05);
        push_ui_bevel(solids, tab_body, 1.5, false, depth + 0.08);

        for (index, label) in CITY_MAP_TAB_SHORT_LABELS.iter().enumerate() {
            let r = win95_city_map_tab_rect(client, index);
            let active = tab == index;
            let fill = if active {
                [0.84, 0.84, 0.84, 1.0]
            } else {
                [0.68, 0.68, 0.68, 1.0]
            };
            push_ui_rect(solids, r, fill, depth + 0.1);
            push_ui_bevel(solids, r, 1.5, !active, depth + 0.14);
            let tw = ui::pixel_text_width(label, text_scale);
            ui::push_pixel_text(
                solids,
                label,
                r.x + ((r.w - tw) * 0.5).max(2.0),
                r.y + ((r.h - 7.0 * text_scale) * 0.5).max(2.0),
                text_scale,
                black,
                depth + 0.18,
            );
        }

        // `id=445` 128x128 City Map canvas inside sunken bevel.
        let canvas = city_map_canvas_rect(client, false);
        let frame = FloatRect {
            x: canvas.x - 2.0,
            y: canvas.y - 2.0,
            w: canvas.w + 4.0,
            h: canvas.h + 4.0,
        };
        push_ui_rect(solids, frame, black, depth + 0.15);
        self.push_city_map_canvas(
            canvas,
            tab,
            sub,
            false,
            center_x,
            center_y,
            view_w,
            view_h,
            zoom_level,
            solids,
            depth + 0.2,
        );
        push_ui_bevel(solids, frame, 2.0, true, depth + 0.5);

        // `id=449` sub-mode listbox `(40, 190, 80, 36)`.
        let listbox = win95_city_map_listbox_rect(client);
        push_ui_rect(solids, listbox, white, depth + 0.15);
        push_ui_bevel(solids, listbox, 1.5, true, depth + 0.2);
        let modes = CITY_MAP_TABS[tab];
        for (row, mode_label) in modes.iter().enumerate() {
            let row_rect = win95_city_map_listbox_row_rect(client, row);
            let is_sel = row == sub;
            if is_sel {
                push_ui_rect(solids, row_rect, navy, depth + 0.22);
            }
            ui::push_pixel_text(
                solids,
                mode_label,
                row_rect.x + 4.0,
                row_rect.y + ((row_rect.h - 7.0 * text_scale) * 0.5).max(1.0),
                text_scale,
                if is_sel { white } else { black },
                depth + 0.26,
            );
        }

        // `id=457` checkbox `(10, 240, 85, 10)` "Show City In Window".
        let check_row = win95_city_map_show_in_window_rect(client);
        let box_size = (check_row.h * 0.85).clamp(10.0, 16.0);
        let box_rect = FloatRect {
            x: check_row.x,
            y: check_row.y + (check_row.h - box_size) * 0.5,
            w: box_size,
            h: box_size,
        };
        push_ui_rect(solids, box_rect, white, depth + 0.2);
        push_ui_bevel(solids, box_rect, 1.5, true, depth + 0.24);
        if self.city_map_window.show_in_window {
            let inset = (box_size * 0.22).max(2.0);
            push_ui_rect(
                solids,
                FloatRect {
                    x: box_rect.x + inset,
                    y: box_rect.y + inset,
                    w: (box_rect.w - inset * 2.0).max(2.0),
                    h: (box_rect.h - inset * 2.0).max(2.0),
                },
                black,
                depth + 0.28,
            );
        }
        ui::push_pixel_text(
            solids,
            "Show City In Window",
            box_rect.x + box_rect.w + 6.0,
            check_row.y + ((check_row.h - 7.0 * text_scale) * 0.5).max(1.0),
            text_scale,
            black,
            depth + 0.26,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn push_mac_city_map_panel(
        &self,
        client: FloatRect,
        tab: usize,
        sub: usize,
        center_x: i32,
        center_y: i32,
        view_w: i32,
        view_h: i32,
        zoom_level: u32,
        solids: &mut Vec<UiSolid>,
        depth: f32,
    ) {
        let face = [0.75, 0.75, 0.75, 1.0];
        let black = [0.0, 0.0, 0.0, 1.0];
        let white = [1.0, 1.0, 1.0, 1.0];

        push_ui_rect(solids, client, face, depth);

        let scale = (client.w / MAC_CITY_MAP_CLIENT.0).min(client.h / MAC_CITY_MAP_CLIENT.1);
        let text_scale = (scale * 0.85).clamp(1.0, 2.0);

        // Left 32px tool strip: buttons `0..=8` categories + button `9` ("Win" / `ColorTile`).
        for button in 0..MAC_CITY_MAP_BUTTON_COUNT {
            let r = mac_city_map_button_rect(client, button);
            let inverted = if button < CITY_MAP_TAB_COUNT {
                tab == button
            } else {
                self.city_map_window.show_in_window
            };
            push_ui_rect(solids, r, if inverted { black } else { face }, depth + 0.1);
            push_ui_bevel(solids, r, 1.5, inverted, depth + 0.14);
            let label = if button < CITY_MAP_TAB_COUNT {
                CITY_MAP_TAB_SHORT_LABELS[button]
            } else {
                "Win"
            };
            let tw = ui::pixel_text_width(label, text_scale);
            ui::push_pixel_text(
                solids,
                label,
                r.x + ((r.w - tw) * 0.5).max(2.0),
                r.y + ((r.h - 7.0 * text_scale) * 0.5).max(2.0),
                text_scale,
                if inverted { white } else { black },
                depth + 0.18,
            );
        }

        // Right 256x256 2x map canvas.
        let canvas = city_map_canvas_rect(client, true);
        self.push_city_map_canvas(
            canvas,
            tab,
            sub,
            true,
            center_x,
            center_y,
            view_w,
            view_h,
            zoom_level,
            solids,
            depth + 0.2,
        );
        push_ui_bevel(solids, canvas, 1.5, true, depth + 0.5);

        // `CODE 11 0x4846..0x488a`: Land Value (`tab == 7`) draws a `+` cross at city center.
        if tab == 7 {
            let (cx, cy) = self.city.pe_city_center();
            let px_w = canvas.w / CITY_WIDTH as f32;
            let px_h = canvas.h / CITY_HEIGHT as f32;
            let mx = canvas.x + cx.clamp(0, 127) as f32 * px_w;
            let my = canvas.y + cy.clamp(0, 127) as f32 * px_h;
            let arm = (4.0 * scale).max(4.0);
            push_ui_rect(
                solids,
                FloatRect {
                    x: mx - arm,
                    y: my - 1.0,
                    w: arm * 2.0 + 2.0,
                    h: 2.0,
                },
                black,
                depth + 0.55,
            );
            push_ui_rect(
                solids,
                FloatRect {
                    x: mx - 1.0,
                    y: my - arm,
                    w: 2.0,
                    h: arm * 2.0 + 2.0,
                },
                black,
                depth + 0.55,
            );
        }

        // `CODE 11 0x4824..0x4844`: active mode label centered at top (`center_y >= 64`) or bottom (`center_y < 64`).
        let label = self.city_map_window.mode_label();
        let label_scale = (scale * 1.1).clamp(1.2, 2.2);
        let tw = ui::pixel_text_width(label, label_scale);
        let lx = canvas.x + ((canvas.w - tw) * 0.5).max(4.0);
        let ly = if center_y >= 64 {
            canvas.y + canvas.h * (6.0 / 128.0)
        } else {
            canvas.y + canvas.h * (114.0 / 128.0)
        };
        ui::push_pixel_text(
            solids,
            label,
            lx + 1.0,
            ly + 1.0,
            label_scale,
            black,
            depth + 0.58,
        );
        ui::push_pixel_text(solids, label, lx, ly, label_scale, white, depth + 0.6);
    }

    pub(super) fn push_population_panel(
        &self,
        rect: FloatRect,
        solids: &mut Vec<UiSolid>,
        depth: f32,
    ) {
        if self.engine_fidelity.uses_win95() {
            self.push_win95_population_panel(rect, solids, depth);
        } else {
            self.push_mac_population_panel(rect, solids, depth);
        }
    }

    fn push_mac_population_panel(&self, rect: FloatRect, solids: &mut Vec<UiSolid>, depth: f32) {
        let client = win95_population_client_rect(rect);
        let sx = client.w / MAC_POPULATION_CLIENT.0;
        let sy = client.h / MAC_POPULATION_CLIENT.1;
        let to_rect = |(l, t, r, b): (i32, i32, i32, i32)| FloatRect {
            x: client.x + l as f32 * sx,
            y: client.y + t as f32 * sy,
            w: (r - l) as f32 * sx,
            h: (b - t) as f32 * sy,
        };
        let blue = [0.0, 0.0, 0.5, 1.0];
        let black = [0.0, 0.0, 0.0, 1.0];
        let baseline = 7.0 * CITY_INFO_UI_SCALE;
        let text = |solids: &mut Vec<UiSolid>, label: &str, x: f32, y: f32, color| {
            let x = client.x + x * sx;
            let y = client.y + y * sy - baseline;
            ui::push_pixel_text(solids, label, x, y, CITY_INFO_UI_SCALE, color, depth + 0.3);
        };
        let frame = to_rect(MAC_POPULATION_FRAME);
        push_ui_rect(solids, frame, [0.69, 0.69, 0.69, 1.0], depth);
        push_ui_bevel(solids, frame, 1.0, true, depth + 0.1);

        let mode = self.population_window_mode;
        let (bins, headline) = population_window_bins(&self.city, mode, true);
        for bar in mac_population_window_bars(&bins) {
            let bar = to_rect(bar);
            push_ui_rect(solids, bar, [0.0, 0.25, 0.0, 1.0], depth + 0.2);
            let inner = FloatRect {
                x: bar.x + sx,
                y: bar.y + sy,
                w: (bar.w - 2.0 * sx).max(0.0),
                h: (bar.h - 2.0 * sy).max(0.0),
            };
            push_ui_rect(solids, inner, [0.0, 0.81, 0.0, 1.0], depth + 0.25);
        }

        let width = |label: &str| ui::pixel_text_width(label, CITY_INFO_UI_SCALE) / sx;
        for tick in 0..10 {
            let label = (tick * 10).to_string();
            let x = 40.0 + 16.0 * tick as f32 - width(&label) * 0.5;
            text(solids, &label, x, 125.0, black);
        }
        let age = "Resident Age";
        text(solids, age, 112.0 - width(age) * 0.5, 134.0, black);
        text(solids, "Work Force", 106.0, 13.0, black);
        for line in population_window_bracket(true, MAC_POPULATION_FRAME) {
            let map = |x: f32, y: f32| (client.x + x * sx, client.y + y * sy);
            push_population_polyline(solids, &line, map, black, depth + 0.3);
        }
        for (y, label) in mac_population_window_y_labels(mode) {
            text(solids, &label, 34.0 - width(&label), y as f32, blue);
        }
        text(
            solids,
            WIN95_POPULATION_MODES[usize::from(mode.min(2))],
            38.0,
            13.0,
            blue,
        );
        let headline = mac_population_window_headline(mode, headline);
        text(solids, &headline, 159.0, 13.0, blue);

        for (index, label) in WIN95_POPULATION_MODES.into_iter().enumerate() {
            push_dialog_button(
                solids,
                population_mode_rect(rect, index as u8, true),
                label,
                index == usize::from(mode),
                depth + 0.2,
            );
        }
    }

    fn push_win95_industry_panel(
        &self,
        renderer: Option<&Renderer<'_>>,
        rect: FloatRect,
        solids: &mut Vec<UiSolid>,
        images: &mut Vec<UiImage>,
        depth: f32,
    ) {
        let frame_px = WIN95_INDUSTRY_FRAME;
        let frame = industry_window_rect(rect, frame_px, false);
        let (l, t, _, b) = frame_px;
        push_ui_rect(solids, frame, WIN95_GRAPH_FACE, depth);
        push_ui_bevel(solids, frame, 1.0, true, depth + 0.1);
        if let Some((atlas, [src_x, src_y, src_w, src_h])) = renderer.and_then(|renderer| {
            let atlas = renderer.win95_industry_picture_atlas()?;
            let frame =
                renderer.sprite_frame_rect(atlas, crate::assets::WIN95_INDUSTRY_BITMAP_ID)?;
            Some((atlas, frame))
        }) {
            let strip = industry_window_rect(rect, (115, 3, 136, 208), false);
            images.push(UiImage {
                atlas,
                src_x,
                src_y,
                src_w,
                src_h,
                x: strip.x,
                y: strip.y,
                w: strip.w,
                h: strip.h,
                depth: depth + 0.15,
                tint: [1.0; 4],
            });
        }
        let black = [0.0, 0.0, 0.0, 1.0];
        let mode = self.industry_window_mode;
        let rows = industry_stats_for_city(&self.city);
        let (values, max) = win95_industry_window_values(&rows, mode);
        let pitch = (b - t) as f32 / 11.0;
        let row_top = |index: usize| {
            industry_window_rect(rect, (0, t + (index as f32 * pitch) as i32, 1, b), false).y
        };
        let column = industry_window_rect(rect, (WIN95_INDUSTRY_COLUMN_LEFT, t, l, b), false);
        for (index, name) in INDUSTRY_LABELS.iter().enumerate() {
            let y = row_top(index) + 2.0;
            let x = industry_window_rect(rect, (3, 0, 4, 1), false).x;
            ui::push_pixel_text(solids, name, x, y, CITY_INFO_UI_SCALE, black, depth + 0.3);
            let half = pitch * 0.5 * frame.h / (b - t) as f32;
            let start = x + ui::pixel_text_width(name, CITY_INFO_UI_SCALE) + 3.0;
            push_ui_rect(
                solids,
                FloatRect {
                    x: start,
                    y: y + half,
                    w: (column.x - start).max(0.0),
                    h: 1.0,
                },
                black,
                depth + 0.2,
            );
        }
        for (_, bar_px) in win95_industry_window_bars(&values, max, frame_px) {
            let bar = industry_window_rect(rect, bar_px, false);
            push_ui_rect(solids, bar, [0.0, 0.0, 0.5, 1.0], depth + 0.2);
            let inner = FloatRect {
                x: bar.x + 1.0,
                y: bar.y + 1.0,
                w: (bar.w - 2.0).max(0.0),
                h: (bar.h - 2.0).max(0.0),
            };
            push_ui_rect(solids, inner, [0.0, 0.0, 0.75, 1.0], depth + 0.25);
        }
        if mode == 1 {
            let city_tax = tax_rate_for_city(&self.city, 2).min(i32::MAX as u32) as i32;
            let x = win95_industry_window_tax_line_x(city_tax, max, frame_px);
            let line = industry_window_rect(rect, (x, t, x + 1, b - 1), false);
            let mut y = line.y;
            while y < line.y + line.h {
                let h = 2.0_f32.min(line.y + line.h - y);
                push_ui_rect(
                    solids,
                    FloatRect {
                        x: line.x,
                        y,
                        w: 1.0,
                        h,
                    },
                    black,
                    depth + 0.3,
                );
                y += 4.0;
            }
            for (index, row) in rows.iter().enumerate() {
                let label = format!("{}%", row.tax as i16);
                let w = ui::pixel_text_width(&label, CITY_INFO_UI_SCALE);
                let y = row_top(index) + 2.0;
                ui::push_pixel_text(
                    solids,
                    &label,
                    frame.x + frame.w - w,
                    y,
                    CITY_INFO_UI_SCALE,
                    black,
                    depth + 0.35,
                );
            }
        }
        for (index, label) in WIN95_INDUSTRY_MODES.into_iter().enumerate() {
            push_dialog_button(
                solids,
                industry_mode_rect(rect, index as u8, false),
                label,
                index == usize::from(mode),
                depth + 0.2,
            );
        }
    }

    fn push_win95_population_panel(&self, rect: FloatRect, solids: &mut Vec<UiSolid>, depth: f32) {
        let client = win95_population_client_rect(rect);
        let sx = client.w / WIN95_POPULATION_CLIENT.0;
        let sy = client.h / WIN95_POPULATION_CLIENT.1;
        let px = |x: f32| client.x + x * sx;
        let py = |y: f32| client.y + y * sy;
        let black = [0.0, 0.0, 0.0, 1.0];
        let (l, t, r, b) = WIN95_POPULATION_FRAME;
        let frame = FloatRect {
            x: px(l as f32),
            y: py(t as f32),
            w: (r - l) as f32 * sx,
            h: (b - t) as f32 * sy,
        };
        push_ui_rect(solids, frame, WIN95_GRAPH_FACE, depth);
        push_ui_bevel(solids, frame, 1.0, true, depth + 0.1);

        let mode = self.population_window_mode;
        let (bins, headline) = population_window_bins(&self.city, mode, false);
        for (left, top, right, bottom) in win95_population_window_bars(&bins, mode, (l, t, r, b)) {
            let bar = FloatRect {
                x: px(left as f32),
                y: py(top as f32),
                w: ((right - left) as f32 * sx).max(1.0),
                h: (bottom - top) as f32 * sy,
            };
            push_ui_rect(solids, bar, [0.0, 0.0, 0.25, 1.0], depth + 0.2);
        }

        let text = |solids: &mut Vec<UiSolid>, label: &str, x: f32, y: f32| {
            ui::push_pixel_text(solids, label, x, y, CITY_INFO_UI_SCALE, black, depth + 0.3);
        };
        let tick_w = (r - l - 2) as f32 * 0.1;
        for tick in 0..10 {
            let x = px(l as f32 + 1.0 + tick as f32 * tick_w);
            let label = (tick * 10).to_string();
            let w = ui::pixel_text_width(&label, CITY_INFO_UI_SCALE);
            text(solids, &label, x - w * 0.5, py(b as f32 + 4.0));
        }
        let age = "Resident Age";
        let w = ui::pixel_text_width(age, CITY_INFO_UI_SCALE);
        text(
            solids,
            age,
            frame.x + (frame.w - w) * 0.5,
            py(b as f32 + 16.0),
        );

        let y_step = (b - t - 2) as f32 / 6.0;
        for (tick, label) in win95_population_window_y_labels(mode) {
            let y = py(b as f32 - 1.0 - tick as f32 * y_step);
            let w = ui::pixel_text_width(&label, CITY_INFO_UI_SCALE);
            text(
                solids,
                &label,
                frame.x - w - 4.0,
                y - 4.0 * CITY_INFO_UI_SCALE,
            );
        }
        let [bracket, stem] = population_window_bracket(false, (l, t, r, b));
        for line in [&bracket, &stem] {
            push_population_polyline(solids, line, |x, y| (px(x), py(y)), black, depth + 0.3);
        }
        let headline = win95_population_window_headline(mode, headline);
        let (stem_x, stem_y) = stem[2];
        let headline_y = py(stem_y as f32) - 4.0 * CITY_INFO_UI_SCALE;
        text(solids, &headline, px(stem_x as f32 + 9.0), headline_y);

        for (index, label) in WIN95_POPULATION_MODES.into_iter().enumerate() {
            push_dialog_button(
                solids,
                population_mode_rect(rect, index as u8, false),
                label,
                index == usize::from(mode),
                depth + 0.2,
            );
        }
    }

    pub(super) fn push_neighbors_panel(
        &self,
        renderer: Option<&Renderer<'_>>,
        rect: FloatRect,
        solids: &mut Vec<UiSolid>,
        images: &mut Vec<UiImage>,
        depth: f32,
    ) {
        let area = FloatRect {
            x: rect.x + 24.0,
            y: rect.y + 58.0,
            w: rect.w - 48.0,
            h: rect.h - 82.0,
        };
        push_ui_rect(solids, area, [0.70, 0.70, 0.70, 1.0], depth);
        push_ui_bevel(solids, area, 2.0, true, depth + 0.1);
        let line_height = 10.0 * CITY_INFO_UI_SCALE;
        let mac = self.engine_fidelity == EngineFidelity::Mac68k;
        if !mac && let Some(atlas) = renderer.and_then(Renderer::win95_neighbors_atlas) {
            let icon_positions: [(f32, f32); 5] = [
                (38.0, 31.0),
                (-1.0, -26.0),
                (102.0, -1.0),
                (102.0, 63.0),
                (-26.0, 63.0),
            ];
            let rotation = usize::from(self.city.rotation());
            let mut populations = vec![self.city.neighbors_window_city_population(false)];
            for turn in [2, 3, 0, 1] {
                populations.push(self.city.neighbor_population((rotation + turn) & 3, false));
            }
            for (index, ((x, y), population)) in
                icon_positions.into_iter().zip(populations).enumerate()
            {
                let row = win95_neighbor_population_icon_row(population, index != 0);
                let left = x.max(0.0);
                let top = y.max(0.0);
                let right = (x + 128.0).min(NEIGHBORS_FRAME.0);
                let bottom = (y + 64.0).min(NEIGHBORS_FRAME.1);
                if right <= left || bottom <= top {
                    continue;
                }
                let scale_x = area.w / NEIGHBORS_FRAME.0;
                let scale_y = area.h / NEIGHBORS_FRAME.1;
                images.push(UiImage {
                    atlas,
                    src_x: (left - x) as u32,
                    src_y: u32::from(row) * 64 + (top - y) as u32,
                    src_w: (right - left) as u32,
                    src_h: (bottom - top) as u32,
                    x: area.x + left * scale_x,
                    y: area.y + top * scale_y,
                    w: (right - left) * scale_x,
                    h: (bottom - top) * scale_y,
                    depth: depth + 0.15,
                    tint: [1.0, 1.0, 1.0, 1.0],
                });
            }
        }
        for (x, y, lines) in neighbors_window_texts(&self.city, mac) {
            let center_x = area.x + x * area.w / NEIGHBORS_FRAME.0;
            let top = area.y + y * area.h / NEIGHBORS_FRAME.1;
            for (row, line) in lines.iter().enumerate() {
                ui::push_pixel_text(
                    solids,
                    line,
                    center_x - ui::pixel_text_width(line, CITY_INFO_UI_SCALE) * 0.5,
                    top + row as f32 * line_height,
                    CITY_INFO_UI_SCALE,
                    [0.0, 0.0, 0.0, 1.0],
                    depth + 0.2,
                );
            }
        }
    }

    pub(super) fn push_graphs_panel(&self, rect: FloatRect, solids: &mut Vec<UiSolid>, depth: f32) {
        if self.engine_fidelity.uses_win95() {
            self.push_win95_graphs_panel(rect, solids, depth);
        } else {
            self.push_mac_graphs_panel(rect, solids, depth);
        }
    }

    fn push_win95_graphs_panel(&self, rect: FloatRect, solids: &mut Vec<UiSolid>, depth: f32) {
        let graph_window_rect_w = |rect, r| graph_window_rect(rect, r, false);
        let black = [0.0, 0.0, 0.0, 1.0];
        let white = [1.0, 1.0, 1.0, 1.0];
        let unit = graph_window_rect_w(rect, (0, 0, 1, 1));
        let text_scale = unit.h * 2.0;
        let glyph_h = 5.0 * text_scale;
        let label_height = 12;
        let pixel = |(l, t): (i32, i32), (x, y): (i32, i32), w: i32| {
            graph_window_rect_w(rect, (l + x, t + y, l + x + w, t + y + 1))
        };
        let colorref = |c: u32| {
            [
                (c & 0xff) as f32 / 255.0,
                ((c >> 8) & 0xff) as f32 / 255.0,
                ((c >> 16) & 0xff) as f32 / 255.0,
                1.0,
            ]
        };

        let (l, t, r, b) = win95_graph_frame();
        let (w, h) = (r - l, b - t);
        push_ui_rect(
            solids,
            graph_window_rect_w(rect, (l, t, r, b)),
            black,
            depth,
        );
        push_ui_rect(
            solids,
            graph_window_rect_w(rect, (l, t, r - 1, b - 1)),
            white,
            depth + 0.05,
        );
        let xgrp = self.city.chunk_u32_values(XGRP_CHUNK_NAME, 0, XGRP_VALUES);
        let lines = win95_graph_lines(
            &xgrp,
            self.city.graph_maxima(),
            self.graph_series_visible,
            self.graph_scale,
            (w, h),
            label_height,
        );
        for line in &lines {
            let color = colorref(WIN95_GRAPH_COLORS[line.series]);
            let mut pixels = polyline_pixels(&line.points, false);
            pixels.retain(|&(x, y)| (0..w - 1).contains(&x) && (0..h - 1).contains(&y));
            pixels.sort_by_key(|&(x, y)| (y, x));
            pixels.dedup();
            let mut index = 0;
            while index < pixels.len() {
                let (x, y) = pixels[index];
                let mut run = 1;
                while pixels.get(index + run) == Some(&(x + run as i32, y)) {
                    run += 1;
                }
                push_ui_rect(
                    solids,
                    pixel((l, t), (x, y), run as i32),
                    color,
                    depth + 0.1,
                );
                index += run;
            }
        }
        for line in &lines {
            let (x, y) = line.label_origin;
            let origin = graph_window_rect_w(rect, (l + x, t + y, l + x, t + y));
            ui::push_pixel_text_preserving_case(
                solids,
                &line.label,
                origin.x,
                origin.y - glyph_h,
                text_scale,
                colorref(WIN95_GRAPH_COLORS[line.series]),
                depth + 0.15,
            );
        }
        let divider = win95_graph_divider_x(w);
        for y in (0..h - 1).filter(|y| y % 6 < 3) {
            push_ui_rect(solids, pixel((l, t), (divider, y), 1), black, depth + 0.12);
        }

        let (al, at, ar, ab) = win95_graph_axis_frame();
        push_ui_rect(
            solids,
            graph_window_rect_w(rect, (al, at, ar, ab)),
            black,
            depth,
        );
        push_ui_rect(
            solids,
            graph_window_rect_w(rect, (al, at, ar - 1, ab - 1)),
            white,
            depth + 0.05,
        );
        let axis = win95_graph_axis(
            ar - al,
            self.graph_scale,
            self.city.pe_w_calendar_month_mod(),
            self.city.pe_w_local_fame_base(),
            self.city.pe_w_year_founded,
        );
        for (x, label) in axis {
            for y in 0..2 {
                push_ui_rect(solids, pixel((al, at), (x, y), 1), black, depth + 0.1);
            }
            if let Some(label) = label {
                let width = ui::pixel_text_width(&label, text_scale);
                let origin = graph_window_rect_w(rect, (al + x, at + 4, al + x, at + 4));
                ui::push_pixel_text_preserving_case(
                    solids,
                    &label,
                    origin.x - width * 0.5,
                    origin.y,
                    text_scale,
                    black,
                    depth + 0.15,
                );
            }
        }

        let control_label = |solids: &mut Vec<UiSolid>, control: FloatRect, label: &str| {
            ui::push_pixel_text_preserving_case(
                solids,
                label,
                control.x + 16.0 * unit.w,
                control.y + (control.h - glyph_h) * 0.5,
                text_scale,
                black,
                depth + 0.3,
            );
        };
        for (series, label) in WIN95_GRAPH_LABELS.into_iter().enumerate() {
            let control = graph_series_checkbox_rect(rect, series, false);
            let (cl, ct, _, cb) = win95_graph_checkbox(series);
            let top = ct + (cb - ct - 13) / 2;
            let check = graph_window_rect_w(rect, (cl, top, cl + 13, top + 13));
            push_ui_rect(solids, check, white, depth + 0.2);
            push_ui_bevel(solids, check, 2.0 * unit.w, true, depth + 0.25);
            if self.graph_series_visible[series] {
                let mark = graph_window_rect_w(rect, (cl + 4, top + 4, cl + 9, top + 9));
                push_ui_rect(solids, mark, black, depth + 0.3);
            }
            control_label(solids, control, label);
        }
        for (index, (scale, label)) in GraphScale::ALL
            .into_iter()
            .zip(WIN95_GRAPH_SCALE_LABELS)
            .enumerate()
        {
            let control = graph_scale_rect(rect, index, false);
            let (cl, ct, _, cb) = win95_graph_scale_radio(index);
            let top = ct + (cb - ct - 12) / 2;
            let dot = graph_window_rect_w(rect, (cl, top, cl + 12, top + 12));
            push_ui_rect(solids, dot, white, depth + 0.2);
            push_ui_bevel(solids, dot, 2.0 * unit.w, true, depth + 0.25);
            if self.graph_scale == scale {
                let mark = graph_window_rect_w(rect, (cl + 4, top + 4, cl + 8, top + 8));
                push_ui_rect(solids, mark, black, depth + 0.3);
            }
            control_label(solids, control, label);
        }
    }

    fn push_mac_graphs_panel(&self, rect: FloatRect, solids: &mut Vec<UiSolid>, depth: f32) {
        let mac_rect = |r| graph_window_rect(rect, r, true);
        let black = [0.0, 0.0, 0.0, 1.0];
        let gray = f32::from(MAC_GRAPH_FILL) / 65535.0;
        let fill = [gray, gray, gray, 1.0];
        let unit = mac_rect((0, 0, 1, 1));
        let text_scale = unit.h * 1.6;
        let glyph_h = 5.0 * text_scale;
        let pixel = |(x, y): (i32, i32), w: i32| mac_rect((x, y, x + w, y + 1));
        push_ui_rect(
            solids,
            mac_rect((0, 0, 259, 218)),
            [0.62, 0.62, 0.62, 1.0],
            depth,
        );

        let frame = MAC_GRAPH_FRAME;
        push_ui_rect(solids, mac_rect(frame), fill, depth + 0.05);
        let xgrp = self.city.chunk_u32_values(XGRP_CHUNK_NAME, 0, XGRP_VALUES);
        let lines = mac_graph_lines(
            &xgrp,
            self.city.graph_maxima(),
            self.graph_series_visible,
            self.graph_scale,
            frame,
        );
        let inside =
            |(x, y): (i32, i32)| (frame.0..frame.2).contains(&x) && (frame.1..frame.3).contains(&y);
        for line in &lines {
            let [r, g, b] = MAC_GRAPH_COLORS[line.series];
            let color = [
                f32::from(r) / 65535.0,
                f32::from(g) / 65535.0,
                f32::from(b) / 65535.0,
                1.0,
            ];
            let mut pixels = polyline_pixels(&line.points, true);
            pixels.retain(|&point| inside(point));
            pixels.sort_by_key(|&(x, y)| (y, x));
            pixels.dedup();
            let mut index = 0;
            while index < pixels.len() {
                let (x, y) = pixels[index];
                let mut run = 1;
                while pixels.get(index + run) == Some(&(x + run as i32, y)) {
                    run += 1;
                }
                push_ui_rect(solids, pixel((x, y), run as i32), color, depth + 0.1);
                index += run;
            }
            let (x, y) = line.label_origin;
            if inside((x, y - 1)) {
                let origin = mac_rect((x, y, x, y));
                ui::push_pixel_text_preserving_case(
                    solids,
                    &line.label,
                    origin.x,
                    origin.y - glyph_h,
                    text_scale,
                    color,
                    depth + 0.15,
                );
            }
        }
        let divider = frame.0 + MAC_GRAPH_DIVIDER_X;
        for y in (frame.1..frame.3).filter(|y| (divider + y) % 2 == 0) {
            push_ui_rect(solids, pixel((divider, y), 1), black, depth + 0.12);
        }

        let axis = MAC_GRAPH_AXIS;
        push_ui_rect(solids, mac_rect(axis), fill, depth + 0.05);
        let age = self.city.city_age_days().unwrap_or(0);
        for (x, label) in mac_graph_axis(
            self.graph_scale,
            ((age / 25) % 12) as u16,
            (age / 300) as u16,
            self.city.pe_w_year_founded,
        ) {
            push_ui_rect(
                solids,
                mac_rect((x, axis.1, x + 1, axis.1 + 3)),
                black,
                depth + 0.1,
            );
            if let Some(label) = label {
                let width = ui::pixel_text_width(&label, text_scale);
                let origin = mac_rect((x, axis.1 + 10, x, axis.1 + 10));
                ui::push_pixel_text_preserving_case(
                    solids,
                    &label,
                    origin.x - width * 0.5,
                    origin.y - glyph_h,
                    text_scale,
                    black,
                    depth + 0.15,
                );
            }
        }

        for (series, label) in MAC_GRAPH_LABELS.into_iter().enumerate() {
            push_dialog_button(
                solids,
                graph_series_checkbox_rect(rect, series, true),
                label,
                self.graph_series_visible[series],
                depth + 0.2,
            );
        }
        for (index, (scale, label)) in GraphScale::ALL
            .into_iter()
            .zip(MAC_GRAPH_SCALE_LABELS)
            .enumerate()
        {
            push_dialog_button(
                solids,
                graph_scale_rect(rect, index, true),
                label,
                self.graph_scale == scale,
                depth + 0.2,
            );
        }
    }

    pub(super) fn push_industry_panel(
        &self,
        renderer: Option<&Renderer<'_>>,
        rect: FloatRect,
        solids: &mut Vec<UiSolid>,
        images: &mut Vec<UiImage>,
        depth: f32,
    ) {
        if self.engine_fidelity.uses_win95() {
            self.push_win95_industry_panel(renderer, rect, solids, images, depth);
        } else {
            self.push_mac_industry_panel(renderer, rect, solids, images, depth);
        }
    }

    /// Mac CODE 15 `initIndW` frame plus CODE 11 `DrawInd`.
    fn push_mac_industry_panel(
        &self,
        renderer: Option<&Renderer<'_>>,
        rect: FloatRect,
        solids: &mut Vec<UiSolid>,
        images: &mut Vec<UiImage>,
        depth: f32,
    ) {
        let to_rect = |r| industry_window_rect(rect, r, true);
        let unit = to_rect((0, 0, 1, 1));
        let (sx, sy) = (unit.w, unit.h);
        let baseline = 7.0 * CITY_INFO_UI_SCALE;
        let text = |solids: &mut Vec<UiSolid>, label: &str, x: f32, y: f32, color| {
            let x = unit.x + x * sx;
            let y = unit.y + y * sy - baseline;
            ui::push_pixel_text(solids, label, x, y, CITY_INFO_UI_SCALE, color, depth + 0.3);
        };
        let width = |label: &str| ui::pixel_text_width(label, CITY_INFO_UI_SCALE) / sx;
        let blue = [0.0, 0.0, 0.5, 1.0];
        let black = [0.0, 0.0, 0.0, 1.0];
        let (_, t, r, b) = MAC_INDUSTRY_GRAPH;

        push_ui_rect(
            solids,
            to_rect((0, 0, 160, 194)),
            [0.62, 0.62, 0.62, 1.0],
            depth,
        );
        let graph = to_rect(MAC_INDUSTRY_GRAPH);
        push_ui_rect(solids, graph, [0.73, 0.73, 0.73, 1.0], depth + 0.05);
        push_ui_bevel(solids, graph, 1.0, true, depth + 0.1);

        if let Some((atlas, [src_x, src_y, src_w, src_h])) = renderer.and_then(|renderer| {
            let atlas = renderer.mac_industry_picture_atlas()?;
            let frame =
                renderer.sprite_frame_rect(atlas, crate::assets::MAC_INDUSTRY_PICTURE_ID)?;
            Some((atlas, frame))
        }) {
            images.push(UiImage {
                atlas,
                src_x,
                src_y,
                src_w,
                src_h,
                x: unit.x + 70.0 * sx,
                y: unit.y + 17.0 * sy,
                w: src_w as f32 * sx,
                h: src_h as f32 * sy,
                depth: depth + 0.15,
                tint: [1.0; 4],
            });
        }

        let title = "City Industry";
        text(solids, title, (160.0 - width(title)) * 0.5, 11.0, blue);
        for (index, name) in INDUSTRY_LABELS.iter().enumerate() {
            let y = 29 + 14 * index as i32;
            text(solids, name, 2.0, y as f32, blue);
            let start = (3.0 + width(name)).ceil() as i32;
            if start <= MAC_INDUSTRY_LEADER_RIGHT {
                let line = to_rect((start, y - 4, MAC_INDUSTRY_LEADER_RIGHT + 1, y - 3));
                push_ui_rect(solids, line, blue, depth + 0.2);
            }
        }

        let mode = self.industry_window_mode;
        let rows = mac_industry_stats_for_city(&self.city);
        let (values, max) = win95_industry_window_values(&rows, mode);
        for (_, bar_px) in mac_industry_window_bars(&values, max) {
            let bar = to_rect(bar_px);
            push_ui_rect(solids, bar, [0.0, 0.0, 0.5, 1.0], depth + 0.2);
            let inner = FloatRect {
                x: bar.x + sx,
                y: bar.y + sy,
                w: (bar.w - 2.0 * sx).max(0.0),
                h: (bar.h - 2.0 * sy).max(0.0),
            };
            push_ui_rect(solids, inner, [0.0, 0.0, 0.75, 1.0], depth + 0.25);
        }
        if mode == 1 {
            let city_tax = tax_rate_for_city(&self.city, 2).min(i32::MAX as u32) as i32;
            let x = mac_industry_window_tax_line_x(city_tax, max);
            for y in (t..b - 1).filter(|y| (x + y) % 2 == 0) {
                push_ui_rect(solids, to_rect((x, y, x + 1, y + 1)), black, depth + 0.3);
            }
            for (index, row) in rows.iter().enumerate() {
                let label = format!("{}%", row.tax as i16);
                let y = t + 14 * index as i32 + 10;
                text(solids, &label, r as f32 - width(&label), y as f32, black);
            }
        }

        for (index, label) in WIN95_INDUSTRY_MODES.into_iter().enumerate() {
            push_dialog_button(
                solids,
                industry_mode_rect(rect, index as u8, true),
                label,
                index == usize::from(mode),
                depth + 0.2,
            );
        }
    }

    /// Spin editors under the open Win95 BOOK list: Property Taxes (120),
    /// Education (125) and Transit (126).
    pub(super) fn win95_book_funding(&self) -> Vec<(&'static str, i32)> {
        if self.engine_fidelity.uses_win95()
            && self.budget_book_open == Some(budget_window::Win95BudgetBook::Taxes)
        {
            ["Res%", "Com%", "Ind%"]
                .into_iter()
                .enumerate()
                .map(|(tax_index, label)| {
                    let value = tax_rate_misc_offset_for_city(&self.city, tax_index)
                        .and_then(|offset| self.city.budget_misc_u32_at(offset))
                        .unwrap_or(DEFAULT_TAX_RATE) as i32;
                    (label, value)
                })
                .collect()
        } else {
            let (labels, first): (&[&'static str], usize) = match self.budget_book_open {
                Some(budget_window::Win95BudgetBook::Education)
                    if self.engine_fidelity.uses_win95() =>
                {
                    (&["Schools", "Colleges"], 3)
                }
                Some(budget_window::Win95BudgetBook::Transit)
                    if self.engine_fidelity.uses_win95() =>
                {
                    (&["Road", "Hiway", "Bridge", "Rail", "Subway", "Tunnel"], 5)
                }
                _ => (&[], 0),
            };
            labels
                .iter()
                .enumerate()
                .map(|(slot, label)| {
                    let value =
                        budget_service_funding_misc_offset_for_city(&self.city, first + slot)
                            .and_then(|offset| self.city.budget_misc_u32_at(offset))
                            .unwrap_or(0) as i32;
                    (*label, value)
                })
                .collect()
        }
    }

    pub(super) fn push_budget_panel(
        &self,
        renderer: Option<&Renderer<'_>>,
        rect: FloatRect,
        solids: &mut Vec<UiSolid>,
        images: &mut Vec<UiImage>,
        depth: f32,
    ) {
        let bonds = outstanding_bond_count_for_city(&self.city);
        let bond_score = if self.engine_fidelity.uses_win95() {
            pe_bond_city_value_ratio_score_would_41e580(&self.city)
        } else {
            mac_bond_city_value_ratio_3a714(mac_city_value_total_3a714(&self.city), bonds)
                .unwrap_or(u32::MAX)
                .min(6) as u16
        };
        let entries = budget_window::entries_for_city_for_month(
            &self.city,
            self.engine_fidelity,
            self.game_clock.month(),
            self.mac_loop_scheduler.january_budget_review_pending
                || budget_window::budget_year_end_flag_set(&self.city, self.engine_fidelity),
        );
        let date = self.game_clock.status_line();
        budget_window::draw(
            rect,
            &budget_window::Content {
                city: &self.city.name,
                date: &date,
                funds: i64::from(self.city.city_funds()),
                bonds,
                rating: pe_bond_credit_rating_caption_4e6a78(bond_score),
                auto_budget: auto_budget_enabled_for_engine(&self.city, self.engine_fidelity),
                can_issue: self.budget_bond_action_enabled(true),
                can_repay: self.budget_bond_action_enabled(false),
                entries: &entries,
                font_atlas: renderer
                    .and_then(|r| r.atlas_for_sprite(crate::newspaper_font::ATLAS_ID)),
                dark_appearance: renderer.is_some_and(|r| r.dark_appearance()),
                mac_layout: !self.engine_fidelity.uses_win95(),
                bond_book: (self.engine_fidelity.uses_win95()
                    && self.budget_book_open == Some(budget_window::Win95BudgetBook::Bonds))
                .then(|| {
                    win95_bond_book_rows(&self.city, pe_budget_month_index(self.game_clock.month()))
                }),
                loan_book: (self.engine_fidelity.uses_win95()
                    && self.budget_book_open == Some(budget_window::Win95BudgetBook::Loan))
                .then(|| win95_loan_rating(&self.city)),
                book_funding: self.win95_book_funding(),
                advice: match self.budget_book_open {
                    Some(budget_window::Win95BudgetBook::Advice { message, .. })
                        if self.engine_fidelity.uses_win95() =>
                    {
                        Some(super::advisor::PE_ADVICE_STRINGS[usize::from(message).min(32)])
                    }
                    _ => None,
                },
                service_book: self
                    .budget_book_open
                    .filter(|_| self.engine_fidelity.uses_win95())
                    .and_then(|book| {
                        let service = match book {
                            budget_window::Win95BudgetBook::Police => 0,
                            budget_window::Win95BudgetBook::Fire => 1,
                            budget_window::Win95BudgetBook::Health => 2,
                            _ => return None,
                        };
                        Some((
                            book,
                            win95_service_book_rows(
                                &self.city,
                                service,
                                pe_budget_month_index(self.game_clock.month()),
                            ),
                        ))
                    }),
                table_book: self
                    .budget_book_open
                    .filter(|_| self.engine_fidelity.uses_win95())
                    .and_then(|book| {
                        let month = pe_budget_month_index(self.game_clock.month());
                        let name = |month: usize| {
                            [
                                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep",
                                "Oct", "Nov", "Dec",
                            ][month.min(11)]
                            .to_owned()
                        };
                        match book {
                            budget_window::Win95BudgetBook::Taxes => Some((
                                book,
                                win95_tax_book_rows(&self.city, month)
                                    .iter()
                                    .map(|row| {
                                        let mut cells = vec![name(row.month)];
                                        for sector in 0..3 {
                                            cells.push(format!("{}%", row.rates[sector]));
                                            cells.push(row.revenue[sector].to_string());
                                        }
                                        cells.push(row.total.to_string());
                                        cells
                                    })
                                    .collect(),
                            )),
                            budget_window::Win95BudgetBook::Education => Some((
                                book,
                                win95_education_book_rows(&self.city, month)
                                    .iter()
                                    .map(|row| {
                                        vec![
                                            name(row.month),
                                            row.school_count.to_string(),
                                            format!("{}%", row.school_funding),
                                            row.school_cost.to_string(),
                                            row.college_count.to_string(),
                                            format!("{}%", row.college_funding),
                                            row.college_cost.to_string(),
                                            row.total.to_string(),
                                        ]
                                    })
                                    .collect(),
                            )),
                            budget_window::Win95BudgetBook::Transit => Some((
                                book,
                                win95_transit_book_rows(&self.city, month)
                                    .iter()
                                    .map(|row| {
                                        let mut cells = vec![name(row.month)];
                                        cells.extend(row.costs.iter().map(|c| c.to_string()));
                                        cells.push(row.total.to_string());
                                        cells
                                    })
                                    .collect(),
                            )),
                            _ => None,
                        }
                    }),
                bond_book_month: {
                    let month = pe_budget_month_index(self.game_clock.month());
                    // `0x41ef5c` highlights only while the year-end flag is clear;
                    // the bonds list (`0x41b18d`) highlights unconditionally.
                    let year_end = self.city.misc_u32_at(MISC_YEAR_END_OFFSET).unwrap_or(0) != 0;
                    if year_end
                        && self.budget_book_open != Some(budget_window::Win95BudgetBook::Bonds)
                    {
                        usize::MAX
                    } else {
                        month
                    }
                },
            },
            solids,
            images,
            depth,
        );
    }

    /// Win95 DIALOG 119 (`0x4194b0` refresh, `0x419680` toggle).
    fn push_win95_ordinances_panel(&self, rect: FloatRect, solids: &mut Vec<UiSolid>, depth: f32) {
        let black = [0.0, 0.0, 0.0, 1.0];
        let scale = 2.0;
        let book = win95_ordinance_book(&self.city, pe_budget_month_index(self.game_clock.month()));
        let flags = ordinance_flags_for_city_with_fidelity(&self.city, self.engine_fidelity);
        push_ui_rect(solids, rect, [0.75, 0.75, 0.75, 1.0], depth);
        push_ui_bevel(solids, rect, 3.0, false, depth + 0.1);
        let edit = |solids: &mut Vec<UiSolid>, field: FloatRect, text: &str, z: f32| {
            push_ui_rect(solids, field, [1.0, 1.0, 1.0, 1.0], z);
            push_ui_bevel(solids, field, 2.0, true, z + 0.1);
            let width = ui::pixel_text_width(text, scale);
            ui::push_pixel_text(
                solids,
                text,
                field.x + field.w - width - 4.0,
                field.y + (field.h - 7.0 * scale) * 0.5,
                scale,
                black,
                z + 0.2,
            );
        };
        for (group, title) in [
            "Finance",
            "Safety & Health",
            "Education",
            "Promotional",
            "Other",
        ]
        .into_iter()
        .enumerate()
        {
            let frame = win95_ordinance_group_frame(rect, group);
            push_ui_bevel(solids, frame, 1.0, true, depth + 0.2);
            ui::push_pixel_text(
                solids,
                title,
                frame.x + 8.0,
                frame.y - 7.0,
                scale,
                black,
                depth + 0.4,
            );
            let (label, field) = win95_ordinance_group_total_rects(rect, group);
            ui::push_pixel_text(
                solids,
                title,
                label.x,
                label.y + 2.0,
                scale,
                black,
                depth + 0.4,
            );
            edit(solids, field, &book.groups[group].to_string(), depth + 0.3);
        }
        ui::push_pixel_text(
            solids,
            "Estimated Annual Cost",
            win95_ordinance_estimated_header_rect(rect).x,
            win95_ordinance_estimated_header_rect(rect).y,
            scale,
            black,
            depth + 0.4,
        );
        for (index, ordinance) in ORDINANCE_CHOICES.iter().enumerate() {
            let label = win95_ordinance_label_rect(rect, index);
            ui::push_pixel_text(
                solids,
                ordinance.label,
                label.x,
                label.y,
                scale,
                black,
                depth + 0.4,
            );
            let checkbox = win95_ordinance_checkbox_rect(rect, index);
            let enabled = (flags & (1 << ordinance.bit)) != 0;
            push_ui_rect(solids, checkbox, [1.0, 1.0, 1.0, 1.0], depth + 0.2);
            push_ui_bevel(solids, checkbox, 2.0, true, depth + 0.3);
            if enabled {
                push_ui_rect(
                    solids,
                    FloatRect {
                        x: checkbox.x + 3.0,
                        y: checkbox.y + 3.0,
                        w: checkbox.w - 6.0,
                        h: checkbox.h - 6.0,
                    },
                    black,
                    depth + 0.45,
                );
            }
            // Enabled ordinances show `raw / 75`; a toggled-off one shows `0`, and
            // one that has been off since the dialog opened stays blank.
            let text = match book.costs[index] {
                Some(cost) => cost.to_string(),
                None if self.win95_ordinance_touched & (1 << index) != 0 => "0".to_owned(),
                None => String::new(),
            };
            edit(
                solids,
                win95_ordinance_cost_rect(rect, index),
                &text,
                depth + 0.3,
            );
        }
        let [ytd_label, ytd, est_label, est] = win95_ordinance_total_rects(rect);
        for (label, text) in [(ytd_label, "YTD Total $"), (est_label, "Estimated Total $")] {
            let width = ui::pixel_text_width(text, scale);
            ui::push_pixel_text(
                solids,
                text,
                label.x + label.w - width,
                label.y + 2.0,
                scale,
                black,
                depth + 0.4,
            );
        }
        edit(solids, ytd, &book.year_to_date.to_string(), depth + 0.3);
        edit(solids, est, &book.estimated.to_string(), depth + 0.3);
        push_dialog_button(
            solids,
            win95_ordinance_ok_rect(rect),
            "OK",
            false,
            depth + 0.2,
        );
    }

    /// Mac CODE 11 `Ordinanc` / `DrawOrdi` (`0x1256..0x1dd8`): 356x320 port with
    /// seven raised `#9f9f9f` panels, 20 sunken label/cost boxes, 15x15 checkboxes,
    /// `Estimated Annual Cost` summary, `YTD Total$` / `EST Total$` bar, and `Done`.
    fn push_mac_ordinances_panel(&self, rect: FloatRect, solids: &mut Vec<UiSolid>, depth: f32) {
        let black = [0.0, 0.0, 0.0, 1.0];
        let white = [1.0, 1.0, 1.0, 1.0];
        let panel_gray = [0x9f as f32 / 255.0; 3];
        let panel_fill = [panel_gray[0], panel_gray[1], panel_gray[2], 1.0];
        let unit = rect.w / 356.0;
        let text_scale = (unit * 0.95).max(1.0);
        let title_scale = (unit * 1.1).max(1.0);
        let glyph_h = 5.0 * text_scale;
        let title_h = 5.0 * title_scale;
        let year_end = self.mac_loop_scheduler.january_budget_review_pending
            || budget_window::budget_year_end_flag_set(&self.city, EngineFidelity::Mac68k);
        let book = mac_ordinance_book(
            &self.city,
            pe_budget_month_index(self.game_clock.month()),
            year_end,
        );
        let flags = ordinance_flags_for_city_with_fidelity(&self.city, self.engine_fidelity);

        push_ui_rect(solids, rect, panel_fill, depth);
        for panel in 0..7 {
            let area = mac_ordinance_panel_rect(rect, panel);
            push_ui_rect(solids, area, panel_fill, depth + 0.05);
            push_ui_bevel(solids, area, (2.0 * unit).max(1.0), false, depth + 0.1);
        }

        let sunken = |solids: &mut Vec<UiSolid>, field: FloatRect, z: f32| {
            push_ui_rect(solids, field, white, z);
            push_ui_bevel(solids, field, (1.0 * unit).max(1.0), true, z + 0.05);
        };
        let right_text = |solids: &mut Vec<UiSolid>, field: FloatRect, text: &str, z: f32| {
            if text.is_empty() {
                return;
            }
            let width = ui::pixel_text_width(text, text_scale);
            ui::push_pixel_text_preserving_case(
                solids,
                text,
                field.x + field.w - width - 2.0 * unit,
                field.y + (field.h - glyph_h) * 0.5,
                text_scale,
                black,
                z,
            );
        };
        let left_text = |solids: &mut Vec<UiSolid>, field: FloatRect, text: &str, z: f32| {
            ui::push_pixel_text_preserving_case(
                solids,
                text,
                field.x + 4.0 * unit,
                field.y + (field.h - glyph_h) * 0.5,
                text_scale,
                black,
                z,
            );
        };

        let group_titles = [
            "Finance",
            "Safety & Health",
            "Education",
            "Promotional",
            "Other",
        ];
        for (group, title) in group_titles.into_iter().enumerate() {
            let title_box = mac_ordinance_group_title_rect(rect, group);
            sunken(solids, title_box, depth + 0.2);
            let width = ui::pixel_text_width(title, title_scale);
            ui::push_pixel_text_preserving_case(
                solids,
                title,
                title_box.x + (title_box.w - width) * 0.5,
                title_box.y + (title_box.h - title_h) * 0.5,
                title_scale,
                black,
                depth + 0.35,
            );

            let (summary_label, summary_total) = mac_ordinance_summary_rects(rect, group);
            sunken(solids, summary_label, depth + 0.2);
            left_text(solids, summary_label, title, depth + 0.35);
            sunken(solids, summary_total, depth + 0.2);
            right_text(
                solids,
                summary_total,
                &mac_draw_budget_amount(book.groups[group]),
                depth + 0.35,
            );
        }

        // Heading above summary rows (`STRS 0x35b2`, `(186, 211)` baseline).
        let (first_summary_label, _) = mac_ordinance_summary_rects(rect, 0);
        ui::push_pixel_text_preserving_case(
            solids,
            "Estimated Annual Cost",
            first_summary_label.x + 2.0 * unit,
            first_summary_label.y - 4.0 * unit - glyph_h,
            text_scale,
            black,
            depth + 0.35,
        );

        for (index, ordinance) in ORDINANCE_CHOICES.iter().enumerate() {
            let label_box = mac_ordinance_label_rect(rect, index);
            sunken(solids, label_box, depth + 0.2);
            left_text(solids, label_box, ordinance.label_for(true), depth + 0.35);

            let checkbox = mac_ordinance_checkbox_rect(rect, index);
            let enabled = (flags & (1 << ordinance.bit)) != 0;
            // Mac draws PICT 303 and inverts the 15x15 rect (`0x402`) when enabled.
            push_ui_rect(
                solids,
                checkbox,
                if enabled { black } else { white },
                depth + 0.2,
            );
            push_ui_bevel(
                solids,
                checkbox,
                (1.5 * unit).max(1.0),
                enabled,
                depth + 0.3,
            );
            if enabled {
                push_ui_rect(
                    solids,
                    FloatRect {
                        x: checkbox.x + 4.0 * unit,
                        y: checkbox.y + 4.0 * unit,
                        w: (checkbox.w - 8.0 * unit).max(2.0),
                        h: (checkbox.h - 8.0 * unit).max(2.0),
                    },
                    white,
                    depth + 0.4,
                );
            }

            let cost_box = mac_ordinance_cost_rect(rect, index);
            sunken(solids, cost_box, depth + 0.2);
            // Unlike Win95, Mac leaves disabled cost boxes blank (`EraseRect`).
            if let Some(cost) = book.costs[index] {
                right_text(
                    solids,
                    cost_box,
                    &mac_draw_budget_amount(cost),
                    depth + 0.35,
                );
            }
        }

        let ytd_box = mac_ordinance_ytd_rect(rect);
        let est_box = mac_ordinance_est_rect(rect);
        for (label, field, value) in [
            ("YTD Total$", ytd_box, book.year_to_date),
            ("EST Total$", est_box, book.estimated),
        ] {
            let width = ui::pixel_text_width(label, text_scale);
            ui::push_pixel_text_preserving_case(
                solids,
                label,
                field.x - 4.0 * unit - width,
                field.y + (field.h - glyph_h) * 0.5,
                text_scale,
                black,
                depth + 0.35,
            );
            sunken(solids, field, depth + 0.2);
            right_text(solids, field, &mac_draw_budget_amount(value), depth + 0.35);
        }

        push_dialog_button(
            solids,
            mac_ordinance_done_rect(rect),
            "Done",
            false,
            depth + 0.2,
        );
    }

    pub(super) fn push_help_panel(&self, rect: FloatRect, solids: &mut Vec<UiSolid>, depth: f32) {
        if self.engine_fidelity.uses_win95() {
            win95_help::push_panel(
                self.help_context_selector,
                &self.win95_help_find_query,
                rect,
                solids,
                depth,
            );
            return;
        }
        let context_topic = self.help_context_selector.and_then(|selector| {
            budget_window::mac_budget_help_topic(selector)
                .map(|(title, body)| ("Budget topic", title, body))
                .or_else(|| {
                    mac_ordinance_help_topic(selector)
                        .map(|(title, body)| ("Ordinance topic", title, body))
                })
                .or_else(|| {
                    graph_window::mac_graph_help_topic(selector)
                        .map(|(title, body)| ("Graph topic", title, body))
                })
                .or_else(|| {
                    industry::mac_industry_help_topic(selector)
                        .map(|(title, body)| ("Industry topic", title, body))
                })
        });
        let panel = if context_topic.is_some() {
            FloatRect {
                x: rect.x + 36.0,
                y: rect.y + 48.0,
                w: rect.w - 72.0,
                h: rect.h - 96.0,
            }
        } else {
            FloatRect {
                x: rect.x + 72.0,
                y: rect.y + 96.0,
                w: rect.w - 144.0,
                h: rect.h - 180.0,
            }
        };
        push_ui_rect(solids, panel, [0.72, 0.72, 0.72, 1.0], depth);
        push_ui_bevel(solids, panel, 3.0, false, depth + 0.1);
        if let Some((heading, title, description)) = context_topic {
            push_info_text(
                solids,
                heading,
                title,
                panel.x + 36.0,
                panel.y + 30.0,
                depth + 0.2,
            );
            let body_scale = 1.25;
            let max_chars = ((panel.w - 72.0) / (6.0 * body_scale)).max(1.0) as usize;
            let mut y = panel.y + 70.0;
            for line in wrap_dialog_text(description, max_chars) {
                ui::push_pixel_text(
                    solids,
                    &line,
                    panel.x + 36.0,
                    y,
                    body_scale,
                    [0.0, 0.0, 0.0, 1.0],
                    depth + 0.2,
                );
                y += 18.0 * body_scale;
            }
            return;
        }
        let mode = match self.mode {
            AppMode::CityView => "City View",
            AppMode::EditNewMap => "Edit Map",
        };
        let rows = [
            ("City", self.city.name.as_str()),
            ("Mode", mode),
            ("Selected Tool", self.tool.label()),
            ("Simulation Speed", self.traffic.speed().label()),
        ];
        let mut y = panel.y + 48.0;
        for (label, value) in rows {
            push_info_text(solids, label, value, panel.x + 36.0, y, depth + 0.2);
            y += 54.0;
        }
    }

    pub(super) fn push_scenario_panel(
        &self,
        rect: FloatRect,
        solids: &mut Vec<UiSolid>,
        depth: f32,
    ) {
        let panel = FloatRect {
            x: rect.x + 36.0,
            y: rect.y + 66.0,
            w: rect.w - 72.0,
            h: rect.h - 126.0,
        };
        push_ui_rect(solids, panel, [0.74, 0.74, 0.72, 1.0], depth);
        push_ui_bevel(solids, panel, 3.0, true, depth + 0.1);

        let title = city_display_name(&self.city);
        ui::push_pixel_text(
            solids,
            &title,
            panel.x + (panel.w - ui::pixel_text_width(&title, 2.5)) * 0.5,
            panel.y + 18.0,
            2.5,
            [0.0, 0.0, 0.0, 1.0],
            depth + 0.2,
        );

        let briefing_rect = FloatRect {
            x: panel.x + 22.0,
            y: panel.y + 54.0,
            w: panel.w - 44.0,
            h: 130.0,
        };
        push_ui_rect(solids, briefing_rect, [0.68, 0.68, 0.66, 1.0], depth + 0.1);
        push_ui_bevel(solids, briefing_rect, 2.0, false, depth + 0.2);
        let scenario_text = scenario_text_for_city(&self.city);
        let briefing = scenario_text
            .extended
            .as_deref()
            .or(scenario_text.selection.as_deref())
            .unwrap_or("No scenario briefing text found.");
        let mut y = briefing_rect.y + 16.0;
        for line in wrap_dialog_text(briefing, 76).into_iter().take(5) {
            ui::push_pixel_text(
                solids,
                &line,
                briefing_rect.x + 16.0,
                y,
                2.0,
                [0.0, 0.0, 0.0, 1.0],
                depth + 0.3,
            );
            y += 20.0;
        }

        let goals_rect = FloatRect {
            x: panel.x + 22.0,
            y: briefing_rect.y + briefing_rect.h + 18.0,
            w: panel.w - 44.0,
            h: panel.y + panel.h - briefing_rect.y - briefing_rect.h - 40.0,
        };
        push_ui_rect(solids, goals_rect, [0.68, 0.68, 0.66, 1.0], depth + 0.1);
        push_ui_bevel(solids, goals_rect, 2.0, false, depth + 0.2);
        ui::push_pixel_text(
            solids,
            "Goals",
            goals_rect.x + 16.0,
            goals_rect.y + 14.0,
            2.5,
            [0.0, 0.0, 0.0, 1.0],
            depth + 0.3,
        );
        let goal_lines = scenario_goals_for_city(&self.city)
            .map(|goals| {
                scenario_goal_lines_with_entry_seed(
                    &self.city,
                    goals,
                    self.scenario_deadline_base_clock(),
                    self.game_clock,
                    self.engine_fidelity,
                    self.pe_process_crt.seed(),
                )
            })
            .unwrap_or_else(|| vec!["No scenario goal data found.".to_owned()]);
        let mut y = goals_rect.y + 46.0;
        for line in goal_lines.into_iter().take(10) {
            ui::push_pixel_text(
                solids,
                &line,
                goals_rect.x + 18.0,
                y,
                2.0,
                [0.0, 0.0, 0.0, 1.0],
                depth + 0.3,
            );
            y += 22.0;
        }
    }

    pub(super) fn push_newspaper_panel(
        &self,
        renderer: Option<&Renderer<'_>>,
        rect: FloatRect,
        solids: &mut Vec<UiSolid>,
        images: &mut Vec<UiImage>,
        depth: f32,
        edition: NewspaperEdition,
    ) {
        let population = self.live_population_stats_for_fidelity();
        let services =
            ServiceStatus::for_city_with_entry_seed(&self.city, self.pe_process_crt.seed());
        let active_disaster_tiles = active_disaster_tiles_for_city(&self.city).len();
        let available_rewards = self.active_reward_mask();
        let pe_story = if matches!(
            edition,
            NewspaperEdition::Founding
                | NewspaperEdition::MacDisaster
                | NewspaperEdition::MacStandard
                | NewspaperEdition::MacStoryWindow
        ) {
            None
        } else {
            pe_top_newspaper_story_for_city(&self.city)
        };
        let headline = match pe_story {
            Some((PE_NEWSPAPER_STORY_POWER_PLANT_AGING, param)) => {
                pe_power_plant_aging_headline(edition, param)
            }
            Some((PE_NEWSPAPER_STORY_FUND_EDUCATION, _)) => pe_fund_education_headline(edition),
            Some((PE_NEWSPAPER_STORY_PRISON_OVERCROWDED, _)) => {
                pe_prison_overcrowded_headline(edition)
            }
            Some((PE_NEWSPAPER_STORY_BRIDGE_COLLAPSE, _)) => pe_bridge_collapse_headline(edition),
            Some((story_id, _)) if pe_disaster_end_summary_label(story_id).is_some() => {
                pe_disaster_end_summary_headline(edition, story_id)
            }
            Some((story_id, _)) if pe_health_amenities_newspaper_label(story_id).is_some() => {
                pe_health_amenities_newspaper_headline(edition, story_id)
            }
            _ => edition.headline(&services, active_disaster_tiles, available_rewards),
        };
        let headline = self
            .pe_newspaper_paint
            .as_ref()
            .map(|paint| crate::win95_oem::decode_oem(&paint.lead.headline))
            .unwrap_or(headline);
        let headline = if edition.is_mac() {
            self.mac_newspaper.headline.clone().unwrap_or_else(|| {
                if edition == NewspaperEdition::MacDisaster
                    && self.city.mac_state_misc_u32_at(0x1044) == Some(1)
                {
                    format!("Fire in {}", self.city.name)
                } else {
                    headline
                }
            })
        } else {
            headline
        };
        let story = match pe_story {
            Some((PE_NEWSPAPER_STORY_POWER_PLANT_AGING, param)) => {
                pe_power_plant_aging_story(&self.city.name, param)
            }
            Some((PE_NEWSPAPER_STORY_FUND_EDUCATION, _)) => {
                pe_fund_education_story(&self.city.name)
            }
            Some((PE_NEWSPAPER_STORY_PRISON_OVERCROWDED, _)) => {
                pe_prison_overcrowded_story(&self.city.name)
            }
            Some((PE_NEWSPAPER_STORY_BRIDGE_COLLAPSE, _)) => {
                pe_bridge_collapse_story(&self.city.name)
            }
            Some((story_id, _)) if pe_disaster_end_summary_label(story_id).is_some() => {
                pe_disaster_end_summary_story(&self.city.name, story_id)
            }
            Some((story_id, _)) if pe_health_amenities_newspaper_label(story_id).is_some() => {
                pe_health_amenities_newspaper_story(&self.city.name, story_id)
            }
            _ => edition.story(
                &self.city.name,
                &population,
                active_disaster_tiles,
                available_rewards,
            ),
        };

        let story = if edition.is_mac() {
            self.mac_newspaper.article.clone().unwrap_or(story)
        } else {
            story
        };

        let masthead = if edition.is_mac() {
            let page = if matches!(
                edition,
                NewspaperEdition::MacStandard | NewspaperEdition::MacStoryWindow
            ) {
                self.city
                    .mac_state_misc_u32_at(MISC_NEWSPAPER_CHOICE_OFFSET)
                    .unwrap_or(0) as u16 as usize
            } else {
                0
            };
            // CODE 7 indexes this name table through the saved paper row.
            let row = self
                .city
                .mac_state_misc_u32_at(0x0e50 + page.saturating_mul(20))
                .unwrap_or(0) as u8 as usize;
            crate::menu_model::MAC_PAPER_NAMES.get(row).map_or_else(
                || edition.masthead(&self.city.name, 0),
                |name| format!("{} {name}", self.city.name),
            )
        } else if self.pe_newspaper_paint.is_some() {
            let paper = if edition == NewspaperEdition::Founding {
                0
            } else {
                newspaper_choice_for_city(&self.city) as usize
            };
            pe_newspaper_masthead(&self.city, paper)
                .unwrap_or_else(|| edition.masthead(&self.city.name, paper as u32))
        } else if edition == NewspaperEdition::Founding {
            edition.masthead(&self.city.name, 0)
        } else {
            NewspaperEdition::Courier
                .masthead(&self.city.name, newspaper_choice_for_city(&self.city))
        };
        let connection = |served: u32, demand: u32| {
            if demand == 0 {
                "No current demand".to_owned()
            } else {
                format!(
                    "{}% connected",
                    (u64::from(served) * 100 / u64::from(demand)).min(100)
                )
            }
        };
        let statistics = [
            ("Population", format_number(population.total_population)),
            (
                "City treasury",
                format!("${}", format_signed_number(self.city.city_funds())),
            ),
            (
                "Water service",
                connection(services.water.served, services.water.demand),
            ),
            (
                "Power service",
                connection(services.power.served, services.power.demand),
            ),
        ];
        let weather = super::weather::weather_status_label(&self.city);
        let picture_base = if !edition.is_mac() && self.pe_newspaper_paint.is_some() {
            crate::assets::WIN95_NEWSPAPER_PICTURE_BASE
        } else {
            crate::assets::NEWSPAPER_PICTURE_BASE
        };
        let picture_id = picture_base
            + self
                .mac_newspaper
                .paint
                .as_ref()
                .filter(|_| edition.is_mac())
                .map_or_else(
                    || {
                        self.pe_newspaper_paint.as_ref().map_or_else(
                            || newspaper::picture_for_headline(&headline).0,
                            |paint| u32::from(paint.lead.picture),
                        )
                    },
                    |paint| u32::from(paint.lead.picture_id),
                );
        let picture = renderer.and_then(|renderer| {
            renderer.atlas_for_sprite(picture_id).and_then(|atlas| {
                renderer
                    .sprite_frame_rect(atlas, picture_id)
                    .map(|frame| (atlas, frame))
            })
        });
        let date = self.game_clock.status_line();
        let edition_label = match edition {
            NewspaperEdition::Founding => "FOUNDING EDITION",
            NewspaperEdition::Extra => "SPECIAL EXTRA EDITION",
            NewspaperEdition::Subscription => "DELIVERED TO YOUR CITY",
            NewspaperEdition::Courier => "THE DAILY EDITION",
            NewspaperEdition::MacStandard => "THE DAILY EDITION",
            NewspaperEdition::MacStoryWindow => "CITY NEWS",
            NewspaperEdition::MacDisaster => "DISASTER REPORT",
        };
        if let Some(paint) = self
            .mac_newspaper
            .paint
            .as_ref()
            .filter(|_| edition.is_mac())
        {
            newspaper::draw_mac_paper(
                rect,
                paint,
                &masthead,
                &date,
                picture,
                renderer.and_then(|renderer| {
                    renderer.atlas_for_sprite(crate::newspaper_font::ATLAS_ID)
                }),
                solids,
                images,
                depth,
            );
        } else if let Some(paint) = self
            .pe_newspaper_paint
            .as_ref()
            .filter(|_| !edition.is_mac())
        {
            let paper = if edition == NewspaperEdition::Founding {
                0
            } else {
                newspaper_choice_for_city(&self.city) as usize
            };
            let header = self.city.pe_newspaper_tables().and_then(|tables| {
                let wording = *tables.papers.get(paper.checked_mul(5)?.checked_add(2)?)? as u8;
                crate::win95_newspaper::pe_newspaper_header(
                    pe_city_founded_year(&self.city, self.game_clock),
                    self.city.city_age_days()?,
                    wording,
                )
            });
            let paper_date = header
                .as_ref()
                .map_or(date.as_str(), |value| value.0.as_str());
            let price = header
                .as_ref()
                .and_then(|value| crate::win95_newspaper::pe_newspaper_price(value.1));
            let tail_text = self.city.pe_newspaper_tables().and_then(|tables| {
                let offset = paper.checked_mul(5)?;
                let (weather_label, opinion_label) =
                    crate::win95_newspaper::pe_newspaper_tail_labels(
                        *tables.papers.get(offset + 4)? as u8,
                        *tables.papers.get(offset + 3)? as u8,
                    )?;
                let kind = *tables.papers.get(offset + 3)? as u8;
                let (counts, order) = self.city.pe_opinion_poll_results();
                Some(newspaper::PeTailText {
                    weather_label,
                    opinion_label,
                    weather_line: crate::win95_newspaper::pe_newspaper_weather_line(
                        self.city.pe_b_weather_heat,
                        self.city.pe_b_weather_wind,
                        self.city.pe_b_weather_humid,
                    ),
                    opinion_lines: crate::win95_newspaper::pe_newspaper_opinion_lines(
                        kind,
                        self.city.pe_mayor_approval(),
                        counts,
                        order,
                    ),
                })
            });
            newspaper::draw_pe_paper(
                rect,
                paint,
                &masthead,
                paper_date,
                price,
                tail_text.as_ref(),
                picture,
                renderer.and_then(|renderer| {
                    renderer.atlas_for_sprite(crate::newspaper_font::ATLAS_ID)
                }),
                solids,
                images,
                depth,
            );
        } else {
            newspaper::draw(
                rect,
                &newspaper::Content {
                    masthead: &masthead,
                    headline: &headline,
                    story: &story,
                    date: &date,
                    edition: edition_label,
                    weather,
                    statistics: &statistics,
                    picture,
                    font_atlas: renderer.and_then(|renderer| {
                        renderer.atlas_for_sprite(crate::newspaper_font::ATLAS_ID)
                    }),
                },
                solids,
                images,
                depth,
            );
        }
        if let Some(article) = self
            .pe_newspaper_article
            .as_ref()
            .filter(|_| !edition.is_mac())
        {
            newspaper::draw_pe_detail(
                rect,
                &article.headline,
                &article.body,
                article.scroll,
                renderer.and_then(|r| r.atlas_for_sprite(crate::newspaper_font::ATLAS_ID)),
                solids,
                images,
                depth + 1.0,
            );
        }
        if edition.is_mac() && self.mac_newspaper.detail_open {
            newspaper::draw_mac_detail(
                rect,
                &headline,
                &story,
                self.mac_newspaper.detail_scroll,
                renderer.and_then(|r| r.atlas_for_sprite(crate::newspaper_font::ATLAS_ID)),
                solids,
                images,
                depth + 1.0,
            );
        }
    }

    pub(super) fn city_info_dialog_action_enabled(&self, action: CityInfoDialogAction) -> bool {
        match action {
            CityInfoDialogAction::IssueBond => self.budget_bond_action_enabled(true),
            CityInfoDialogAction::RepayBond => self.budget_bond_action_enabled(false),
            CityInfoDialogAction::SelectRoadBridge(selector) => {
                self.city_info_dialog.is_some_and(|dialog| match dialog {
                    CityInfoDialog::RoadBridge { selector_mask, .. } => {
                        selector_mask & (1 << selector) != 0
                    }
                    _ => false,
                })
            }
            CityInfoDialogAction::SelectRailBridge => self
                .city_info_dialog
                .is_some_and(|dialog| matches!(dialog, CityInfoDialog::RailBridge { .. })),
            CityInfoDialogAction::SelectPowerBridge => self
                .city_info_dialog
                .is_some_and(|dialog| matches!(dialog, CityInfoDialog::PowerBridge { .. })),
            CityInfoDialogAction::SelectHighwayWaterBridge(selector) => {
                self.city_info_dialog.is_some_and(|dialog| match dialog {
                    CityInfoDialog::HighwayWaterBridge { candidate } => {
                        candidate.selector_mask & (1 << selector) != 0
                            && pe_highway_water_selector_cost_45c1e0(selector).is_some()
                    }
                    _ => false,
                })
            }
            _ => true,
        }
    }
}

/// Win95 `0x402e64` chooses a 128×64 row from `_neighbor.bmp`.
fn win95_neighbor_population_icon_row(population: u32, neighbor: bool) -> u8 {
    if population == 0 && neighbor {
        0
    } else if population < 2_000 {
        1
    } else if population < 10_000 {
        2
    } else if population < 50_000 {
        3
    } else if population < 100_000 {
        4
    } else {
        5
    }
}

/// PE `0x46c540` scales this logical frame with `MulDiv` and centers text
/// (`SetTextAlign(6)`); Mac CODE 11 `0x3db8` uses the same neighbor points.
const NEIGHBORS_FRAME: (f32, f32) = (204.0, 160.0);

/// Centered text blocks `(x, y, lines)` of the Neighbors window. Each city is
/// its name over its population, which `0x46ce20` / CODE 11 `0x414e` omit
/// when zero.
pub(super) fn neighbors_window_texts(city: &City, mac: bool) -> Vec<(f32, f32, Vec<String>)> {
    let block = |name: &str, population: u32| {
        let mut lines = vec![name.to_owned()];
        if population != 0 {
            lines.push(population.to_string());
        }
        lines
    };
    let city_y = if mac { 70.0 } else { 75.0 };
    let mut texts = vec![(
        100.0,
        city_y,
        block(&city.name, city.neighbors_window_city_population(mac)),
    )];
    let rotation = usize::from(city.rotation());
    for ((x, y), turn) in [
        ((40.0, 39.0), 2),
        ((160.0, 39.0), 3),
        ((160.0, 100.0), 0),
        ((40.0, 100.0), 1),
    ] {
        let index = (rotation + turn) & 3;
        texts.push((
            x,
            y,
            block(
                city.neighbor_name(index, mac).unwrap_or(""),
                city.neighbor_population(index, mac),
            ),
        ));
    }
    let national = city.pe_dw_national_population;
    texts.push(if mac {
        (
            100.0,
            133.0,
            block("SimNation", national.wrapping_mul(1000)),
        )
    } else {
        (100.0, 143.0, vec![format!("Nat. Pop: {national}000")])
    });
    texts
}

#[cfg(test)]
mod fiscal_notice_tests {
    use super::*;

    #[test]
    #[ignore = "requires the user's Chicago font and private Quadra screenshot"]
    fn mac_fiscal_notice_matches_quadras_pixels() {
        let bytes = std::fs::read(std::env::var_os("CITYGAME_MAC_CHICAGO_FONT").unwrap()).unwrap();
        let root =
            std::env::temp_dir().join(format!("citygame-mac-notice-font-{}", std::process::id()));
        let pack = root.join("pack");
        std::fs::create_dir_all(pack.join("catalog/mac-system")).unwrap();
        std::fs::write(pack.join("catalog/mac-system/chicago.bin"), bytes).unwrap();
        let settings = root.join("settings.json");
        std::fs::write(
            &settings,
            serde_json::json!({"schema_version": 1, "original_graphics": pack}).to_string(),
        )
        .unwrap();
        let profile = crate::asset_profile::AssetProfile::load_from(settings).unwrap();
        let mut state = super::super::tests::test_state(
            crate::city::City::new_blank("/tmp/mac-notice.sc2", "City").unwrap(),
        );
        state.engine_fidelity = crate::engine_fidelity::EngineFidelity::Mac68k;
        state.configure_original_newspaper_data(&profile);
        assert!(state.mac_system_font.is_some());
        state.open_mac_fiscal_crisis_notice();
        let image = std::fs::read(std::env::var_os("CITYGAME_MAC_FISCAL_PPM").unwrap()).unwrap();
        let parts: Vec<_> = image.splitn(4, |&b| b == b'\n').collect();
        assert_eq!(parts[0], b"P6");
        assert_eq!(parts[1], b"640 480");
        let mut solids = Vec::new();
        state.push_city_info_dialog(None, (640, 480), 1.0, &mut solids, &mut Vec::new());
        let mut srgb_solids = Vec::new();
        draw_mac_notice(
            &mut srgb_solids,
            (640, 480),
            state.mac_system_font.as_deref(),
            true,
            0.0,
            super::super::mac_loop_scheduler::MacNoticeText::FiscalCrisis,
        );
        for (solids, srgb) in [(solids, false), (srgb_solids, true)] {
            let mut actual = vec![0u8; 226 * 82];
            for solid in solids {
                let linear = solid.color[0];
                let encoded = if !srgb {
                    linear
                } else if linear <= 0.0031308 {
                    12.92 * linear
                } else {
                    1.055 * linear.powf(1.0 / 2.4) - 0.055
                };
                let shade = (encoded * 255.0).round() as u8;
                for y in (solid.y as i32)..((solid.y + solid.h) as i32) {
                    for x in (solid.x as i32)..((solid.x + solid.w) as i32) {
                        if (207..433).contains(&x) && (199..281).contains(&y) {
                            actual[(y as usize - 199) * 226 + (x as usize - 207)] = shade;
                        }
                    }
                }
            }
            let native = parts[3];
            let mut mismatch = 0;
            let mut first = Vec::new();
            for y in 199..281 {
                for x in 207..433 {
                    let expected = native[(y * 640 + x) * 3];
                    let got = actual[(y - 199) * 226 + x - 207];
                    if got != expected {
                        mismatch += 1;
                        if first.len() < 20 {
                            first.push((x, y, got, expected));
                        }
                    }
                }
            }
            assert_eq!(mismatch, 0, "srgb={srgb}, first mismatch {first:?}");
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod neighbors_window_tests {
    use super::*;

    #[test]
    fn neighbors_window_shows_native_names_populations_and_nation() {
        let mut city =
            City::new_blank("/tmp/sc2000-neighbors-window.sc2", "Riverton").expect("blank city");
        let rows = [(0, 0), (9, 1_234), (36, 50), (4, 7)];
        for (index, (name, population)) in rows.into_iter().enumerate() {
            let base = 0x06d8 + index * 16;
            city.set_misc_u32_at(base, name);
            city.set_misc_u32_at(base + 4, population);
            city.set_mac_state_misc_u32_at(base, name);
            city.set_mac_state_misc_u32_at(base + 4, population);
        }
        city.set_pe_dw_city_population(9_000);
        city.set_mac_state_misc_u32_at(0x102c, 8_000);
        // The arcology slot is shared by both engines.
        city.set_mac_state_misc_u32_at(0x1020, 300);
        city.pe_dw_national_population = 42;
        let lines = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();

        assert_eq!(
            neighbors_window_texts(&city, false),
            [
                (100.0, 75.0, lines(&["Riverton", "9300"])),
                (40.0, 39.0, lines(&["Lister", "50"])),
                (160.0, 39.0, lines(&["Schwinton", "7"])),
                (160.0, 100.0, lines(&["Ocean"])),
                (40.0, 100.0, lines(&["Eubancs", "1234"])),
                (100.0, 143.0, lines(&["Nat. Pop: 42000"])),
            ]
        );

        city.set_rotation(1);
        let mac = neighbors_window_texts(&city, true);
        assert_eq!(mac[0], (100.0, 70.0, lines(&["Riverton", "8300"])));
        assert_eq!(mac[1], (40.0, 39.0, lines(&["Schwinton", "7"])));
        assert_eq!(mac[4], (40.0, 100.0, lines(&["Lister", "50"])));
        assert_eq!(mac[3], (160.0, 100.0, lines(&["Eubanks", "1234"])));
        assert_eq!(mac[5], (100.0, 133.0, lines(&["SimNation", "42000"])));
    }
}

fn push_population_polyline(
    solids: &mut Vec<UiSolid>,
    points: &[(i32, i32)],
    map: impl Fn(f32, f32) -> (f32, f32),
    color: [f32; 4],
    depth: f32,
) {
    for pair in points.windows(2) {
        let (x0, y0) = map(pair[0].0 as f32, pair[0].1 as f32);
        let (x1, y1) = map(pair[1].0 as f32, pair[1].1 as f32);
        let rect = FloatRect {
            x: x0.min(x1),
            y: y0.min(y1),
            w: (x1 - x0).abs().max(1.0),
            h: (y1 - y0).abs().max(1.0),
        };
        push_ui_rect(solids, rect, color, depth);
    }
}

#[cfg(test)]
mod population_window_tests {
    use super::*;

    #[test]
    fn win95_population_and_industry_graphs_fill_with_the_button_face_brush() {
        let city = City::new_blank("/tmp/sc2000-graph-face.sc2", "Face").expect("blank city");
        let state = crate::app::tests::test_state(city);
        let rect = FloatRect {
            x: 0.0,
            y: 0.0,
            w: 640.0,
            h: 480.0,
        };
        let mut solids = Vec::new();
        let mut images = Vec::new();
        state.push_win95_industry_panel(None, rect, &mut solids, &mut images, 0.0);
        assert_eq!(solids[0].color, WIN95_GRAPH_FACE);
        solids.clear();
        state.push_win95_population_panel(rect, &mut solids, 0.0);
        assert!(solids.iter().any(|solid| solid.color == WIN95_GRAPH_FACE));
        assert!(
            !solids
                .iter()
                .any(|solid| solid.color == [1.0, 1.0, 1.0, 1.0])
        );
    }

    #[test]
    fn win95_population_window_bins_follow_the_46db70_paint_routine() {
        let mut city =
            City::new_blank("/tmp/sc2000-population-window.sc2", "Riverton").expect("blank city");
        assert_eq!(population_window_bins(&city, 0, false), ([0; 20], 0));
        city.test_add_pe_eq_cohort(0, 100);
        city.test_add_pe_eq_cohort(5, 1);
        city.test_add_pe_eq_cohort(10, 300);
        city.set_pe_dw_city_population(1_000);
        city.set_misc_u32_at(MISC_WORK_FORCE_PERCENT_OFFSET, 47);
        city.set_misc_u32_at(MISC_CITY_LIFE_EXPECTANCY_OFFSET, 61);
        city.set_misc_u32_at(MISC_CITY_EDUCATION_QUOTIENT_OFFSET, 0x1_0005);

        let (population, workforce) = population_window_bins(&city, 0, false);
        // pop * 600 / dwCityPopulation, with nonzero cohorts floored at 1.
        assert_eq!((population[0], population[5], population[10]), (60, 1, 180));
        assert_eq!(population.iter().filter(|&&v| v != 0).count(), 3);
        assert_eq!(workforce, 47);

        let life_per = city.pe_eq_life_points_at(10) / 300;
        let (health, life) = population_window_bins(&city, 1, false);
        assert_eq!((health[0], health[10]), (life_per as i16, life_per as i16));
        assert_eq!(life, 61);

        // aux * 15 / (pop * 25); the headline is the low word of the EQ dword.
        let (education, eq) = population_window_bins(&city, 2, false);
        assert_eq!((education[0], education[5], education[10]), (0, 0, 0));
        assert_eq!(eq, 5);
        assert_eq!(
            win95_population_window_headline(0, 47),
            "Work Force % =  47"
        );
        assert_eq!(
            win95_population_window_headline(1, 61),
            "Work Force LE =  61"
        );
        assert_eq!(
            win95_population_window_headline(2, -3),
            "Work Force EQ =  -3"
        );
    }

    #[test]
    fn win95_population_window_bars_collapse_empty_bins_and_label_axes() {
        let mut bins = [0_i16; 20];
        bins[0] = 46;
        bins[3] = 2;
        bins[4] = 30_000;
        let bars = win95_population_window_bars(&bins, 0, (45, 24, 290, 163));
        // w = 243 / 80 = 3.0375; bars start at l + w + 1 and step 4w.
        assert_eq!(
            bars,
            [(49, 93, 55, 163), (61, 159, 67, 163), (73, 4, 79, 163)]
        );
        assert_eq!(
            win95_population_window_y_labels(0),
            [(0, "0%"), (2, "5%"), (4, "10%"), (6, "15%")]
                .map(|(tick, label)| (tick, label.to_string()))
        );
        assert_eq!(
            win95_population_window_y_labels(1)[6],
            (6, "90yrs".to_string())
        );
        assert_eq!(
            win95_population_window_y_labels(2)[6],
            (6, "150eq".to_string())
        );
        // w = 243 * 0.05 = 12.15 from l + 1: ages 20 and 55, stem at 7.5w.
        assert_eq!(
            population_window_bracket(false, (45, 24, 290, 163)),
            [
                vec![(94, 168), (94, 28), (179, 28), (179, 168)],
                vec![(137, 28), (137, 12), (147, 12)],
            ]
        );
    }

    #[test]
    fn mac_population_window_reads_code8_lanes_and_draws_code11_slots() {
        let mut city = City::new_blank("/tmp/sc2000-mac-population-window.sc2", "Riverton")
            .expect("blank city");
        let lanes = [
            (0, [100, 400, 5_000]),
            (5, [1, 3, 70]),
            (10, [300, 600, 18_000]),
        ];
        for (index, values) in lanes {
            for (lane, value) in values.into_iter().enumerate() {
                city.set_mac_state_misc_u32_at(0x7c + (index * 3 + lane) * 4, value);
            }
        }
        assert_eq!(population_window_bins(&city, 0, true), ([0; 20], 0));
        city.set_mac_state_misc_u32_at(0x102c, 1_000);
        city.set_mac_state_misc_u32_at(0x44, 0x2_002f);
        city.set_mac_state_misc_u32_at(0x48, 63);
        city.set_mac_state_misc_u32_at(0x4c, 88);

        let (population, workforce) = population_window_bins(&city, 0, true);
        assert_eq!((population[0], population[5], population[10]), (60, 1, 180));
        assert_eq!(workforce, 47);
        let (health, life) = population_window_bins(&city, 1, true);
        assert_eq!((health[0], health[5], health[10]), (50, 70, 60));
        assert_eq!(life, 63);
        let (education, eq) = population_window_bins(&city, 2, true);
        // 400*15/(100*25) = 2; 3*15/25 = 1; 600*15/(300*25) = 1.
        assert_eq!((education[0], education[5], education[10]), (2, 1, 1));
        assert_eq!(eq, 88);
        assert_eq!(mac_population_window_headline(1, life), "LE = 63");

        // Fixed 8-pixel slots; bins of 92 or more keep the slot top at 20.
        assert_eq!(
            mac_population_window_bars(&population),
            [(41, 52, 46, 112), (81, 111, 86, 112), (121, 20, 126, 112)]
        );
        assert_eq!(
            mac_population_window_y_labels(0),
            [(110, "0%"), (80, "5%"), (50, "10%"), (20, "15%")]
                .map(|(y, label)| (y, label.to_string()))
        );
        assert_eq!(
            mac_population_window_y_labels(2)[6],
            (20, "150eq".to_string())
        );
    }
}
