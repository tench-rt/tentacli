use anyhow::Context;
use async_broadcast::broadcast;
use cfg_if::cfg_if;
use futures::StreamExt;
use futures::stream::FuturesUnordered;
use serde::de::DeserializeOwned;
use std::collections::{HashMap, HashSet};
use std::env;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::RwLock;
use tokio::sync::mpsc::{self, Sender};
use tokio_util::sync::CancellationToken;

pub mod objects;
pub mod packet;
pub mod plugin;
pub mod prelude;
pub mod reconnect;
pub(crate) mod transport;
pub mod types;

pub use prelude::*;

inventory::collect!(PluginLoader<dyn NetworkPlugin>);
inventory::collect!(PluginLoader<dyn CorePlugin>);
inventory::collect!(PluginLoader<dyn ProcessorPlugin>);

#[macro_export]
macro_rules! register_plugin {
    ($plugin_type:ty, $trait_obj:ty) => {
        $crate::__inventory::submit! {
            $crate::client::PluginLoader::<$trait_obj> {
                load: || {
                    ::std::sync::Arc::new(<$plugin_type>::default()) as ::std::sync::Arc<$trait_obj>
                },
                name: stringify!($plugin_type),
            }
        }
    };
}

cfg_if! {
    if #[cfg(feature = "wow-wotlk")] {
        #[cfg(not(feature = "replay"))]
        use crate::plugins::games::wow::wotlk::login;
        #[cfg(not(feature = "replay"))]
        use crate::plugins::games::wow::logger::Logger;
        use crate::plugins::games::wow::wotlk::realm;

        // network plugins
        #[cfg(not(feature = "replay"))]
        register_plugin!(login::LoginPlugin, dyn NetworkPlugin);
        register_plugin!(realm::RealmPlugin, dyn NetworkPlugin);

        // processor plugins
        #[cfg(not(feature = "replay"))]
        register_plugin!(login::Processors, dyn ProcessorPlugin);
        register_plugin!(realm::Processors, dyn ProcessorPlugin);
        #[cfg(not(feature = "replay"))]
        register_plugin!(Logger, dyn CorePlugin);
    }
}

cfg_if! {
    if #[cfg(feature = "barony")] {
        use crate::plugins::games::barony;

        register_plugin!(barony::BaronyPlugin, dyn NetworkPlugin);
        register_plugin!(barony::Processors, dyn ProcessorPlugin);
    }
}

cfg_if! {
    if #[cfg(feature = "cs16")] {
        use crate::plugins::games::cs16;

        register_plugin!(cs16::Cs16Plugin, dyn NetworkPlugin);
        register_plugin!(cs16::Processors, dyn ProcessorPlugin);
    }
}

cfg_if! {
    if #[cfg(feature = "mindustry")] {
        use crate::plugins::games::mindustry;

        register_plugin!(mindustry::MindustryPlugin, dyn NetworkPlugin);
        register_plugin!(mindustry::Processors, dyn ProcessorPlugin);
    }
}

cfg_if! {
    if #[cfg(feature = "necesse")] {
        use crate::plugins::games::necesse;

        register_plugin!(necesse::NecessePlugin, dyn NetworkPlugin);
        register_plugin!(necesse::Processors, dyn ProcessorPlugin);
    }
}

cfg_if! {
    if #[cfg(feature = "oa")] {
        use crate::plugins::games::openarena;

        register_plugin!(openarena::OpenArenaPlugin, dyn NetworkPlugin);
        register_plugin!(openarena::Processors, dyn ProcessorPlugin);
    }
}

cfg_if! {
    if #[cfg(feature = "terraria")] {
        use crate::plugins::games::terraria;

        register_plugin!(terraria::TerrariaPlugin, dyn NetworkPlugin);
        register_plugin!(terraria::Processors, dyn ProcessorPlugin);
    }
}

