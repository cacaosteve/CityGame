//! Win95 WinHelp topic data and a Contents/article view backed by `sc2usa.hlp`.
//!
//! The catalog preserves the flat 164-row order generated from the retail
//! HLP's `.cnt` file. Its symbolic targets were resolved to topic IDs from
//! HelpDeco 2.1.4's listing of the same HLP (SHA-256
//! `12398d05fb53b2e87879fb51dd1be57004286aaff22408d4388f8a8d5ea1c36b`).

use super::dialog_content::{
    CityInfoDialogAction, push_dialog_button, push_dialog_button_disabled, push_info_text,
    wrap_dialog_text,
};
use super::dialog_layout::city_info_close_rect;
use super::*;
use serde::Deserialize;
use std::sync::OnceLock;

const PE_HELP_TAG: u16 = 0x8000;
const TOPICS_PER_PAGE: usize = 12;
const ARTICLE_LINES_PER_PAGE: usize = 14;
const HELP_TOPICS_JSON: &str = include_str!("../../assets/help/win95_topics.json");

#[derive(Deserialize)]
struct Win95HelpData {
    catalog: Vec<Win95HelpCatalogEntry>,
    topics: Vec<Win95HelpTopic>,
}

#[derive(Clone, Debug, Deserialize)]
struct Win95HelpCatalogEntry {
    title: String,
    topic_id: u16,
}

#[derive(Clone, Debug, Deserialize)]
struct Win95HelpTopic {
    id: u16,
    title: String,
    body: String,
}

#[derive(Clone, Copy)]
struct PeHelpState {
    list_page: usize,
    article_page: usize,
    selected_topic: u16,
}

fn help_data() -> &'static Win95HelpData {
    static DATA: OnceLock<Win95HelpData> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(HELP_TOPICS_JSON)
            .expect("embedded Win95 Help topic data must be valid JSON")
    })
}

fn topics() -> &'static [Win95HelpTopic] {
    &help_data().topics
}

fn catalog() -> &'static [Win95HelpCatalogEntry] {
    &help_data().catalog
}

fn state(selector: Option<u16>) -> PeHelpState {
    let Some(value) = selector.filter(|value| value & PE_HELP_TAG != 0) else {
        return PeHelpState {
            list_page: 0,
            article_page: 0,
            selected_topic: 0,
        };
    };
    PeHelpState {
        list_page: usize::from((value >> 8) & 0x0f),
        article_page: usize::from((value >> 12) & 0x07),
        selected_topic: value & 0x00ff,
    }
}

fn encode_state(state: PeHelpState) -> u16 {
    PE_HELP_TAG
        | (((state.list_page.min(15) as u16) & 0x0f) << 8)
        | (((state.article_page.min(7) as u16) & 0x07) << 12)
        | (state.selected_topic & 0x00ff)
}

pub(super) fn select_topic(selector: Option<u16>, topic_id: u16) -> Option<u16> {
    (topic_id > 0 && topic_id <= topics().len() as u16).then(|| {
        let mut current = state(selector);
        current.selected_topic = topic_id;
        current.article_page = 0;
        encode_state(current)
    })
}

pub(super) fn topic_for_row(selector: Option<u16>, row: u8) -> Option<u16> {
    let current = state(selector);
    catalog()
        .get(current.list_page * TOPICS_PER_PAGE + usize::from(row))
        .map(|item| item.topic_id)
}

pub(super) fn show_contents(selector: Option<u16>) -> u16 {
    let mut current = state(selector);
    current.selected_topic = 0;
    current.article_page = 0;
    encode_state(current)
}

pub(super) fn move_topic_page(selector: Option<u16>, delta: i8) -> u16 {
    let mut current = state(selector);
    let last_page = catalog().len().saturating_sub(1) / TOPICS_PER_PAGE;
    current.list_page = current
        .list_page
        .saturating_add_signed(isize::from(delta))
        .min(last_page);
    encode_state(current)
}

