use super::*;
use crate::client::plugin::EchoRoutes;
use crate::client::prelude::*;
use async_trait::async_trait;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::RwLock;
use tokio::sync::mpsc::{self, Sender};
use tokio::time::{sleep, timeout};
use tokio_util::sync::CancellationToken;

const LABEL: &str = "test";
const WAIT: Duration = Duration::from_secs(3);

struct TestPlugin {
    policy: ReconnectPolicy,
    udp: bool,
    addr: String,
    attempts: mpsc::UnboundedSender<Sender<Vec<Packet>>>,
    ends: mpsc::UnboundedSender<DisconnectReason>,
}

#[async_trait]
impl NetworkPlugin for TestPlugin {
    fn reconnect_policy(&self) -> ReconnectPolicy {
        self.policy.clone()
    }
    fn label(&self) -> ServerLabel {
        LABEL
    }
    fn protocol(&self) -> Protocol {
        if self.udp {
            Protocol::UDP
        } else {
            Protocol::TCP
        }
    }
    fn remote_addr(&self) -> anyhow::Result<Option<String>> {
        Ok(Some(self.addr.clone()))
    }
    fn get_reader(&self) -> Box<dyn BytesRead> {
        Box::new(Codec)
    }
    fn get_serializer(&self) -> Box<dyn Serializer> {
        Box::new(Codec)
    }
    fn get_processors(&self) -> Vec<Box<dyn Processor>> {
        vec![Box::new(Codec)]
    }
    async fn on_connect(
        &self,
        packets: Sender<Vec<Packet>>,
        _: async_broadcast::Sender<OrderedOutput>,
        _: &CancellationToken,
        _: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<()> {
        self.attempts.send(packets.clone()).unwrap();
        packets.send(vec![Packet::default()]).await?;
        Ok(())
    }
    fn on_disconnect(&self, reason: &DisconnectReason, ctx: &mut CtxMap) {
        ctx.remove::<usize>();
        let _ = self.ends.send(reason.clone());
    }
    fn recovery_action(&self, reason: &DisconnectReason, _: u32) -> RecoveryAction {
        match reason {
            DisconnectReason::Protocol(7) => RecoveryAction::RestartFrom("other"),
            _ if reason.is_transient() => RecoveryAction::Retry,
            _ => RecoveryAction::Stop,
        }
    }
}

struct Codec;
impl BytesRead for Codec {
    fn read(&mut self, data: &mut [u8], _: &CtxMap) -> anyhow::Result<Packet> {
        let byte = data
            .first()
            .ok_or(std::io::Error::from(std::io::ErrorKind::UnexpectedEof))?;
        let mut packet = Packet::default();
        packet.set_packet_size(1);
        packet.set_opcode(PacketOpcode::U8(*byte));
        Ok(packet)
    }
}
impl Serializer for Codec {
    fn serialize(&mut self, _: &Packet, _: &CtxMap) -> anyhow::Result<Vec<u8>> {
        Ok(vec![42])
    }
}
#[async_trait]
impl Processor for Codec {
    fn get_handlers(
        &mut self,
        opcode: &PacketOpcode,
        _: &CtxMap,
    ) -> anyhow::Result<Vec<Box<dyn PacketHandler>>> {
        if matches!(opcode, PacketOpcode::U8(3)) {
            return Ok(vec![Box::new(Codec), Box::new(AfterChoice)]);
        }
        Ok(vec![Box::new(Codec)])
    }
}
#[async_trait]
impl PacketHandler for Codec {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let request = match packet.metadata.opcode {
            PacketOpcode::U8(1) => Request::Ready,
            PacketOpcode::U8(2) => Request::InitChoice(
                ChoiceItems(Arc::new(vec!["first".into()])),
                Some(Box::new(|_| {
                    Ok(vec![HandlerOutput::Requests(vec![
                        Request::Connect("other", "chosen".to_owned()),
                        Request::SetContext(Some(Box::new(|ctx| {
                            ctx.insert(123u32);
                        }))),
                        Request::Drop(LABEL),
                    ])])
                })),
            ),
            PacketOpcode::U8(3) => Request::InitChoice(
                ChoiceItems(Arc::new(vec!["first".into(), "second".into()])),
                Some(Box::new(|ids| {
                    Ok(vec![HandlerOutput::Requests(vec![Request::SetContext(
                        Some(Box::new(move |ctx| {
                            ctx.insert(ids[0]);
                        })),
                    )])])
                })),
            ),
            PacketOpcode::U8(4) => Request::PauseInitialization,
            PacketOpcode::U8(5) => Request::ResumeInitialization,
            PacketOpcode::U8(6) => Request::SetContext(Some(Box::new(|ctx| {
                let count = ctx.get::<usize>().copied().unwrap_or_default();
                ctx.insert(count + 1);
            }))),
            PacketOpcode::U8(code) => Request::Disconnect(code.into()),
            _ => unreachable!(),
        };
        Ok(vec![HandlerOutput::Requests(vec![request])])
    }
}

