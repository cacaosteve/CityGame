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
const PE_HELP_INDEX_MODE: u16 = 0x4000;
const TOPICS_PER_PAGE: usize = 12;
const ARTICLE_LINES_PER_PAGE: usize = 14;
const HELP_TOPICS_JSON: &str = include_str!("../../assets/help/win95_topics.json");
const HELP_INDEX_JSON: &str = include_str!("../../assets/help/win95_index.json");

#[derive(Deserialize)]
struct Win95HelpData {
    catalog: Vec<Win95HelpCatalogEntry>,
    topics: Vec<Win95HelpTopic>,
}

#[derive(Deserialize)]
struct Win95HelpIndexEntry {
    term: String,
    topic_ids: Vec<u16>,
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
    links: Vec<Win95HelpLink>,
}

#[derive(Clone, Debug, Deserialize)]
struct Win95HelpLink {
    text: String,
    topic_id: u16,
    kind: Win95HelpLinkKind,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Win95HelpLinkKind {
    Topic,
    Popup,
}

#[derive(Clone, Copy)]
struct PeHelpState {
    list_page: usize,
    article_page: usize,
    selected_topic: u16,
    index_mode: bool,
    selected_keyword: Option<usize>,
    selected_index_target: usize,
    popup_target: Option<u16>,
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

fn index_entries() -> &'static [Win95HelpIndexEntry] {
    static INDEX: OnceLock<Vec<Win95HelpIndexEntry>> = OnceLock::new();
    INDEX.get_or_init(|| {
        serde_json::from_str(HELP_INDEX_JSON)
            .expect("embedded Win95 Help index data must be valid JSON")
    })
}

fn state(selector: Option<u16>) -> PeHelpState {
    let Some(value) = selector.filter(|value| value & PE_HELP_TAG != 0) else {
        return PeHelpState {
            list_page: 0,
            article_page: 0,
            selected_topic: 0,
            index_mode: false,
            selected_keyword: None,
            selected_index_target: 0,
            popup_target: None,
        };
    };
    let index_mode = value & PE_HELP_INDEX_MODE != 0;
    let selected_topic = if index_mode { 0 } else { value & 0x00ff };
    let popup_active = !index_mode && ((value >> 12) & 0x07) == 7;
    PeHelpState {
        list_page: if popup_active {
            catalog()
                .iter()
                .position(|item| item.topic_id == selected_topic)
                .unwrap_or(0)
                / TOPICS_PER_PAGE
        } else {
            usize::from((value >> 8) & 0x0f)
        },
        article_page: if index_mode {
            0
        } else if popup_active {
            usize::from((value >> 8) & 0x07)
        } else {
            usize::from((value >> 12) & 0x07)
        },
        selected_topic,
        index_mode,
        selected_keyword: index_mode
            .then_some(usize::from(value & 0x00ff))
            .filter(|index| *index < index_entries().len()),
        selected_index_target: if index_mode {
            usize::from((value >> 12) & 0x03)
        } else {
            0
        },
        popup_target: popup_active.then_some(if value & 0x0800 != 0 { 166 } else { 165 }),
    }
}

pub(super) fn is_index_mode(selector: Option<u16>) -> bool {
    let current = state(selector);
    current.index_mode && current.selected_keyword.is_some()
}

pub(super) fn is_finder_mode(selector: Option<u16>) -> bool {
    let current = state(selector);
    current.index_mode && current.selected_keyword.is_none()
}

fn encode_state(state: PeHelpState) -> u16 {
    if state.index_mode {
        PE_HELP_TAG
            | PE_HELP_INDEX_MODE
            | (((state.list_page.min(15) as u16) & 0x0f) << 8)
            | (((state.selected_index_target.min(3) as u16) & 0x03) << 12)
            | state
                .selected_keyword
                .map(|index| index.min(254) as u16)
                .unwrap_or(0x00ff)
    } else if let Some(popup_target) = state.popup_target {
        PE_HELP_TAG
            | (((state.article_page.min(7) as u16) & 0x07) << 8)
            | (u16::from(popup_target == 166) << 11)
            | (7 << 12)
            | (state.selected_topic & 0x00ff)
    } else {
        PE_HELP_TAG
            | (((state.list_page.min(15) as u16) & 0x0f) << 8)
            | (((state.article_page.min(6) as u16) & 0x07) << 12)
            | (state.selected_topic & 0x00ff)
    }
}

pub(super) fn select_topic(selector: Option<u16>, topic_id: u16) -> Option<u16> {
    (topic_id > 0 && topic_id <= topics().len() as u16).then(|| {
        let mut current = state(selector);
        current.selected_topic = topic_id;
        if let Some(index) = catalog().iter().position(|item| item.topic_id == topic_id) {
            current.list_page = index / TOPICS_PER_PAGE;
        }
        current.article_page = 0;
        current.index_mode = false;
        current.selected_keyword = None;
        current.popup_target = None;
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
    current.list_page = 0;
    current.article_page = 0;
    current.index_mode = false;
    current.selected_keyword = None;
    current.popup_target = None;
    encode_state(current)
}

pub(super) fn show_index(selector: Option<u16>) -> u16 {
    let mut current = state(selector);
    current.index_mode = true;
    current.list_page = 0;
    current.selected_keyword = Some(0);
    current.selected_index_target = 0;
    current.popup_target = None;
    encode_state(current)
}

pub(super) fn show_finder(selector: Option<u16>) -> u16 {
    let mut current = state(selector);
    current.index_mode = true;
    current.list_page = 0;
    current.selected_keyword = None;
    current.selected_index_target = 0;
    current.popup_target = None;
    encode_state(current)
}

pub(super) fn keyword_for_row(selector: Option<u16>, row: u8) -> Option<usize> {
    let current = state(selector);
    let index = current.list_page * TOPICS_PER_PAGE + usize::from(row);
    (index < index_entries().len()).then_some(index)
}

pub(super) fn select_keyword(selector: Option<u16>, index: usize) -> Option<u16> {
    (index < index_entries().len()).then(|| {
        let mut current = state(selector);
        current.index_mode = true;
        current.list_page = index / TOPICS_PER_PAGE;
        current.selected_keyword = Some(index);
        current.selected_index_target = 0;
        encode_state(current)
    })
}

pub(super) fn find_keyword_prefix(prefix: &str) -> Option<usize> {
    let prefix = prefix.trim().to_ascii_lowercase();
    if prefix.is_empty() {
        return None;
    }
    index_entries()
        .iter()
        .position(|entry| entry.term.to_ascii_lowercase().starts_with(&prefix))
}

fn find_results(query: &str) -> Vec<&'static Win95HelpTopic> {
    let query = query.trim().to_ascii_lowercase();
    if query.is_empty() {
        return Vec::new();
    }
    catalog()
        .iter()
        .filter_map(|entry| topic(entry.topic_id))
        .filter(|item| {
            item.title.to_ascii_lowercase().contains(&query)
                || item.body.to_ascii_lowercase().contains(&query)
        })
        .collect()
}

pub(super) fn finder_topic_for_row(selector: Option<u16>, query: &str, row: u8) -> Option<u16> {
    let current = state(selector);
    let index = current.list_page * TOPICS_PER_PAGE + usize::from(row);
    find_results(query).get(index).map(|item| item.id)
}

pub(super) fn select_index_target(selector: Option<u16>, target: u8) -> Option<u16> {
    let current = state(selector);
    let keyword = index_entries().get(current.selected_keyword?)?;
    let topic_id = *keyword.topic_ids.get(usize::from(target))?;
    let mut next = current;
    next.index_mode = false;
    next.selected_keyword = None;
    next.selected_topic = topic_id;
    next.article_page = 0;
    next.popup_target = None;
    next.list_page = catalog()
        .iter()
        .position(|item| item.topic_id == topic_id)
        .unwrap_or(0)
        / TOPICS_PER_PAGE;
    Some(encode_state(next))
}

pub(super) fn move_topic_page(selector: Option<u16>, delta: i8) -> u16 {
    let mut current = state(selector);
    current.index_mode = false;
    current.selected_keyword = None;
    current.popup_target = None;
    let last_page = catalog().len().saturating_sub(1) / TOPICS_PER_PAGE;
    current.list_page = current
        .list_page
        .saturating_add_signed(isize::from(delta))
        .min(last_page);
    encode_state(current)
}

pub(super) fn move_index_page(selector: Option<u16>, delta: i8) -> u16 {
    let mut current = state(selector);
    let last_page = index_entries().len().saturating_sub(1) / TOPICS_PER_PAGE;
    current.index_mode = true;
    current.selected_keyword = None;
    current.selected_index_target = 0;
    current.popup_target = None;
    current.list_page = current
        .list_page
        .saturating_add_signed(isize::from(delta))
        .min(last_page);
    current.selected_keyword = Some(current.list_page * TOPICS_PER_PAGE);
    encode_state(current)
}

pub(super) fn move_finder_page(selector: Option<u16>, query: &str, delta: i8) -> u16 {
    let mut current = state(selector);
    let last_page = find_results(query).len().saturating_sub(1) / TOPICS_PER_PAGE;
    current.index_mode = true;
    current.selected_keyword = None;
    current.selected_index_target = 0;
    current.popup_target = None;
    current.list_page = current
        .list_page
        .saturating_add_signed(isize::from(delta))
        .min(last_page);
    encode_state(current)
}

pub(super) fn move_article_page(selector: Option<u16>, delta: i8) -> u16 {
    let mut current = state(selector);
    current.index_mode = false;
    current.selected_keyword = None;
    current.popup_target = None;
    let topic_id = current.selected_topic.max(1);
    let Some(topic) = topic(topic_id) else {
        return show_contents(selector);
    };
    let line_count = wrap_dialog_text(&topic.body, 43).len();
    let last_page = line_count.saturating_sub(1) / ARTICLE_LINES_PER_PAGE;
    current.article_page = current
        .article_page
        .saturating_add_signed(isize::from(delta))
        .min(last_page.min(6));
    encode_state(current)
}

pub(super) fn show_popup(selector: Option<u16>, topic_id: u16) -> Option<u16> {
    if !matches!(topic_id, 165 | 166) || is_index_mode(selector) || is_finder_mode(selector) {
        return None;
    }
    let mut current = state(selector);
    current.popup_target = Some(topic_id);
    Some(encode_state(current))
}

pub(super) fn dismiss_popup(selector: Option<u16>) -> u16 {
    let mut current = state(selector);
    current.popup_target = None;
    encode_state(current)
}

fn topic(id: u16) -> Option<&'static Win95HelpTopic> {
    topics().get(usize::from(id.checked_sub(1)?))
}

pub(super) fn hit_test(
    screen: Vec2,
    dialog: FloatRect,
    selector: Option<u16>,
    find_query: &str,
) -> Option<CityInfoDialogAction> {
    if point_in_float_rect(screen, city_info_close_rect(dialog)) {
        return Some(CityInfoDialogAction::Close);
    }
    let client = client_rect(dialog);
    let current = state(selector);
    if current.popup_target.is_some() {
        return Some(CityInfoDialogAction::DismissWin95HelpPopup);
    }
    if point_in_float_rect(screen, help_tab_rect(client, false)) {
        return Some(CityInfoDialogAction::ShowWin95HelpContents);
    }
    if point_in_float_rect(screen, help_tab_rect(client, true)) {
        return Some(CityInfoDialogAction::ShowWin95HelpIndex);
    }
    if point_in_float_rect(screen, help_find_tab_rect(client)) {
        return Some(CityInfoDialogAction::ShowWin95HelpFind);
    }
    if is_finder_mode(selector) {
        let results = find_results(find_query);
        for row in 0..TOPICS_PER_PAGE {
            let index = current.list_page * TOPICS_PER_PAGE + row;
            if index < results.len() && point_in_float_rect(screen, topic_row_rect(client, row)) {
                return Some(CityInfoDialogAction::SelectWin95HelpFindResult(row as u8));
            }
        }
        if current.list_page > 0 && point_in_float_rect(screen, topic_page_rect(client, false)) {
            return Some(CityInfoDialogAction::NavigateWin95HelpFind(-1));
        }
        if current.list_page < results.len().saturating_sub(1) / TOPICS_PER_PAGE
            && point_in_float_rect(screen, topic_page_rect(client, true))
        {
            return Some(CityInfoDialogAction::NavigateWin95HelpFind(1));
        }
        return None;
    }
    for row in 0..TOPICS_PER_PAGE {
        if point_in_float_rect(screen, topic_row_rect(client, row)) {
            let index = current.list_page * TOPICS_PER_PAGE + row;
            if current.index_mode {
                if index >= index_entries().len() {
                    return None;
                }
                return Some(CityInfoDialogAction::SelectWin95HelpKeyword(row as u8));
            }
            if index >= catalog().len() {
                return None;
            }
            return Some(CityInfoDialogAction::SelectWin95HelpRow(row as u8));
        }
    }
    if current.index_mode {
        if let Some(keyword) = current.selected_keyword
            && let Some(entry) = index_entries().get(keyword)
        {
            for target in 0..entry.topic_ids.len() {
                if point_in_float_rect(screen, index_target_rect(client, target)) {
                    return Some(CityInfoDialogAction::SelectWin95HelpIndexTarget(
                        target as u8,
                    ));
                }
            }
        }
        if current.list_page > 0 && point_in_float_rect(screen, topic_page_rect(client, false)) {
            return Some(CityInfoDialogAction::NavigateWin95HelpIndex(-1));
        }
        if current.list_page < index_entries().len().saturating_sub(1) / TOPICS_PER_PAGE
            && point_in_float_rect(screen, topic_page_rect(client, true))
        {
            return Some(CityInfoDialogAction::NavigateWin95HelpIndex(1));
        }
        return None;
    }
    if current.list_page > 0 && point_in_float_rect(screen, topic_page_rect(client, false)) {
        return Some(CityInfoDialogAction::NavigateWin95HelpTopics(-1));
    }
    if current.list_page < catalog().len().saturating_sub(1) / TOPICS_PER_PAGE
        && point_in_float_rect(screen, topic_page_rect(client, true))
    {
        return Some(CityInfoDialogAction::NavigateWin95HelpTopics(1));
    }
    if current.article_page > 0 && point_in_float_rect(screen, article_page_rect(client, false)) {
        return Some(CityInfoDialogAction::NavigateWin95HelpArticle(-1));
    }
    let active_id = current.selected_topic.max(1);
    let Some(active) = topic(active_id) else {
        return None;
    };
    let active_pages =
        wrap_dialog_text(&active.body, 43).len().saturating_sub(1) / ARTICLE_LINES_PER_PAGE;
    if current.article_page < active_pages
        && point_in_float_rect(screen, article_page_rect(client, true))
    {
        return Some(CityInfoDialogAction::NavigateWin95HelpArticle(1));
    }
    let article = article_rect(client);
    for (link_rect, topic_id, kind) in article_link_segments(active, article, current.article_page)
    {
        if point_in_float_rect(screen, link_rect) {
            return Some(CityInfoDialogAction::FollowWin95HelpLink {
                topic_id,
                popup: matches!(kind, Win95HelpLinkKind::Popup),
            });
        }
    }
    None
}

pub(super) fn push_panel(
    selector: Option<u16>,
    find_query: &str,
    rect: FloatRect,
    solids: &mut Vec<UiSolid>,
    depth: f32,
) {
    let client = client_rect(rect);
    let current = state(selector);
    let finder_mode = is_finder_mode(selector);
    let help_catalog = catalog();
    let help_index_entries = index_entries();
    let results = finder_mode.then(|| find_results(find_query));
    let entries = if finder_mode {
        results.as_ref().map_or(0, Vec::len)
    } else if current.index_mode {
        help_index_entries.len()
    } else {
        help_catalog.len()
    };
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
    let article = article_rect(client);
    push_ui_rect(solids, client, [0.72, 0.72, 0.72, 1.0], depth);
    push_ui_bevel(solids, client, 2.0, false, depth + 0.1);
    push_ui_rect(solids, list, [0.91, 0.91, 0.89, 1.0], depth + 0.15);
    push_ui_bevel(solids, list, 1.0, true, depth + 0.2);
    push_dialog_button(
        solids,
        help_tab_rect(client, false),
        "Contents",
        !current.index_mode,
        depth + 0.3,
    );
    push_dialog_button(
        solids,
        help_tab_rect(client, true),
        "Index",
        is_index_mode(selector),
        depth + 0.3,
    );
    push_dialog_button(
        solids,
        help_find_tab_rect(client),
        "Find",
        finder_mode,
        depth + 0.3,
    );

    let first = current.list_page * TOPICS_PER_PAGE;
    let last = (first + TOPICS_PER_PAGE).min(entries);
    ui::push_pixel_text(
        solids,
        &format!(
            "{} {}-{} of {}",
            if finder_mode {
                "Find"
            } else if current.index_mode {
                "Index"
            } else {
                "Topics"
            },
            first + 1,
            last,
            entries
        ),
        list.x + 7.0,
        list.y + 31.0,
        1.25,
        [0.0, 0.0, 0.0, 1.0],
        depth + 0.3,
    );
    for row in 0..TOPICS_PER_PAGE {
        let index = first + row;
        if finder_mode {
            let Some(item) = results.as_ref().and_then(|items| items.get(index)) else {
                break;
            };
            let row_rect = topic_row_rect(client, row);
            ui::push_pixel_text(
                solids,
                &item.title,
                row_rect.x + 5.0,
                row_rect.y + 5.0,
                1.1,
                [0.0, 0.0, 0.0, 1.0],
                depth + 0.35,
            );
            continue;
        }
        if current.index_mode {
            let item_index = first + row;
            let Some(item) = help_index_entries.get(item_index) else {
                break;
            };
            let row_rect = topic_row_rect(client, row);
            if current.selected_keyword == Some(item_index) {
                push_ui_rect(solids, row_rect, [0.12, 0.22, 0.55, 1.0], depth + 0.25);
            }
            ui::push_pixel_text(
                solids,
                &item.term,
                row_rect.x + 5.0,
                row_rect.y + 5.0,
                1.1,
                if current.selected_keyword == Some(item_index) {
                    [1.0, 1.0, 1.0, 1.0]
                } else {
                    [0.0, 0.0, 0.0, 1.0]
                },
                depth + 0.35,
            );
            continue;
        }
        let Some(item) = help_catalog.get(index) else {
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
        last == entries,
        depth + 0.3,
    );

    if finder_mode {
        let count = results.as_ref().map_or(0, Vec::len);
        let summary = if find_query.trim().is_empty() {
            "Type a word or phrase to search all help articles.".to_owned()
        } else {
            format!("Search: {}    {} matching articles", find_query, count)
        };
        push_info_text(
            solids,
            "Find Help",
            &summary,
            article.x + 8.0,
            article.y + 8.0,
            depth + 0.3,
        );
        return;
    }

    if current.index_mode {
        let Some(keyword) = current
            .selected_keyword
            .and_then(|index| index_entries().get(index))
        else {
            push_info_text(
                solids,
                "Help Index",
                "Select a keyword",
                article.x + 8.0,
                article.y + 8.0,
                depth + 0.3,
            );
            return;
        };
        push_info_text(
            solids,
            "Help Index",
            &keyword.term,
            article.x + 8.0,
            article.y + 8.0,
            depth + 0.3,
        );
        for (target, topic_id) in keyword.topic_ids.iter().enumerate() {
            let Some(target_topic) = topic(*topic_id) else {
                continue;
            };
            let target_rect = index_target_rect(client, target);
            push_dialog_button(solids, target_rect, &target_topic.title, false, depth + 0.3);
        }
        return;
    }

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
    for (link_rect, _, kind) in article_link_segments(active, article, current.article_page) {
        let color = [0.05, 0.18, 0.62, 1.0];
        push_ui_rect(
            solids,
            FloatRect {
                x: link_rect.x,
                y: link_rect.y + 9.0,
                w: link_rect.w,
                h: 1.0,
            },
            color,
            depth + 0.32,
        );
        if matches!(kind, Win95HelpLinkKind::Topic) {
            push_ui_rect(
                solids,
                FloatRect {
                    x: link_rect.x,
                    y: link_rect.y + 11.0,
                    w: link_rect.w,
                    h: 1.0,
                },
                color,
                depth + 0.32,
            );
        }
    }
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
    if let Some(popup_topic_id) = current.popup_target
        && let Some(popup_topic) = topic(popup_topic_id)
    {
        let popup = FloatRect {
            x: article.x + 12.0,
            y: article.y + 58.0,
            w: (article.w - 24.0).clamp(100.0, 248.0),
            h: 47.0,
        };
        push_ui_rect(solids, popup, [1.0, 1.0, 0.83, 1.0], depth + 0.5);
        push_ui_bevel(solids, popup, 1.0, false, depth + 0.55);
        for (line, text) in wrap_dialog_text(&popup_topic.body, 48)
            .into_iter()
            .take(2)
            .enumerate()
        {
            ui::push_pixel_text(
                solids,
                &text,
                popup.x + 6.0,
                popup.y + 7.0 + line as f32 * 17.0,
                1.1,
                [0.0, 0.0, 0.0, 1.0],
                depth + 0.6,
            );
        }
    }
}

#[derive(Clone)]
struct HelpTextLine {
    first_word: usize,
    end_word: usize,
}

fn article_link_segments(
    topic: &Win95HelpTopic,
    article: FloatRect,
    article_page: usize,
) -> Vec<(FloatRect, u16, Win95HelpLinkKind)> {
    let words: Vec<&str> = topic.body.split_whitespace().collect();
    let mut lines = Vec::<HelpTextLine>::new();
    let mut line = String::new();
    let mut first_word = 0;
    let mut line_words = 0;
    for (index, word) in words.iter().enumerate() {
        let next_len = if line.is_empty() {
            word.len()
        } else {
            line.len() + 1 + word.len()
        };
        if next_len > 43 && !line.is_empty() {
            lines.push(HelpTextLine {
                first_word,
                end_word: index,
            });
            line.clear();
            first_word = index;
            line_words = 0;
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
        line_words += 1;
    }
    if line_words > 0 {
        lines.push(HelpTextLine {
            first_word,
            end_word: words.len(),
        });
    }

    let body_start = article_page * ARTICLE_LINES_PER_PAGE;
    let body_end = body_start + ARTICLE_LINES_PER_PAGE;
    let mut word_cursor = 0;
    let mut output = Vec::new();
    for link in &topic.links {
        let needle: Vec<&str> = link.text.split_whitespace().collect();
        if needle.is_empty() || word_cursor + needle.len() > words.len() {
            continue;
        }
        let Some(start_word) = (word_cursor..=words.len() - needle.len())
            .find(|start| words[*start..*start + needle.len()] == needle)
        else {
            continue;
        };
        let end_word = start_word + needle.len();
        word_cursor = end_word;
        for (line_index, line) in lines.iter().enumerate() {
            if line_index < body_start || line_index >= body_end {
                continue;
            }
            let segment_start = start_word.max(line.first_word);
            let segment_end = end_word.min(line.end_word);
            if segment_start >= segment_end {
                continue;
            }
            let prefix = words[line.first_word..segment_start].join(" ");
            let segment = words[segment_start..segment_end].join(" ");
            let x_offset = help_text_width(&prefix);
            let width = help_text_width(&segment) + 2.0;
            let page_line = line_index - body_start;
            output.push((
                FloatRect {
                    x: article.x + 8.0 + x_offset,
                    y: article.y + 52.0 + page_line as f32 * 17.0,
                    w: width.max(8.0),
                    h: 13.0,
                },
                link.topic_id,
                link.kind,
            ));
        }
    }
    output
}

fn help_text_width(text: &str) -> f32 {
    text.chars()
        .map(|ch| if ch == ' ' { 3.0 } else { 4.0 })
        .sum::<f32>()
        * 1.1
}

fn article_rect(client: FloatRect) -> FloatRect {
    let list_width = (client.w * 0.38).min(202.0);
    FloatRect {
        x: client.x + list_width + 12.0,
        y: client.y,
        w: (client.w - list_width - 12.0).max(0.0),
        h: client.h,
    }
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
        y: client.y + 53.0 + row as f32 * 23.0,
        w: (client.w * 0.38).min(196.0),
        h: 22.0,
    }
}

fn help_tab_rect(client: FloatRect, index: bool) -> FloatRect {
    FloatRect {
        x: client.x + 5.0 + if index { 91.0 } else { 0.0 },
        y: client.y + 1.0,
        w: 86.0,
        h: 25.0,
    }
}

fn help_find_tab_rect(client: FloatRect) -> FloatRect {
    FloatRect {
        x: client.x + 5.0 + 182.0,
        y: client.y + 1.0,
        w: 86.0,
        h: 25.0,
    }
}

fn index_target_rect(client: FloatRect, target: usize) -> FloatRect {
    let left_w = (client.w * 0.38).min(202.0);
    FloatRect {
        x: client.x + left_w + 18.0,
        y: client.y + 61.0 + target as f32 * 34.0,
        w: (client.w - left_w - 25.0).max(70.0),
        h: 29.0,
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
