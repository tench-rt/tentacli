//! Transport-independent timeouts and retry policy.
use std::io::ErrorKind;
use std::time::Duration;

use super::ServerLabel;

#[derive(Clone, Debug)]
pub struct ReconnectPolicy {
    /// Time limit for opening a transport, including address resolution.
    pub connect_timeout: Duration,
    /// When set, the plugin must emit Request::Ready. Manual choices pause this timer.
    pub initialization_timeout: Option<Duration>,
    /// Maximum wait for a complete packet after initialization.
    pub read_timeout: Option<Duration>,
    /// Optional time limit for writing one packet.
    pub write_timeout: Option<Duration>,
    /// Backoff before the first retry, before applying jitter.
    pub initial_delay: Duration,
    /// Upper bound on exponential backoff.
    pub max_delay: Duration,
    /// Ready time required to reset consecutive failures.
    pub stable_after: Duration,
    /// Fraction of the delay to randomize downwards (0.0..=1.0).
    pub jitter: f64,
}

impl Default for ReconnectPolicy {
    fn default() -> Self {
        Self {
            connect_timeout: Duration::from_secs(10),
            initialization_timeout: None,
            read_timeout: None,
            write_timeout: Some(Duration::from_secs(30)),
            initial_delay: Duration::from_secs(2),
            max_delay: Duration::from_secs(60),
            stable_after: Duration::from_secs(60),
            jitter: 0.2,
        }
    }
}

impl ReconnectPolicy {
    pub(crate) fn delay(&self, failures: u32) -> Duration {
        // Independent processes must not all reconnect at the same instant.
        let sample = std::collections::hash_map::RandomState::new();
        use std::hash::BuildHasher;
        let fraction = sample.hash_one(failures) as f64 / u64::MAX as f64;
        let factor = 1u32 << failures.saturating_sub(1).min(31);
        self.initial_delay
            .saturating_mul(factor)
            .min(self.max_delay)
            .mul_f64(1.0 - self.jitter.clamp(0.0, 1.0) * fraction)
            .max(Duration::from_millis(1))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DisconnectReason {
    /// The transport did not open before the deadline.
    ConnectTimeout,
    /// Address resolution or transport setup failed.
    ConnectFailed(ErrorKind),
    /// The plugin did not declare readiness before the deadline.
    InitializationTimeout,
    /// No complete packet arrived before the read deadline.
    ReadTimeout,
    /// A packet write exceeded its deadline.
    WriteTimeout,
    /// The remote peer closed the stream.
    PeerClosed,
    /// Reading or writing failed on an established transport.
    Transport(ErrorKind),
    /// A plugin-defined code, scoped to the network label.
    Protocol(u32),
    /// An explicit command stopped or replaced this attempt.
    Requested,
    /// The entire client is stopping.
    Shutdown,
    /// A local configuration, framing or plugin operation failed.
    LocalError,
}

impl DisconnectReason {
    pub fn is_transient(&self) -> bool {
        use ErrorKind::*;
        // DNS lookup errors can have platform-specific kinds. A failed
        // connect should retry unless the endpoint or operation is invalid.
        if let Self::ConnectFailed(kind) = self {
            return !matches!(
                kind,
                InvalidInput | InvalidData | PermissionDenied | Unsupported
            );
        }
        matches!(
            self,
            Self::ConnectTimeout
                | Self::InitializationTimeout
                | Self::ReadTimeout
                | Self::WriteTimeout
                | Self::PeerClosed
                | Self::Transport(
                    ConnectionRefused
                        | ConnectionAborted
                        | ConnectionReset
                        | NotConnected
                        | TimedOut
                        | UnexpectedEof
                        | BrokenPipe
                        | Interrupted
                        | AddrNotAvailable
                        | NetworkDown
                        | NetworkUnreachable
                        | HostUnreachable
                        | WouldBlock
                )
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RecoveryAction {
    /// Wait for a new explicit command. The receiver stays alive.
    Stop,
    /// Try the most recent address with exponential backoff.
    Retry,
    /// Try the most recent address after a plugin-specified delay.
    RetryAfter(Duration),
    /// After backoff, resume another label using its most recent address.
    RestartFrom(ServerLabel),
}

#[cfg(test)]
mod tests;