struct AfterChoice;

#[async_trait]
impl PacketHandler for AfterChoice {
    async fn handle(
        &mut self,
        _: &mut Packet,
        context: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let mut ctx = context.write().await;
        let selected = ctx.get::<usize>().copied();
        ctx.insert(selected);
        Ok(vec![HandlerOutput::Packets(vec![Packet::default()])])
    }
}

struct Harness {
    tx: Sender<Echo>,
    other: mpsc::Receiver<Echo>,
    attempts: mpsc::UnboundedReceiver<Sender<Vec<Packet>>>,
    ends: mpsc::UnboundedReceiver<DisconnectReason>,
    shutdown: CancellationToken,
    task: Task,
    events: async_broadcast::Receiver<OrderedOutput>,
    context: Arc<RwLock<CtxMap>>,
}

impl Harness {
    fn start(addr: String, policy: ReconnectPolicy) -> Self {
        Self::with_transport(addr, policy, false)
    }

    fn with_transport(addr: String, policy: ReconnectPolicy, udp: bool) -> Self {
        let (tx, rx) = mpsc::channel(10);
        let (other_tx, other) = mpsc::channel(10);
        let (attempt_tx, attempts) = mpsc::unbounded_channel();
        let (end_tx, ends) = mpsc::unbounded_channel();
        let (output, mut events) = async_broadcast::broadcast(2);
        events.set_overflow(true);
        let shutdown = CancellationToken::new();
        let context = Arc::new(RwLock::new(CtxMap::default()));
        let plugin = Arc::new(TestPlugin {
            addr,
            udp,
            policy,
            attempts: attempt_tx,
            ends: end_tx,
        });
        context
            .try_write()
            .unwrap()
            .insert(EchoRoutes([("other", other_tx)].into()));
        let (packet_tx, packet_rx) = mpsc::channel(10);
        let task = plugin.connect(
            rx,
            tx.clone(),
            packet_tx,
            packet_rx,
            output,
            shutdown.clone(),
            context.clone(),
        );
        Self {
            tx,
            other,
            attempts,
            ends,
            shutdown,
            task,
            events,
            context,
        }
    }

    async fn end(&mut self) -> DisconnectReason {
        timeout(WAIT, self.ends.recv()).await.unwrap().unwrap()
    }
    async fn accept(&mut self, listener: &TcpListener) -> TcpStream {
        let (mut stream, _) = timeout(WAIT, listener.accept()).await.unwrap().unwrap();
        assert_eq!(timeout(WAIT, stream.read_u8()).await.unwrap().unwrap(), 42);
        stream
    }
    async fn stop(self) {
        self.shutdown.cancel();
        timeout(WAIT, self.task).await.unwrap().unwrap().unwrap();
    }
}

fn policy() -> ReconnectPolicy {
    ReconnectPolicy {
        initial_delay: Duration::from_millis(40),
        jitter: 0.0,
        ..Default::default()
    }
}

#[test]
fn backoff_caps_without_overflow() {
    let p = policy();
    assert_eq!(p.delay(1), p.initial_delay);
    assert_eq!(p.delay(2), p.initial_delay * 2);
    assert_eq!(p.delay(u32::MAX), p.max_delay);
    assert!(!DisconnectReason::Protocol(9).is_transient());
    assert!(!DisconnectReason::Transport(ErrorKind::PermissionDenied).is_transient());
}