cfg_if! {
    if #[cfg(feature = "tes3mp")] {
        use crate::plugins::games::tes3mp;

        register_plugin!(tes3mp::Tes3mpPlugin, dyn NetworkPlugin);
        register_plugin!(tes3mp::Processors, dyn ProcessorPlugin);
    }
}

cfg_if! {
    if #[cfg(feature = "uo")] {
        use crate::plugins::games::uo;

        register_plugin!(uo::login::LoginPlugin, dyn NetworkPlugin);
        register_plugin!(uo::game::GamePlugin, dyn NetworkPlugin);
        register_plugin!(uo::login::Processors, dyn ProcessorPlugin);
        register_plugin!(uo::game::Processors, dyn ProcessorPlugin);
    }
}

cfg_if! {
    if #[cfg(feature = "windward")] {
        use crate::plugins::games::windward;

        register_plugin!(windward::WindwardPlugin, dyn NetworkPlugin);
        register_plugin!(windward::Processors, dyn ProcessorPlugin);
    }
}

cfg_if! {
    if #[cfg(feature = "replay")] {
        use crate::plugins::utils::replay::Replay;
        register_plugin!(Replay, dyn CorePlugin);
    }
}

// core plugins
cfg_if! {
    if #[cfg(feature = "tui")] {
        use crate::plugins::ui::tui::TUIPlugin;

        register_plugin!(TUIPlugin, dyn CorePlugin);
    } else if #[cfg(feature = "dbg-ui")] {
        use crate::plugins::ui::dbg_ui::DbgUI;

        register_plugin!(DbgUI, dyn CorePlugin);
    }
}

cfg_if! {
    if #[cfg(feature = "websocket")] {
        use crate::plugins::utils::websocket::WebSocket;
        register_plugin!(WebSocket, dyn CorePlugin);
    }
}

register_plugin!(crate::plugins::utils::core::Core, dyn CorePlugin);

async fn labeled_task(label: ServerLabel, task: Task) -> (ServerLabel, anyhow::Result<()>) {
    (label, task.await.unwrap_or_else(|error| Err(error.into())))
}

pub struct Client;
impl Client {
    fn collect_labels() -> (Vec<ServerLabel>, Vec<ServerLabel>) {
        let network_labels: Vec<ServerLabel> = inventory::iter::<PluginLoader<dyn NetworkPlugin>>
            .into_iter()
            .map(|loader| (loader.load)().label())
            .collect();

        let processor_labels: Vec<ServerLabel> =
            inventory::iter::<PluginLoader<dyn ProcessorPlugin>>
                .into_iter()
                .map(|loader| (loader.load)().label())
                .collect();

        (network_labels, processor_labels)
    }

    fn validate_labels(
        network_labels: &[ServerLabel],
        processor_labels: &[ServerLabel],
    ) -> Result<(), ValidationError> {
        let mut network_set = HashSet::with_capacity(network_labels.len());

        // Check duplicates and build set
        for &label in network_labels {
            if !network_set.insert(label) {
                return Err(ValidationError::DuplicateNetworkLabel(label));
            }
        }

        // Check processors are wired to a network
        for &label in processor_labels {
            if !network_set.contains(&label) {
                return Err(ValidationError::MissingNetworkForProcessor(label));
            }
        }

        Ok(())
    }