pub(super) fn move_article_page(selector: Option<u16>, delta: i8) -> u16 {
    let mut current = state(selector);
    let topic_id = current.selected_topic.max(1);
    let Some(topic) = topic(topic_id) else {
        return show_contents(selector);
    };
    let line_count = wrap_dialog_text(&topic.body, 43).len();
    let last_page = line_count.saturating_sub(1) / ARTICLE_LINES_PER_PAGE;
    current.article_page = current
        .article_page
        .saturating_add_signed(isize::from(delta))
        .min(last_page.min(7));
    encode_state(current)
}

fn topic(id: u16) -> Option<&'static Win95HelpTopic> {
    topics().get(usize::from(id.checked_sub(1)?))
}

pub(super) fn hit_test(
    screen: Vec2,
    dialog: FloatRect,
    selector: Option<u16>,
) -> Option<CityInfoDialogAction> {
    if point_in_float_rect(screen, city_info_close_rect(dialog)) {
        return Some(CityInfoDialogAction::Close);
    }
    let client = client_rect(dialog);
    let current = state(selector);
    for row in 0..TOPICS_PER_PAGE {
        if point_in_float_rect(screen, topic_row_rect(client, row)) {
            if current.list_page * TOPICS_PER_PAGE + row >= catalog().len() {
                return None;
            }
            return Some(CityInfoDialogAction::SelectWin95HelpRow(row as u8));
        }
    }
    if current.list_page > 0 && point_in_float_rect(screen, topic_page_rect(client, false)) {
        return Some(CityInfoDialogAction::NavigateWin95HelpTopics(-1));
    }
    if current.list_page < catalog().len().saturating_sub(1) / TOPICS_PER_PAGE
        && point_in_float_rect(screen, topic_page_rect(client, true))
    {
        return Some(CityInfoDialogAction::NavigateWin95HelpTopics(1));
    }
    if point_in_float_rect(screen, contents_rect(client)) {
        return Some(CityInfoDialogAction::ShowWin95HelpContents);
    }
    if current.article_page > 0 && point_in_float_rect(screen, article_page_rect(client, false)) {
        return Some(CityInfoDialogAction::NavigateWin95HelpArticle(-1));
    }
    let active_id = current.selected_topic.max(1);
    let active_pages = topic(active_id)
        .map(|topic| {
            wrap_dialog_text(&topic.body, 43).len().saturating_sub(1) / ARTICLE_LINES_PER_PAGE
        })
        .unwrap_or(0);
    if current.article_page < active_pages
        && point_in_float_rect(screen, article_page_rect(client, true))
    {
        return Some(CityInfoDialogAction::NavigateWin95HelpArticle(1));
    }
    None
}