#[tokio::test]
async fn refused_then_eof_recreates_session_and_discards_old_sender() {
    let addr = TcpListener::bind("127.0.0.1:0")
        .await
        .unwrap()
        .local_addr()
        .unwrap();
    let mut h = Harness::start(addr.to_string(), policy());
    assert_eq!(
        h.end().await,
        DisconnectReason::ConnectFailed(ErrorKind::ConnectionRefused)
    );
    let listener = TcpListener::bind(addr).await.unwrap();
    let first = h.accept(&listener).await;
    let stale = h.attempts.recv().await.unwrap();
    drop(first);
    assert_eq!(h.end().await, DisconnectReason::PeerClosed);
    let mut second = h.accept(&listener).await;
    assert!(stale.send(vec![Packet::default()]).await.is_err());
    second.write_all(&[9]).await.unwrap();
    assert_eq!(h.end().await, DisconnectReason::Protocol(9));
    assert!(
        timeout(Duration::from_millis(180), listener.accept())
            .await
            .is_err()
    );
    h.stop().await;
}

#[tokio::test]
async fn drop_interrupts_backoff_and_explicit_reconnect_reuses_address() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut h = Harness::start(listener.local_addr().unwrap().to_string(), policy());
    drop(h.accept(&listener).await);
    assert_eq!(h.end().await, DisconnectReason::PeerClosed);
    h.tx.send(Echo::Drop).await.unwrap();
    assert!(
        timeout(Duration::from_millis(100), listener.accept())
            .await
            .is_err()
    );
    h.tx.send(Echo::Reconnect).await.unwrap();
    let mut second = h.accept(&listener).await;
    second.write_all(&[7]).await.unwrap();
    assert!(matches!(
        timeout(WAIT, h.other.recv()).await.unwrap(),
        Some(Echo::Reconnect)
    ));
    h.stop().await;
}

#[tokio::test]
async fn initialization_deadline_stops_at_ready() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut p = policy();
    p.initialization_timeout = Some(Duration::from_millis(100));
    let mut h = Harness::start(listener.local_addr().unwrap().to_string(), p);
    let _silent = h.accept(&listener).await;
    assert_eq!(h.end().await, DisconnectReason::InitializationTimeout);
    let mut second = h.accept(&listener).await;
    second.write_all(&[1]).await.unwrap();
    assert!(
        timeout(Duration::from_millis(160), h.ends.recv())
            .await
            .is_err()
    );
    h.stop().await;
}

#[tokio::test]
async fn initialization_can_pause_until_admission_and_resume_once() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut p = policy();
    p.initialization_timeout = Some(Duration::from_millis(150));
    let mut h = Harness::start(listener.local_addr().unwrap().to_string(), p);
    let mut stream = h.accept(&listener).await;

    stream.write_all(&[4, 4]).await.unwrap();
    assert!(
        timeout(Duration::from_millis(250), h.ends.recv())
            .await
            .is_err()
    );
    stream.write_all(&[5, 5]).await.unwrap();
    assert_eq!(h.end().await, DisconnectReason::InitializationTimeout);

    let mut second = h.accept(&listener).await;
    second.write_all(&[4, 1, 5]).await.unwrap();
    assert!(
        timeout(Duration::from_millis(250), h.ends.recv())
            .await
            .is_err()
    );
    h.stop().await;
}

#[tokio::test]
async fn choices_pause_initialization_and_route_nested_commands_despite_overflow() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut p = policy();
    p.initialization_timeout = Some(Duration::from_millis(100));
    let mut h = Harness::start(listener.local_addr().unwrap().to_string(), p);
    for drop_choice in [true, false] {
        let mut stream = h.accept(&listener).await;
        stream.write_all(&[2]).await.unwrap();
        timeout(WAIT, async {
            loop {
                if let Ok(event) = h.events.recv().await {
                    assert_eq!(event.label, LABEL);
                    if matches!(&event.outputs[0],HandlerOutput::Requests(r) if matches!(r[0], Request::InitChoice(..))) {break;}
                }
            }
        }).await.unwrap();
        if drop_choice {
            h.tx.send(Echo::Drop).await.unwrap();
            assert_eq!(h.end().await, DisconnectReason::Requested);
            h.tx.send(Echo::Reconnect).await.unwrap();
        } else {
            sleep(Duration::from_millis(150)).await;
            h.tx.send(Echo::Choose(vec![0])).await.unwrap();
            assert!(
                matches!(timeout(WAIT,h.other.recv()).await.unwrap(),Some(Echo::Connect(a)) if a == "chosen")
            );
            assert_eq!(h.context.read().await.get::<u32>(), Some(&123));
            assert_eq!(h.end().await, DisconnectReason::Requested);
        }
    }
    h.stop().await;
}

