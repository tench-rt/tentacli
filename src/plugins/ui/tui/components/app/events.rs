use serde::{Deserialize, Serialize};

use crate::client::ChoiceItems;

#[derive(Serialize, Deserialize, Clone)]
pub struct ChoicesEvent(pub ChoiceItems);

#[derive(Serialize, Deserialize, Clone)]
pub struct ClearFilter;

#[derive(Serialize, Deserialize, Clone)]
pub struct ExclusionsChanged;
