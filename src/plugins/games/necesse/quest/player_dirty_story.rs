use super::super::decode::handler;

// Only changed entries carry a registry ID, ahead of the objective flags.
handler!(|d| super::types::story(d, true));
