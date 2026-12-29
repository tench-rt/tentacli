use super::super::{combat, decode::handler};

// The header GUID is the player. Targets use the shared combat format.
handler!(|d| combat::cast(d, true));
