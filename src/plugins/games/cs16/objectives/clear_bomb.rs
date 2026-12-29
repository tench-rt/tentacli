use crate::plugins::games::cs16::message::command_handler;
use serde_json::json;

// RestartRound, CGrenade::DefuseBombEnd and a real pickup all send the
// same empty message. Only remove the radar marker. ScoreAttrib or a
// separate announcement supplies the actual carrier or outcome.
command_handler!(|_d, s, game| {
    use crate::plugins::games::cs16::objects::BOMB;
    if game.bomb.as_ref().is_some_and(|b| b.status == "dropped") {
        game.bomb_status("marker cleared", None, None);
    }
    Ok(json!({"object_id":s.id(BOMB),"kind":"Objective","opcode_meaning":"Clear C4 radar marker"}))
});
