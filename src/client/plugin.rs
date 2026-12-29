use async_trait::async_trait;
use std::any::Any;
use std::borrow::Cow;
use std::collections::{HashMap, VecDeque};
use std::future::{Future, pending};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::RwLock;
use tokio::sync::mpsc::{self, Receiver, Sender};
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep_until, timeout};
use tokio_util::sync::CancellationToken;

use crate::client::packet::{
    BytesRead, OutputBuilder, PENDING_HANDLERS, Packet, Processor, Serializer,
};
use crate::client::transport::{
    Protocol, TcpRead, TcpWrite, TransportRead, TransportWrite, UdpRead, UdpWrite,
};
use crate::client::types::{
    CtxMap, Echo, HandlerOutput, Message, MsgType, OrderedOutput, Request, ServerLabel, Task,
};
use crate::client::{
    DisconnectReason, ObjectSource, PluginLoader, ReconnectPolicy, RecoveryAction, SharedContext,
};

#[derive(Default)]
pub(crate) struct EchoRoutes(pub HashMap<ServerLabel, Sender<Echo>>);

// Read the committed state before another packet can change it. The broadcast
// may be consumed later, after an object has left and re-entered the world.
pub(crate) type ContextObserver = Box<dyn Fn(ServerLabel, &CtxMap) + Send + Sync>;

pub(crate) fn notify_observer(label: ServerLabel, ctx: &CtxMap) {
    if let Some(observe) = ctx.get::<ContextObserver>() {
        observe(label, ctx);
    }
}

type Broadcast = async_broadcast::Sender<OrderedOutput>;
type ReadTask = JoinHandle<(Receiver<Echo>, Option<Instant>, Result<(), AttemptError>)>;

/// How a read or write task ended.
#[derive(Debug)]
pub enum AttemptError {
    /// An explicit command interrupted the attempt.
    Command(Echo),
    /// The transport or protocol ended the attempt.
    Disconnected(DisconnectReason),
    /// A local operation failed. Preserve the error for diagnostics.
    Local(anyhow::Error),
}

impl From<anyhow::Error> for AttemptError {
    fn from(error: anyhow::Error) -> Self {
        Self::Local(error)
    }
}

impl AttemptError {
    fn transport(error: anyhow::Error) -> Self {
        match error.downcast_ref::<std::io::Error>() {
            Some(e) => Self::Disconnected(DisconnectReason::Transport(e.kind())),
            None => Self::Local(error),
        }
    }
}

async fn deadline(at: Option<Instant>) {
    match at {
        Some(at) => sleep_until(at).await,
        None => pending().await,
    }
}

/// Command receiver and initialization deadline for the active read task.
pub struct Control<'a> {
    receiver: &'a mut Receiver<Echo>,
    initializing_until: Option<Instant>,
    paused_remaining: Option<Duration>,
    ready_since: Option<Instant>,
}

impl Control<'_> {
    // Pin the operation across irrelevant choices: cancelling a partially written
    // packet or discarding a partially decoded header would corrupt the stream.
    async fn wait<T>(&mut self, work: impl Future<Output = T>) -> Result<T, AttemptError> {
        tokio::pin!(work);
        loop {
            tokio::select! {
                biased;
                command = self.receiver.recv() => match command {
                    Some(Echo::Choose(_)) => continue,
                    command => return Err(AttemptError::Command(command.unwrap_or(Echo::Drop))),
                },
                _ = deadline(self.initializing_until) => {
                    return Err(AttemptError::Disconnected(DisconnectReason::InitializationTimeout));
                }
                result = &mut work => return Ok(result),
            }
        }
    }

    async fn choice(&mut self) -> Result<Vec<usize>, AttemptError> {
        let start = Instant::now();
        match self.receiver.recv().await {
            Some(Echo::Choose(ids)) => {
                if let Some(at) = self.initializing_until.as_mut() {
                    *at += start.elapsed();
                }
                Ok(ids)
            }
            command => Err(AttemptError::Command(command.unwrap_or(Echo::Drop))),
        }
    }
}

