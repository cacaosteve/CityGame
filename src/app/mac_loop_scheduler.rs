use super::*;
use crate::mac_random::{MacAppLfsrRng, MacGameLcgRng};
use crate::win95_overlay::{
    XTHG_FIRST_USABLE_SLOT, XTHG_MAXIS_MAN, XTHG_RECORD_COUNT, XTHG_SAILBOAT,
};

mod ambient_disaster;
mod facility_disaster;
mod hurricane;
mod map_redraw;
mod maxis_man;
pub(super) mod palette;
pub(super) mod rail_consist;
mod rail_routes;
mod riot;
pub(super) mod scenario_action;

const MAC_KIND3_CANDIDATE_ROW_DELTA: [i16; 8] = [0, 3, 3, 3, 0, -3, -3, -3];
const MAC_KIND3_CANDIDATE_COL_DELTA: [i16; 8] = [-3, -3, 0, 3, 3, 3, 0, -3];
const MAC_KIND3_ALLOWED_XBLD: [u8; 9] = [0x51, 0x52, 0x54, 0x55, 0x58, 0x59, 0x5b, 0x5c, 0x6b];
const MAC_KIND3_MOVE_ROW_DELTA: [i16; 8] = [0, 3, 4, 3, 0, -3, -4, -3];
const MAC_KIND3_MOVE_COL_DELTA: [i16; 8] = [-4, -3, 0, 3, 4, 3, 0, -3];
const MAC_KIND3_HAZARD_ROW_DELTA: [i16; 4] = [2, 0, -2, 0];
const MAC_KIND3_HAZARD_COL_DELTA: [i16; 4] = [0, 2, 0, -2];
const MAC_KIND3_PHASE2_ZERO_WINDOW: [i16; 9] = [0, 7, 6, 5, 4, 3, 2, 1, 2];
const MAC_KIND3_FORWARD_DIRECTION_WINDOW: [i16; 9] = [0, 1, 2, 3, 4, 5, 6, 7, 0];
const MAC_KIND1_MOVE_ROW_UNIT: [i16; 8] = [0, 1, 1, 1, 0, -1, -1, -1];
const MAC_KIND1_MOVE_COL_UNIT: [i16; 8] = [-1, -1, 0, 1, 1, 1, 0, -1];
const MAC_EXPORT80_RENDER_WAIT_TICKS_PER_LOOP: u32 = 12;
const MAC_EARTHQUAKE_SHAKE_FRAMES: u8 = 24;
const MAC_EARTHQUAKE_FRAME_WAIT_TICKS: u32 = 5;
const MAC_EARTHQUAKE_FIRST_FRAME_TICKS: u32 = 2;
// One live pixel census kept the native January review visible across 4,760
// TickCount ticks; a second annual boundary had a 5,180-tick CODE 7 gap. The
// current nominal timeout is 4,800 ticks, with adjacent annual work accounting
// for the remainder of the observed dispatch gaps.
pub(super) const MAC_JANUARY_BUDGET_REVIEW_TIMEOUT_TICKS: u32 = 4_800;
const MAC_STORY_WINDOW_TIMEOUT_TICKS: u32 = 3_600;

