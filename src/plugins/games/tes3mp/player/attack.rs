use super::super::{combat, decode::handler};

// The header GUID is the attacker. Targets use the shared combat format.
handler!(combat::attack);