async fn open_transport(
    protocol: Protocol,
    addr: &str,
) -> std::io::Result<(Box<dyn TransportRead>, Box<dyn TransportWrite>)> {
    match protocol {
        Protocol::TCP => {
            let (rx, tx) = TcpStream::connect(addr).await?.into_split();
            Ok((Box::new(TcpRead(rx)), Box::new(TcpWrite(tx))))
        }
        Protocol::UDP => {
            let socket = Arc::new(UdpSocket::bind("0.0.0.0:0").await?);
            socket.connect(addr).await?;
            Ok((
                Box::new(UdpRead(socket.clone())),
                Box::new(UdpWrite(socket)),
            ))
        }
    }
}

async fn publish(output: &Broadcast, label: ServerLabel, outputs: Vec<HandlerOutput>) {
    let _ = output
        .broadcast(OrderedOutput::new(label, Arc::new(outputs)))
        .await;
}

async fn publish_packet_output(
    output: &Broadcast,
    label: ServerLabel,
    payload: HandlerOutput,
    _context: &SharedContext,
) {
    let event = OrderedOutput::new(label, Arc::new(vec![payload]));
    #[cfg(feature = "tui")]
    let event = event.capture_objects(_context).await;
    let _ = output.broadcast(event).await;
}

async fn message(output: &Broadcast, label: ServerLabel, text: String) {
    publish(
        output,
        label,
        vec![HandlerOutput::Messages(vec![Message {
            msg_type: MsgType::Error,
            text,
        }])],
    )
    .await;
}

async fn send_command(
    context: &SharedContext,
    label: ServerLabel,
    command: Echo,
) -> anyhow::Result<()> {
    let tx = context
        .read()
        .await
        .get::<EchoRoutes>()
        .and_then(|routes| routes.0.get(label))
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("Unknown connection: {label}"))?;
    tx.send(command)
        .await
        .map_err(|_| anyhow::anyhow!("Connection stopped: {label}"))
}

// Pending delivery of a restart is also interruptible (e.g. a full target mailbox).
async fn wait_for_start(
    label: ServerLabel,
    context: &SharedContext,
    output: &Broadcast,
    shutdown: &CancellationToken,
    receiver: &mut Receiver<Echo>,
    next: Option<(ServerLabel, Duration)>,
) -> Option<Echo> {
    let scheduled = async {
        let Some((target, delay)) = next else {
            return pending().await;
        };
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        if target == label {
            return Echo::Reconnect;
        }
        if let Err(error) = send_command(context, target, Echo::Reconnect).await {
            message(output, label, error.to_string()).await;
        }
        // The target may later connect us with a new address.
        pending().await
    };
    tokio::pin!(scheduled);
    loop {
        tokio::select! {
            biased;
            _ = shutdown.cancelled() => return None,
            command = receiver.recv() => match command {
                Some(Echo::Choose(_)) => continue,
                command => return command,
            },
            command = &mut scheduled => return Some(command),
        }
    }
}

type NormalizePacket = fn(&mut [u8], &CtxMap) -> anyhow::Result<()>;

/// Recording and offline playback rules for one network connection.
/// The plugin's label identifies the stream in both modes.
pub struct SessionProfile {
    pub config: &'static str,
    pub start_at: &'static str,
    /// Applied even when the user overrides the capture boundary.
    pub allowed: fn(&Packet) -> bool,
    pub starts: fn(&Packet, &str) -> bool,
    /// Save only the protocol state needed to initialize offline processors.
    pub describe: fn(&CtxMap) -> anyhow::Result<Vec<u8>>,
    pub restore: fn(&[u8], &mut CtxMap) -> anyhow::Result<()>,
    /// Remove dependencies on the live connection from a copy of the input.
    pub normalize: Option<NormalizePacket>,
}

impl Default for SessionProfile {
    fn default() -> Self {
        Self {
            config: "",
            start_at: "",
            allowed: |_| true,
            starts: |packet, opcode| packet.metadata.packet_name == opcode,
            describe: |_| Ok(Vec::new()),
            restore: |_, _| Ok(()),
            normalize: None,
        }
    }
}

