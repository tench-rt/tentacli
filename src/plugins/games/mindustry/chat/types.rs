use binrw::BinRead;
use serde::Serialize;

use crate::client::prelude::*;
use crate::plugins::games::mindustry::fields::Text;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
pub(super) struct MessageText {
    // TypeIO text uses a presence byte followed by a modified UTF-8 string when present.
    message: Text,
}
