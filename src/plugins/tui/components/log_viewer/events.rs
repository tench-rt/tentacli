use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct SelectedIndex(pub usize);

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct ActivityAdded(pub std::ops::Range<usize>);