    pub async fn run(context: Option<SharedContext>) -> anyhow::Result<()> {
        let context = context.unwrap_or_else(|| Arc::new(RwLock::new(CtxMap::default())));

        cfg_if! {
            if #[cfg(all(feature = "recording", not(feature = "replay")))] {
                use crate::plugins::utils::recording::{RecordTo, Recorder, Settings};
                let target = context.write().await.remove::<RecordTo>();
                let (recorder, worker) = Recorder::start(Settings::load()?, target)?;
                context.write().await.insert(recorder.clone());
                let result = Self::run_plugins(context.clone()).await;
                context.write().await.remove::<Arc<Recorder>>();
                let finished = recorder.finish(worker).await;
                result.and(finished)
            } else {
                Self::run_plugins(context).await
            }
        }
    }

    fn output_channel() -> (
        async_broadcast::Sender<OrderedOutput>,
        async_broadcast::Receiver<OrderedOutput>,
    ) {
        // A UO login burst can queue over 1,000 packet and context notifications
        // while the terminal is busy. Keep the queue bounded for stalled viewers.
        let capacity = if cfg!(all(feature = "tui", not(feature = "replay"))) {
            2_048
        } else {
            100
        };
        let (tx, mut rx) = broadcast(capacity);
        // Only offline playback can wait for every viewer to catch up.
        rx.set_overflow(!cfg!(feature = "replay"));
        (tx, rx)
    }

    async fn run_plugins(context: SharedContext) -> anyhow::Result<()> {
        // Root cancellation token for the whole system
        let shutdown = CancellationToken::new();

        let mut echo_senders: HashMap<ServerLabel, Sender<Echo>> = HashMap::new();
        let (broadcast_tx, broadcast_rx) = Self::output_channel();

        let mut tasks: Vec<Task> = vec![];

        // Collect and validate plugin labels
        let (network_labels, processor_labels) = Client::collect_labels();

        Client::validate_labels(&network_labels, &processor_labels).map_err(|err| match err {
            ValidationError::DuplicateNetworkLabel(label) => {
                anyhow::anyhow!("Duplicate NetworkPlugin label \"{}\"", label)
            }
            ValidationError::MissingNetworkForProcessor(label) => {
                anyhow::anyhow!("No NetworkPlugin was registered with label \"{}\"", label)
            }
        })?;

        // Wire every label before starting any producer, including dynamic endpoints.
        let mut networks = Vec::new();
        // Replay uses registered processors directly and never opens a game
        // connection, including login plugins of other games in the build.
        if !cfg!(feature = "replay") {
            for loader in inventory::iter::<PluginLoader<dyn NetworkPlugin>> {
                let plugin = (loader.load)();
                plugin.prepare_runtime();
                let (echo_tx, echo_rx) = mpsc::channel(100);
                echo_senders.insert(plugin.label(), echo_tx);
                networks.push((plugin, echo_rx));
            }
        }
        context
            .write()
            .await
            .insert(plugin::EchoRoutes(echo_senders.clone()));
        let echo_senders = Arc::new(echo_senders);

        // Start core plugins
        for loader in inventory::iter::<PluginLoader<dyn CorePlugin>> {
            let plugin = (loader.load)();
            tasks.extend(plugin.get_tasks(
                broadcast_rx.clone(),
                echo_senders.clone(),
                shutdown.clone(),
                context.clone(),
            )?);
        }

        drop(broadcast_rx);
        let mut futures = FuturesUnordered::new();
        for task in tasks {
            futures.push(labeled_task("core", task));
        }
        for (plugin, receiver) in networks {
            let label = plugin.label();
            let (packet_tx, packet_rx) = mpsc::channel(100);
            let task = plugin.connect(
                receiver,
                echo_senders[label].clone(),
                packet_tx,
                packet_rx,
                broadcast_tx.clone(),
                shutdown.clone(),
                context.clone(),
            );
            futures.push(labeled_task(label, task));
        }

        while let Some((label, result)) = futures.next().await {
            if let Err(error) = result {
                if cfg!(feature = "replay") && !cfg!(feature = "tui") {
                    shutdown.cancel();
                    return Err(error);
                }
                let payload = Arc::new(vec![HandlerOutput::Messages(vec![Message {
                    msg_type: MsgType::Error,
                    text: error.to_string(),
                }])]);
                broadcast_tx
                    .broadcast(OrderedOutput::new(label, payload))
                    .await?;
            }
        }

        Ok(())
    }

    fn snapshot_plugins() -> PluginSnapshot {
        let networks = inventory::iter::<PluginLoader<dyn NetworkPlugin>>
            .into_iter()
            .map(|l| {
                let plugin = (l.load)();
                (plugin.label(), l.name)
            })
            .collect::<Vec<_>>();

        let processors = inventory::iter::<PluginLoader<dyn ProcessorPlugin>>
            .into_iter()
            .map(|l| {
                let plugin = (l.load)();
                (plugin.label(), l.name)
            })
            .collect::<Vec<_>>();

        let cores = inventory::iter::<PluginLoader<dyn CorePlugin>>
            .into_iter()
            .map(|l| l.name)
            .collect::<Vec<_>>();

        PluginSnapshot {
            networks,
            processors,
            cores,
        }
    }

    pub fn doctor() -> anyhow::Result<()> {
        println!("Tentacli Doctor\n");

        println!("[OK] Build features");
        println!("  - tui        : {}", cfg!(feature = "tui"));
        println!("  - dbg-ui     : {}", cfg!(feature = "dbg-ui"));
        println!("  - barony     : {}", cfg!(feature = "barony"));
        println!("  - cs16       : {}", cfg!(feature = "cs16"));
        println!("  - mindustry  : {}", cfg!(feature = "mindustry"));
        println!("  - necesse    : {}", cfg!(feature = "necesse"));
        println!("  - oa         : {}", cfg!(feature = "oa"));
        println!("  - terraria   : {}", cfg!(feature = "terraria"));
        println!("  - tes3mp     : {}", cfg!(feature = "tes3mp"));
        println!("  - uo         : {}", cfg!(feature = "uo"));
        println!("  - windward   : {}", cfg!(feature = "windward"));
        println!("  - wow-wotlk  : {}", cfg!(feature = "wow-wotlk"));
        println!("  - recording  : {}", cfg!(feature = "recording"));
        println!("  - replay     : {}", cfg!(feature = "replay"));

        let snapshot = Client::snapshot_plugins();

        println!("\n[OK] Plugins");

        println!("  - Network:");
        if snapshot.networks.is_empty() {
            println!("      <none>");
        } else {
            for (label, name) in &snapshot.networks {
                println!("      {}  ({})", label, name);
            }
        }

        println!("  - Processor:");
        if snapshot.processors.is_empty() {
            println!("      <none>");
        } else {
            for (label, name) in &snapshot.processors {
                println!("      {}  ({})", label, name);
            }
        }

        println!("  - Core:");
        if snapshot.cores.is_empty() {
            println!("      <none>");
        } else {
            for name in &snapshot.cores {
                println!("      {}", name);
            }
        }

        let network_labels: Vec<ServerLabel> = snapshot.networks.iter().map(|(l, _)| *l).collect();

        let processor_labels: Vec<ServerLabel> =
            snapshot.processors.iter().map(|(l, _)| *l).collect();

        Client::validate_labels(&network_labels, &processor_labels)
            .map_err(|e| anyhow::anyhow!("Wiring error: {:?}", e))?;

        println!("\n[OK] Wiring");
        println!("  - All processor plugins are bound to a network plugin");

        println!("\n[INFO] Config lookup order");

        if let Some(dir) = env::var_os("TENTACLI_CONFIG_DIR") {
            println!("  - TENTACLI_CONFIG_DIR = {:?}", dir);
        } else {
            println!("  - TENTACLI_CONFIG_DIR = <not set>");
        }

        if let Some(dir) = dirs_next::config_dir() {
            println!("  - OS config dir       = {:?}", dir);
        } else {
            println!("  - OS config dir       = <not available>");
        }

        if let Ok(cwd) = env::current_dir() {
            println!("  - Current dir        = {:?}", cwd);
        }

        println!("\n[OK] Doctor finished");
        Ok(())
    }
}

