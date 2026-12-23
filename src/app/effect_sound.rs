//! Effect-sound mappings and optional/enabled-player playback gates.
//!
//! Effect IDs, labels, unknown-ID handling and playback operations retain their
//! existing behavior. Native effect queues, trigger decisions and audio resource
//! ownership stay with their existing callers.

use super::{DisasterKind, ViewerState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PlacementSound {
    Build,
    Plop,
    PowerLine,
    Pipe,
    Flood,
    Police,
    Riot,
    Fire,
    FireTruck,
    Cheers,
    Mayday,
    /// Both editions request effect 520 at their disaster-start common tail.
    Disaster,
    Wind,
    Explode,
    /// Win95 cargo tick and Mac kind-3 actor request selector `0x205`.
    Cargo,
    /// Win95 sailboat state-0 roll (`0x20f`) and Mac kind-9 marina actor
    /// activation request 527 (`Roar1`).
    SailboatRoar,
    /// Win95 airplane state 0 and Mac kind-1 phase zero request 518 (`Takeoff`).
    Takeoff,
    /// Win95 airplane state 1 and Mac kind-1 phase one request 519 (`Land`).
    Land,
    /// Win95 helicopter and Mac kind-2 state 2 request selector `0x1fe`
    /// (resource 510) over heavy traffic.
    Kind2Traffic,
    Center,
    CenterHelicopter,
    Horns,
    Prison,
    School,
    Train,
    Military,
    Monster,
    /// Win95 Launch arco wipe pre-walk `0x211` / `529.WAV` (`0x44f29c`).
    LaunchArcoWipeStart,
    TerrainGenerated,
    ArcologyQuery,
    AppActivated,
    PlaceFailed,
    /// Win95 Launch arco wipe post-funds `0x212` / `530.WAV` (`0x44f2f6`).
    LaunchArcoWipeEnd,
}

impl PlacementSound {
    pub(super) fn sound_id(self) -> u16 {
        match self {
            Self::Build | Self::Pipe => crate::audio::SOUND_BUILD,
            Self::Plop => crate::audio::SOUND_PLOP,
            Self::PowerLine => crate::audio::SOUND_ZAP,
            Self::Flood => crate::audio::SOUND_FLOOD,
            Self::Police => crate::audio::SOUND_POLICE,
            Self::Riot => crate::audio::SOUND_RIOT,
            Self::Fire => crate::audio::SOUND_FIRE,
            Self::FireTruck => crate::audio::SOUND_FIRETRUCK,
            Self::Cheers => crate::audio::SOUND_CHEERS,
            Self::Mayday => crate::audio::SOUND_MAYDAY,
            Self::Disaster => crate::audio::SOUND_DISASTER,
            Self::Wind => crate::audio::SOUND_WIND,
            Self::Explode => crate::audio::SOUND_EXPLODE,
            Self::Cargo => crate::audio::SOUND_CARGO,
            Self::SailboatRoar => crate::audio::SOUND_MAC_SAILBOAT_ROAR,
            Self::Takeoff => crate::audio::SOUND_MAC_TAKEOFF,
            Self::Land => crate::audio::SOUND_MAC_LAND,
            Self::Kind2Traffic => crate::audio::SOUND_MAC_KIND2_TRAFFIC,
            Self::Center => crate::audio::SOUND_CENTER,
            Self::CenterHelicopter => crate::audio::SOUND_CENTER_HELICOPTER,
            Self::Horns => crate::audio::SOUND_HORNS,
            Self::Prison => crate::audio::SOUND_PRISON,
            Self::School => crate::audio::SOUND_SCHOOL,
            Self::Train => crate::audio::SOUND_TRAIN,
            Self::Military => crate::audio::SOUND_MILITARY,
            Self::Monster => crate::audio::SOUND_MONSTER,
            Self::LaunchArcoWipeStart => crate::audio::SOUND_LAUNCH_ARCO_WIPE_START,
            Self::TerrainGenerated => crate::audio::SOUND_TERRAIN_GENERATED,
            Self::ArcologyQuery => crate::audio::SOUND_ARCOLOGY_QUERY,
            Self::AppActivated => crate::audio::SOUND_APP_ACTIVATED,
            Self::PlaceFailed => crate::audio::SOUND_PLACE_FAILED,
            Self::LaunchArcoWipeEnd => crate::audio::SOUND_LAUNCH_ARCO_WIPE_END,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Build => "build",
            Self::Plop => "plop",
            Self::PowerLine => "power line",
            Self::Pipe => "pipe",
            Self::Flood => "flood",
            Self::Police => "police",
            Self::Riot => "riot",
            Self::Fire => "fire",
            Self::FireTruck => "fire truck",
            Self::Cheers => "cheers",
            Self::Mayday => "mayday",
            Self::Disaster => "disaster",
            Self::Wind => "wind",
            Self::Explode => "explode",
            Self::Cargo => "cargo",
            Self::SailboatRoar => "sailboat Roar1",
            Self::Takeoff => "takeoff",
            Self::Land => "land",
            Self::Kind2Traffic => "kind-2 traffic",
            Self::Center => "center",
            Self::CenterHelicopter => "center helicopter",
            Self::Horns => "horns",
            Self::Prison => "prison",
            Self::School => "school",
            Self::Train => "train",
            Self::Military => "military",
            Self::Monster => "monster",
            Self::LaunchArcoWipeStart => "launch arco wipe start",
            Self::TerrainGenerated => "terrain generated",
            Self::ArcologyQuery => "arcology query",
            Self::AppActivated => "app activated",
            Self::PlaceFailed => "place failed",
            Self::LaunchArcoWipeEnd => "launch arco wipe end",
        }
    }

    pub(super) fn from_pe_effect_id(id: u16) -> Option<Self> {
        match id {
            crate::audio::SOUND_EXPLODE => Some(Self::Explode),
            crate::audio::SOUND_LAUNCH_ARCO_WIPE_START => Some(Self::LaunchArcoWipeStart),
            crate::audio::SOUND_LAUNCH_ARCO_WIPE_END => Some(Self::LaunchArcoWipeEnd),
            _ => None,
        }
    }

    fn play(self, sound: &crate::audio::SoundPlayer) {
        sound.play_sc2k_effect(self.sound_id(), self.label());
    }
}

impl ViewerState {
    /// The Mac Bulldozer hold loop, gated on the sound-effects flag
    /// (`ffffd608`) like `FUN_00008546`'s start and stop calls.
    pub(super) fn mac_bulldozer_loop(&self) -> Option<crate::audio::EffectLoop> {
        (self.mac_bulldozer_hold && self.sound_effects_enabled)
            .then_some(crate::audio::MAC_BULLDOZER_LOOP)
    }

    pub(super) fn sound_effects_player<'a>(
        &self,
        sound: Option<&'a crate::audio::SoundPlayer>,
    ) -> Option<&'a crate::audio::SoundPlayer> {
        sound
            .filter(|_| self.sound_effects_enabled)
            .inspect(|player| {
                player.set_mac_voice_mode(
                    self.engine_fidelity == crate::engine_fidelity::EngineFidelity::Mac68k,
                );
            })
    }

    /// Win95 `WM_ACTIVATEAPP` (`0x40bee0`): activation with `[0x4c70fc]` clear
    /// sets it and, unless the frame is iconic, plays `0x212`; deactivation
    /// clears it. Sampled once per frame so moving focus between the app's own
    /// windows is not an app (de)activation.
    pub(super) fn note_pe_app_activation(&mut self, active: bool, minimized: bool) {
        if active == self.pe_app_active {
            return;
        }
        self.pe_app_active = active;
        if active && !minimized && self.engine_fidelity.uses_win95() {
            self.queue_disaster_extra_sounds(PlacementSound::AppActivated, 1);
        }
    }

    pub(super) fn play_click_sound(&self, sound: Option<&crate::audio::SoundPlayer>) {
        if let Some(sound) = self.sound_effects_player(sound) {
            sound.play_click();
        }
    }
}

