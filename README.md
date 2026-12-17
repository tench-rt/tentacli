## Tentacli

Tentacli is a framework for exploring how network protocols work, extended through plugins.

It runs as a client application that connects directly to a server (or multiple servers), reads and sends packets according to defined rules, and presents the protocol in a human-readable form.

Tentacli is not a sniffer or a MITM tool.  
It does not intercept third-party traffic — it participates in the protocol as a full-fledged endpoint.

On top of Tentacli, you can build automated clients that share a common context.  
The context (`anymap2`) is shared across all plugins and connections, used to store protocol state and processing logic, and is available for both read and write access at runtime (`Arc<RwLock<CtxMap>>`).

Tentacli can be used, for example:
- as a protocol visualization tool
- as a testbed for servers using controlled clients
- as a foundation for specialized protocol clients

The architecture does not lock you into a fixed set of use cases — what you build is defined by the plugins you write and the packet processing logic you attach.

![Image](https://github.com/user-attachments/assets/9f753516-2a2c-41fe-865f-b92dbc963a41)

# History

Tentacli began as a console-based World of Warcraft client, built to study protocol behavior from the client side.

As development progressed, recurring patterns became clear:

- connection management
- packet framing and parsing
- protocol semantics
- event propagation
- UI and automation

These patterns were extracted into a generic, protocol-agnostic runtime.  
The result is a framework capable of hosting multiple independent TCP/UDP connections, each extended through modular, reusable plugins.

---

## How Tentacli Is Structured

The core is a runtime responsible for launching and coordinating plugins.  
There are three types of plugins:

---

### Network plugin

Used to establish a connection to a server and define how the protocol is handled.

Responsible for:
- establishing the connection to the server
- selecting the transport (TCP / UDP)
- reading the raw byte stream from the socket
- extracting packets from the incoming buffer
- serializing packets for transmission

Internally, it spawns two asynchronous tasks:
- `read_task` — reads data from the socket, accumulates a buffer, and extracts packets
- `write_task` — receives packets from the core and sends them to the server

Each network plugin operates under its own label (`ServerLabel`).  
Labels must be unique. `Client::run` returns an error at startup if two network plugins share a label.

---

### Processor plugin

Extends a specific network plugin.

It does not participate in the connection itself. Instead, it provides:
- parsers for specific packet types
- groups of protocol logic handlers
- generators for outgoing packets and requests
- logic for reading from and modifying the shared context

Processor plugins attach to a network plugin by matching its `ServerLabel` and are inserted into the shared packet processing pipeline.

---

### Core plugin

Acts as the system coordinator.

A core plugin:
- receives signals from all processor plugins
- can send control signals and responses back to network plugins
- can implement higher-level logic for routing and handling those signals

It does not work with raw bytes or protocol data directly, but operates on events and processing results (`HandlerOutput`, `Echo`, `Request`).

---

## Reconnecting

Each network label has a persistent command receiver. A static address starts immediately.
A dynamic address arrives through `Request::Connect(label, address)` or `Echo::Connect(address)`.
`Drop` closes the current attempt and cancels pending retries. A later `Echo::Reconnect`
reuses the last address. Shutdown cancels every label.

- Override `NetworkPlugin::reconnect_policy` to configure timeouts and backoff. Defaults are a
  10 s connect timeout, a 30 s write timeout and no read or initialization timeout.
  Retry delays start at 2 s, double up to 60 s and vary downwards by up to 20%.
  The failure count resets after 60 s of stable operation.
- With an initialization timeout, emit `Request::Ready` after the handshake. Waiting for
  `Request::InitChoice` pauses this timeout. For a protocol-specific wait, emit
  `Request::PauseInitialization` and then `Request::ResumeInitialization` to continue
  with the remaining time. Repeated pauses or resumes have no effect. The optional
  read timeout applies to complete packets after readiness, including on UDP.
- Emit `Request::Disconnect(code)` for a protocol failure. The code belongs to the plugin.
  `NetworkPlugin::recovery_action` selects `Stop`, `Retry`, `RetryAfter(duration)` or
  `RestartFrom(label)`. By default transient transport failures retry and protocol errors stop.
- Each attempt gets new readers, serializers, processors and packet queues. Use
  `on_disconnect` to clear only the plugin's own entries in the shared context.
  Return `UnexpectedEof` for a partial frame or override `BytesRead::is_incomplete`.
- Core plugins can observe `HandlerOutput::Connected` and `HandlerOutput::Disconnected`.
  Send commands through the label's `Echo` sender. The observer broadcast can overflow.

`NetworkPlugin::connect` manages the lifetime of one label. It joins both tasks before
a retry. The packet channel supplied to `connect` belongs to the first attempt.
Use the sender passed to `on_connect` for each new session. A sender retained
from an earlier attempt no longer accepts packets.

For a manual choice, `Echo::Choose` supplies the selected indices. The callback
runs before subsequent handlers for that packet. Its `Request::SetContext`
updates are applied before another connection is started.

The WotLK plugin reauthenticates through `login` after a lost world connection.
The optional `[reconnect]` section of [connection.toml](src/plugins/wow/wotlk/connection.toml)
sets the limits for invalid proofs and accounts already online (three retries each),
the database busy delay (60 s) and the initialization timeout (30 s).
Time in the realm queue does not count toward the initialization timeout.
Explicit credential and account restrictions stop retries. Replay disables automatic recovery.

## Doctor mode

Tentacli provides a built-in diagnostic mode to inspect the current build and runtime environment:

```bash
cargo run --no-default-features --features <your features> -- doctor

# or

./tentacli doctor
```

It reports:
- Enabled build features
- Registered plugins (network / processor / core)
- Wiring between processors and network plugins
- Configuration resolution context (env, OS config dir, working directory)
- This is useful for debugging misconfigured builds, missing plugins, or unexpected config resolution.

## Want to Contribute? 

Contributions are always welcome. Feel free to open a pull request with improvements, bug fixes, or new plugins.

At the moment, a network plugin for **WoW WotLK** is implemented.

If this project speaks to you, I’d be glad for any help in building new plugins for other gaming and application-level protocols — network, processor, and core plugins alike.

## Join us in Discord

Before joining, please read the rules: https://discord.gg/tgEdFD8V22 !

## License

This project is licensed under the Apache License 2.0.
See the LICENSE and NOTICE files for details.
