use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;
use crate::plugins::games::mindustry::fields::Text;

// Display only. Never open a link or change the clipboard on a server request.
#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Hud {
    // Nullable TypeIO string. The opcode decides whether this is HUD text, a URI or clipboard
    // content.
    message: Text,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Menu {
    // Dialog ID echoed when a player chooses an option.
    menu: i32,
    title: Text,
    // Body displayed above the following table of option strings.
    message: Text,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct HideMenu {
    // ID of the existing dialog to dismiss. The opcode selects which menu collection owns it.
    menu: i32,
}

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct Marker {
    // Map-local key in state.markers. This ID belongs to logic markers, separate from
    // Groups.sync world labels.
    marker: i32,
}
