use crate::plugins::games::cs16::{config::Team, goldsrc::channel::Response};

#[derive(Clone, Copy, Default)]
pub enum Join {
    #[default]
    Inactive,
    TeamMenu(Team),
    ClassMenu(Team),
}

impl Join {
    pub fn begin(&mut self, team: Team, response: &mut Response) {
        *self = Self::Inactive;
        if team == Team::Spectator {
            response.send("spectate");
        } else {
            // Wait for JoiningThink to finish the initial briefing. A
            // premature jointeam can change TeamInfo yet leave the player
            // at the camera when HLDS opens its first team menu.
            *self = Self::TeamMenu(team);
        }
        response.send("VModEnable 0");
    }

    pub fn team_menu(&mut self, keys: u16, more: u8, response: &mut Response) {
        let Self::TeamMenu(team) = *self else { return };
        if more != 0 || keys == 0 {
            return;
        }
        // CS ClientCommand maps slots 1 and 2 to T and CT. Never send
        // auto-select or retry a refused team with another choice.
        match team {
            Team::T if keys & 1 != 0 => response.send("jointeam 1"),
            Team::Ct if keys & 2 != 0 => response.send("jointeam 2"),
            _ => {
                self.reject(
                    "The server has disabled the selected team in the team menu.",
                    response,
                );
                return;
            }
        }
        *self = Self::ClassMenu(team);
    }

    pub fn reject(&mut self, reason: &'static str, response: &mut Response) {
        if !matches!(self, Self::Inactive) {
            *self = Self::Inactive;
            response.join_error = Some(reason);
        }
    }

    // HandleMenu_ChooseTeam sends these keys to the requesting client
    // via ClientPrint(HUD_PRINTCENTER) when it refuses a team change.
    pub fn restriction(token: &str) -> Option<&'static str> {
        Some(match token {
            "#Terrorists_Full" => "The Terrorist team is full.",
            "#CTs_Full" => "The Counter-Terrorist team is full.",
            "#Too_Many_Terrorists" => "Team balance prevents joining the Terrorists.",
            "#Too_Many_CTs" => "Team balance prevents joining the Counter-Terrorists.",
            "#Humans_Join_Team_CT" => {
                "This server only allows players to join the Counter-Terrorists."
            }
            "#Humans_Join_Team_T" => "This server only allows players to join the Terrorists.",
            "#Only_1_Team_Change" => "The server allows one team change per round.",
            _ => return None,
        })
    }

    pub fn class_menu(&mut self, selection: Team, keys: u16, more: u8, response: &mut Response) {
        // HandleMenu_ChooseTeam opens the appearance menu after accepting
        // the team. Slot 1 is the first stock model for either side. Ignore
        // arbitrary mod menus, disabled options and repeated messages.
        if more == 0 && keys & 1 != 0 && matches!(*self, Self::ClassMenu(team) if team == selection)
        {
            *self = Self::Inactive;
            response.send("joinclass 1");
        }
    }
}
