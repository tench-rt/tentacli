# Reconnecting

Each network label has a persistent command receiver. A static address starts immediately.
A dynamic address arrives through `Request::Connect(label, address)` or `Echo::Connect(address)`.
`Drop` closes the current attempt and cancels pending retries. A later `Echo::Reconnect`
reuses the last address. Shutdown cancels every label.

## Retry policy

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

## Session lifecycle

`NetworkPlugin::connect` manages the lifetime of one label. It joins both tasks before
a retry. The packet channel supplied to `connect` belongs to the first attempt.
Use the sender passed to `on_connect` for each new session. A sender retained
from an earlier attempt no longer accepts packets.

For a manual choice, `Echo::Choose` supplies the selected indices. The callback
runs before subsequent handlers for that packet. Its `Request::SetContext`
updates are applied before another connection is started.

## WotLK

The WotLK plugin reauthenticates through `login` after a lost world connection.
The optional `[reconnect]` section of [connection.toml](../plugins/games/wow/wotlk/connection.toml)
sets the limits for invalid proofs and accounts already online (three retries each),
the database busy delay (60 s) and the initialization timeout (30 s).
Time in the realm queue does not count toward the initialization timeout.
Explicit credential and account restrictions stop retries. Replay disables automatic recovery.
