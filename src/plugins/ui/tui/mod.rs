use async_broadcast::Receiver;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use tokio::sync::mpsc::Sender;
use tokio_util::sync::CancellationToken;

mod components;
mod events;
mod layout;
mod settings;
mod theme;
mod traits;

use crate::client::prelude::*;
use crate::plugins::ui::tui::components::app::App;

#[derive(Default)]
pub struct TUIPlugin;

impl CorePlugin for TUIPlugin {
    fn get_tasks(
        &self,
        broadcast_rx: Receiver<OrderedOutput>,
        echo_senders: Arc<HashMap<ServerLabel, Sender<Echo>>>,
        shutdown: CancellationToken,
        context: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<Vec<Task>> {
        Ok(vec![App::handle_run(
            broadcast_rx,
            echo_senders.clone(),
            shutdown.clone(),
            context,
        )])
    }
}