/// CODE 2's post-event 0x26..0xb2 admission. The adaptive actor timer and
/// native action state are separate workers, not the shared road renderer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct MacLoopScheduler {
    elapsed: Duration,
    live_clock: bool,
    clock_origin: u32,
    /// TickCount spent in actor sweeps invoked synchronously from CODE 8.
    nested_actor_wait_ticks: u32,
    deadline: u32,
    palette: Option<palette::MacPaletteSchedule>,
    palette_tick_origin: u32,
    palette_uses_host_clock: bool,
    /// Native TickCount deadline `ffff8cb2` for CODE 6 export 109.
    actor_deadline: u32,
    /// Native signed WORD `ffff8c82` used to select the next 30/45-tick interval.
    actor_smoother: i16,
    /// Native WORD ffff8c80, accumulated after normal calendar dispatches.
    dispatch_counter: u16,
    /// CODE 14 phase 0 is suspended inside CODE 4 export 225.
    pub(super) january_budget_review_pending: bool,
    /// The final December phase returned; open the January review on a due event frame.
    pub(super) january_budget_review_open_pending: bool,
    /// TickCount at which the native January budget review was shown.
    pub(super) january_budget_review_started_at: Option<u32>,
    /// TickCount at which the automatic CODE 7 story window was shown.
    pub(super) mac_story_window_started_at: Option<u32>,
    /// TickCount deadline origin for the timed CODE 7 disaster paper.
    pub(super) mac_disaster_paper_started_at: Option<u32>,
    /// Deferred CODE 4 monthly-budget tail after a CODE 3 plant story returns.
    pub(super) mac_annual_story_continuation: Option<u8>,
    /// Suspended CODE 8 phase-21 technology/story call, resumed after CODE 7 returns.
    pub(super) mac_phase21_event_continuation: Option<super::rci::MacPhase21EventContinuation>,
    /// The CODE 2 `0x12fe` message box: centred lines held up to 30 s
    /// (`0xe86(0x1e)`) or until a click or key.
    pub(super) notice: Option<MacNotice>,
    /// A Mac SCEN resource or a point-bearing menu arm supplies the active point.
    pub(super) pending_action_point: Option<(i16, i16)>,
    /// CODE 10's synchronous 24-frame Earthquake prelude, advanced by TickCount.
    mac_earthquake_prelude: Option<MacEarthquakePrelude>,
    /// CODE 10 calls the sound gateway after CopyBits presents a shake frame.
    mac_earthquake_sound_pending: bool,
    /// CODE 10's successful action tail clears the CODE 9 effect pool.
    pending_effect_reset: Option<(usize, bool)>,
    /// CODE 7's current status-window message, separate from the story queue.
    pub(super) status_message: Option<MacStatusMessage>,
    /// Last represented CODE 10 Point, available to starts whose proposal
    /// does not write new coordinates.
    disaster_point: (i16, i16),
    /// Host drawable size used to derive the native map window geometry.
    viewport_size: Option<(u32, u32)>,
    /// A Fire Auto-Goto redraw occurs before the action's first marker scan.
    redraw_view_override: Option<map_redraw::MacMapRedrawView>,
    /// Known screen-space invalidation to flush during the next action pass.
    redraw_dirty_override: Option<map_redraw::MacMapClip>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MacStatusMessage {
    Story(u16),
    Weather(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct MacNotice {
    pub(super) text: MacNoticeText,
    start_tick: u32,
    pub(super) dismissed: bool,
    pub(super) button_down: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MacNoticeText {
    /// The monthly-budget fiscal-crisis warning, which suspends CODE 4.
    FiscalCrisis,
    /// CODE 13's bridge refusals: template `ffffb38c` ("Engineers Report:")
    /// with the message in its second slot.
    EngineersReport(&'static str),
    /// CODE 14's military results through jump-table `0x24a`: templates
    /// `ffffb9ce` (army), `b9d6` (air force), `b9de` (navy), `b9e6`
    /// (silos) and `b9ee` (no site), keyed by the saved base type.
    Military(u32),
    /// A fixed A5 line template with no continuation (CODE 5 placement
    /// refusals).
    Template(&'static [&'static str]),
}

/// CODE 5 `0xe0e` / `0xe40`: template `ffff9d52`.
pub(super) const MAC_EDGE_OF_MAP_LINES: &[&str] = &[
    "Sorry, you may not",
    "place this item on",
    "the edge of the map.",
];

/// CODE 5 `0x11da`: template `ffff9d6e`.
pub(super) const MAC_MARINA_SHORELINE_LINES: &[&str] =
    &["Marinas must be placed", "across shorelines."];

/// CODE 5 `0x1496`: template `ffff9d7a`.
pub(super) const MAC_DAM_WATERFALL_LINES: &[&str] = &[
    "HydroElectric Dams can only",
    "be placed on Waterfall Tiles.",
];

impl MacNoticeText {
    pub(super) fn lines(self) -> Vec<&'static str> {
        match self {
            Self::FiscalCrisis => vec![
                "Due to the current fiscal crisis,",
                "the city council urges you to",
                "cut back drastically on city",
                "expenditures.",
            ],
            Self::EngineersReport(message) => vec!["Engineers Report:", message],
            Self::Military(base_type) => match base_type {
                super::MILITARY_BASE_ARMY => vec!["The army has built a base in your city."],
                super::MILITARY_BASE_AIR_FORCE => {
                    vec!["An air force base has been placed here."]
                }
                super::MILITARY_BASE_NAVY => vec!["A naval base is built on your coastline."],
                super::MILITARY_BASE_MISSILE_SILOS => {
                    vec!["Six missile sites are placed in your city."]
                }
                _ => vec![
                    "The military is unable to find a suitable",
                    "location for a base near your city.  You",
                    "have the thanks of the nation for your",
                    "patriotic acquiesence.  SALUTE!!",
                ],
            },
            Self::Template(lines) => lines.to_vec(),
        }
    }
}

impl MacNotice {
    fn holds_dispatch(self, now: u32) -> bool {
        // CODE 2 export 66 compares the absolute wrapping deadline with
        // the current unsigned TickCount (BLS), before waiting for _Button.
        self.button_down || (!self.dismissed && now < self.start_tick.wrapping_add(1800))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MacLoopDispatch {
    Calendar,
    Action,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MacEarthquakePrelude {
    point: (i16, i16),
    frames_done: u8,
    deadline: u32,
}

impl MacLoopScheduler {
    #[cfg(test)]
    pub(super) fn actor_timer_diagnostics(&self) -> (u32, u16, i16) {
        (
            self.actor_deadline,
            self.dispatch_counter,
            self.actor_smoother,
        )
    }

    /// CODE 2 initializes both loop deadlines from one TickCount sample.
    pub(super) fn start_live_clock(&mut self, tick: u32) {
        self.live_clock = true;
        self.deadline = tick;
        self.actor_deadline = tick;
    }

    #[cfg(test)]
    pub(super) fn start_captured_clock(&mut self, tick: u32) {
        self.live_clock = false;
        self.elapsed = Duration::ZERO;
        self.clock_origin = tick;
        self.deadline = tick;
        self.actor_deadline = tick;
    }

    #[cfg(test)]
    pub(super) fn advance_captured_elapsed(&mut self, elapsed: Duration) -> u32 {
        assert!(!self.live_clock);
        self.advance_elapsed(elapsed)
    }

    #[cfg(test)]
    pub(super) fn install_palette(&mut self, palette: palette::MacPaletteSchedule, tick: u32) {
        self.palette = Some(palette);
        self.palette_tick_origin = tick.wrapping_sub(self.current_tick());
        self.palette_uses_host_clock = false;
    }

    pub(super) fn install_live_palette(&mut self, palette: palette::MacPaletteSchedule) {
        self.palette = Some(palette);
        self.palette_uses_host_clock = true;
    }

    pub(super) fn advance_palette(&mut self, speed: i16, now: u32) {
        self.advance_palette_with_clock(speed, now, super::title_flow::mac_tick_count);
    }

    fn advance_palette_with_clock(&mut self, speed: i16, now: u32, tick: impl FnMut() -> u32) {
        if let Some(palette) = &mut self.palette {
            if self.palette_uses_host_clock {
                // Each check and refresh samples the same host clock as the
                // title, including calls during a long calendar scan.
                palette.update(speed, tick, || true);
            } else {
                // Deterministic scheduler callers supply their virtual frame
                // tick; they do not depend on the host clock.
                let tick = self.palette_tick_origin.wrapping_add(now);
                palette.update(speed, || tick, || true);
            }
        }
    }

    pub(super) fn palette_phases(&self) -> (u8, u8) {
        self.palette
            .map(|palette| (palette.fast.phase, palette.slow.phase))
            .unwrap_or((0, 0))
    }

    pub(super) fn current_tick(&self) -> u32 {
        Self::sample_tick(self.live_clock, self.clock_origin, self.elapsed)
    }

    /// CODE 8's accepted non-portal XUND path calls CODE 2 `FUN_00000372`,
    /// which stores `_TickCount() + 30` into the independent CODE 6 actor
    /// deadline (`ffff8cb2`). The event/SystemTask tail is not represented by
    /// this deadline update.
    pub(super) fn defer_actor_sweep_for_xund_timing_at(&mut self, now: u32) {
        self.actor_deadline = now.wrapping_add(30);
    }

    pub(super) fn live_clock_enabled(&self) -> bool {
        self.live_clock
    }

    pub(super) fn note_actor_action_point(&mut self, point: (i16, i16)) {
        self.disaster_point = point;
        self.pending_action_point = Some(point);
    }

    pub(super) fn note_nested_actor_wait_ticks(&mut self, ticks: u32) {
        self.nested_actor_wait_ticks = self.nested_actor_wait_ticks.wrapping_add(ticks);
    }

    pub(super) fn set_viewport_size(&mut self, size: (u32, u32)) {
        self.viewport_size = Some(size);
    }
    pub(super) fn viewport_size(&self) -> Option<(u32, u32)> {
        self.viewport_size
    }
    pub(super) fn load_scenario_point(&mut self, action: u16, (x, y): (u8, u8)) {
        // CODE 4 writes SCEN coordinates even when the opening selector is zero.
        self.disaster_point = (i16::from(x), i16::from(y));
        self.pending_action_point = (action != 0).then_some(self.disaster_point);
    }

    fn begin_mac_earthquake_prelude(&mut self, point: (i16, i16), now: u32) {
        self.mac_earthquake_sound_pending = false;
        self.mac_earthquake_prelude = Some(MacEarthquakePrelude {
            point,
            frames_done: 0,
            deadline: now.wrapping_add(MAC_EARTHQUAKE_FIRST_FRAME_TICKS),
        });
    }

    fn mac_earthquake_prelude_active(&self) -> bool {
        self.mac_earthquake_prelude.is_some()
    }

    pub(super) fn cancel_mac_earthquake_prelude(&mut self) {
        self.mac_earthquake_prelude = None;
        self.mac_earthquake_sound_pending = false;
    }

    pub(super) fn take_mac_earthquake_sound_request(&mut self) -> bool {
        std::mem::take(&mut self.mac_earthquake_sound_pending)
    }

    fn set_mac_earthquake_sound_pending(&mut self) {
        self.mac_earthquake_sound_pending = true;
    }

    pub(super) fn mac_earthquake_shake_phase(&self) -> Option<u8> {
        self.mac_earthquake_prelude
            .and_then(|prelude| prelude.frames_done.checked_sub(1))
    }

    fn mac_earthquake_prelude(&self) -> Option<MacEarthquakePrelude> {
        self.mac_earthquake_prelude
    }

    fn set_mac_earthquake_prelude(&mut self, prelude: Option<MacEarthquakePrelude>) {
        self.mac_earthquake_prelude = prelude;
    }

    fn advance_elapsed(&mut self, elapsed: Duration) -> u32 {
        self.elapsed = self.elapsed.saturating_add(elapsed);
        Self::sample_tick(self.live_clock, self.clock_origin, self.elapsed)
    }

    fn sample_tick(live_clock: bool, origin: u32, elapsed: Duration) -> u32 {
        if live_clock {
            super::title_flow::mac_tick_count()
        } else {
            origin.wrapping_add(Self::tick_at(elapsed))
        }
    }

    fn tick_at(elapsed: Duration) -> u32 {
        (elapsed.as_nanos() * 60 / 1_000_000_000) as u32
    }

    fn admit_at(
        &mut self,
        mode: i16,
        speed: i16,
        check: u32,
        refresh: u32,
    ) -> Option<MacLoopDispatch> {
        self.admit_at_with_refresh(mode, speed, check, || refresh)
    }

    fn admit_at_with_refresh(
        &mut self,
        mode: i16,
        speed: i16,
        check: u32,
        mut refresh_tick: impl FnMut() -> u32,
    ) -> Option<MacLoopDispatch> {
        if !matches!(mode, 1 | 2) || speed <= 1 || check <= self.deadline {
            return None;
        }
        let interval = match speed {
            2 => 36,
            3 => 12,
            4 => 0,
            // Invalid selectors would address outside the native menu table.
            _ => return None,
        };
        self.deadline = refresh_tick().wrapping_add(interval);
        Some(if mode == 1 {
            MacLoopDispatch::Calendar
        } else {
            MacLoopDispatch::Action
        })
    }

    fn finish_dispatch(&mut self) {
        // The native WORD increment occurs after the worker returns.
        self.dispatch_counter = self.dispatch_counter.wrapping_add(1);
    }

    fn due_actor_sweep(&mut self, run_state: i16, speed: i16, now: u32) -> bool {
        self.due_actor_sweep_with_refresh(run_state, speed, now, || now)
    }

    fn due_actor_sweep_with_refresh(
        &mut self,
        run_state: i16,
        speed: i16,
        check_tick: u32,
        mut refresh_tick: impl FnMut() -> u32,
    ) -> bool {
        if speed <= 1 {
            return false;
        }
        if check_tick <= self.actor_deadline {
            return false;
        }

        // CODE 2 `0x336..0x360`: scale the WORD counter by four with WORD
        // wrap, sign-extend it through ADDA.W, smooth, and store the result.
        let scaled_counter = self.dispatch_counter.wrapping_mul(4) as i16;
        let sum = 7i32 * i32::from(self.actor_smoother) + i32::from(scaled_counter);
        self.actor_smoother = (sum / 8) as i16;
        self.dispatch_counter = 0;
        let interval = if run_state == 2 || self.actor_smoother >= 6 {
            30
        } else {
            45
        };
        // CODE 2 calls _TickCount again after the smoothing arithmetic and
        // bases the next actor deadline on this fresh sample.
        self.actor_deadline = refresh_tick().wrapping_add(interval);
        true
    }
}

fn mac_tick_at_or_after(now: u32, deadline: u32) -> bool {
    now.wrapping_sub(deadline) < 0x8000_0000
}

impl ViewerState {
    pub(super) fn take_pending_mac_earthquake_sound(&mut self) -> bool {
        self.mac_loop_scheduler.take_mac_earthquake_sound_request()
    }

    /// CODE 4 restarts the January review's hourglass when the user clicks
    /// inside the budget window, even when the click is not on a control.
    pub(super) fn note_mac_january_budget_review_window_click(&mut self) {
        if self.engine_fidelity == EngineFidelity::Mac68k
            && self.mac_loop_scheduler.january_budget_review_pending
            && self.city_info_dialog == Some(CityInfoDialog::Budget)
        {
            let now = self.mac_loop_scheduler.current_tick();
            self.mac_loop_scheduler.january_budget_review_started_at = Some(now);
        }
    }

    pub(super) fn open_mac_fiscal_crisis_notice(&mut self) {
        self.mac_loop_scheduler.notice = Some(MacNotice {
            text: MacNoticeText::FiscalCrisis,
            start_tick: self.mac_loop_scheduler.current_tick(),
            dismissed: false,
            button_down: false,
        });
        self.open_city_info_dialog(CityInfoDialog::FiscalCrisis);
    }

    /// A tool action's CODE 13 refusal; the scheduler is not running, so the
    /// box only holds input until it is dismissed or times out.
    pub(super) fn open_mac_engineers_notice(&mut self, message: &'static str) {
        self.open_mac_text_notice(MacNoticeText::EngineersReport(message));
    }

    /// CODE 2 `0x12fe` text box without a scheduler continuation.
    pub(super) fn open_mac_text_notice(&mut self, text: MacNoticeText) {
        self.mac_loop_scheduler.notice = Some(MacNotice {
            text,
            start_tick: self.mac_loop_scheduler.current_tick(),
            dismissed: false,
            button_down: false,
        });
    }

    /// CODE 3 `0x29ac` shows its window only while `_StillDown` holds the
    /// click that opened it, then disposes it.
    pub(super) fn open_mac_hold_notice(&mut self, text: MacNoticeText) {
        self.open_mac_text_notice(text);
        if let Some(notice) = self.mac_loop_scheduler.notice.as_mut() {
            notice.dismissed = true;
        }
    }

    /// Closes a dismissed or timed-out notice that has no scheduler
    /// continuation.
    pub(super) fn expire_mac_engineers_notice(&mut self) {
        let now = self.mac_loop_scheduler.current_tick();
        if self.mac_loop_scheduler.notice.is_some_and(|notice| {
            matches!(
                notice.text,
                MacNoticeText::EngineersReport(_)
                    | MacNoticeText::Military(_)
                    | MacNoticeText::Template(_)
            ) && !notice.holds_dispatch(now)
        }) {
            self.mac_loop_scheduler.notice = None;
        }
    }

    pub(super) fn redraw_mac_map(&mut self) {
        if self.show_underground {
            if self.mac_loop_scheduler.viewport_size.is_some() {
                let (_, speed) = self.mac_scheduler_inputs();
                let scheduler = &mut self.mac_loop_scheduler;
                let now = scheduler.current_tick();
                map_redraw::redraw_underground_palette(&mut |_| {
                    scheduler.advance_palette(speed, now)
                });
            }
            return;
        }
        let Some(view) = self.mac_map_redraw_view() else {
            return;
        };
        let (_, speed) = self.mac_scheduler_inputs();
        let scheduler = &mut self.mac_loop_scheduler;
        let now = scheduler.current_tick();
        let effects =
            view.redraw_markers_with_palette(&self.city, &mut self.mac_process_rng, &mut |_| {
                scheduler.advance_palette(speed, now)
            });
        effects.apply(&mut self.city, &mut self.mac_app_lfsr);
    }

    pub(super) fn advance_mac_presentation_palettes(&mut self) {
        let (_, speed) = self.mac_scheduler_inputs();
        let scheduler = &mut self.mac_loop_scheduler;
        let now = scheduler.current_tick();
        // CODE 14 phases 23 and 24 each contain three direct export 130
        // calls. Their intervening presentation workers are not all ported.
        for _ in 0..3 {
            scheduler.advance_palette(speed, now);
        }
    }

    /// CODE 2 MENU 1004 queues a selector before the post-event poll.
    pub(super) fn queue_mac_manual_disaster(&mut self, kind: DisasterKind) -> bool {
        if self.mode != AppMode::CityView
            || self.mac_loop_scheduler.mac_earthquake_prelude_active()
            || !matches!(
                self.city.mac_state_misc_u32_at(MISC_CITY_MODE_OFFSET),
                Some(CITY_MODE_GAMEPLAY | CITY_MODE_DISASTER)
            )
        {
            return false;
        }
        let (selector, point) = match kind {
            DisasterKind::Fire => {
                // The menu stores a point, but selector 1 draws a new pair
                // from the developed hotspot after the calendar admission.
                let point = scenario_action::fire_origin(&self.city, &mut self.mac_process_rng);
                (scenario_action::FIRE_ACTION, Some(point))
            }
            DisasterKind::Flood => {
                let (x, y) = self.city.mac_kind2_hotspot().unwrap_or((0, 0));
                (scenario_action::FLOOD_ACTION, Some((x as i16, y as i16)))
            }
            DisasterKind::Earthquake | DisasterKind::Tornado => {
                let selector = match kind {
                    DisasterKind::Earthquake => scenario_action::EARTHQUAKE_ACTION,
                    _ => scenario_action::TORNADO_ACTION,
                };
                let (x, y) = mac_random_interior_map_tile(&mut self.mac_process_rng);
                (selector, Some((x as i16, y as i16)))
            }
            DisasterKind::Monster | DisasterKind::Rioters => {
                let (x, y) = self.city.mac_kind2_hotspot().unwrap_or((0, 0));
                let mut jitter = |anchor: u16| {
                    (anchor as i16)
                        .wrapping_add((self.mac_process_rng.random_u16() & 31) as i16 - 15)
                };
                let selector = if kind == DisasterKind::Rioters {
                    riot::RIOTERS_ACTION
                } else {
                    scenario_action::HOLLYWOOD_ACTION
                };
                (selector, Some((jitter(x), jitter(y))))
            }
            DisasterKind::Hurricane => (scenario_action::HURRICANE_ACTION, None),
            DisasterKind::AirCrash => (scenario_action::AIR_CRASH_ACTION, None),
            _ => return false,
        };
        self.close_tool_menu();
        self.close_modal_dialogs();
        self.cancel_active_drag();
        self.mac_loop_scheduler.pending_action_point = point;
        if let Some(point) = point {
            self.mac_loop_scheduler.disaster_point = point;
        }
        self.city.set_mac_pending_action(u32::from(selector));
        true
    }

    pub(super) fn advance_mac_frame_simulation(&mut self, elapsed: Duration) -> GameClockAdvance {
        let actor_wait_ticks = self.begin_mac_frame_actor_phase(elapsed);
        self.finish_mac_frame_calendar_phase(Duration::ZERO, actor_wait_ticks)
    }

    pub(super) fn mac_scheduler_inputs(&self) -> (i16, i16) {
        let speed = match self.traffic.speed() {
            GameSpeed::Paused => 1,
            GameSpeed::Turtle => 2,
            GameSpeed::Llama => 3,
            GameSpeed::Cheetah | GameSpeed::AfricanSwallow => 4,
        };
        // Mac CODE 4 owns MISC +0x04 as its run-state gate for either layout.
        let run_state = self
            .city
            .mac_state_misc_u32_at(MISC_CITY_MODE_OFFSET)
            .unwrap_or(CITY_MODE_GAMEPLAY) as i16;
        (run_state, speed)
    }

    /// CODE 2 runs the due CODE 6 sweep before reading a gameplay event.
    pub(super) fn begin_mac_frame_actor_phase(&mut self, elapsed: Duration) -> u32 {
        self.begin_mac_frame_actor_phase_with_tick_refresh(elapsed, || Duration::ZERO)
    }

    pub(super) fn begin_mac_frame_actor_phase_with_tick_refresh(
        &mut self,
        elapsed: Duration,
        mut since_frame_sample: impl FnMut() -> Duration,
    ) -> u32 {
        let mut now = self.mac_loop_scheduler.advance_elapsed(elapsed);
        if self.mode == AppMode::CityView
            && self.city_info_dialog
                == Some(CityInfoDialog::Newspaper(NewspaperEdition::MacStoryWindow))
        {
            let expired = self
                .mac_loop_scheduler
                .mac_story_window_started_at
                .is_some_and(|started_at| {
                    mac_tick_at_or_after(
                        now,
                        started_at.wrapping_add(MAC_STORY_WINDOW_TIMEOUT_TICKS),
                    )
                });
            if expired {
                self.close_city_info_dialog();
            } else {
                return 0;
            }
        }
        if self.mode == AppMode::CityView
            && self.city_info_dialog
                == Some(CityInfoDialog::Newspaper(NewspaperEdition::MacDisaster))
        {
            let expired = self
                .mac_loop_scheduler
                .mac_disaster_paper_started_at
                .is_some_and(|started_at| {
                    mac_tick_at_or_after(
                        now,
                        started_at.wrapping_add(MAC_STORY_WINDOW_TIMEOUT_TICKS),
                    )
                });
            if expired {
                self.close_city_info_dialog();
            } else {
                return 0;
            }
        }
        if self.mode == AppMode::CityView
            && self.city_info_dialog.is_none()
            && self
                .mac_loop_scheduler
                .mac_phase21_event_continuation
                .is_some()
        {
            self.resume_mac_phase21_event_draws();
            return 0;
        }
        // TickCount continues while the map editor is open, but the Mac
        // simulation callback belongs to the live city view. Keep editor
        // frames out of both the actor sweep and calendar/action dispatcher.
        // The military offer and the CODE 11 `0x4f4`/`0xb38` pickers run their
        // own event loops, so the main idle loop does not reach the scheduler.
        if self.mode != AppMode::CityView
            || self.mac_modal_loop_open()
            || self
                .city_info_dialog
                .is_some_and(CityInfoDialog::holds_mac_simulation)
            || (self.mac_loop_scheduler.january_budget_review_pending
                && !self.mac_loop_scheduler.january_budget_review_open_pending)
            || self.mac_loop_scheduler.notice.is_some()
        {
            return 0;
        }
        let (run_state, speed) = self.mac_scheduler_inputs();
        self.mac_loop_scheduler.advance_palette(speed, now);
        if self.mac_loop_scheduler.mac_earthquake_prelude_active() {
            return 0;
        }
        let actor_check_tick = now;
        let elapsed_at_frame_sample = self.mac_loop_scheduler.elapsed;
        let live_clock = self.mac_loop_scheduler.live_clock;
        let clock_origin = self.mac_loop_scheduler.clock_origin;
        // Native CODE 2 checks the independent actor timer before CODE 14's
        // calendar deadline. The Mac actor pass includes kind-1/2/3/5/6/9/16,
        // kind-10/12 trains, sailboat, and tornado handlers. It remains a
        // bounded port: draw-time cleanup and original-session QuickDraw
        // chronology are not established. The
        // rail-head counter is rebuilt here and shared with its constructor
        // and monthly producer. This does not enter the PE actor or
        // road-traffic path.
        if self
            .mac_loop_scheduler
            .due_actor_sweep_with_refresh(run_state, speed, now, || {
                MacLoopScheduler::sample_tick(
                    live_clock,
                    clock_origin,
                    elapsed_at_frame_sample.saturating_add(since_frame_sample()),
                )
            })
        {
            // Zoom gates the native redraw helper, not the actor update.
            let native_zoom = (crate::traffic::traffic_shape_scale_band(self.zoom) / 500) as u16;
            let mut actor_action_point = None;
            let redraw_view = self.mac_map_redraw_view();
            let scheduler = &mut self.mac_loop_scheduler;
            let sound_requests = tick_mac_actors_with_tick_source_and_redraw(
                &mut self.city,
                &mut self.mac_process_rng,
                &mut self.mac_game_rng,
                &mut self.mac_app_lfsr,
                &mut self.mac_kind2_sound_deadline,
                native_zoom,
                &mut now,
                &mut actor_action_point,
                &mut |virtual_tick| {
                    if live_clock {
                        // The worker's virtual wait delta represents native
                        // presentation waits that are not yet blocked on the host.
                        super::title_flow::mac_tick_count()
                            .wrapping_add(virtual_tick.wrapping_sub(actor_check_tick))
                    } else {
                        virtual_tick
                    }
                },
                redraw_view,
                &mut |_| scheduler.advance_palette(speed, actor_check_tick),
            );
            if let Some(point) = actor_action_point {
                self.mac_loop_scheduler.disaster_point = point;
                self.mac_loop_scheduler.pending_action_point = Some(point);
            }
            for sound in sound_requests {
                self.queue_disaster_extra_sounds(sound, 1);
            }
        }
        now.wrapping_sub(actor_check_tick)
    }

    /// CODE 2 reloads run state and speed after its event handler returns.
    pub(super) fn finish_mac_frame_calendar_phase(
        &mut self,
        elapsed: Duration,
        actor_wait_ticks: u32,
    ) -> GameClockAdvance {
        self.finish_mac_frame_calendar_phase_with_tick_refresh(elapsed, actor_wait_ticks, || {
            Duration::ZERO
        })
    }

    /// CODE 2 samples TickCount again after the calendar due check before
    /// storing the next deadline. The SDL runtime provides elapsed time since
    /// its frame-start sample; deterministic callers retain equal samples.
    pub(super) fn finish_mac_frame_calendar_phase_with_tick_refresh(
        &mut self,
        elapsed: Duration,
        actor_wait_ticks: u32,
        since_frame_start: impl FnMut() -> Duration,
    ) -> GameClockAdvance {
        self.finish_mac_frame_calendar_phase_with_tick_refresh_and_budget_pointer(
            elapsed,
            actor_wait_ticks,
            false,
            since_frame_start,
        )
    }

    /// A held control keeps CODE 4 inside its `_StillDown` loop, so the
    /// January review's modal timeout cannot be processed until release.
    pub(super) fn finish_mac_frame_calendar_phase_with_tick_refresh_and_budget_pointer(
        &mut self,
        elapsed: Duration,
        actor_wait_ticks: u32,
        budget_pointer_down: bool,
        since_frame_start: impl FnMut() -> Duration,
    ) -> GameClockAdvance {
        self.finish_mac_frame_calendar_phase_with_music(
            elapsed,
            actor_wait_ticks,
            budget_pointer_down,
            since_frame_start,
            &mut |_| {},
        )
    }

    pub(super) fn finish_mac_frame_calendar_phase_with_music(
        &mut self,
        elapsed: Duration,
        actor_wait_ticks: u32,
        budget_pointer_down: bool,
        since_frame_start: impl FnMut() -> Duration,
        music_callback: &mut impl FnMut(&mut ViewerState),
    ) -> GameClockAdvance {
        let advance = self.finish_mac_frame_calendar_phase_step(
            elapsed,
            actor_wait_ticks,
            budget_pointer_down,
            since_frame_start,
            music_callback,
        );
        self.open_pending_mac_parade();
        advance
    }

    fn finish_mac_frame_calendar_phase_step(
        &mut self,
        elapsed: Duration,
        actor_wait_ticks: u32,
        budget_pointer_down: bool,
        mut since_frame_start: impl FnMut() -> Duration,
        music_callback: &mut impl FnMut(&mut ViewerState),
    ) -> GameClockAdvance {
        let actor_wait_ticks = actor_wait_ticks.wrapping_add(std::mem::take(
            &mut self.mac_loop_scheduler.nested_actor_wait_ticks,
        ));
        let mut now = self
            .mac_loop_scheduler
            .advance_elapsed(elapsed)
            .wrapping_add(actor_wait_ticks);
        if self.mode == AppMode::CityView
            && self.city_info_dialog
                == Some(CityInfoDialog::Newspaper(NewspaperEdition::MacDisaster))
            && self
                .mac_loop_scheduler
                .mac_disaster_paper_started_at
                .is_some_and(|started_at| {
                    mac_tick_at_or_after(
                        now,
                        started_at.wrapping_add(MAC_STORY_WINDOW_TIMEOUT_TICKS),
                    )
                })
        {
            self.close_city_info_dialog();
        }
        let fiscal_notice_resumable = self
            .mac_loop_scheduler
            .notice
            .is_some_and(|notice| !notice.holds_dispatch(now));
        if self.mode != AppMode::CityView
            || self.mac_modal_loop_open()
            || self.city_info_dialog.is_some_and(|dialog| {
                dialog.holds_mac_simulation()
                    && !(fiscal_notice_resumable && dialog == CityInfoDialog::FiscalCrisis)
            })
        {
            return GameClockAdvance::default();
        }
        if self.mac_loop_scheduler.mac_earthquake_prelude_active() {
            self.advance_mac_earthquake_prelude(now, music_callback);
            return GameClockAdvance::default();
        }
        if self.mac_loop_scheduler.january_budget_review_pending
            && self.mac_loop_scheduler.january_budget_review_open_pending
            && self.city_info_dialog.is_none()
        {
            // The review runs inside the next admitted CODE 14 dispatch
            // (R39: December return 16741, actor pass 16748, review dispatch
            // 16754), so outer frames before that deadline only run actors.
            let (run_state, speed) = self.mac_scheduler_inputs();
            let elapsed_at_frame_start = self.mac_loop_scheduler.elapsed;
            let live_clock = self.mac_loop_scheduler.live_clock;
            let clock_origin = self.mac_loop_scheduler.clock_origin;
            let admitted =
                self.mac_loop_scheduler
                    .admit_at_with_refresh(run_state, speed, now, || {
                        MacLoopScheduler::sample_tick(
                            live_clock,
                            clock_origin,
                            elapsed_at_frame_start.saturating_add(since_frame_start()),
                        )
                        .wrapping_add(actor_wait_ticks)
                    });
            if admitted.is_none() {
                return GameClockAdvance::default();
            }
            self.city.set_saved_date_and_day(
                crate::city::CityDate {
                    year: self.game_clock.year(),
                    month: self.game_clock.month(),
                },
                self.game_clock.day(),
            );
            self.mac_loop_scheduler.january_budget_review_open_pending = false;
            self.mac_loop_scheduler.january_budget_review_started_at = Some(now);
            self.open_january_budget_review();
            return GameClockAdvance::default();
        }
        if !budget_pointer_down
            && self.mac_loop_scheduler.january_budget_review_pending
            && self
                .mac_loop_scheduler
                .january_budget_review_started_at
                .is_some_and(|started_at| {
                    now.wrapping_sub(started_at) >= MAC_JANUARY_BUDGET_REVIEW_TIMEOUT_TICKS
                })
            && self.city_info_dialog == Some(CityInfoDialog::Budget)
        {
            self.close_city_info_dialog();
        }
        let resumed_notice = if let Some(notice) = self.mac_loop_scheduler.notice {
            if notice.holds_dispatch(now) {
                return GameClockAdvance::default();
            }
            if notice.text == MacNoticeText::FiscalCrisis {
                self.resume_mac_fiscal_notice_continuation();
                true
            } else {
                self.mac_loop_scheduler.notice = None;
                false
            }
        } else {
            false
        };
        let (run_state, speed) = self.mac_scheduler_inputs();
        let advance = if resumed_notice {
            // Return to the outer loop after the suspended CODE 14 callback.
            // Native CODE 2 checks the actor timer on its next turn with a
            // fresh TickCount; an inline check here reuses this frame's sample.
            // Preserve the callback's completion signal without admitting a
            // second calendar step in the same frame.
            GameClockAdvance { days: 1, months: 1 }
        } else if self.mac_loop_scheduler.january_budget_review_pending
            && !self.mac_loop_scheduler.january_budget_review_open_pending
        {
            if self.city_info_dialog.is_some_and(|dialog| {
                dialog == CityInfoDialog::Budget || dialog.holds_mac_simulation()
            }) {
                return GameClockAdvance::default();
            }
            self.mac_loop_scheduler.january_budget_review_pending = false;
            self.mac_loop_scheduler.january_budget_review_open_pending = false;
            self.mac_loop_scheduler.january_budget_review_started_at = None;
            self.finish_mac_january_budget_review();
            if let Some(notice) = self.mac_loop_scheduler.notice.as_mut() {
                notice.start_tick = MacLoopScheduler::sample_tick(
                    self.mac_loop_scheduler.live_clock,
                    self.mac_loop_scheduler.clock_origin,
                    self.mac_loop_scheduler
                        .elapsed
                        .saturating_add(since_frame_start()),
                )
                .wrapping_add(actor_wait_ticks);
                return GameClockAdvance::default();
            }
            self.mac_loop_scheduler.finish_dispatch();
            GameClockAdvance { days: 1, months: 1 }
        } else {
            let elapsed_at_frame_start = self.mac_loop_scheduler.elapsed;
            let live_clock = self.mac_loop_scheduler.live_clock;
            let clock_origin = self.mac_loop_scheduler.clock_origin;
            let mut refreshed_now = now;
            let dispatch =
                self.mac_loop_scheduler
                    .admit_at_with_refresh(run_state, speed, now, || {
                        refreshed_now = MacLoopScheduler::sample_tick(
                            live_clock,
                            clock_origin,
                            elapsed_at_frame_start.saturating_add(since_frame_start()),
                        )
                        .wrapping_add(actor_wait_ticks);
                        refreshed_now
                    });
            now = refreshed_now;
            match dispatch {
                Some(MacLoopDispatch::Calendar) => {
                    let start = self.game_clock;
                    self.game_clock = start.wrapping_add_days(1);
                    let advance = GameClockAdvance {
                        days: 1,
                        months: u32::from(start.month() != self.game_clock.month()),
                    };
                    let mac_annual_review_due = !mac_auto_budget_enabled_for_city(&self.city)
                        && ((advance.months == 1
                            && self.game_clock.month() == 1
                            && self.mac_annual_budget_due(
                                self.game_clock.year(),
                                self.game_clock.month(),
                            ))
                            || (self.game_clock.month() == 12
                                && self.game_clock.day() == crate::game_clock::DAYS_PER_MONTH - 1
                                && self.mac_annual_budget_due(
                                    self.game_clock.year().saturating_add(1),
                                    1,
                                )));
                    if mac_annual_review_due {
                        if self.game_clock.month() == 12 {
                            // CODE 14 enters the annual review on the final
                            // December day. Return that day's completed phase
                            // at the December age, then show January while
                            // holding settlement and CODE 3 until review return.
                            // The native annual worker publishes January's
                            // saved date after the review closes.
                            self.apply_game_clock_advance(start, advance);
                            self.game_clock = self.game_clock.wrapping_add_days(1);
                            self.mac_loop_scheduler.january_budget_review_pending = true;
                            self.mac_loop_scheduler.january_budget_review_open_pending = true;
                            self.mac_loop_scheduler.january_budget_review_started_at = None;
                            self.mac_loop_scheduler.finish_dispatch();
                            return advance;
                        }
                        // The January-rollover fallback persists the January
                        // display date before showing the review. Normal live
                        // year boundaries enter through the deferred
                        // December branch above.
                        self.city.set_saved_date_and_day(
                            crate::city::CityDate {
                                year: self.game_clock.year(),
                                month: self.game_clock.month(),
                            },
                            self.game_clock.day(),
                        );
                        self.query_status_pinned = false;
                        self.mac_loop_scheduler.january_budget_review_pending = true;
                        self.mac_loop_scheduler.january_budget_review_open_pending = false;
                        self.mac_loop_scheduler.january_budget_review_started_at = Some(now);
                        self.open_january_budget_review();
                        return advance;
                    }
                    self.apply_game_clock_advance(start, advance);
                    if let Some(notice) = self.mac_loop_scheduler.notice.as_mut() {
                        notice.start_tick = MacLoopScheduler::sample_tick(
                            self.mac_loop_scheduler.live_clock,
                            self.mac_loop_scheduler.clock_origin,
                            self.mac_loop_scheduler
                                .elapsed
                                .saturating_add(since_frame_start()),
                        )
                        .wrapping_add(actor_wait_ticks);
                        return GameClockAdvance::default();
                    }
                    self.mac_loop_scheduler.finish_dispatch();
                    advance
                }
                Some(MacLoopDispatch::Action) => {
                    // CODE 2 calls the same pending/active dispatcher in mode 2.
                    // A successful replacement has already run its first pass.
                    if !self.consume_mac_pending_action(&mut now, music_callback) {
                        self.advance_mac_scenario_action_with_music(&mut now, music_callback);
                    }
                    self.mac_loop_scheduler.finish_dispatch();
                    GameClockAdvance::default()
                }
                None => GameClockAdvance::default(),
            }
        };
        // Mode 1 polls pending after the optional calendar step, even paused.
        if run_state == 1 && self.city.mac_pending_action() != 0 {
            let started = self.consume_mac_pending_action(&mut now, music_callback);
            // CODE 10 clears an unmatched/rejected selector, then falls
            // through to the active action pass when one is still live.
            // Selector 11 is not consumed here because its worker is not
            // modeled; the retained pending word keeps it distinguishable.
            if !started
                && self.city.mac_pending_action() == 0
                && scenario_action::mac_scenario_action_active(&self.city)
            {
                self.advance_mac_scenario_action_with_music(&mut now, music_callback);
            }
        }
        advance
    }

    fn resume_mac_fiscal_notice_continuation(&mut self) {
        self.mac_loop_scheduler.notice = None;
        self.close_city_info_dialog();
        self.finish_mac_monthly_budget_publication(self.game_clock.month());
        self.mac_loop_scheduler.finish_dispatch();
    }

    fn advance_mac_earthquake_prelude(
        &mut self,
        now: u32,
        music_callback: &mut impl FnMut(&mut ViewerState),
    ) {
        let Some(mut prelude) = self.mac_loop_scheduler.mac_earthquake_prelude() else {
            return;
        };
        // CODE 10 records TickCount, copies the captured city frame to the
        // shifted destination on even frames (identity on odd frames),
        // requests SND 504, then polls until start_tick + 5. The live caller
        // advances one frame at a time; poll count depends on host clock rate.
        if !mac_tick_at_or_after(now, prelude.deadline) {
            return;
        }
        if prelude.frames_done < MAC_EARTHQUAKE_SHAKE_FRAMES {
            self.mac_loop_scheduler.set_mac_earthquake_sound_pending();
            prelude.frames_done += 1;
            prelude.deadline = now.wrapping_add(MAC_EARTHQUAKE_FRAME_WAIT_TICKS);
            self.mac_loop_scheduler
                .set_mac_earthquake_prelude(Some(prelude));
            return;
        }

        self.mac_loop_scheduler.set_mac_earthquake_prelude(None);
        let mut worker_now = now;
        scenario_action::seed_earthquake(
            &mut self.city,
            prelude.point,
            &mut self.mac_process_rng,
            &mut worker_now,
            &mut self.mac_app_lfsr,
        );
        self.advance_mac_scenario_action_with_music(&mut worker_now, music_callback);
    }

    fn consume_mac_pending_action(
        &mut self,
        now: &mut u32,
        music_callback: &mut impl FnMut(&mut ViewerState),
    ) -> bool {
        let selector = self.city.mac_pending_action() as u16;
        // Selector 11's terrain-height worker is still unmodeled.
        if matches!(selector, 0 | 11) {
            return false;
        }
        let scenario_point = self
            .city
            .take_mac_scenario_pending_point()
            .map(|(x, y)| (i16::from(x), i16::from(y)));
        let point = self
            .mac_loop_scheduler
            .pending_action_point
            .take()
            .or(scenario_point);
        if let Some(point) = point {
            self.mac_loop_scheduler.disaster_point = point;
        }
        // The selector can be restored from a save while the Point lives in the app.
        let point = self.mac_loop_scheduler.disaster_point;
        self.city.set_mac_pending_action(0);
        let was_gameplay =
            self.city.mac_state_misc_u32_at(MISC_CITY_MODE_OFFSET) == Some(CITY_MODE_GAMEPLAY);
        let started = match selector {
            scenario_action::ACTOR_IGNITION_ACTION | scenario_action::MONSTER_IGNITION_ACTION => {
                scenario_action::begin_action(&mut self.city, selector);
                true
            }
            scenario_action::FIRE_ACTION => {
                let started = scenario_action::seed_fire(
                    &mut self.city,
                    &mut self.mac_loop_scheduler.disaster_point,
                    &mut self.mac_process_rng,
                    now,
                    &mut self.mac_app_lfsr,
                );
                if started && self.auto_goto_enabled {
                    let (x, y) = self.mac_loop_scheduler.disaster_point;
                    // Both the spiral and fallback branches of CODE 10's
                    // Fire start center on the accepted candidate.
                    self.pending_disaster_auto_goto = Some((x as usize, y as usize));
                    if let Some(mut view) = self.mac_map_redraw_view() {
                        view.center_on(&self.city, x as usize, y as usize);
                        let (_, speed) = self.mac_scheduler_inputs();
                        let scheduler = &mut self.mac_loop_scheduler;
                        let effects = view.redraw_markers_with_palette(
                            &self.city,
                            &mut self.mac_process_rng,
                            &mut |_| scheduler.advance_palette(speed, *now),
                        );
                        effects.apply(&mut self.city, &mut self.mac_app_lfsr);
                        self.mac_loop_scheduler.redraw_view_override = Some(view);
                    }
                }
                started
            }
            scenario_action::FLOOD_ACTION => {
                let started = hurricane::start_flood(
                    &mut self.city,
                    &mut self.mac_loop_scheduler.disaster_point,
                    &mut self.mac_app_lfsr,
                );
                if started {
                    self.queue_disaster_extra_sounds(PlacementSound::Flood, 1);
                }
                started
            }
            scenario_action::TOXIC_SPILL_ACTION => {
                scenario_action::seed_toxic_spill(&mut self.city, point)
            }
            riot::RIOTERS_ACTION | riot::REPEATED_RIOTERS_ACTION => {
                let count = riot::start(
                    &mut self.city,
                    selector,
                    &mut self.mac_loop_scheduler.disaster_point,
                    &mut self.mac_process_rng,
                );
                self.queue_disaster_extra_sounds(PlacementSound::Riot, count);
                count != 0
            }
            scenario_action::EARTHQUAKE_ACTION => {
                self.mac_loop_scheduler
                    .begin_mac_earthquake_prelude(point, *now);
                true
            }
            scenario_action::TORNADO_ACTION => {
                let started =
                    scenario_action::seed_tornado(&mut self.city, point, &mut self.mac_process_rng);
                if started {
                    let (x, y) = (
                        point.0.clamp(0, 127) as usize,
                        point.1.clamp(0, 127) as usize,
                    );
                    self.mac_loop_scheduler.redraw_dirty_override = self
                        .mac_map_redraw_view()
                        .and_then(|view| view.tornado_dirty_bounds(&self.city, x, y));
                }
                if started && self.auto_goto_enabled {
                    let (x, y) = (point.0.clamp(0, 127), point.1.clamp(0, 127));
                    self.pending_disaster_auto_goto = Some((x as usize, y as usize));
                    if let Some(mut view) = self.mac_map_redraw_view() {
                        view.center_on(&self.city, x as usize, y as usize);
                        let (_, speed) = self.mac_scheduler_inputs();
                        let scheduler = &mut self.mac_loop_scheduler;
                        let mut dirty = scheduler.redraw_dirty_override.take();
                        let effects = view.redraw_markers_recording_dirty(
                            &self.city,
                            &mut self.mac_process_rng,
                            &mut |_| scheduler.advance_palette(speed, *now),
                            &mut dirty,
                        );
                        effects.apply(&mut self.city, &mut self.mac_app_lfsr);
                        // The recentered full-view walk already covers the
                        // actor bounds; do not replay the pre-center dirty
                        // rectangle as a second clipped redraw.
                        scheduler.redraw_dirty_override = None;
                        self.mac_loop_scheduler.redraw_view_override = Some(view);
                    }
                }
                started
            }
            scenario_action::HOLLYWOOD_ACTION => {
                // The active Point is transient in a native Mac save.
                scenario_action::seed_monster(&mut self.city, point, &mut self.mac_process_rng)
            }
            scenario_action::OAKLAND_ACTION => {
                scenario_action::seed_oakland(
                    &mut self.city,
                    &mut self.mac_loop_scheduler.disaster_point,
                    &mut self.mac_process_rng,
                    now,
                    &mut self.mac_app_lfsr,
                ) != 0
            }
            scenario_action::REPEATED_FLOOD_ACTION => {
                let count = hurricane::start_repeated_flood(
                    &mut self.city,
                    &mut self.mac_loop_scheduler.disaster_point,
                    &mut self.mac_process_rng,
                    &mut self.mac_app_lfsr,
                );
                if count != 0 {
                    self.queue_disaster_extra_sounds(PlacementSound::Flood, count);
                }
                count != 0
            }
            scenario_action::CLOUD_SCATTER_ACTION => scenario_action::seed_cloud_scatter(
                &mut self.city,
                point,
                &mut self.mac_process_rng,
            )
            .is_some_and(|last_stamp| {
                self.mac_loop_scheduler.disaster_point = last_stamp;
                true
            }),
            scenario_action::HURRICANE_ACTION => {
                hurricane::start(
                    &mut self.city,
                    &mut self.mac_process_rng,
                    now,
                    &mut self.mac_app_lfsr,
                );
                self.queue_disaster_extra_sounds(PlacementSound::Wind, 1);
                true
            }
            scenario_action::AIR_CRASH_ACTION => {
                scenario_action::seed_air_crash(&mut self.city, &mut self.mac_app_lfsr).is_some_and(
                    |spawn| {
                        self.mac_loop_scheduler.disaster_point = spawn;
                        true
                    },
                )
            }
            facility_disaster::SCATTER_ACTION => facility_disaster::start_scatter(
                &mut self.city,
                point,
                &mut self.mac_process_rng,
                now,
                &mut self.mac_app_lfsr,
            ),
            facility_disaster::WALK_ACTION => {
                if let Some(count) = facility_disaster::start_walk(
                    &mut self.city,
                    &mut self.mac_process_rng,
                    now,
                    &mut self.mac_app_lfsr,
                ) {
                    self.queue_disaster_extra_sounds(PlacementSound::PowerLine, count);
                    true
                } else {
                    false
                }
            }
            _ => false,
        };
        if started {
            // The shared CODE 10 success tail calls CODE 9's stop-all before
            // submitting the optional disaster alert. Requests accumulated
            // before this boundary must not play after that reset.
            // CODE 10 `0x572`: from gameplay mode the tail calls
            // SetGameMode(2), whose dispatch setup (CODE 3 `0x23b8`) can
            // open the National Guard dialog; its sound precedes the stop-all.
            if was_gameplay {
                self.open_national_guard_if_unstaffed();
            }
            self.mac_loop_scheduler.pending_effect_reset = Some((
                self.pending_disaster_extra_sounds.len(),
                self.sound_effects_enabled,
            ));
            let tornado_was_redrawn_by_auto_goto = selector == scenario_action::TORNADO_ACTION
                && self.auto_goto_enabled
                && self.mac_loop_scheduler.redraw_view_override.is_some();
            self.advance_mac_scenario_action_with_music_and_redraw(
                now,
                music_callback,
                !tornado_was_redrawn_by_auto_goto,
            );
        }
        started
    }

    pub(in crate::app) fn take_mac_disaster_effect_reset(&mut self) -> Option<(usize, bool)> {
        std::mem::take(&mut self.mac_loop_scheduler.pending_effect_reset)
    }

    #[cfg(test)]
    fn advance_mac_scenario_action(&mut self, now: &mut u32) {
        self.advance_mac_scenario_action_with_music(now, &mut |_| {});
    }

    fn advance_mac_scenario_action_with_music(
        &mut self,
        now: &mut u32,
        music_callback: &mut impl FnMut(&mut ViewerState),
    ) {
        self.advance_mac_scenario_action_with_music_and_redraw(now, music_callback, true);
    }

    fn advance_mac_scenario_action_with_music_and_redraw(
        &mut self,
        now: &mut u32,
        music_callback: &mut impl FnMut(&mut ViewerState),
        redraw_map: bool,
    ) {
        let override_view = self.mac_loop_scheduler.redraw_view_override.take();
        let view = if redraw_map {
            override_view.or_else(|| self.mac_map_redraw_view())
        } else {
            // CODE 10's Auto-Goto view walk has just rendered the new Tornado
            // marker. Its immediate action pass does not draw that marker
            // again; the native QuickDraw seed is unchanged at that return.
            None
        };
        let (_, speed) = self.mac_scheduler_inputs();
        let scheduler = &mut self.mac_loop_scheduler;
        let palette_tick = scheduler.current_tick();
        let dirty = scheduler.redraw_dirty_override.take();
        let pass = scenario_action::advance_action_with_redraw(
            &mut self.city,
            &mut self.mac_process_rng,
            now,
            &mut self.mac_app_lfsr,
            view,
            dirty,
            &mut |_| scheduler.advance_palette(speed, palette_tick),
        );
        // Action workers can clear native XTRF cells. Keep the save
        // buffer in step with those mutations.
        self.traffic.sync_from_city(&self.city);
        if pass.riot_sound {
            self.queue_disaster_extra_sounds(PlacementSound::Riot, 1);
        }
        if pass.flood_sound {
            self.queue_disaster_extra_sounds(PlacementSound::Flood, 1);
        }
        if pass.wind_sound {
            self.queue_disaster_extra_sounds(PlacementSound::Wind, 1);
        }
        if pass.complete {
            // CODE 10 restores run state through CODE 2 export 75. Its
            // mode-1 arm runs the status/disaster chooser before CODE 10
            // opens the newspaper independently of Extra and Subscription.
            self.run_mac_disaster_chooser();
            music_callback(self);
            let selector = self.city.mac_state_misc_u32_at(0x1044).unwrap_or(0) as usize;
            let class = self.city.take_mac_disaster_damage_class();
            const STORY_FOR_ACTION: [u16; 19] = [
                0, 22, 23, 35, 32, 24, 27, 26, 28, 29, 30, 31, 22, 35, 23, 33, 34, 25, 24,
            ];
            if let Some(&story) = STORY_FOR_ACTION.get(selector)
                && story != 0
            {
                self.city.queue_mac_newspaper_story(story, class);
            }
            self.city
                .mac_poll_for_newspaper(|| self.mac_process_rng.random_u16());
            if !self.city.mac_newspaper_suppressed() {
                self.open_city_info_dialog(CityInfoDialog::Newspaper(
                    NewspaperEdition::MacDisaster,
                ));
            }
            self.refresh_status_line();
        }
    }

    pub(super) fn mac_map_redraw_view(&self) -> Option<map_redraw::MacMapRedrawView> {
        if self.show_underground {
            return None;
        }
        Some(map_redraw::MacMapRedrawView::from_host(
            self.mac_loop_scheduler.viewport_size?,
            self.viewport_pixel_scale,
            self.zoom,
            self.camera,
            self.camera_rotation,
        ))
    }
}

/// Controlled actor sweep with a zero app LFSR for the existing fixtures.
#[cfg(test)]
fn tick_mac_marina_actors_and_count_kind3(
    city: &mut City,
    quickdraw: &mut MacToolboxRng,
    _native_zoom: u16,
) -> Vec<PlacementSound> {
    let mut game_rng = MacGameLcgRng::new(MacGameLcgRng::INITIAL_STATE);
    tick_mac_actors_with_rng(city, quickdraw, &mut game_rng, _native_zoom)
}

fn tick_mac_actors_with_rng(
    city: &mut City,
    quickdraw: &mut MacToolboxRng,
    game_rng: &mut MacGameLcgRng,
    _native_zoom: u16,
) -> Vec<PlacementSound> {
    let mut kind2_sound_deadline = 0;
    tick_mac_actors_with_rng_at(
        city,
        quickdraw,
        game_rng,
        &mut kind2_sound_deadline,
        _native_zoom,
        0,
    )
}

fn tick_mac_actors_with_rng_at(
    city: &mut City,
    quickdraw: &mut MacToolboxRng,
    game_rng: &mut MacGameLcgRng,
    kind2_sound_deadline: &mut u32,
    _native_zoom: u16,
    now: u32,
) -> Vec<PlacementSound> {
    let mut tick_count = now;
    tick_mac_actors_with_rng_and_clock(
        city,
        quickdraw,
        game_rng,
        &mut MacAppLfsrRng::new(MacAppLfsrRng::INITIAL_STATE),
        kind2_sound_deadline,
        _native_zoom,
        &mut tick_count,
        &mut None,
    )
}

fn tick_mac_actors_with_rng_and_clock(
    city: &mut City,
    quickdraw: &mut MacToolboxRng,
    game_rng: &mut MacGameLcgRng,
    app_lfsr: &mut MacAppLfsrRng,
    kind2_sound_deadline: &mut u32,
    _native_zoom: u16,
    tick_count: &mut u32,
    action_point: &mut Option<(i16, i16)>,
) -> Vec<PlacementSound> {
    tick_mac_actors_with_tick_source(
        city,
        quickdraw,
        game_rng,
        app_lfsr,
        kind2_sound_deadline,
        _native_zoom,
        tick_count,
        action_point,
        &mut |tick| tick,
    )
}

fn tick_mac_actors_with_tick_source(
    city: &mut City,
    quickdraw: &mut MacToolboxRng,
    game_rng: &mut MacGameLcgRng,
    app_lfsr: &mut MacAppLfsrRng,
    kind2_sound_deadline: &mut u32,
    _native_zoom: u16,
    tick_count: &mut u32,
    action_point: &mut Option<(i16, i16)>,
    sample_tick: &mut impl FnMut(u32) -> u32,
) -> Vec<PlacementSound> {
    tick_mac_actors_with_tick_source_and_redraw(
        city,
        quickdraw,
        game_rng,
        app_lfsr,
        kind2_sound_deadline,
        _native_zoom,
        tick_count,
        action_point,
        sample_tick,
        None,
        &mut |_| {},
    )
}

pub(super) fn tick_mac_actors_with_tick_source_and_redraw(
    city: &mut City,
    quickdraw: &mut MacToolboxRng,
    game_rng: &mut MacGameLcgRng,
    app_lfsr: &mut MacAppLfsrRng,
    kind2_sound_deadline: &mut u32,
    _native_zoom: u16,
    tick_count: &mut u32,
    action_point: &mut Option<(i16, i16)>,
    sample_tick: &mut impl FnMut(u32) -> u32,
    redraw_view: Option<map_redraw::MacMapRedrawView>,
    palette: &mut impl FnMut(usize),
) -> Vec<PlacementSound> {
    // This is called only by the Mac-fidelity scheduler. Keep the simulation
    // engine's actor semantics independent from the saved city-file layout.
    // Native export 109 always owns a 40×12 runtime table even when the
    // optional serialized chunk was absent.
    let _ = city.mac_object_slot_records_mut();
    let mut now = *tick_count;
    city.mac_marina_actor_counter = 0;
    city.mac_kind3_actor_counter = 0;
    city.mac_kind1_actor_counter = 0;
    city.mac_kind2_actor_counter = 0;
    city.mac_kind5_actor_counter = 0;
    city.mac_kind16_actor_counter = 0;
    city.mac_tornado_actor_counter = 0;
    city.mac_rail_actor_counter = 0;
    // The native pre-slot sound probes consume the same QuickDraw stream as
    // the later actor handlers, even when playback is disabled.
    let mut sound_requests =
        if let Some((traffic, crime, police)) = mac_actor_sweep_history_inputs(city) {
            mac_actor_sweep_prelude(traffic, crime, police, || quickdraw.random_u16())
        } else {
            Vec::new()
        };
    for slot in XTHG_FIRST_USABLE_SLOT..XTHG_RECORD_COUNT {
        let Some(mut record) = city
            .traffic_overlays()
            .and_then(|records| records.get(slot))
            .copied()
        else {
            continue;
        };
        if !matches!(
            record.kind,
            1 | 2 | 3 | 5 | 6 | 10 | 12 | XTHG_SAILBOAT | XTHG_TORNADO | XTHG_MAXIS_MAN
        ) {
            continue;
        }
        if record.kind == XTHG_MAXIS_MAN {
            city.mac_kind16_actor_counter = city.mac_kind16_actor_counter.wrapping_add(1);
            maxis_man::tick(city, slot, &mut record, quickdraw, &mut sound_requests);
            city.set_mac_object_slot_record(slot, record);
            continue;
        }
        if record.kind == XTHG_TORNADO {
            // CODE 6 FUN_0000e380 counts this visit, destructs the actor's
            // current developed tile through export 80, then makes one or two
            // independent heading/movement attempts from the saved heading.
            city.mac_tornado_actor_counter = city.mac_tornado_actor_counter.wrapping_add(1);
            let x = usize::from(record.tile_x);
            let y = usize::from(record.tile_y);
            let old_bounds = redraw_view.and_then(|view| view.tornado_dirty_bounds(city, x, y));
            let origin_building = city.building_at(x, y);
            if origin_building >= 6 {
                let animation_origin =
                    super::budget::mac_export81_footprint(city, x, y, origin_building)
                        .and_then(|(ax, ay, _)| {
                            Some((usize::try_from(ax).ok()?, usize::try_from(ay).ok()?))
                        })
                        .filter(|&(ax, ay)| ax < CITY_WIDTH && ay < CITY_HEIGHT)
                        .map(|(ax, ay)| {
                            let wet = city
                                .tile_bits_at(x, y)
                                .is_some_and(|bits| bits.raw_bits() & 4 != 0);
                            let height = if wet {
                                city.water_height_at(ax, ay)
                            } else {
                                city.altitude_at(ax, ay)
                            };
                            (ax, ay, height)
                        });
                let mut dirty: Option<map_redraw::MacMapClip> = None;
                let wait_loops = super::budget::mac_destroy_building_export80_with_animation(
                    city,
                    x,
                    y,
                    quickdraw,
                    &mut |frame, column, row, variant| {
                        if let (Some(view), Some((ax, ay, height))) =
                            (redraw_view, animation_origin)
                        {
                            let bounds = view.destruction_frame_bounds(
                                ax, ay, height, frame, column, row, variant,
                            );
                            dirty = Some(dirty.map_or(bounds, |old| old.union(bounds)));
                        }
                    },
                );
                now = now
                    .wrapping_add(wait_loops.wrapping_mul(MAC_EXPORT80_RENDER_WAIT_TICKS_PER_LOOP));
                if let (Some(view), Some(bounds)) = (redraw_view, dirty) {
                    view.redraw_dirty_with_palette(city, quickdraw, bounds, palette)
                        .apply(city, app_lfsr);
                }
            }

            let first_a = quickdraw.random_u16();
            let first_b = quickdraw.random_u16();
            let first_heading = mac_tornado_heading_mod3(record.lane, first_a, first_b);
            mac_move_one_step_with_heading(city, slot, &mut record, 8, first_heading);
            // Native BFTST (SP){8:8} selects the low byte of the big-endian
            // QuickDraw WORD; cleanup is gated by that byte being zero.
            if quickdraw.random_u16() & 0x00ff == 0 {
                mac_export121_clear_actor(city, slot, &mut record);
            }

            // The native condition uses the XBLD value saved before export 80.
            // Its second turn is relative to the original record heading, not
            // the first computed movement heading; export 121 does not abort
            // this handler's remaining branch.
            if origin_building < 0x0d {
                let second_a = quickdraw.random_u16();
                let second_b = quickdraw.random_u16();
                let second_heading = mac_tornado_heading_bit(record.lane, second_a, second_b);
                mac_move_one_step_with_heading(city, slot, &mut record, 8, second_heading);
                if quickdraw.random_u16() & 0x00ff == 0 {
                    mac_export121_clear_actor(city, slot, &mut record);
                }
            }
            city.set_mac_object_slot_record(slot, record);
            if let Some(view) = redraw_view {
                let new_bounds = (record.kind == XTHG_TORNADO)
                    .then(|| {
                        view.tornado_dirty_bounds(
                            city,
                            usize::from(record.tile_x),
                            usize::from(record.tile_y),
                        )
                    })
                    .flatten();
                let bounds = match (old_bounds, new_bounds) {
                    (Some(old), Some(new)) => Some(old.union(new)),
                    (Some(bounds), None) | (None, Some(bounds)) => Some(bounds),
                    (None, None) => None,
                };
                if let Some(bounds) = bounds {
                    view.redraw_actor_with_palette(
                        city,
                        quickdraw,
                        bounds,
                        old_bounds.map(|_| (x, y)),
                        new_bounds
                            .map(|_| (usize::from(record.tile_x), usize::from(record.tile_y))),
                        palette,
                    )
                    .apply(city, app_lfsr);
                }
            }
            continue;
        }
        if record.kind == 1 {
            // CODE 6 increments ffffa092 on handler entry. The early sprite-
            // height redirect precedes the phase switch.
            city.mac_kind1_actor_counter = city.mac_kind1_actor_counter.wrapping_add(1);
            if mac_kind1_height_redirect(city, &mut record, app_lfsr) {
                city.set_mac_object_slot_record(slot, record);
                continue;
            }
            if record.state & 0x0f == 0 {
                mac_kind1_move_one_step(city, slot, &mut record);
                if record.height == 0 {
                    sound_requests.push(PlacementSound::Takeoff);
                }
                if record.height >= 0x0e {
                    record.state = 2;
                } else {
                    record.height = record.height.wrapping_add(1);
                }
                city.set_mac_object_slot_record(slot, record);
            } else if record.state & 0x0f == 1 {
                // CODE 6 d20c moves before decrementing +5. Reaching zero
                // requests Land, restores the proxy underlay, then either
                // retires on runway XBLD 0xdd or becomes a kind-6 actor.
                mac_kind1_move_one_step(city, slot, &mut record);
                record.height = record.height.wrapping_sub(1);
                if record.height == 0 {
                    sound_requests.push(PlacementSound::Land);
                    let x = usize::from(record.tile_x);
                    let y = usize::from(record.tile_y);
                    if x < CITY_WIDTH && y < CITY_HEIGHT {
                        city.set_text_overlay(x, y, record.saved_a);
                        city.mark_render_dirty(x, y);
                        if city.building_at(x, y) == 0xdd {
                            city.set_text_overlay(x, y, 0);
                            record.kind = 0;
                        } else {
                            record.kind = 6;
                            record.state = 5;
                            record.saved_b = 1;
                            record.lane = 0;
                        }
                    }
                }
                city.set_mac_object_slot_record(slot, record);
            } else if record.state & 0x0f == 2 {
                // CODE 6 d354 perturbs +1 with FUN_0000b2c6(5), checks the
                // adjacent XBLD arcology band through FUN_0000dbc8, then moves.
                record.lane = mac_kind1_perturb_heading(record.lane, quickdraw);
                mac_kind1_avoid_arcology_neighbor(city, &mut record);
                mac_kind1_move_one_step(city, slot, &mut record);
                city.set_mac_object_slot_record(slot, record);
            } else if record.state & 0x0f == 3 {
                // CODE 6 d3ac selects a sign-octant heading with FUN_0000b354,
                // moves, then turns toward the state high nibble once within
                // Manhattan distance 1. That transition enters phase 4 and
                // moves the target six tiles along cardinal headings.
                record.lane = mac_kind1_sign_heading(&record);
                mac_kind1_move_one_step(city, slot, &mut record);
                if mac_kind1_target_distance(&record) < 2 {
                    let target_heading = record.state >> 4;
                    record.lane = mac_kind3_heading_turn(record.lane, target_heading);
                    record.state = (target_heading << 4) | 4;
                    match target_heading {
                        0 => record.target_y = record.target_y.wrapping_sub(6),
                        2 => record.target_x = record.target_x.wrapping_add(6),
                        4 => record.target_y = record.target_y.wrapping_add(6),
                        6 => record.target_x = record.target_x.wrapping_sub(6),
                        // Native odd-heading table entries return directly;
                        // heading 7 reaches a shared guard that exits for all
                        // usable (nonzero) actor slots.
                        _ => {}
                    }
                }
                city.set_mac_object_slot_record(slot, record);
            } else if record.state & 0x0f == 4 {
                // CODE 6 d522 calls FUN_0000b3b6 (FUN_0000b41e's slope-aware
                // heading plus one-octant turn), moves, then finishes the
                // alignment once it is within Manhattan distance 1.
                let desired = crate::mac_traffic_geometry::mac_direction_to_tile(
                    usize::from(record.tile_x),
                    usize::from(record.tile_y),
                    usize::from(record.target_x),
                    usize::from(record.target_y),
                );
                record.lane = mac_kind3_turn_one_step(record.lane, desired);
                mac_kind1_move_one_step(city, slot, &mut record);
                if mac_kind1_target_distance(&record) < 2 {
                    let target_heading = record.state >> 4;
                    record.lane = target_heading;
                    record.state = 1;
                    match target_heading {
                        0 | 4 => record.tile_x = record.target_x,
                        2 | 6 => record.tile_y = record.target_y,
                        // The native heading-7 arm clears +1; odd nonterminal
                        // arms leave coordinates as they are.
                        7 => record.lane = 0,
                        _ => {}
                    }
                }
                city.set_mac_object_slot_record(slot, record);
            } else if record.state & 0x0f == 7 {
                // CODE 6 d678 uses the old heading for movement and stores
                // the incremented heading for the next visit.
                if record.height == 0 {
                    record.kind = 6;
                    record.state = 5;
                    record.saved_b = 1;
                    record.lane = 0;
                } else {
                    record.height = record.height.wrapping_sub(1);
                    if record.height == 8 {
                        sound_requests.push(PlacementSound::Mayday);
                    }
                    let heading = record.lane;
                    record.lane = heading.wrapping_add(1) & 7;
                    mac_move_one_step_with_heading(city, slot, &mut record, 16, heading);
                }
                city.set_mac_object_slot_record(slot, record);
            }
            continue;
        }
        if record.kind == 2 {
            // CODE 6 increments ffffa094 on kind-2 handler entry. Its rooted
            // states 0, 2, 3, 4, and 5 are integrated below. State 2 uses the
            // native kind-2 stride, shared hotspot, XTRF threshold and ordered
            // QuickDraw draws independently of the saved file layout.
            city.mac_kind2_actor_counter = city.mac_kind2_actor_counter.wrapping_add(1);
            match record.state {
                0 => {
                    record.lane = record.lane.wrapping_add(1) & 7;
                    if record.height < 10 {
                        record.height = record.height.wrapping_add(1);
                    } else {
                        record.state = 2;
                    }
                    city.set_mac_object_slot_record(slot, record);
                }
                2 => {
                    let desired = crate::mac_traffic_geometry::mac_direction_to_tile(
                        usize::from(record.tile_x),
                        usize::from(record.tile_y),
                        usize::from(record.target_x),
                        usize::from(record.target_y),
                    );
                    record.lane = mac_kind3_turn_one_step(record.lane, desired);
                    mac_kind1_avoid_arcology_neighbor(city, &mut record);
                    mac_move_one_step_with_stride(city, slot, &mut record, 8);

                    let x = usize::from(record.tile_x);
                    let y = usize::from(record.tile_y);
                    if x < CITY_WIDTH
                        && y < CITY_HEIGHT
                        && city.traffic_density_at(x, y).unwrap_or(0) >= 0xaa
                        && *kind2_sound_deadline < sample_tick(now)
                    {
                        sound_requests.push(PlacementSound::Kind2Traffic);
                        *kind2_sound_deadline = sample_tick(now).wrapping_add(5000);
                    }

                    if mac_kind1_target_distance(&record) < 2 {
                        let (hotspot_x, hotspot_y) =
                            city.mac_kind2_hotspot().unwrap_or_else(|| {
                                let (x, y) = super::density::mac_developed_tile_anchor(city);
                                city.set_mac_kind2_hotspot(x as u16, y as u16);
                                (x as u16, y as u16)
                            });
                        record.target_x = mac_kind2_random_target_axis(hotspot_x, quickdraw);
                        record.target_y = mac_kind2_random_target_axis(hotspot_y, quickdraw);

                        let landing_gate = quickdraw.random_u16() & 1 != 0;
                        let x = usize::from(record.tile_x);
                        let y = usize::from(record.tile_y);
                        if landing_gate
                            && x < CITY_WIDTH
                            && y < CITY_HEIGHT
                            && city.building_at(x, y) == 0
                            && city.terrain_at(x, y) == 0
                        {
                            record.state = 3;
                        }
                    }
                    city.set_mac_object_slot_record(slot, record);
                }
                3 => {
                    record.lane = record.lane.wrapping_add(1) & 7;
                    if record.height > 2 {
                        if record.height == 4 {
                            sound_requests.push(PlacementSound::Mayday);
                        }
                        record.height = record.height.wrapping_sub(1);
                    } else {
                        record.kind = 6;
                        record.state = 0x11;
                        record.saved_b = 1;
                        record.lane = 0;
                    }
                    city.set_mac_object_slot_record(slot, record);
                }
                4 => {
                    // CODE 6's state-4 arm consumes one QuickDraw `_Random`
                    // value and clears the phase only when its signed
                    // remainder modulo 20 is zero.
                    if quickdraw.random_i16() % 20 == 0 {
                        record.state = 0;
                        city.set_mac_object_slot_record(slot, record);
                    }
                }
                5 => {
                    record.lane = record.lane.wrapping_add(2) & 7;
                    if record.height == 4 {
                        sound_requests.push(PlacementSound::Mayday);
                    }
                    if record.height <= 2 {
                        record.kind = 6;
                        record.state = 0x11;
                        record.saved_b = 1;
                        record.lane = 0;
                    } else {
                        record.height = record.height.wrapping_sub(1);
                    }
                    city.set_mac_object_slot_record(slot, record);
                }
                _ => {}
            }
            continue;
        }
        if record.kind == 5 {
            // CODE 6 increments ffffa09c at kind-5 handler entry. That
            // sweep-associated gate is shared with the manual creator.
            city.mac_kind5_actor_counter = city.mac_kind5_actor_counter.wrapping_add(1);
            // CODE 6 FUN_0000deba first applies the cross-actor state writes,
            // then runs the Monster's own update. The native scans are
            // ordered kind-1 then kind-2 and cover usable slots 1..=39.
            // Counters include constructors and handler visits since the
            // sweep reset. This Rust slice models visits already reached in
            // this actor walk; monthly constructor interleave is not yet wired.
            if city.mac_kind1_actor_counter != 0 {
                for target_slot in XTHG_FIRST_USABLE_SLOT..XTHG_RECORD_COUNT {
                    if let Some(mut target) = city
                        .traffic_overlays()
                        .and_then(|records| records.get(target_slot))
                        .copied()
                        && target.kind == 1
                    {
                        target.state = 7;
                        city.set_mac_object_slot_record(target_slot, target);
                    }
                }
            }
            if city.mac_kind2_actor_counter != 0 {
                for target_slot in XTHG_FIRST_USABLE_SLOT..XTHG_RECORD_COUNT {
                    if let Some(mut target) = city
                        .traffic_overlays()
                        .and_then(|records| records.get(target_slot))
                        .copied()
                        && target.kind == 2
                    {
                        target.state = 5;
                        city.set_mac_object_slot_record(target_slot, target);
                    }
                }
            }
            // States 0, 1, and 2 enter the common kind-5 movement tail; state
            // 3 owns its bounded proxy-cleanup branch below. Direct Monster
            // drawing remains separate.
            if record.state == 0 {
                if record.height <= 8 {
                    record.state = 1;
                } else {
                    record.height = record.height.wrapping_sub(1);
                }
                record.target_x = 0;
                record.target_y = 0;

                let (target_x, target_y) = city.mac_kind2_hotspot().unwrap_or((0, 0));
                let direction = crate::mac_traffic_geometry::mac_direction_to_tile(
                    usize::from(record.tile_x),
                    usize::from(record.tile_y),
                    usize::from(target_x),
                    usize::from(target_y),
                );
                if mac_kind5_candidate_is_kind14(city, &record, direction) {
                    record.state = 3;
                }
                // Native 0xe2ac..0xe352 still calls the shared mover after a
                // kind-14 hit. The mover walks through occupied XTXT actor
                // proxies, so the collision changes state but does not stop
                // this visit's movement attempt.
                record.lane = direction;
                mac_move_one_step_with_stride(city, slot, &mut record, 8);
                city.set_mac_object_slot_record(slot, record);
            } else if record.state == 2 {
                // CODE 6 FUN_0000deba @ 0xe190 waits for +5 to reach 15.
                // It then uses QuickDraw _Random modulo 3 to either clear the
                // state or enter state 3. Both paths continue into the shared
                // target/movement tail during this same visit.
                if record.height < 15 {
                    record.height = record.height.wrapping_add(1);
                } else {
                    record.state = if quickdraw.random_u16() % 3 == 0 {
                        3
                    } else {
                        0
                    };
                }

                // A second _Random supplies the shared 0..=7 target, which
                // is stored in 9-pixel/tile units on both axes.
                let target = (quickdraw.random_u16() & 7).wrapping_mul(9) as u8;
                record.target_x = target;
                record.target_y = target;
                let direction = mac_kind1_perturb_heading(record.lane, quickdraw);
                if record.state != 3 && mac_kind5_candidate_is_kind14(city, &record, direction) {
                    record.state = 3;
                }
                record.lane = direction;
                mac_move_one_step_with_stride(city, slot, &mut record, 8);
                city.set_mac_object_slot_record(slot, record);
            } else if record.state == 1 {
                // CODE 6 FUN_0000deba @ 0xdfe6 uses three independent
                // QuickDraw _Random calls: one modulo-25 state gate and two
                // modulo-128 target coordinates. These are not TickCount
                // samples and must advance the shared Mac Random stream.
                if quickdraw.random_u16() % 25 == 0 {
                    record.state = 2;
                }
                record.target_x = (quickdraw.random_u16() % 128) as u8;
                record.target_y = (quickdraw.random_u16() % 128) as u8;
                let direction = mac_kind1_perturb_heading(record.lane, quickdraw);
                // State 1 tests the actor's current row/column. The heading
                // update affects the common mover, not the map-effect cell.
                let x = i16::from(record.tile_x);
                let y = i16::from(record.tile_y);

                // The native candidate test rejects row/column >= 127 before
                // translating them to one-based PlaceTile helper coordinates.
                if (0..127).contains(&x) && (0..127).contains(&y) {
                    let x = x as usize;
                    let y = y as usize;
                    if record.saved_b == 0 {
                        if city.building_at(x, y) >= 6 {
                            if mac_export247_candidate(
                                city, x, y, true, app_lfsr, quickdraw, &mut now,
                            ) {
                                record.target_x |= 0x80;
                            }
                        }
                    } else if city
                        .tile_bits_at(x, y)
                        .is_some_and(|bits| bits.raw_bits() & 0x04 == 0)
                        && city.building_at(x, y) >= 0x0e
                        && city.building_at(x, y) != 0xc8
                    {
                        // Export 80 is called with option 0xff. Its render
                        // branch consumes selector-specific QuickDraw draws
                        // from the shared Toolbox RNG even though CityGame
                        // does not reproduce those sprite callbacks here.
                        // Preserve that RNG cadence with the map edits, then
                        // reread +0xb as the native handler does.
                        let render_wait_loops =
                            super::budget::mac_destroy_building_export80_for_kind5_actor(
                                city, x, y, quickdraw,
                            );
                        // Export 80 has selector-specific +12 wait loops. Its
                        // generic outer extent repeats the wait once per row;
                        // connected extents have one terminal wait, and
                        // classifier-triggered nested export-80 calls add
                        // their own waits. The static helper returns this
                        // count while presentation callbacks remain omitted.
                        now = now.wrapping_add(
                            render_wait_loops.wrapping_mul(MAC_EXPORT80_RENDER_WAIT_TICKS_PER_LOOP),
                        );
                        // Native reloads XTHG +0x0b after the helper. Keep
                        // that memory boundary visible instead of branching
                        // on only the pre-call local record copy.
                        let status = city
                            .traffic_overlays()
                            .and_then(|records| records.get(slot))
                            .map_or(record.saved_b, |after| after.saved_b);
                        record.saved_b = status;
                        match status as i8 {
                            1 => {
                                // CODE 6 `0xe12a` selects this tile with
                                // QuickDraw `_Random & 3` after export 80.
                                let tile = 9 + (quickdraw.random_u16() as u8 & 3);
                                city.set_building(x, y, tile);
                            }
                            2 => {
                                super::terrain_generation::mac68k_repair_water_component(city, x, y)
                            }
                            3 => mac_kind5_place_c8(city, x, y, quickdraw),
                            _ => {}
                        }
                        // CODE 6's nonzero-status epilogue sets this regardless
                        // of whether export 80 or the selected helper changed
                        // the map.
                        record.target_x |= 0x80;
                    }
                }
                record.lane = direction;
                mac_move_one_step_with_stride(city, slot, &mut record, 8);
                city.set_mac_object_slot_record(slot, record);
            } else if record.state == 3 {
                // CODE 6 `FUN_0000deba @ 0xe236` clears +8/+9 each visit,
                // sets both bytes to 0x24 when QuickDraw `_Random & 1` is
                // nonzero. CODE 13 export 203 with bound 100 gates retirement.
                record.target_x = 0;
                record.target_y = 0;
                if quickdraw.random_u16() & 1 != 0 {
                    record.target_x = 0x24;
                    record.target_y = 0x24;
                }
                if app_lfsr.bounded(100) == 0 {
                    mac_export121_clear_actor(city, slot, &mut record);
                } else {
                    city.set_mac_object_slot_record(slot, record);
                }
            }
            continue;
        }
        if matches!(record.kind, 10 | 12) {
            // CODE 6 export 109 counts each enabled head before dispatch and
            // visits heads in this same slot order. The count is pre-handler:
            // teardown does not subtract it until the next sweep. CODE 13
            // export 201 and Toolbox _Random remain separate streams.
            city.mac_rail_actor_counter = city.mac_rail_actor_counter.wrapping_add(1);
            if let Some((_, Some(sound_requested))) = rail_consist::mac_rail_handler(
                city,
                slot,
                app_lfsr,
                || game_rng.bounded(2),
                || quickdraw.random_u16(),
            ) {
                if sound_requested {
                    sound_requests.push(PlacementSound::Train);
                }
            }
            continue;
        }
        // The native kind-3 handler increments ffffa096 and calls QuickDraw
        // _Random before checking the actor's XBIT or phase. Preserve this
        // visit count and slot-ordered draw on every handler path.
        if record.kind == 3 {
            city.mac_kind3_actor_counter = city.mac_kind3_actor_counter.wrapping_add(1);
            if mac_kind3_sound_requested(quickdraw.random_u16()) {
                sound_requests.push(PlacementSound::Cargo);
            }
            // CODE 8 establishes X as the row-pointer index and Y as the
            // within-row byte offset. Kind-3 +3/+4 preserve that raw X/Y
            // order, as does export 116's boundary constructor.
            let x = usize::from(record.tile_x);
            let y = usize::from(record.tile_y);
            if !city
                .tile_bits_at(x, y)
                .is_some_and(|bits| bits.raw_bits() & 0x04 != 0)
            {
                // CODE 6 FUN_0000f970 does not free the record or clear its
                // XTXT proxy here. It changes the kind and clears only +1,+2,
                // and +0x0b; the enabled kind-6 handler owns later cleanup.
                record.kind = 6;
                record.lane = 0;
                record.state = 0;
                record.saved_b = 0;
                city.set_mac_object_slot_record(slot, record);
                continue;
            }
            if record.state == 0 {
                let original_x = i16::from(record.tile_x);
                let original_y = i16::from(record.tile_y);
                if app_lfsr.bounded(10) == 0 {
                    let desired = crate::mac_traffic_geometry::mac_direction_to_tile(
                        usize::from(record.tile_x),
                        usize::from(record.tile_y),
                        usize::from(record.target_x),
                        usize::from(record.target_y),
                    );
                    let proposed = mac_kind3_turn_one_step(record.lane, desired);
                    if mac_kind3_route_candidate(city, &record, proposed) {
                        record.lane = proposed;
                    }
                }
                if mac_kind3_route_candidate(city, &record, record.lane) {
                    mac_kind3_move_one_step(city, slot, &mut record);
                } else {
                    record.state = 1;
                }
                // FUN_0000f970 checks these four offsets from the coordinates
                // loaded before movement; XBLD 0xdf forces phase 3.
                for index in 0..4 {
                    let x = original_x + MAC_KIND3_HAZARD_ROW_DELTA[index];
                    let y = original_y + MAC_KIND3_HAZARD_COL_DELTA[index];
                    if (0..128).contains(&x)
                        && (0..128).contains(&y)
                        && city.building_at(x as usize, y as usize) == 0xdf
                    {
                        record.state = 3;
                    }
                }
                city.set_mac_object_slot_record(slot, record);
                continue;
            }
            if record.state == 1 {
                // CODE 6 FUN_0000b41e receives the raw +3/+4 and +8/+9
                // coordinate pairs in that order; the shared helper preserves
                // its half-slope octant calculation. FUN_0000b30a then turns
                // one step on the eight-direction ring.
                let desired = crate::mac_traffic_geometry::mac_direction_to_tile(
                    usize::from(record.tile_x),
                    usize::from(record.tile_y),
                    usize::from(record.target_x),
                    usize::from(record.target_y),
                );
                let turned = mac_kind3_heading_turn(record.lane, desired);
                record.lane = turned;
                if turned == desired {
                    record.state = if mac_kind3_route_candidate(city, &record, turned) {
                        0
                    } else {
                        2
                    };
                }
                city.set_mac_object_slot_record(slot, record);
                continue;
            }
            if record.state == 2 {
                let offsets = if app_lfsr.bounded(2) == 0 {
                    &MAC_KIND3_PHASE2_ZERO_WINDOW
                } else {
                    &MAC_KIND3_FORWARD_DIRECTION_WINDOW
                };
                let mut direction = record.lane & 7;
                for (index, offset) in offsets.iter().copied().enumerate() {
                    direction = (i16::from(record.lane) + offset).rem_euclid(8) as u8;
                    if mac_kind3_route_candidate(city, &record, direction) {
                        if index == 8 {
                            // Keep the binary's call-before-write order. With
                            // unchanged initialized tables and read-only
                            // candidate checks, index 8 repeats index 6 and
                            // cannot be the first accepted candidate.
                            let x = usize::from(record.tile_x);
                            let y = usize::from(record.tile_y);
                            record.kind = 0;
                            if x < CITY_WIDTH && y < CITY_HEIGHT {
                                city.set_text_overlay(x, y, 0);
                            }
                        }
                        break;
                    }
                }
                record.lane = direction;
                record.state = 0;
                city.set_mac_object_slot_record(slot, record);
                continue;
            }
            if record.state == 3 {
                if app_lfsr.bounded(30) == 0 {
                    record.state = 4;
                    (record.target_x, record.target_y) = city.mac_kind3_boundary_target;
                }
                city.set_mac_object_slot_record(slot, record);
                continue;
            }
            if record.state == 4 {
                if mac_kind3_route_candidate(city, &record, record.lane) {
                    mac_kind3_move_one_step(city, slot, &mut record);
                } else {
                    let start = usize::from(app_lfsr.bounded(2));
                    let mut direction = record.lane & 7;
                    for offset in MAC_KIND3_FORWARD_DIRECTION_WINDOW.iter().skip(start) {
                        direction = (i16::from(record.lane) + offset).rem_euclid(8) as u8;
                        if mac_kind3_route_candidate(city, &record, direction) {
                            break;
                        }
                    }
                    // The native state-4 search stores the last candidate even
                    // when every route fails and leaves phase 4 unchanged.
                    record.lane = direction;
                }
                city.set_mac_object_slot_record(slot, record);
            }
            // Native FUN_0000f970 has no phase arm above 4. Signed-negative
            // phase bytes also skip its nonnegative dispatch; every such visit
            // still performs the common counter and QuickDraw prelude above.
            continue;
        }
        if record.kind == 6 {
            // FUN_0000dd56 advances byte +1 for every kind-6 record, including
            // variants with +0x0b set. Its zero-countdown path plays selector
            // 0x1f8 before the first increment. The optional search follows
            // cleanup and is handled below for rooted export-247 cases.
            if record.lane <= 1 {
                if record.lane == 0 {
                    sound_requests.push(PlacementSound::Explode);
                }
                record.lane = record.lane.wrapping_add(1);
                city.set_mac_object_slot_record(slot, record);
                continue;
            }
            let x = usize::from(record.tile_x);
            let y = usize::from(record.tile_y);
            record.kind = 0;
            city.set_mac_object_slot_record(slot, record);
            if x < 128 && y < 128 {
                city.set_text_overlay(x, y, 0);
                city.mark_render_dirty(x, y);
            }
            if record.saved_b != 0
                && (!no_disasters_enabled_for_engine(city, EngineFidelity::Mac68k)
                    || city.mac_scenario_active())
            {
                // FUN_0000dd56 makes four pairs of CODE 13 export-203 calls
                // with bound 5 on the shared app LFSR.
                let mut ignited = false;
                for _ in 0..4 {
                    let x_offset = app_lfsr.bounded(5) as i16 - 2;
                    let y_offset = app_lfsr.bounded(5) as i16 - 2;
                    let x = i16::from(record.tile_x) + x_offset;
                    let y = i16::from(record.tile_y) + y_offset;
                    if (0..128).contains(&x) && (0..128).contains(&y) {
                        ignited |= mac_export247_candidate(
                            city, x as usize, y as usize, false, app_lfsr, quickdraw, &mut now,
                        );
                    }
                }
                if ignited
                    && city
                        .mac_state_misc_u32_at(MISC_CITY_MODE_OFFSET)
                        .is_none_or(|mode| mode as u16 != CITY_MODE_DISASTER as u16)
                {
                    // The original queues the actor's origin, independent of
                    // which nearby candidate ignited.
                    *action_point = Some((i16::from(record.tile_x), i16::from(record.tile_y)));
                    let selector = if record.state == 0 {
                        scenario_action::FIRE_ACTION
                    } else {
                        u16::from(record.state)
                    };
                    city.set_mac_pending_action(u32::from(selector));
                }
            }
            continue;
        }
        if record.kind != XTHG_SAILBOAT {
            continue;
        }

        city.mac_marina_actor_counter = city.mac_marina_actor_counter.wrapping_add(1);
        // Mac CODE 6 indexes its map as tile_x * 128 + tile_y, matching the
        // x-major City planes. XTHG bytes +3/+4 therefore map directly to the
        // Rust record's tile_x/tile_y fields; do not apply the old transposing
        // rail adapter here.
        let old_x = usize::from(record.tile_x);
        let old_y = usize::from(record.tile_y);
        let remove = if city.mac_marina_actor_counter > 4 {
            true
        } else if record.state == 0 {
            if app_lfsr.bounded(4) != 0 {
                mac_kind9_move(city, slot, &mut record)
            } else if !city
                .tile_bits_at(old_x, old_y)
                .is_some_and(|bits| bits.raw_bits() & 0x04 != 0)
            {
                true
            } else {
                if app_lfsr.bounded(4000) == 0 {
                    record.state = 1;
                    sound_requests.push(PlacementSound::SailboatRoar);
                }
                record.lane = mac_kind9_turn(record.lane, quickdraw.random_u16());
                false
            }
        } else {
            app_lfsr.bounded(5) == 0
        };

        if remove {
            record.kind = 0;
            city.set_mac_object_slot_record(slot, record);
            if old_x < CITY_WIDTH && old_y < CITY_HEIGHT {
                city.set_text_overlay(old_x, old_y, 0);
            }
        } else {
            city.set_mac_object_slot_record(slot, record);
            city.mark_render_dirty(old_x, old_y);
        }
    }
    *tick_count = now;
    sound_requests
}

/// CODE 6 validates the next tile before advancing the 16-unit sub-tile position.
fn mac_kind9_move(
    city: &mut City,
    slot: usize,
    record: &mut crate::win95_overlay::Win95OverlayRecord,
) -> bool {
    const DIRECTIONS: [(i16, i16); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
    let Some(&(dx, dy)) = DIRECTIONS.get(usize::from(record.lane)) else {
        return false;
    };
    let (x, y) = (i16::from(record.tile_x), i16::from(record.tile_y));
    let within_map = |x: i16, y: i16| (0..128).contains(&x) && (0..128).contains(&y);
    let (nx, ny) = (x + dx, y + dy);
    if within_map(nx, ny) {
        let (nx, ny) = (nx as usize, ny as usize);
        match city.building_at(nx, ny) {
            0xf8 => return true,
            0xdf => return false,
            _ => {}
        }
        if city.text_overlay_at(nx, ny) != Some(0)
            || !city
                .tile_bits_at(nx, ny)
                .is_some_and(|bits| bits.raw_bits() & 4 != 0)
        {
            return false;
        }
    }
    let step = |sub: u8, delta: i16| {
        let sub = i16::from(sub) + 16 * delta;
        if sub > 16 {
            ((sub - 16) as u8, 1)
        } else if sub < 0 {
            ((sub + 16) as u8, -1)
        } else {
            (sub as u8, 0)
        }
    };
    let (sub_x, step_x) = step(record.sub_x, dx);
    let (sub_y, step_y) = step(record.sub_y, dy);
    (record.sub_x, record.sub_y) = (sub_x, sub_y);
    if (step_x, step_y) == (0, 0) {
        return false;
    }
    let (nx, ny) = (x + step_x, y + step_y);
    if !(0..127).contains(&nx) || !(0..127).contains(&ny) {
        return true;
    }
    if within_map(x, y) {
        city.set_text_overlay(x as usize, y as usize, 0);
    }
    (record.tile_x, record.tile_y) = (nx as u8, ny as u8);
    city.set_text_overlay(nx as usize, ny as usize, (0xc9 + slot) as u8);
    false
}

/// CODE 6 FUN_0000d02a's pre-switch redirect for XBLD above 0x70. The original
/// bypasses zone 8, uses the app-LFSR/status branch above 0xfa, and otherwise
/// compares unsigned +5 with the base-zoom sprite height divided by three.
/// This precedes the integrated kind-1 phase handlers.
fn mac_kind1_height_redirect(
    city: &City,
    record: &mut crate::win95_overlay::Win95OverlayRecord,
    app_lfsr: &mut MacAppLfsrRng,
) -> bool {
    let x = usize::from(record.tile_x);
    let y = usize::from(record.tile_y);
    if x >= CITY_WIDTH || y >= CITY_HEIGHT {
        return false;
    }
    let building = city.building_at(x, y);
    if !(building > 0x70)
        || city
            .zone_at(x, y)
            .is_some_and(|zone| zone.raw_bits() & 0x0f == 8)
    {
        return false;
    }
    if building >= 0xfb {
        record.saved_b = u8::from(app_lfsr.bounded(16) == 0);
        record.kind = 6;
        record.state = 5;
        record.lane = 0;
        return true;
    }
    let Some(threshold) = crate::mac_shape_table::kind1_redirect_height_threshold(building) else {
        return false;
    };
    if record.height >= threshold {
        return false;
    }
    record.kind = 6;
    record.state = 5;
    record.saved_b = 1;
    record.lane = 0;
    true
}

/// CODE 6 `FUN_0000d02a` phases 0/1 and their shared `FUN_0000b4fa` mover.
/// The reconstructed A5 tables give kind 1 a stride of 16 and eight signed
/// cardinal/diagonal direction vectors. The shared mover uses strict `> 16`
/// and `< 0` accumulator carries, restores XTXT underlay before stepping, then
/// skips occupied actor-proxy cells along the carried direction.
fn mac_kind1_move_one_step(
    city: &mut City,
    slot: usize,
    record: &mut crate::win95_overlay::Win95OverlayRecord,
) {
    mac_move_one_step_with_stride(city, slot, record, 16);
}

/// CODE 6 tornado's first turn: two unsigned QuickDraw results are reduced
/// with DIVU.W 3, then combined with the original heading and masked to 3 bits.
fn mac_tornado_heading_mod3(heading: u8, first: u16, second: u16) -> u8 {
    (i16::from(heading) + 8 + (first % 3) as i16 - (second % 3) as i16) as u8 & 7
}

/// CODE 6 tornado's optional second turn uses the low bit of each result.
fn mac_tornado_heading_bit(heading: u8, first: u16, second: u16) -> u8 {
    (i16::from(heading) + 8 + (first & 1) as i16 - (second & 1) as i16) as u8 & 7
}

fn mac_move_one_step_with_heading(
    city: &mut City,
    slot: usize,
    record: &mut crate::win95_overlay::Win95OverlayRecord,
    stride: i16,
    heading: u8,
) {
    let saved_heading = record.lane;
    record.lane = heading;
    mac_move_one_step_with_stride(city, slot, record, stride);
    // FUN_0000b4fa uses the heading as an argument and does not persist it.
    record.lane = saved_heading;
}

/// CODE 6 export 121 clears the record kind and its current XTXT proxy byte;
/// it does not restore the saved underlay.
fn mac_export121_clear_actor(
    city: &mut City,
    slot: usize,
    record: &mut crate::win95_overlay::Win95OverlayRecord,
) {
    record.kind = 0;
    city.set_mac_object_slot_record(slot, *record);
    let x = usize::from(record.tile_x);
    let y = usize::from(record.tile_y);
    if x < CITY_WIDTH && y < CITY_HEIGHT {
        city.set_text_overlay(x, y, 0);
        city.mark_render_dirty(x, y);
    }
}

/// CODE 6 kind 5 checks the next tile before movement. A kind-14 XTXT proxy
/// changes the Monster to state 3 and defers movement until its next visit.
fn mac_kind5_candidate_is_kind14(
    city: &City,
    record: &crate::win95_overlay::Win95OverlayRecord,
    direction: u8,
) -> bool {
    let direction = usize::from(direction & 7);
    let x = i16::from(record.tile_x) + MAC_KIND1_MOVE_ROW_UNIT[direction];
    let y = i16::from(record.tile_y) + MAC_KIND1_MOVE_COL_UNIT[direction];
    if !(0..CITY_WIDTH as i16).contains(&x) || !(0..CITY_HEIGHT as i16).contains(&y) {
        return false;
    }
    let proxy = city.text_overlay_at(x as usize, y as usize).unwrap_or(0);
    let Some(target_slot) = crate::win95_overlay::xthg_slot_for_proxy(proxy) else {
        return false;
    };
    city.traffic_overlays()
        .and_then(|records| records.get(target_slot))
        .is_some_and(|target| target.kind == 14)
}

/// CODE 6 `FUN_0000b4fa` shared subtile mover. Kinds 1 and 2 supply distinct
/// native strides (16 and 8); accumulator carries and proxy-cell handling are
/// otherwise identical.
fn mac_move_one_step_with_stride(
    city: &mut City,
    slot: usize,
    record: &mut crate::win95_overlay::Win95OverlayRecord,
    stride: i16,
) {
    let direction = usize::from(record.lane & 7);
    let (sub_row, row_carry) =
        mac_kind1_advance_subtile(record.sub_x, MAC_KIND1_MOVE_ROW_UNIT[direction] * stride);
    let (sub_col, col_carry) =
        mac_kind1_advance_subtile(record.sub_y, MAC_KIND1_MOVE_COL_UNIT[direction] * stride);
    record.sub_x = sub_row;
    record.sub_y = sub_col;
    if row_carry == 0 && col_carry == 0 {
        return;
    }

    let old_x = i16::from(record.tile_x);
    let old_y = i16::from(record.tile_y);
    if (0..CITY_WIDTH as i16).contains(&old_x) && (0..CITY_HEIGHT as i16).contains(&old_y) {
        city.set_text_overlay(old_x as usize, old_y as usize, record.saved_a);
    }

    let mut next_x = old_x + row_carry;
    let mut next_y = old_y + col_carry;
    loop {
        if !(0..CITY_WIDTH as i16).contains(&next_x) || !(0..CITY_HEIGHT as i16).contains(&next_y) {
            // CODE 6 export 121 clears the current slot and its in-bounds
            // record-coordinate XTXT cell. Before the first collision that is
            // the original tile; after a collision it is the last proxy tile.
            if (0..CITY_WIDTH as i16).contains(&i16::from(record.tile_x))
                && (0..CITY_HEIGHT as i16).contains(&i16::from(record.tile_y))
            {
                city.set_text_overlay(usize::from(record.tile_x), usize::from(record.tile_y), 0);
            }
            record.kind = 0;
            return;
        }

        let x = next_x as usize;
        let y = next_y as usize;
        let overlay = city.text_overlay_at(x, y).unwrap_or(0);
        if overlay >= 0xc9 {
            // The native helper updates the record coordinate to this occupied
            // proxy before attempting the next carried cell.
            record.tile_x = next_x as u8;
            record.tile_y = next_y as u8;
            next_x += row_carry;
            next_y += col_carry;
            continue;
        }

        record.tile_x = next_x as u8;
        record.tile_y = next_y as u8;
        record.saved_a = overlay;
        city.set_text_overlay(x, y, 0xc9u8.wrapping_add(slot as u8));
        city.mark_render_dirty(x, y);
        break;
    }
    if (0..CITY_WIDTH as i16).contains(&old_x) && (0..CITY_HEIGHT as i16).contains(&old_y) {
        city.mark_render_dirty(old_x as usize, old_y as usize);
    }
}

/// Mac kind-2 state-2 retargeting around the persisted developed-map hotspot.
/// The native handler first tries `center + (Random & 0x3f) - 0x20`; an
/// out-of-map result consumes a second Random and substitutes `32 + (Random & 0x3f)`.
fn mac_kind2_random_target_axis(center: u16, quickdraw: &mut MacToolboxRng) -> u8 {
    let candidate = i32::from(center) + i32::from(quickdraw.random_u16() & 0x3f) - 0x20;
    if (0..CITY_WIDTH as i32).contains(&candidate) {
        candidate as u8
    } else {
        (32 + (quickdraw.random_u16() & 0x3f)) as u8
    }
}

fn mac_kind1_advance_subtile(value: u8, delta: i16) -> (u8, i16) {
    let mut next = i16::from(value) + delta;
    let carry = if next > 0x10 {
        next -= 0x10;
        1
    } else if next < 0 {
        next += 0x10;
        -1
    } else {
        0
    };
    (next as u8, carry)
}

/// CODE 6's `FUN_0000b2c6(5)` heading update. The first QuickDraw result is
/// interpreted as an unsigned word; a zero remainder alone spends the second
/// draw and applies `(Random % 3) - 1` around the eight-heading ring.
fn mac_kind1_perturb_heading(heading: u8, quickdraw: &mut MacToolboxRng) -> u8 {
    if quickdraw.random_u16() % 5 == 0 {
        (heading
            .wrapping_add((quickdraw.random_u16() % 3) as u8)
            .wrapping_sub(1))
            & 7
    } else {
        heading
    }
}

/// CODE 6 `FUN_0000b354`: choose the eight-way heading from row/column signs.
/// This intentionally differs from the slope-aware `FUN_0000b41e` helper used
/// by phase 4.
fn mac_kind1_sign_heading(record: &crate::win95_overlay::Win95OverlayRecord) -> u8 {
    let row_delta = i16::from(record.target_x) - i16::from(record.tile_x);
    let col_delta = i16::from(record.target_y) - i16::from(record.tile_y);
    match (row_delta.signum(), col_delta.signum()) {
        (-1, -1) => 7,
        (-1, 0) => 6,
        (-1, 1) => 5,
        (0, -1) => 0,
        (0, 0 | 1) => 4,
        (1, -1) => 1,
        (1, 0) => 2,
        (1, 1) => 3,
        _ => unreachable!("coordinate signum is in -1..=1"),
    }
}

/// CODE 6 export 112's Manhattan distance between current +3/+4 and target
/// +8/+9 coordinates. City coordinates are bounded to 0..128.
fn mac_kind1_target_distance(record: &crate::win95_overlay::Win95OverlayRecord) -> u16 {
    u16::from(record.tile_x.abs_diff(record.target_x))
        + u16::from(record.tile_y.abs_diff(record.target_y))
}

const MAC_KIND1_NEIGHBOR_ROW: [i16; 8] = [0, 3, 3, 3, 0, -3, -3, -3];
const MAC_KIND1_NEIGHBOR_COL: [i16; 8] = [-3, -3, 0, 3, 3, 3, 0, -3];
const MAC_KIND1_NEIGHBOR_TURNS: [u8; 7] = [1, 7, 2, 6, 3, 5, 4];

/// CODE 6 `FUN_0000dbc8`: rotate away from the first adjacent XBLD >= 0xfb.
/// Off-map candidates count as clear; if all eight headings are blocked the
/// final stored heading is the opposite direction.
fn mac_kind1_avoid_arcology_neighbor(
    city: &City,
    record: &mut crate::win95_overlay::Win95OverlayRecord,
) {
    let heading = usize::from(record.lane);
    if heading >= MAC_KIND1_NEIGHBOR_ROW.len()
        || !mac_kind1_neighbor_is_arcology(city, record, heading)
    {
        return;
    }

    let mut candidate = record.lane;
    for offset in MAC_KIND1_NEIGHBOR_TURNS {
        candidate = record.lane.wrapping_add(offset) & 7;
        if !mac_kind1_neighbor_is_arcology(city, record, usize::from(candidate)) {
            break;
        }
    }
    record.lane = candidate;
}

fn mac_kind1_neighbor_is_arcology(
    city: &City,
    record: &crate::win95_overlay::Win95OverlayRecord,
    heading: usize,
) -> bool {
    let x = i16::from(record.tile_x) + MAC_KIND1_NEIGHBOR_ROW[heading];
    let y = i16::from(record.tile_y) + MAC_KIND1_NEIGHBOR_COL[heading];
    if !(0..CITY_WIDTH as i16).contains(&x) || !(0..CITY_HEIGHT as i16).contains(&y) {
        return false;
    }
    city.building_at(x as usize, y as usize) >= 0xfb
}

/// CODE 6 `export_109` sound probes before the actor slot loop. Inputs are
/// the native report-history traffic/crime values and police-cell census.
fn mac_actor_sweep_prelude(
    traffic_history: u32,
    crime_history: u32,
    police_cells: u16,
    mut quickdraw: impl FnMut() -> u16,
) -> Vec<PlacementSound> {
    let mut requests = Vec::new();
    if traffic_history > 40 && quickdraw() & 0xff == 0 {
        requests.push(PlacementSound::Horns);
    }
    if police_cells != 0 && crime_history > 40 && quickdraw() & 0xff == 0 {
        requests.push(PlacementSound::Police);
    }
    requests
}

/// Read the two newest native XGRP report-history lanes and police census.
/// The four environment rows are published by the Mac phase-21 adapter.
fn mac_actor_sweep_history_inputs(city: &City) -> Option<(u32, u32, u16)> {
    const VALUES_PER_SERIES: usize = 52;
    const TRAFFIC_SERIES: usize = 4;
    const CRIME_SERIES: usize = 7;
    let span = (CRIME_SERIES - TRAFFIC_SERIES) * VALUES_PER_SERIES;
    let values = city.chunk_u32_values("XGRP", TRAFFIC_SERIES * VALUES_PER_SERIES * 4, span + 1);
    Some((
        *values.first()?,
        *values.get(span)?,
        city.mac_xbld_tile_count(0xd2),
    ))
}

/// CODE 6 `0xf6b8..0xf6d4` zero-extends QuickDraw's word before DIVU.W.
fn mac_kind9_turn(lane: u8, random_word: u16) -> u8 {
    (i16::from(lane) + (random_word % 3) as i16 - 1).rem_euclid(4) as u8
}

/// CODE 6 `0xf986` tests the low byte of the QuickDraw result for zero.
fn mac_kind3_sound_requested(random_word: u16) -> bool {
    random_word & 0xff == 0
}

/// Rooted export-247 effects for dry candidates in the empty, label, object,
/// rubble, and `0xfa` XTXT classes. `require_developed_xbld` distinguishes the
/// kind-5 option-zero caller from the kind-6 option-`0xff` caller.
/// The object class passes `0xff00ff00` to FUN_0003dc90, enabling both
/// export-80 render draws and footprint ignition outside the portal bypass.
/// The footprint worker also publishes the affected class for the completion story.
fn mac_export247_candidate(
    city: &mut City,
    x: usize,
    y: usize,
    require_developed_xbld: bool,
    app_lfsr: &mut MacAppLfsrRng,
    quickdraw: &mut MacToolboxRng,
    tick_count: &mut u32,
) -> bool {
    if x >= CITY_WIDTH
        || y >= CITY_HEIGHT
        || (require_developed_xbld && city.building_at(x, y) < 6)
        || !city
            .tile_bits_at(x, y)
            .is_some_and(|bits| bits.raw_bits() & 0x04 == 0)
    {
        return false;
    }
    let Some(xtxt) = city.text_overlay_at(x, y) else {
        return false;
    };
    match xtxt {
        0 => {}
        1..=0x32 => city.mac_export_161_clear_xtxt_resources(xtxt),
        0x33..=0xc8 => {
            let waits = scenario_action::burn_footprint(city, x, y, quickdraw, true);
            *tick_count = tick_count
                .wrapping_add(waits.wrapping_mul(MAC_EXPORT80_RENDER_WAIT_TICKS_PER_LOOP));
        }
        0xf1..=0xf9 => {
            let rubble = app_lfsr.bounded(4) as u8 + 1;
            // CODE 5 export 105 writes XBLD and its Mac census but preserves
            // XTXT, XBIT, XZON, and the Mac half-resolution density plane.
            // This branch's native export-247 return is still zero: rubble
            // placement alone does not signal the caller's success bit.
            city.set_building(x, y, rubble);
            return false;
        }
        0xfa => {
            let building = city.building_at(x, y);
            city.set_text_overlay(x, y, 0);
            city.mac_export80_decrement_xtxt_fa_counter(building);
        }
        // The native export returns zero for actor-proxy bytes and for the
        // reserved high marker tail. XTXT 0xff is handled by its caller's
        // marker worker, not by this candidate helper.
        0xc9..=0xf0 | 0xfb..=0xff => return false,
    }
    city.set_text_overlay(x, y, 0xff);
    // Mac export 247 clears the corresponding ffffe740 half-resolution cell.
    city.set_traffic_density(x, y, 0);
    true
}

/// CODE 5 export 107 as reached by the Mac kind-5 state-1 status-3 arm:
/// PlaceTile `0xc8` at extent 1, restore XZON's high marker while preserving
/// its zone nibble, then provision the fixed XMIC row and its XTXT marker.
fn mac_kind5_place_c8(city: &mut City, x: usize, y: usize, quickdraw: &mut MacToolboxRng) {
    if x >= CITY_WIDTH || y >= CITY_HEIGHT {
        return;
    }
    let bits = city.tile_bits_at(x, y).unwrap_or_default();
    city.set_tile_bits(x, y, TileBits::new((bits.raw_bits() & 0x1f) | 0xe0));
    city.set_building(x, y, 0xc8);
    let zone = city.zone_at(x, y).map_or(0, |zone| zone.raw_bits());
    city.set_zone(x, y, (zone & 0x0f) | 0xf0);
    if let Some(text) = city.provision_mac_microsim_for_building(0xc8, quickdraw) {
        city.set_text_overlay(x, y, text);
    }
}

fn mac_kind3_turn_one_step(current: u8, desired: u8) -> u8 {
    let current = current & 7;
    let desired = desired & 7;
    if current == desired {
        return current;
    }
    if current > desired {
        if current - desired < 5 {
            current.wrapping_sub(1) & 7
        } else {
            current.wrapping_add(1) & 7
        }
    } else if desired - current < 5 {
        current.wrapping_add(1) & 7
    } else {
        current.wrapping_sub(1) & 7
    }
}

/// FUN_0000b30a turns even an aligned heading one octant clockwise: its
/// zero-difference case falls through the incrementing branch. Keep this
/// distinct from FUN_0000b3b6, which composes heading calculation and turn.
fn mac_kind3_heading_turn(current: u8, desired: u8) -> u8 {
    let current = current & 7;
    let desired = desired & 7;
    if current > desired {
        if current - desired < 5 {
            current.wrapping_sub(1) & 7
        } else {
            current.wrapping_add(1) & 7
        }
    } else if desired - current < 5 {
        current.wrapping_add(1) & 7
    } else {
        current.wrapping_sub(1) & 7
    }
}

fn mac_kind3_route_candidate(
    city: &City,
    record: &crate::win95_overlay::Win95OverlayRecord,
    direction: u8,
) -> bool {
    let direction = usize::from(direction & 7);
    let x = i16::from(record.tile_x) + MAC_KIND3_CANDIDATE_ROW_DELTA[direction];
    let y = i16::from(record.tile_y) + MAC_KIND3_CANDIDATE_COL_DELTA[direction];
    if !(0..128).contains(&x) || !(0..128).contains(&y) {
        // FUN_0000fd8a accepts an out-of-bounds direction as a terminal edge.
        return true;
    }
    let (x, y) = (x as usize, y as usize);
    if !city
        .tile_bits_at(x, y)
        .is_some_and(|bits| bits.raw_bits() & 0x04 != 0)
    {
        return false;
    }
    if !(0x10..=0x1f).contains(&city.terrain_at(x, y)) {
        return false;
    }
    let building = city.building_at(x, y);
    if building != 0 && !MAC_KIND3_ALLOWED_XBLD.contains(&building) {
        return false;
    }
    city.text_overlay_at(x, y).unwrap_or(0) < 0xc9
}

fn mac_kind3_move_one_step(
    city: &mut City,
    slot: usize,
    record: &mut crate::win95_overlay::Win95OverlayRecord,
) {
    let direction = usize::from(record.lane & 7);
    let (sub_row, carry_row) =
        mac_kind3_advance_subtile(record.sub_x, MAC_KIND3_MOVE_ROW_DELTA[direction]);
    let (sub_col, carry_col) =
        mac_kind3_advance_subtile(record.sub_y, MAC_KIND3_MOVE_COL_DELTA[direction]);
    record.sub_x = sub_row;
    record.sub_y = sub_col;
    if carry_row == 0 && carry_col == 0 {
        return;
    }

    let old_x = i16::from(record.tile_x);
    let old_y = i16::from(record.tile_y);
    city.set_text_overlay(old_x as usize, old_y as usize, record.saved_a);
    let next_x = old_x + carry_row;
    let next_y = old_y + carry_col;
    if !(0..128).contains(&next_x) || !(0..128).contains(&next_y) {
        // The native caller restores the old underlay before export 121 clears
        // both the slot kind and that same XTXT cell at the terminal edge.
        record.kind = 0;
        city.set_text_overlay(old_x as usize, old_y as usize, 0);
        return;
    }

    record.tile_x = next_x as u8;
    record.tile_y = next_y as u8;
    let x = next_x as usize;
    let y = next_y as usize;
    record.saved_a = city.text_overlay_at(x, y).unwrap_or(0);
    city.set_text_overlay(x, y, 0xc9u8.wrapping_add(slot as u8));
}

fn mac_kind3_advance_subtile(value: u8, delta: i16) -> (u8, i16) {
    let mut next = i16::from(value) + delta;
    let carry = if next > 0x10 {
        next -= 0x10;
        1
    } else if next < 0 {
        next += 0x10;
        -1
    } else {
        0
    };
    (next as u8, carry)
}

#[cfg(test)]
#[path = "mac_loop_scheduler/tests.rs"]
mod tests;