pub(super) fn push_panel(
    selector: Option<u16>,
    rect: FloatRect,
    solids: &mut Vec<UiSolid>,
    depth: f32,
) {
    let client = client_rect(rect);
    let current = state(selector);
    let catalog = catalog();
    let active_id = if current.selected_topic == 0 {
        1
    } else {
        current.selected_topic
    };
    let Some(active) = topic(active_id) else {
        return;
    };
    let list = FloatRect {
        x: client.x,
        y: client.y,
        w: 202.0_f32.min(client.w * 0.38),
        h: client.h,
    };
    let article = FloatRect {
        x: list.x + list.w + 12.0,
        y: client.y,
        w: (client.w - list.w - 12.0).max(0.0),
        h: client.h,
    };
    push_ui_rect(solids, client, [0.72, 0.72, 0.72, 1.0], depth);
    push_ui_bevel(solids, client, 2.0, false, depth + 0.1);
    push_ui_rect(solids, list, [0.91, 0.91, 0.89, 1.0], depth + 0.15);
    push_ui_bevel(solids, list, 1.0, true, depth + 0.2);

    let first = current.list_page * TOPICS_PER_PAGE;
    let last = (first + TOPICS_PER_PAGE).min(catalog.len());
    ui::push_pixel_text(
        solids,
        &format!("Topics {}-{} of {}", first + 1, last, catalog.len()),
        list.x + 7.0,
        list.y + 7.0,
        1.25,
        [0.0, 0.0, 0.0, 1.0],
        depth + 0.3,
    );
    for row in 0..TOPICS_PER_PAGE {
        let index = first + row;
        let Some(item) = catalog.get(index) else {
            break;
        };
        let row_rect = topic_row_rect(client, row);
        let selected = current.selected_topic == item.topic_id;
        if selected {
            push_ui_rect(solids, row_rect, [0.12, 0.22, 0.55, 1.0], depth + 0.25);
        }
        ui::push_pixel_text(
            solids,
            &item.title,
            row_rect.x + 5.0,
            row_rect.y + 5.0,
            1.1,
            if selected {
                [1.0, 1.0, 1.0, 1.0]
            } else {
                [0.0, 0.0, 0.0, 1.0]
            },
            depth + 0.35,
        );
    }
    push_dialog_button_disabled(
        solids,
        topic_page_rect(client, false),
        "Prev",
        false,
        current.list_page == 0,
        depth + 0.3,
    );
    push_dialog_button_disabled(
        solids,
        topic_page_rect(client, true),
        "Next",
        false,
        last == catalog.len(),
        depth + 0.3,
    );

    push_info_text(
        solids,
        "Help Topic",
        &active.title,
        article.x + 8.0,
        article.y + 8.0,
        depth + 0.3,
    );
    let lines = wrap_dialog_text(&active.body, 43);
    let body_start = current.article_page * ARTICLE_LINES_PER_PAGE;
    for (offset, line) in lines
        .iter()
        .skip(body_start)
        .take(ARTICLE_LINES_PER_PAGE)
        .enumerate()
    {
        ui::push_pixel_text(
            solids,
            line,
            article.x + 8.0,
            article.y + 52.0 + offset as f32 * 17.0,
            1.1,
            [0.0, 0.0, 0.0, 1.0],
            depth + 0.3,
        );
    }
    push_dialog_button(
        solids,
        contents_rect(client),
        "Contents",
        current.selected_topic == 0,
        depth + 0.3,
    );
    push_dialog_button_disabled(
        solids,
        article_page_rect(client, false),
        "Back",
        false,
        current.article_page == 0,
        depth + 0.3,
    );
    push_dialog_button_disabled(
        solids,
        article_page_rect(client, true),
        "More",
        false,
        body_start + ARTICLE_LINES_PER_PAGE >= lines.len(),
        depth + 0.3,
    );
}

fn client_rect(dialog: FloatRect) -> FloatRect {
    FloatRect {
        x: dialog.x + 20.0,
        y: dialog.y + 48.0,
        w: dialog.w - 40.0,
        h: dialog.h - 68.0,
    }
}

fn topic_row_rect(client: FloatRect, row: usize) -> FloatRect {
    FloatRect {
        x: client.x + 3.0,
        y: client.y + 30.0 + row as f32 * 23.0,
        w: (client.w * 0.38).min(196.0),
        h: 22.0,
    }
}

fn topic_page_rect(client: FloatRect, next: bool) -> FloatRect {
    let left_w = (client.w * 0.38).min(202.0);
    FloatRect {
        x: client.x + if next { left_w - 62.0 } else { 5.0 },
        y: client.y + client.h - 34.0,
        w: 56.0,
        h: 26.0,
    }
}

fn contents_rect(client: FloatRect) -> FloatRect {
    FloatRect {
        x: client.x + (client.w * 0.38).min(202.0) + 14.0,
        y: client.y + client.h - 34.0,
        w: 88.0,
        h: 26.0,
    }
}

fn article_page_rect(client: FloatRect, next: bool) -> FloatRect {
    let right = client.x + client.w;
    FloatRect {
        x: if next { right - 62.0 } else { right - 124.0 },
        y: client.y + client.h - 34.0,
        w: 56.0,
        h: 26.0,
    }
}
