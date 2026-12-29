use super::super::{
    Game,
    goldsrc::state::State,
    objects::{BOMB, team_key},
};
use serde_json::{Value, json};

impl Game {
    // On an empty server Observer_SetMode reports #Spec_NoTarget and
    // then #Spec_Mode3. Retry only when a new player appears in a frame.
    // Never poll for a target or overrule a server-selected camera.
    pub(in crate::plugins::games::cs16) fn retry_camera(&mut self, state: &State) -> bool {
        if !self.waiting_for_target {
            return false;
        }
        let mut frames = state.frames.iter().rev();
        if frames
            .next()
            .is_none_or(|frame| frame.sequence != state.sequence)
        {
            return false;
        }
        let previous = frames.next();
        let appeared = state.players.iter().any(|(&slot, player)| {
            !player.proxy
                && state.fields(slot).is_some()
                && previous.is_none_or(|frame| !frame.entities.contains_key(&slot))
                && self.stats.get(&slot).is_none_or(|stats| {
                    stats.dead != Some(true) && stats.team.as_deref() != Some("SPECTATOR")
                })
        });
        if appeared {
            self.waiting_for_target = false;
        }
        appeared
    }
}

// ReGameDLL_CS client.cpp Radio1/Radio2/Radio3 pairs each audio
// sentence with a text token. cstrike/sound/sentences.txt also lists
// the corresponding sample paths. Keep the original token in Packets.
pub(in crate::plugins::games::cs16) fn radio_phrase(token: &str) -> Option<&'static str> {
    let token = token.trim();
    if !token.starts_with(['%', '#'])
        && !token
            .get(..6)
            .is_some_and(|s| s.eq_ignore_ascii_case("radio/"))
    {
        return None;
    }
    Some(match token.to_ascii_lowercase().as_str() {
        "%!mrad_coverme" | "#cover_me" | "radio/ct_coverme.wav" => "Cover me",
        "%!mrad_takepoint" | "#you_take_the_point" | "radio/takepoint.wav" => "You take the point",
        "%!mrad_position" | "#hold_this_position" | "radio/position.wav" => "Hold this position",
        "%!mrad_regroup" | "#regroup_team" | "radio/regroup.wav" => "Regroup, team",
        "%!mrad_followme" | "#follow_me" | "radio/followme.wav" => "Follow me",
        "%!mrad_hitassist" | "#taking_fire" | "radio/fireassis.wav" => {
            "Taking fire, need assistance"
        }
        "%!mrad_go" | "%!mrad_gogogo" | "#go_go_go" | "radio/com_go.wav" => "Go, go, go!",
        "%!mrad_fallback" | "#team_fall_back" | "radio/fallback.wav" => "Fall back",
        "%!mrad_sticktog" | "#stick_together_team" | "radio/sticktog.wav" => "Stick together",
        "%!mrad_getinpos" | "#get_in_position_and_wait" | "radio/com_getinpos.wav" => {
            "Get in position and wait"
        }
        "%!mrad_stormfront" | "#storm_the_front" | "radio/stormfront.wav" => "Storm the front",
        "%!mrad_reportin" | "#report_in_team" | "radio/com_reportin.wav" => "Report in, team",
        "%!mrad_affirm" | "#affirmative" | "radio/ct_affirm.wav" => "Affirmative",
        "%!mrad_roger" | "#roger_that" | "radio/roger.wav" => "Roger that",
        "%!mrad_enemyspot" | "#enemy_spotted" | "radio/ct_enemys.wav" => "Enemy spotted",
        "%!mrad_backup" | "#need_backup" | "radio/ct_backup.wav" => "Need backup",
        "%!mrad_clear" | "#sector_clear" | "radio/clear.wav" => "Sector clear",
        "%!mrad_inpos" | "#in_position" | "radio/ct_inpos.wav" => "In position",
        "%!mrad_reprtingin" | "#reporting_in" | "radio/ct_reportingin.wav" => "Reporting in",
        "%!mrad_blow" | "#get_out_of_there" | "radio/blow.wav" => "Get out of there",
        "%!mrad_negative" | "#negative" | "radio/negative.wav" => "Negative",
        "%!mrad_enemydown" | "#enemy_down" | "radio/enemydown.wav" => "Enemy down",
        "%!mrad_fireinhole" | "#fire_in_the_hole" | "radio/ct_fireinhole.wav" => {
            "Fire in the hole!"
        }
        _ => return None,
    })
}

