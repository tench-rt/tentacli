use std::collections::HashMap;

#[derive(Default)]
pub struct Transfers(pub(super) HashMap<i32, Transfer>);

pub(super) struct Transfer {
    // Expected wire byte count from StreamBegin.
    pub total: usize,
    // Registered packet ID retained until the last byte arrives.
    pub kind: u8,
    // Concatenated chunk bodies in arrival order, excluding chunk IDs and lengths.
    pub bytes: Vec<u8>,
}
