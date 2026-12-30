use super::super::decode::handler;

// The policy is the first enum in the interleaved bit stream.
handler!(super::types::policy);