#[async_trait]
pub trait NetworkPlugin: Send + Sync + Any
where
    Self: 'static,
{
    /// Initialize native libraries that print to the terminal before a
    /// core plugin starts drawing. Surface any failure on the connection
    /// that needs the library so other protocols can still run.
    fn prepare_runtime(&self) {}

    /// Own the command receiver for this label until shutdown. The supplied
    /// packet channel belongs to the first attempt only. Subsequent attempts
    /// get fresh channels, which are exposed to the plugin via on_connect.
    #[allow(clippy::too_many_arguments)]
    fn connect(
        self: Arc<Self>,
        mut echo_rx: Receiver<Echo>,
        echo_tx: Sender<Echo>,
        packet_tx: Sender<Vec<Packet>>,
        packet_rx: Receiver<Vec<Packet>>,
        broadcast_tx: Broadcast,
        shutdown: CancellationToken,
        context: SharedContext,
    ) -> Task {
        tokio::spawn(async move {
            let label = self.label();
            let policy = self.reconnect_policy();
            // Custom runners can call connect directly, without Client::run.
            context
                .write()
                .await
                .entry::<EchoRoutes>()
                .or_insert_with(EchoRoutes::default)
                .0
                .insert(label, echo_tx);
            let mut first = Some((packet_tx, packet_rx));
            let mut address = self.remote_addr()?;
            let mut next = address.as_ref().map(|_| (label, Duration::ZERO));
            let mut failures = 0u32;

            while let Some(command) = wait_for_start(
                label,
                &context,
                &broadcast_tx,
                &shutdown,
                &mut echo_rx,
                next.take(),
            )
            .await
            {
                match command {
                    Echo::Connect(addr) => address = Some(addr),
                    Echo::Reconnect => {}
                    Echo::Drop => {
                        first = None;
                        failures = 0;
                        continue;
                    }
                    Echo::Choose(_) => continue,
                }
                let Some(addr) = address.as_deref() else {
                    message(&broadcast_tx, label, "No address to reconnect to".into()).await;
                    continue;
                };

                let channels = first.take().unwrap_or_else(|| mpsc::channel(100));
                let connect = timeout(
                    policy.connect_timeout,
                    open_transport(self.protocol(), addr),
                );
                let opened = tokio::select! {
                    biased;
                    _ = shutdown.cancelled() => Err(AttemptError::Disconnected(DisconnectReason::Shutdown)),
                    result = async {
                        let mut waiting = Control {
                            receiver: &mut echo_rx,
                            initializing_until: None,
                            paused_remaining: None,
                            ready_since: None,
                        };
                        waiting.wait(connect).await?
                            .map_err(|_| AttemptError::Disconnected(DisconnectReason::ConnectTimeout))?
                            .map_err(|e| AttemptError::Disconnected(DisconnectReason::ConnectFailed(e.kind())))
                    } => result,
                };
                let (end, ready_since) = match opened {
                    Err(error) => {
                        drop(channels);
                        (error, None)
                    }
                    Ok((rx, tx)) => {
                        publish(
                            &broadcast_tx,
                            label,
                            vec![
                                HandlerOutput::Connected,
                                HandlerOutput::Messages(vec![Message {
                                    msg_type: MsgType::Success,
                                    text: format!("Connected to {addr}"),
                                }]),
                            ],
                        )
                        .await;
                        let cancel = shutdown.child_token();
                        let mut read_task = self.clone().spawn_read_task(
                            channels.0,
                            broadcast_tx.clone(),
                            rx,
                            echo_rx,
                            cancel.clone(),
                            context.clone(),
                            policy.clone(),
                        );
                        let mut write_task = self.clone().spawn_write_task(
                            channels.1,
                            tx,
                            cancel.clone(),
                            context.clone(),
                            policy.write_timeout,
                        );

                        // Join both tasks before clearing state or starting another attempt.
                        let (read, write) = tokio::select! {
                            biased;
                            read = &mut read_task => {
                                cancel.cancel();
                                (read, write_task.await)
                            }
                            write = &mut write_task => {
                                cancel.cancel();
                                (read_task.await, write)
                            }
                        };
                        let (receiver, ready, result) = read?;
                        echo_rx = receiver;
                        let end = if shutdown.is_cancelled() {
                            AttemptError::Disconnected(DisconnectReason::Shutdown)
                        } else {
                            result
                                .err()
                                .or(write?.err())
                                .unwrap_or(AttemptError::Command(Echo::Drop))
                        };
                        (end, ready)
                    }
                };
                let reason = match &end {
                    AttemptError::Command(_) => DisconnectReason::Requested,
                    AttemptError::Disconnected(reason) => reason.clone(),
                    AttemptError::Local(_) => DisconnectReason::LocalError,
                };
                {
                    let mut context = context.write().await;
                    #[cfg(feature = "recording")]
                    if let Some(recorder) =
                        context.get::<Arc<crate::plugins::utils::recording::Recorder>>()
                    {
                        recorder.disconnect(label);
                    }
                    self.on_disconnect(&reason, &mut context);
                    notify_observer(label, &context);
                }

                let mut outputs = Vec::new();
                if let AttemptError::Command(command) = end {
                    failures = 0;
                    match command {
                        Echo::Connect(addr) => {
                            address = Some(addr);
                            next = Some((label, Duration::ZERO));
                        }
                        Echo::Reconnect => next = Some((label, Duration::ZERO)),
                        _ => {}
                    }
                } else if !shutdown.is_cancelled() {
                    if ready_since.is_some_and(|at| at.elapsed() >= policy.stable_after) {
                        failures = 0;
                    }
                    failures = failures.saturating_add(1);
                    next = match self.recovery_action(&reason, failures) {
                        RecoveryAction::Stop => None,
                        RecoveryAction::Retry => Some((label, policy.delay(failures))),
                        RecoveryAction::RetryAfter(wait) => {
                            Some((label, wait.max(Duration::from_millis(1))))
                        }
                        RecoveryAction::RestartFrom(target) => {
                            Some((target, policy.delay(failures)))
                        }
                    };
                    let description = match end {
                        AttemptError::Local(error) => format!("{error:#}"),
                        _ => format!("{reason:?}"),
                    };
                    let text = if let Some((target, wait)) = next {
                        format!("{description}; retry {target} in {wait:.2?} (failure {failures})")
                    } else {
                        failures = 0;
                        format!("{description}; stopped")
                    };
                    outputs.push(HandlerOutput::Messages(vec![Message {
                        msg_type: MsgType::Error,
                        text,
                    }]));
                }
                outputs.push(HandlerOutput::Disconnected {
                    reason,
                    retry: next,
                });
                publish(&broadcast_tx, label, outputs).await;
            }
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_read_task(
        self: Arc<Self>,
        packets: Sender<Vec<Packet>>,
        output: Broadcast,
        mut rx: Box<dyn TransportRead>,
        mut echo_rx: Receiver<Echo>,
        cancel: CancellationToken,
        context: SharedContext,
        policy: ReconnectPolicy,
    ) -> ReadTask {
        tokio::spawn(async move {
            let now = Instant::now();
            let mut control = Control {
                receiver: &mut echo_rx,
                initializing_until: policy.initialization_timeout.map(|t| now + t),
                paused_remaining: None,
                ready_since: policy.initialization_timeout.is_none().then_some(now),
            };
            let read = async {
                let mut processors = self.get_processors();
                let mut reader = self.get_reader();
                let mut buffer = Vec::new();
                {
                    let mut ctx = control.wait(context.write()).await?;
                    for processor in &mut processors {
                        processor.init(&mut ctx)?;
                    }
                }
                control
                    .wait(self.on_connect(
                        packets.clone(),
                        output.clone(),
                        &cancel,
                        context.clone(),
                    ))
                    .await??;
                #[cfg(feature = "recording")]
                let mut capture = crate::plugins::utils::recording::Capture::new(
                    &*context.read().await,
                    self.label(),
                );
                for mut builder in self.get_builders() {
                    let outputs = control.wait(builder.build(context.clone())).await??;
                    self.handle_outputs(outputs, &packets, &output, &mut control, &context)
                        .await?;
                }

                loop {
                    let until = policy
                        .read_timeout
                        .filter(|_| control.ready_since.is_some())
                        .map(|t| Instant::now() + t);
                    let mut packet = control.wait(async {
                        tokio::select! {
                            _ = deadline(until) => Err(AttemptError::Disconnected(DisconnectReason::ReadTimeout)),
                            result = self.read_next_packet(&mut *rx, &mut *reader, &mut buffer, &context) => result,
                        }
                    }).await??;

                    #[cfg(feature = "recording")]
                    if let Some(capture) = &mut capture {
                        capture.prepare(&packet, &context).await;
                        if processors.is_empty() {
                            capture.commit(&packet);
                        }
                    }
                    let mut outcome = Ok(());
                    'processors: for processor in &mut processors {
                        let mut result = control
                            .wait(processor.process(&mut packet, context.clone()))
                            .await?;
                        #[cfg(feature = "recording")]
                        if let Some(capture) = &mut capture {
                            capture.commit(&packet);
                        }
                        loop {
                            let mut remaining = PENDING_HANDLERS.with(|slot| slot.take());
                            match result {
                                Ok(Some(outputs)) => {
                                    outcome = self
                                        .handle_outputs(
                                            outputs,
                                            &packets,
                                            &output,
                                            &mut control,
                                            &context,
                                        )
                                        .await;
                                    if outcome.is_err() {
                                        break 'processors;
                                    }
                                }
                                Ok(None) => {}
                                Err(error) => {
                                    message(
                                        &output,
                                        self.label(),
                                        format!("{}: {error}", packet.metadata.packet_name),
                                    )
                                    .await;
                                    break;
                                }
                            }
                            if remaining.is_empty() {
                                break;
                            }
                            result = control
                                .wait(processor.call_handlers(
                                    &mut remaining,
                                    &mut packet,
                                    context.clone(),
                                ))
                                .await?;
                        }
                    }
                    publish_packet_output(
                        &output,
                        self.label(),
                        HandlerOutput::Packets(vec![packet]),
                        &context,
                    )
                    .await;
                    outcome?;
                }
            };
            let result = tokio::select! {
                biased;
                _ = cancel.cancelled() => Ok(()),
                result = PENDING_HANDLERS.scope(Default::default(), read) => result,
            };
            let ready = control.ready_since;
            (echo_rx, ready, result)
        })
    }

    fn spawn_write_task(
        self: Arc<Self>,
        mut packets: Receiver<Vec<Packet>>,
        mut tx: Box<dyn TransportWrite>,
        cancel: CancellationToken,
        context: SharedContext,
        write_timeout: Option<Duration>,
    ) -> JoinHandle<Result<(), AttemptError>> {
        tokio::spawn(async move {
            let mut serializer = self.get_serializer();
            #[cfg(feature = "recording")]
            let recorder = context
                .read()
                .await
                .get::<Arc<crate::plugins::utils::recording::Recorder>>()
                .cloned();
            let write = async {
                while let Some(batch) = packets.recv().await {
                    for packet in batch {
                        let mut bytes = {
                            let ctx = context.read().await;
                            serializer.serialize(&packet, &ctx)?
                        };
                        let until = write_timeout.map(|t| Instant::now() + t);
                        tokio::select! {
                            _ = deadline(until) => return Err(AttemptError::Disconnected(DisconnectReason::WriteTimeout)),
                            result = tx.write(&mut bytes) => { result.map_err(AttemptError::transport)?; }
                        }
                        #[cfg(feature = "recording")]
                        if let Some(recorder) = &recorder {
                            recorder.outgoing(self.label(), &packet);
                        }
                    }
                }
                Ok(())
            };
            let result = tokio::select! {
                biased;
                _ = cancel.cancelled() => Ok(()),
                result = write => result,
            };
            if result.is_ok() && self.enabled_outgoing() && matches!(self.protocol(), Protocol::UDP)
            {
                // Closing a UDP socket is invisible to its peer. Bound the entire
                // best-effort farewell, including waiting for the context lock.
                let _ = timeout(Duration::from_millis(100), async {
                    let datagram = serializer.disconnect_datagram(&*context.read().await);
                    if let Some(mut bytes) = datagram {
                        let _ = tx.write(&mut bytes).await;
                    }
                })
                .await;
            }
            result
        })
    }
    async fn read_next_packet(
        &self,
        rx: &mut dyn TransportRead,
        reader: &mut dyn BytesRead,
        buffer: &mut Vec<u8>,
        context: &SharedContext,
    ) -> Result<Packet, AttemptError> {
        let mut chunk = [0; 4096];
        let mut count = 0;
        loop {
            let result = {
                let ctx = context.read().await;
                if count > 0 {
                    reader.append(buffer, &chunk[..count], &ctx)?;
                }
                reader.read(buffer, &ctx)
            };
            match result {
                Ok(packet) => {
                    let size = packet.metadata.packet_size;
                    if size == 0 || size > buffer.len() {
                        return Err(AttemptError::Local(anyhow::anyhow!(
                            "Invalid packet size {size}"
                        )));
                    }
                    buffer.drain(..size);
                    return Ok(packet);
                }
                Err(error) if reader.is_incomplete(&error) => {}
                Err(error) => return Err(AttemptError::Local(error)),
            }
            count = rx.read(&mut chunk).await.map_err(AttemptError::transport)?;
            if count == 0 && matches!(self.protocol(), Protocol::TCP) {
                return Err(AttemptError::Disconnected(DisconnectReason::PeerClosed));
            }
        }
    }

    async fn handle_requests(
        &self,
        requests: &mut Vec<Request>,
        control: &mut Control<'_>,
        context: &SharedContext,
        queue: &mut VecDeque<HandlerOutput>,
    ) -> Result<Option<crate::client::types::Callback>, AttemptError> {
        let mut choice = None;
        let mut commands = Vec::new();
        for (index, request) in requests.iter_mut().enumerate() {
            match request {
                Request::SetContext(callback) => {
                    if let Some(update) = callback.take() {
                        let mut ctx = control.wait(context.write()).await?;
                        update(&mut ctx);
                        notify_observer(self.label(), &ctx);
                    }
                }
                Request::PauseInitialization => {
                    if let Some(at) = control.initializing_until.take() {
                        control.paused_remaining =
                            Some(at.saturating_duration_since(Instant::now()));
                    }
                }
                Request::ResumeInitialization => {
                    if let Some(remaining) = control.paused_remaining.take() {
                        control.initializing_until = Some(Instant::now() + remaining);
                    }
                }
                Request::Ready => {
                    control.initializing_until = None;
                    control.paused_remaining = None;
                    control.ready_since.get_or_insert_with(Instant::now);
                }
                Request::InitChoice(_, callback) if callback.is_some() => {
                    choice = callback.take();
                    let rest = requests.split_off(index + 1);
                    if !rest.is_empty() {
                        queue.push_front(HandlerOutput::Requests(rest));
                    }
                    break;
                }
                Request::Disconnect(code) if self.enabled_outgoing() => {
                    return Err(AttemptError::Disconnected(DisconnectReason::Protocol(
                        *code,
                    )));
                }
                _ => commands.extend(request.command()),
            }
        }

        // SetContext must run before waking the target. Commands consumed here
        // never reach the observer broadcast, even when it overflows.
        requests.retain(|req| !matches!(req, Request::Connect(..) | Request::Drop(_)));
        if self.enabled_outgoing() {
            for (label, command) in commands {
                if label == self.label() {
                    return Err(AttemptError::Command(command));
                }
                control
                    .wait(send_command(context, label, command))
                    .await??;
            }
        }
        Ok(choice)
    }

    async fn handle_outputs(
        &self,
        outputs: Vec<HandlerOutput>,
        packets: &Sender<Vec<Packet>>,
        broadcast_tx: &Broadcast,
        control: &mut Control<'_>,
        context: &SharedContext,
    ) -> Result<(), AttemptError> {
        let mut queue = VecDeque::from(outputs);
        while let Some(mut output) = queue.pop_front() {
            let mut choice = None;
            if let HandlerOutput::Requests(requests) = &mut output {
                choice = self
                    .handle_requests(requests, control, context, &mut queue)
                    .await?;
                if requests.is_empty() {
                    continue;
                }
            }
            if !self.enabled_outgoing() {
                continue;
            }
            if let HandlerOutput::Packets(batch) = &mut output {
                let outgoing = batch.iter_mut().map(Packet::take_for_send).collect();
                control
                    .wait(packets.send(outgoing))
                    .await?
                    .map_err(|_| AttemptError::Command(Echo::Drop))?;
            }
            publish_packet_output(broadcast_tx, self.label(), output, context).await;
            if let Some(callback) = choice {
                for reply in callback(control.choice().await?)?.into_iter().rev() {
                    queue.push_front(reply);
                }
            }
        }
        Ok(())
    }

    /// Opt in only on game connections. Login traffic stays out of session files.
    fn session_profile(&self) -> Option<SessionProfile> {
        None
    }

    fn reconnect_policy(&self) -> ReconnectPolicy {
        ReconnectPolicy::default()
    }

    /// Consecutive failures start at one. Explicit drops and shutdown never retry.
    fn recovery_action(&self, reason: &DisconnectReason, _failures: u32) -> RecoveryAction {
        if reason.is_transient() {
            RecoveryAction::Retry
        } else {
            RecoveryAction::Stop
        }
    }

    /// Called once per attempt, after both transport halves and their buffers are gone.
    fn on_disconnect(&self, _reason: &DisconnectReason, _context: &mut CtxMap) {}

    /// Called on every new transport, before the per-session output builders.
    async fn on_connect(
        &self,
        _packet_tx: Sender<Vec<Packet>>,
        _broadcast_tx: async_broadcast::Sender<OrderedOutput>,
        _local_cancel: &CancellationToken,
        _context: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<()> {
        Ok(())
    }

    fn get_builders(&self) -> Vec<Box<dyn OutputBuilder>> {
        vec![]
    }

    fn get_reader(&self) -> Box<dyn BytesRead>;
    fn get_serializer(&self) -> Box<dyn Serializer>;

    fn get_processors(&self) -> Vec<Box<dyn Processor>> {
        let mut processors = vec![];

        for loader in inventory::iter::<PluginLoader<dyn ProcessorPlugin>> {
            let plugin = (loader.load)();
            if plugin.label() == self.label() {
                processors.extend(plugin.get_processors());
            }
        }

        processors
    }

    fn label(&self) -> ServerLabel;
    fn protocol(&self) -> Protocol;
    fn remote_addr(&self) -> anyhow::Result<Option<String>> {
        Ok(None)
    }
    fn enabled_outgoing(&self) -> bool {
        true
    }
}

pub struct OutgoingPolicy<T, const ENABLED: bool>(pub T);
impl<T: Default, const ENABLED: bool> Default for OutgoingPolicy<T, ENABLED> {
    fn default() -> Self {
        Self(T::default())
    }
}

#[async_trait]
impl<T, const ENABLED: bool> NetworkPlugin for OutgoingPolicy<T, ENABLED>
where
    T: NetworkPlugin + Send + Sync + 'static,
{
    fn prepare_runtime(&self) {
        self.0.prepare_runtime();
    }

    fn session_profile(&self) -> Option<SessionProfile> {
        self.0.session_profile()
    }

    fn reconnect_policy(&self) -> ReconnectPolicy {
        if ENABLED {
            self.0.reconnect_policy()
        } else {
            ReconnectPolicy::default()
        }
    }

    fn recovery_action(&self, reason: &DisconnectReason, failures: u32) -> RecoveryAction {
        if ENABLED {
            self.0.recovery_action(reason, failures)
        } else {
            RecoveryAction::Stop
        }
    }

    fn on_disconnect(&self, reason: &DisconnectReason, context: &mut CtxMap) {
        self.0.on_disconnect(reason, context);
    }

    async fn on_connect(
        &self,
        packet_tx: Sender<Vec<Packet>>,
        broadcast_tx: async_broadcast::Sender<OrderedOutput>,
        local_cancel: &CancellationToken,
        context: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<()> {
        self.0
            .on_connect(packet_tx, broadcast_tx, local_cancel, context)
            .await
    }

    fn get_builders(&self) -> Vec<Box<dyn OutputBuilder>> {
        self.0.get_builders()
    }

    fn get_reader(&self) -> Box<dyn BytesRead> {
        self.0.get_reader()
    }

    fn get_serializer(&self) -> Box<dyn Serializer> {
        self.0.get_serializer()
    }

    fn get_processors(&self) -> Vec<Box<dyn Processor>> {
        self.0.get_processors()
    }

    fn label(&self) -> ServerLabel {
        self.0.label()
    }

    fn protocol(&self) -> Protocol {
        self.0.protocol()
    }

    fn remote_addr(&self) -> anyhow::Result<Option<String>> {
        self.0.remote_addr()
    }

    fn enabled_outgoing(&self) -> bool {
        ENABLED
    }
}

/// An object leaving the observer's view may still exist in the world.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum ActivityTransition {
    Appeared,
    LeftView,
    Destroyed,
    #[default]
    Other,
}

/// Consecutive observations with the same action can share a summary.
/// The subject is the object being updated, independent of other participants.
#[derive(Clone)]
pub struct ActivityGroup {
    pub action: &'static str,
    pub subject: u64,
    pub name: String,
    pub position: Option<String>,
}

/// One observation in a decoded packet. The path uses the same keys as
/// offsets_info. Object IDs are scoped to this event, even in a batch.
#[derive(Clone, Default)]
pub struct Activity {
    pub kind: &'static str,
    pub transition: ActivityTransition,
    pub text: String,
    pub path: String,
    /// Priority labels in Activity. The viewer also lists the remaining fields.
    /// Paths are relative to the record unless they start at the packet root (/).
    pub details: &'static [(&'static str, &'static str)],
    pub objects: Vec<u64>,
    /// An appearance can precede its name query reply. The original text is
    /// still usable until this connection identifies the object.
    pub awaiting_name: Option<u64>,
    /// Show frequent updates in Object Observer and when filtering by object.
    pub object_only: bool,
    pub group: Option<Box<ActivityGroup>>,
    /// Participant types at the time of this event, including unnamed items.
    pub object_types: Cow<'static, [&'static str]>,
    /// A standalone observation that still applies when a participant is
    /// excluded. It must pass the same visibility rules as the full event.
    pub fallback: Option<Box<Activity>>,
}

impl Activity {
    pub fn group_by(
        &mut self,
        action: &'static str,
        subject: u64,
        name: String,
        position: Option<String>,
    ) {
        self.group = Some(Box::new(ActivityGroup {
            action,
            subject,
            name,
            position,
        }));
    }

    /// Keep a single occurrence when the source, caster or target coincide.
    pub fn participant(&mut self, id: u64, kind: Option<&'static str>) {
        if !self.objects.contains(&id) {
            self.objects.push(id);
        }
        if let Some(kind) = kind
            && !self.object_types.contains(&kind)
        {
            self.object_types.to_mut().push(kind);
        }
    }
}

#[derive(Clone, Default)]
pub struct PacketActivity {
    pub events: Vec<Activity>,
    /// An object name learned from this packet, without an extra event row.
    pub identified: Option<(u64, String)>,
    /// Optional category for a running traffic counter, e.g. snapshots.
    pub traffic: Option<&'static str>,
}

/// Project the packet as received. The live context may already be newer.
pub type ActivitySource = fn(&Packet) -> PacketActivity;

/// Read a single row and its fields without the side effects of interactive inspection.
pub type ObjectLookup = fn(&CtxMap, u64) -> Option<(crate::client::ObjectRow, serde_json::Value)>;

// this is the part of the NetworkPlugin
// this plugin allows to add 3rd-party processors to the same label
pub trait ProcessorPlugin: Sync {
    fn get_processors(&self) -> Vec<Box<dyn Processor>>;

    fn label(&self) -> ServerLabel;

    fn object_source(&self) -> Option<ObjectSource> {
        None
    }

    /// Optional fast path for packet history. Without it, the viewer filters
    /// the regular list and inspects just the referenced IDs.
    fn object_lookup(&self) -> Option<ObjectLookup> {
        None
    }

    fn activity_source(&self) -> Option<ActivitySource> {
        None
    }
}

#[async_trait]
pub trait CorePlugin: Send + Sync
where
    Self: 'static,
{
    fn get_tasks(
        &self,
        broadcast_rx: async_broadcast::Receiver<OrderedOutput>,
        echo_senders: Arc<HashMap<ServerLabel, Sender<Echo>>>,
        shutdown: CancellationToken,
        context: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<Vec<Task>>;
}

pub async fn with_cancel<F, T>(
    brief_info: &str,
    local_cancel: &CancellationToken,
    future: F,
) -> anyhow::Result<T>
where
    F: Future<Output = anyhow::Result<T>> + Send,
{
    tokio::select! {
        biased;
        _ = local_cancel.cancelled() => {
            Err(anyhow::anyhow!("Local cancel: {brief_info}"))
        },
        result = future => result,
    }
}