pub(super) fn disaster_start_sound(kind: DisasterKind) -> PlacementSound {
    match kind {
        DisasterKind::Fire | DisasterKind::Firestorm => PlacementSound::Fire,
        DisasterKind::Flood | DisasterKind::BlizzardFlood => PlacementSound::Flood,
        DisasterKind::Hurricane => PlacementSound::Wind,
        DisasterKind::AirCrash => PlacementSound::Mayday,
        // Win95 types 0x05 / 0x11: only the consume common-path `0x208` alert.
        DisasterKind::NopAirCrash | DisasterKind::HelicopterCrash => PlacementSound::Disaster,
        DisasterKind::Tornado => PlacementSound::Wind,
        DisasterKind::Earthquake => PlacementSound::Explode,
        DisasterKind::Monster => PlacementSound::Monster,
        DisasterKind::Rioters | DisasterKind::MassRiot => PlacementSound::Riot,
        DisasterKind::Meltdown
        | DisasterKind::ToxicSpill
        | DisasterKind::Volcano
        | DisasterKind::PollutionAccident => PlacementSound::Explode,
        DisasterKind::Microwave => PlacementSound::PowerLine,
    }
}

pub(super) fn play_placement_sound(
    sound: Option<&crate::audio::SoundPlayer>,
    effect: PlacementSound,
) {
    if let Some(sound) = sound {
        effect.play(sound);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DisasterEffectPlayback {
    StopEffects,
    Play(PlacementSound),
}

/// Resolve the frame's queued effects around CODE 10's stop-all boundary.
pub(super) fn disaster_effect_playback(
    reset: Option<(usize, bool)>,
    sounds: Vec<PlacementSound>,
) -> Vec<DisasterEffectPlayback> {
    let mut result = Vec::new();
    let start = if let Some((boundary, alert)) = reset {
        result.push(DisasterEffectPlayback::StopEffects);
        if alert {
            result.push(DisasterEffectPlayback::Play(PlacementSound::Disaster));
        }
        boundary.min(sounds.len())
    } else {
        0
    };
    result.extend(
        sounds
            .into_iter()
            .skip(start)
            .map(DisasterEffectPlayback::Play),
    );
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_disaster_effect_plan_cancels_earlier_requests_before_alert() {
        assert_eq!(
            disaster_effect_playback(
                Some((1, true)),
                vec![PlacementSound::Fire, PlacementSound::Flood]
            ),
            [
                DisasterEffectPlayback::StopEffects,
                DisasterEffectPlayback::Play(PlacementSound::Disaster),
                DisasterEffectPlayback::Play(PlacementSound::Flood)
            ]
        );
        assert_eq!(
            disaster_effect_playback(Some((1, false)), vec![PlacementSound::Fire]),
            [DisasterEffectPlayback::StopEffects]
        );
    }
}
