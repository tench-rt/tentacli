// Main.Initialize_TileAndNPCData and AddEchoFurnitureTile, PC revision 329.
// These types serialize frame coordinates (sprite offsets, not map positions)
// even for a single repeated tile. Missing one shifts every following record.
pub(super) fn has_frame(tile: u16) -> bool {
    matches!(
        tile,
        3..=5 | 10..=21 | 24 | 26..=29 | 31 | 33..=36 | 42 | 49..=50 | 55 | 61 | 71..=74 | 77..=79
        | 81..=106 | 110 | 113..=114 | 125..=126 | 128..=129 | 132..=139 | 141..=144 | 149 | 165
        | 171..=174 | 178 | 184..=187 | 201 | 207 | 209..=210 | 212 | 215..=220 | 227..=228 | 231
        | 233 | 235..=247 | 254 | 269..=271 | 275..=283 | 285..=310 | 314 | 316..=320 | 323..=324
        | 334..=335 | 337..=339 | 349 | 354..=356 | 358..=364 | 372..=378 | 380 | 386..=395
        | 405..=406 | 410..=414 | 419..=420 | 423..=425 | 427..=429 | 435..=445 | 452..=457
        | 461..=471 | 475..=476 | 480 | 484..=491 | 493..=494 | 497 | 499 | 505..=506 | 509..=511
        | 518..=527 | 529..=533 | 538 | 542..=545 | 547..=556 | 558..=560 | 564..=565 | 567..=573
        | 579..=617 | 619..=624 | 629..=632 | 634 | 637 | 639..=640 | 642..=654 | 656..=658 | 660
        | 663..=665 | 693..=696 | 698..=707 | 709..=716 | 720..=721 | 723..=726 | 733 | 751..=753
    )
}

// Compare changes visible to the player without grouping continuously varying
// wind strength or the world tick counter into Activity.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct WorldStatus {
    pub progress: [u8; 11],
    pub time_flags: u8,
    pub raining: bool,
    pub sandstorm: bool,
    pub invasion: i8,
    pub mode: u8,
    pub spawn: (i16, i16),
}