struct PluginSnapshot {
    networks: Vec<(ServerLabel, &'static str)>,
    processors: Vec<(ServerLabel, &'static str)>,
    cores: Vec<&'static str>,
}

#[derive(Debug, PartialEq, Eq)]
enum ValidationError {
    DuplicateNetworkLabel(ServerLabel),
    MissingNetworkForProcessor(ServerLabel),
}

pub struct ConfigParser;
impl ConfigParser {
    pub fn parse_from_file<T, P>(path: P) -> anyhow::Result<T>
    where
        T: DeserializeOwned,
        P: AsRef<Path>,
    {
        let path = Self::get_cfg_path(path.as_ref())?;
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("Failed to read config at {}", path.display()))?;

        Self::parse_from_string(text)
    }

    #[cfg(feature = "recording")]
    pub(crate) fn parse_optional<T: DeserializeOwned, P: AsRef<Path>>(
        path: P,
    ) -> anyhow::Result<Option<T>> {
        let Ok(file) = Self::get_cfg_path(path.as_ref()) else {
            return Ok(None);
        };
        let text = std::fs::read_to_string(&file)?;
        Self::parse_from_string(text)
            .with_context(|| format!("Invalid settings in {}", file.display()))
            .map(Some)
    }

    pub fn parse_from_string<T: DeserializeOwned>(cfg_string: String) -> anyhow::Result<T> {
        toml::from_str(&cfg_string).with_context(|| "Failed to parse TOML")
    }

    // Keep flat profiles first, including when a group directory is selected
    // directly. An explicit src/plugins root can also contain all three groups.
    fn plugin_config(root: &Path, relative_path: &Path) -> Option<PathBuf> {
        ["", "games", "utils", "ui"]
            .into_iter()
            .map(|group| root.join(group).join(relative_path))
            .find(|candidate| candidate.is_file())
    }

    fn get_cfg_path(relative_path: &Path) -> anyhow::Result<PathBuf> {
        // Looking for configs with TENTACLI_CONFIG_DIR as the config dir
        if let Some(root_dir) = env::var_os("TENTACLI_CONFIG_DIR")
            && let Some(candidate) = Self::plugin_config(Path::new(&root_dir), relative_path)
        {
            return Ok(candidate);
        }

        // Check the default per-user configuration directory provided by the OS:
        //
        // - Linux / BSD:   $XDG_CONFIG_HOME or $HOME/.config
        // - Windows:       %APPDATA% (e.g. C:\Users\<User>\AppData\Roaming)
        // - macOS:         $HOME/Library/Application Support
        //
        // Append the Cargo package name to keep configs isolated per application.
        if let Some(root_dir) = dirs_next::config_dir() {
            let candidate = root_dir.join(env!("CARGO_PKG_NAME")).join(relative_path);
            if candidate.is_file() {
                return Ok(candidate);
            }
        }

        // Current working directory: ./<path>
        // This makes it convenient to run the binary in a project folder
        // and have configs resolved relative to it.
        if let Ok(cwd) = env::current_dir() {
            let candidate = cwd.join(relative_path);
            if candidate.is_file() {
                return Ok(candidate);
            }
        }

        // Bundled defaults for development builds.
        let plugins = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/plugins");
        if let Some(candidate) = Self::plugin_config(&plugins, relative_path) {
            return Ok(candidate);
        }

        anyhow::bail!("Config file not found for {:?}", relative_path);
    }
}

pub struct PluginLoader<T: ?Sized + 'static> {
    pub load: fn() -> Arc<T>,
    pub name: &'static str,
}

