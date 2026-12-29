//! Ultima Online Classic client. Login and game use separate TCP connections.

pub mod config;
mod fields;
pub mod game;
mod huffman;
mod inspection;
pub mod login;
mod network;
pub mod opcodes;
pub mod protocol;

use regex::Regex;
use std::sync::Arc;

use crate::client::prelude::*;

fn message(msg_type: MsgType, text: String) -> HandlerOutput {
    HandlerOutput::Messages(vec![Message { msg_type, text }])
}

fn select<T, F>(
    label: ServerLabel,
    kind: &'static str,
    pattern: &str,
    choices: Vec<(String, T)>,
    build: F,
) -> anyhow::Result<Vec<HandlerOutput>>
where
    T: Send + Sync + 'static,
    F: FnOnce(T) -> anyhow::Result<Vec<HandlerOutput>> + Send + Sync + 'static,
{
    let stop = |reason| {
        vec![
            message(MsgType::Error, reason),
            HandlerOutput::Requests(vec![Request::Drop(label)]),
        ]
    };
    if choices.is_empty() {
        return Ok(stop(format!("No {kind} available")));
    }
    let items = choices
        .iter()
        .map(|(name, _)| name.clone())
        .collect::<Vec<_>>();
    let choose = move |indices: Vec<usize>| {
        let index = indices
            .first()
            .ok_or_else(|| anyhow::anyhow!("Missing {kind} selection"))?;
        let (name, value) = choices
            .into_iter()
            .nth(*index)
            .ok_or_else(|| anyhow::anyhow!("Invalid {kind} selection"))?;
        let mut outputs = vec![message(
            MsgType::Info,
            format!("Selected {kind} \"{name}\""),
        )];
        outputs.extend(build(value)?);
        Ok(outputs)
    };

    if pattern.is_empty() {
        return Ok(vec![HandlerOutput::Requests(vec![Request::InitChoice(
            ChoiceItems(Arc::new(items)),
            Some(Box::new(choose)),
        )])]);
    }

    let regex = Regex::new(pattern)?;
    match items.iter().position(|name| regex.is_match(name)) {
        Some(index) => choose(vec![index]),
        None => Ok(stop(format!("No {kind} matches the configured selection"))),
    }
}