// CBasePlayer::Radio uses HUD_PRINTRADIO (5). In TextMsg the first
// string is the decimal player slot, followed by the template, sender,
// optional place and phrase. Use the slot for filters, never the nickname.
pub(super) fn radio_text(s: &State, row: &mut Value, token: &str, args: &[String]) -> bool {
    if row["destination"] != 5 {
        return false;
    }
    let Some(slot) = token.parse::<u16>().ok().filter(|&id| s.player(id)) else {
        return false;
    };
    let (sender, location, phrase) = match args {
        [template, sender, phrase] if template == "#Game_radio" => (sender, None, phrase),
        [template, sender, place, phrase]
            if template == "#Game_radio_location" || template.contains("(RADIO)") =>
        {
            (sender, Some(place), phrase)
        }
        _ => return false,
    };
    row["player_id"] = json!(slot);
    if !sender.is_empty() {
        row["name"] = json!(sender);
    }
    if let Some(place) = location {
        row["location"] = json!(place);
    }
    row["radio"] = json!(radio_phrase(phrase).unwrap_or(phrase));
    true
}

// The same event can arrive as localized text and a radio sentence. Retain
// both packet records but surface a single transition for each C4 state.
pub(super) fn announcement(s: &State, game: &mut Game, row: &mut Value, token: &str) {
    let (result, team) = match token {
        "#Spec_NoTarget" => {
            game.waiting_for_target = true;
            return;
        }
        "#Spec_Mode1" | "#Spec_Mode2" | "#Spec_Mode4" | "#Spec_Mode5" | "#Spec_Mode6" => {
            game.waiting_for_target = false;
            return;
        }
        "#Game_Commencing" | "#Game_will_restart_in" | "#Game_will_restart_in_console" => {
            // ReGameDLL sends the countdown to the center and the console.
            if !game.restart_pending {
                row["round_event"] = json!(if token == "#Game_Commencing" {
                    "Match starting"
                } else {
                    "Match restarting"
                });
                game.restart_pending = true;
            } else {
                row["unchanged"] = json!(true);
            }
            return;
        }
        "#Bomb_Planted" | "%!MRAD_BOMBPL" | "%!MRAD_bombpl" => {
            bomb(s, game, row, "planted");
            return;
        }
        "%!MRAD_BOMBDEF" | "%!MRAD_bombdef" => {
            bomb(s, game, row, "defused");
            return;
        }
        "#Game_bomb_drop" => {
            bomb(s, game, row, "dropped");
            return;
        }
        "#Game_bomb_pickup" => {
            bomb(s, game, row, "picked up");
            return;
        }
        "#Target_Bombed" => {
            bomb(s, game, row, "exploded");
            ("Target bombed", "TERRORIST")
        }
        "#Bomb_Defused" => {
            bomb(s, game, row, "defused");
            ("Bomb defused", "CT")
        }
        "#Target_Saved" => ("Target saved", "CT"),
        "#CTs_Win" | "%!MRAD_ctwin" | "%!MRAD_CTWIN" => ("Counter-Terrorists win", "CT"),
        "#Terrorists_Win" | "%!MRAD_terwin" | "%!MRAD_TERWIN" => ("Terrorists win", "TERRORIST"),
        "#Round_Draw" | "%!MRAD_rounddraw" | "%!MRAD_ROUNDDRAW" => ("Round draw", ""),
        "#All_Hostages_Rescued" => ("All hostages rescued", "CT"),
        "#Hostages_Not_Rescued" => ("Hostages not rescued", "TERRORIST"),
        "#VIP_Escaped" => ("VIP escaped", "CT"),
        "#VIP_Assassinated" => ("VIP assassinated", "TERRORIST"),
        "#VIP_Not_Escaped" => ("VIP did not escape", "TERRORIST"),
        "#Terrorists_Escaped" => ("Terrorists escaped", "TERRORIST"),
        "#Terrorists_Not_Escaped" | "#CTs_PreventEscape" | "#Escaping_Terrorists_Neutralized" => {
            ("Escape prevented", "CT")
        }
        _ => return,
    };
    if let Some(key) = team_key(team) {
        row["team"] = json!(team);
        row["team_object_id"] = json!(s.id(key));
        row["team_kind"] = json!("Team");
    }
    // On cs_estate a generic win sound can accompany the more specific
    // hostage outcome. Don't overwrite the reason with the team name.
    if game.result.as_deref() == Some(result) || (token.starts_with('%') && game.result.is_some()) {
        row["unchanged"] = json!(true);
        return;
    }
    game.result = Some(result.into());
    row["round_event"] = json!(result);
}

pub(in crate::plugins::games::cs16) fn bomb(
    s: &State,
    game: &mut Game,
    row: &mut Value,
    status: &'static str,
) {
    let prior = game.bomb.as_ref();
    if prior.is_none_or(|b| b.status != status) {
        row["bomb_event"] = json!(status);
        game.bomb_status(status, None, prior.and_then(|b| b.position));
    }
    row["bomb_object_id"] = json!(s.id(BOMB));
    row["bomb_kind"] = json!("Objective");
}