pub type SharedContext = Arc<RwLock<CtxMap>>;

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use std::fs;
    use tempfile::TempDir;

    #[cfg(all(feature = "tui", not(feature = "replay")))]
    #[test]
    fn live_output_absorbs_a_world_entry_burst_while_the_viewer_draws() {
        // A captured UO session had 611 incoming, 8 outgoing and 588 context
        // notifications. Hold the receiver until the entire burst has arrived.
        let (tx, mut rx) = Client::output_channel();
        let output = OrderedOutput::new("uo-game", Arc::new(Vec::new()));
        let count = 611 + 8 + 588;
        for i in 0..count {
            let mut item = output.clone();
            item.timestamp_ms = i;
            assert!(matches!(tx.try_broadcast(item), Ok(None)));
        }
        for i in 0..count {
            assert_eq!(rx.try_recv().unwrap().timestamp_ms, i);
        }
        assert!(rx.overflow());
    }

    #[derive(Debug, serde::Deserialize, PartialEq)]
    struct TestConfig {
        server: ServerConfig,
    }

    #[derive(Debug, serde::Deserialize, PartialEq)]
    struct ServerConfig {
        host: String,
        port: u16,
    }

    #[test]
    fn config_lookup_prefers_explicit_plugin_root_and_flat_overrides() -> anyhow::Result<()> {
        // A separate process keeps the environment and working directory local
        // to the lookup. Other tests may read profiles at the same time.
        const CHILD: &str = "TENTACLI_CONFIG_TEST_CHILD";
        let file = Path::new("wow/wotlk/connection.toml");
        if env::var_os(CHILD).is_some() {
            let config = ConfigParser::parse_from_file::<TestConfig, _>(file)?;
            println!("loaded {}:{}", config.server.host, config.server.port);
            return Ok(());
        }

        let root = TempDir::new()?;
        let write_profile = |dir: &str, host: &str| -> std::io::Result<()> {
            let path = root.path().join(dir).join(file);
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(path, format!("[server]\nhost = '{host}'\nport = 8080\n"))
        };
        write_profile("profiles/tentacli", "user")?;
        write_profile(".", "cwd")?;
        for (dir, host) in [("src/plugins/games", "grouped"), ("src/plugins", "flat")] {
            write_profile(dir, host)?;
            let output = std::process::Command::new(env::current_exe()?)
                .args([
                    "--exact",
                    "client::tests::config_lookup_prefers_explicit_plugin_root_and_flat_overrides",
                    "--nocapture",
                ])
                .current_dir(root.path())
                .env(CHILD, "1")
                .env("TENTACLI_CONFIG_DIR", root.path().join("src/plugins"))
                .env("XDG_CONFIG_HOME", root.path().join("profiles"))
                .env("HOME", root.path())
                .output()?;
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success() && stdout.contains(&format!("loaded {host}:8080")),
                "expected {host}, got {stdout}{}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        Ok(())
    }

    #[test]
    fn valid_configuration_passes() {
        let networks: Vec<ServerLabel> = vec!["login", "realm"];
        let processors: Vec<ServerLabel> = vec!["login", "realm"];

        let result = Client::validate_labels(&networks, &processors);

        assert!(result.is_ok());
    }

    #[test]
    fn duplicate_network_label_is_detected() {
        let networks: Vec<ServerLabel> = vec!["login", "login"];
        let processors: Vec<ServerLabel> = vec!["login"];

        let result = Client::validate_labels(&networks, &processors);

        assert_eq!(result, Err(ValidationError::DuplicateNetworkLabel("login")));
    }

    #[test]
    fn missing_network_for_processor_is_detected() {
        let networks: Vec<ServerLabel> = vec!["login"];
        let processors: Vec<ServerLabel> = vec!["realm"];

        let result = Client::validate_labels(&networks, &processors);

        assert_eq!(
            result,
            Err(ValidationError::MissingNetworkForProcessor("realm"))
        );
    }

    #[test]
    fn allows_no_processors() {
        let networks: Vec<ServerLabel> = vec!["login"];
        let processors: Vec<ServerLabel> = Vec::new();

        let result = Client::validate_labels(&networks, &processors);

        assert!(result.is_ok());
    }

    #[test]
    fn empty_networks_rejects_any_processor() {
        let networks: Vec<ServerLabel> = Vec::new();
        let processors: Vec<ServerLabel> = vec!["login"];

        let result = Client::validate_labels(&networks, &processors);

        assert_eq!(
            result,
            Err(ValidationError::MissingNetworkForProcessor("login"))
        );
    }
}
