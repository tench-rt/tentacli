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
mod transport;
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
        use crate::plugins::wow::wotlk::login;
        #[cfg(not(feature = "replay"))]
        use crate::plugins::wow::logger::Logger;
        use crate::plugins::wow::wotlk::realm;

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
    if #[cfg(feature = "oa")] {
        use crate::plugins::openarena;

        register_plugin!(openarena::OpenArenaPlugin, dyn NetworkPlugin);
        register_plugin!(openarena::Processors, dyn ProcessorPlugin);
    }
}

cfg_if! {
    if #[cfg(feature = "uo")] {
        use crate::plugins::uo;

        register_plugin!(uo::login::LoginPlugin, dyn NetworkPlugin);
        register_plugin!(uo::game::GamePlugin, dyn NetworkPlugin);
        register_plugin!(uo::login::Processors, dyn ProcessorPlugin);
        register_plugin!(uo::game::Processors, dyn ProcessorPlugin);
    }
}

cfg_if! {
    if #[cfg(feature = "replay")] {
        use crate::plugins::replay::Replay;
        register_plugin!(Replay, dyn CorePlugin);
    }
}

// core plugins
cfg_if! {
    if #[cfg(feature = "tui")] {
        use crate::plugins::tui::TUIPlugin;

        register_plugin!(TUIPlugin, dyn CorePlugin);
    } else if #[cfg(feature = "dbg-ui")] {
        use crate::plugins::dbg_ui::DbgUI;

        register_plugin!(DbgUI, dyn CorePlugin);
    }
}

cfg_if! {
    if #[cfg(feature = "websocket")] {
        use crate::plugins::websocket::WebSocket;
        register_plugin!(WebSocket, dyn CorePlugin);
    }
}

register_plugin!(crate::plugins::core::Core, dyn CorePlugin);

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
                use crate::plugins::recording::{RecordTo, Recorder, Settings};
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
        // A live TUI can be drawing a world update while the next burst arrives.
        // Packet batches and context notifications share this bounded queue.
        let capacity = if cfg!(all(feature = "tui", not(feature = "replay"))) {
            256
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
        println!("  - oa         : {}", cfg!(feature = "oa"));
        println!("  - uo         : {}", cfg!(feature = "uo"));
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

    fn get_cfg_path(relative_path: &Path) -> anyhow::Result<PathBuf> {
        // Looking for configs with TENTACLI_CONFIG_DIR as the config dir
        if let Some(root_dir) = env::var_os("TENTACLI_CONFIG_DIR") {
            let candidate = PathBuf::from(root_dir).join(relative_path);
            if candidate.is_file() {
                return Ok(candidate);
            }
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

        // Development fallback: <CARGO_MANIFEST_DIR>/plugins/<path>
        // This covers `cargo run`, when configs are stored in the project root
        // under "plugins/". It uses the compile-time env var injected by Cargo.
        let candidate = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("src/plugins")
            .join(relative_path);

        if candidate.is_file() {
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
        // One second of WotLK world entry produced 213 notifications, including
        // 104 in a single 20 ms burst. Simulate a viewer busy for the whole burst.
        let (tx, mut rx) = Client::output_channel();
        let output = OrderedOutput::new("world", Arc::new(Vec::new()));
        for i in 0..213 {
            let mut item = output.clone();
            item.timestamp_ms = i;
            assert!(matches!(tx.try_broadcast(item), Ok(None)));
        }
        for i in 0..213 {
            assert_eq!(rx.try_recv().unwrap().timestamp_ms, i);
        }
        assert!(rx.overflow());
    }

    struct EnvGuard {
        key: &'static str,
        old: Option<std::ffi::OsString>,
    }

    impl EnvGuard {
        fn set(key: &'static str, value: &Path) -> Self {
            let old = env::var_os(key);
            unsafe {
                env::set_var(key, value);
            }
            Self { key, old }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            unsafe {
                if let Some(ref v) = self.old {
                    env::set_var(self.key, v);
                } else {
                    env::remove_var(self.key);
                }
            }
        }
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
    fn parses_from_env_config_dir_with_sectioned_toml() {
        let temp_dir = TempDir::new().expect("failed to create temp dir");

        let config_path = temp_dir.path().join("test.toml");

        let toml = r#"
[server]
host = "localhost"
port = 8080
"#;

        fs::write(&config_path, toml).expect("failed to write test config");

        let _guard = EnvGuard::set("TENTACLI_CONFIG_DIR", temp_dir.path());

        let result: TestConfig = ConfigParser::parse_from_file("test.toml").expect("parse failed");

        assert_eq!(
            result,
            TestConfig {
                server: ServerConfig {
                    host: "localhost".into(),
                    port: 8080
                }
            }
        );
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