#[tokio::test]
async fn udp_idle_timeout_restarts_with_a_fresh_writer() {
    let server = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let mut p = policy();
    p.read_timeout = Some(Duration::from_millis(100));
    let mut h = Harness::with_transport(server.local_addr().unwrap().to_string(), p, true);
    let mut bytes = [0; 16];
    let (n, peer) = timeout(WAIT, server.recv_from(&mut bytes))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&bytes[..n], &[42]);
    server.send_to(&[], peer).await.unwrap();
    assert_eq!(h.end().await, DisconnectReason::ReadTimeout);
    let (n, _) = timeout(WAIT, server.recv_from(&mut bytes))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&bytes[..n], &[42]);
    h.stop().await;
}

#[tokio::test]
async fn disconnect_reports_scheduled_retry_and_shutdown_interrupts_it() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut p = policy();
    p.initial_delay = Duration::from_secs(30);
    let mut h = Harness::start(listener.local_addr().unwrap().to_string(), p);
    drop(h.accept(&listener).await);
    assert_eq!(h.end().await, DisconnectReason::PeerClosed);
    let connected = timeout(WAIT, h.events.recv()).await.unwrap().unwrap();
    assert!(matches!(connected.outputs[0], HandlerOutput::Connected));
    let disconnected = timeout(WAIT, h.events.recv()).await.unwrap().unwrap();
    assert_eq!(disconnected.label, LABEL);
    assert!(matches!(disconnected.outputs.last(),
        Some(HandlerOutput::Disconnected { reason: DisconnectReason::PeerClosed, retry: Some((LABEL, wait)) })
        if *wait == Duration::from_secs(30)));
    h.stop().await;
}

#[tokio::test]
async fn context_observer_sees_each_committed_update_and_disconnect() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut h = Harness::start(listener.local_addr().unwrap().to_string(), policy());
    let mut stream = h.accept(&listener).await;
    let (tx, mut states) = mpsc::unbounded_channel();
    let observer: ContextObserver = Box::new(move |label, ctx| {
        tx.send((label, ctx.get::<usize>().copied())).unwrap();
    });
    h.context.write().await.insert(observer);
    stream.write_all(&[6, 6]).await.unwrap();
    for index in [1, 2] {
        let state = timeout(WAIT, states.recv()).await.unwrap().unwrap();
        assert_eq!(state, (LABEL, Some(index)));
    }
    h.tx.send(Echo::Drop).await.unwrap();
    assert_eq!(h.end().await, DisconnectReason::Requested);
    assert_eq!(
        timeout(WAIT, states.recv()).await.unwrap(),
        Some((LABEL, None))
    );
    h.stop().await;
}

#[tokio::test]
async fn choice_callback_runs_before_next_packet_handler() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut h = Harness::start(listener.local_addr().unwrap().to_string(), policy());
    let mut stream = h.accept(&listener).await;
    stream.write_all(&[3]).await.unwrap();
    timeout(WAIT, async {
        while let Ok(event) = h.events.recv().await {
            if matches!(&event.outputs[0], HandlerOutput::Requests(r) if matches!(r[0], Request::InitChoice(..))) {
                return;
            }
        }
        panic!("missing choice");
    }).await.unwrap();
    assert!(h.context.read().await.get::<Option<usize>>().is_none());
    h.tx.send(Echo::Choose(vec![1])).await.unwrap();
    assert_eq!(timeout(WAIT, stream.read_u8()).await.unwrap().unwrap(), 42);
    assert_eq!(
        h.context.read().await.get::<Option<usize>>(),
        Some(&Some(1))
    );
    h.stop().await;
}
