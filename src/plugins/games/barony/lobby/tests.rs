use super::super::config::{Character, Config, Connection, Sex};
use super::super::fixtures::{HOST, ack, keepalive, ready, safe};
use super::super::tests::{context, receive};
use super::*;

async fn live() -> crate::client::SharedContext {
    let ctx = context();
    ctx.write().await.insert(Session::new(Instant::now()));
    ctx
}

fn wire(packet: &Packet) -> Vec<u8> {
    PacketSerializer.serialize(packet, &CtxMap::new()).unwrap()
}

fn sequence(packet: &Packet) -> u32 {
    let bytes = wire(packet);
    assert_eq!(&bytes[..4], b"SAFE");
    u32::from_be_bytes(bytes[5..9].try_into().unwrap())
}

fn helo(sequence: u32, player: u8) -> Vec<u8> {
    let mut hello = b"HELO".to_vec();
    hello.extend(u32::from(player).to_be_bytes());
    hello.resize(8 + 4 * 38, 0); // Four empty lobby records after the slot.
    safe(HOST, sequence, &hello)
}

fn packets(outputs: Vec<HandlerOutput>) -> Vec<Packet> {
    outputs
        .into_iter()
        .flat_map(|output| match output {
            HandlerOutput::Packets(packets) => packets,
            _ => vec![],
        })
        .collect()
}

#[test]
fn join_has_exact_wire_layout() {
    let config = Config {
        connection: Connection {
            host: "127.0.0.1:57165".to_string(),
            version: "v5.0.2".to_string(),
        },
        character: Character {
            name: "Observer".to_string(),
            class: 3,
            sex: Sex::Female,
            race: 2,
            appearance: 4,
        },
    };
    let packet = join::request(&config).unwrap();
    let bytes = wire(&packet);
    assert_eq!(bytes.len(), 69);
    assert_eq!(&bytes[..4], b"JOIN");
    assert_eq!(&bytes[4..13], b"Observer\0");
    assert_eq!(&bytes[36..40], &3_u32.to_be_bytes());
    assert_eq!(&bytes[40..44], &[0, 0, 0, 1]);
    assert_eq!(&bytes[44..48], &0x0402_u32.to_be_bytes());
    assert_eq!(&bytes[48..56], b"v5.0.2\0\0");
    assert_eq!(&bytes[56..], &[0; 13]);
}

#[tokio::test]
async fn handshake_acknowledges_duplicate_without_sending_ready_again() {
    let ctx = live().await;
    let hello = helo(42, 2);
    let first = packets(receive(&ctx, &hello).await.1);
    assert_eq!(first.len(), 2);
    // The first acknowledgement precedes slot assignment. A duplicate uses slot 2.
    assert_eq!(wire(&first[0]), ack(0, 42));
    assert_eq!(&wire(&first[1])[9..], ready(2));
    let duplicate = packets(receive(&ctx, &hello).await.1);
    assert_eq!(duplicate.len(), 1);
    assert_eq!(wire(&duplicate[0]), ack(2, 42));
}

#[tokio::test]
async fn keepalive_and_retransmit_use_same_sequence() {
    let ctx = live().await;
    receive(&ctx, &helo(1, 1)).await;
    let now = Instant::now();
    let tick = async |time| {
        packets(
            ctx.write()
                .await
                .get_mut::<Session>()
                .unwrap()
                .tick(time)
                .unwrap(),
        )
    };
    let first = tick(now).await;
    assert_eq!(first.len(), 1);
    assert_eq!(&wire(&first[0])[9..], keepalive(1));
    let retry = tick(now + RETRY_INTERVAL).await;
    assert_eq!(retry.len(), 2);
    // The keepalive can sort before REDY when the u32 counter wraps.
    assert!(retry.iter().any(|p| wire(p) == wire(&first[0])));
    receive(&ctx, &ack(HOST, sequence(&first[0]))).await;
    let remaining = tick(now + RETRY_INTERVAL * 2).await;
    assert_eq!(remaining.len(), 1);
    assert_eq!(&wire(&remaining[0])[9..], ready(1));
}

#[tokio::test]
async fn unknown_reliable_messages_get_only_an_acknowledgement() {
    let ctx = live().await;
    receive(&ctx, &helo(1, 1)).await;

    // A future tag or a non-text inner header must not interrupt delivery.
    for (sequence, tag) in [(42, b"WXYZ"), (43, b"\xffBAD")] {
        let mut payload = tag.to_vec();
        payload.extend([10, 20]);
        let (frame, outputs) = receive(&ctx, &safe(HOST, sequence, &payload)).await;
        let fields: serde_json::Value = serde_json::from_str(&frame.content.json).unwrap();
        assert!(fields["packet"].get("opcode").is_none());
        assert!(fields["packet"].get("opcode_meaning").is_none());
        assert_eq!(fields["packet"]["payload_hex"], "0A 14");
        assert_eq!(frame.field_bits("packet/payload_hex"), Some(40..56));

        let replies = packets(outputs);
        assert_eq!(replies.len(), 1);
        assert_eq!(wire(&replies[0]), ack(1, sequence));
    }
}

#[tokio::test]
async fn gameplay_packets_do_not_generate_actions() {
    let ctx = live().await;
    receive(&ctx, &helo(1, 1)).await;
    // A position correction and an entity update should never trigger input.
    let mut correction = b"PMOV".to_vec();
    correction.extend(32_i16.to_be_bytes());
    correction.extend(64_i16.to_be_bytes());
    let mut entity = b"ENTU".to_vec();
    entity.resize(47, 0);
    assert!(packets(receive(&ctx, &correction).await.1).is_empty());
    assert!(packets(receive(&ctx, &entity).await.1).is_empty());
}

#[tokio::test]
async fn a_trailing_byte_on_hello_cannot_claim_a_slot() {
    let ctx = live().await;
    let mut invalid = helo(90, 2);
    invalid.push(0); // A different roster size must not be interpreted as v5.0.2.
    let (frame, outputs) = receive(&ctx, &invalid).await;
    let fields: serde_json::Value = serde_json::from_str(&frame.content.json).unwrap();
    assert_eq!(fields["packet"]["decoded"], false);
    let replies = packets(outputs);
    assert_eq!(replies.len(), 1);
    assert_eq!(wire(&replies[0]), ack(0, 90));
    assert_eq!(ctx.read().await.get::<Session>().unwrap().player(), None);
}

#[tokio::test]
async fn only_a_bare_gotp_confirms_a_pending_client_frame() {
    let ctx = live().await;
    let replies = packets(receive(&ctx, &helo(1, 1)).await.1);
    let ready_sequence = sequence(&replies[1]);
    let receipt = ack(HOST, ready_sequence);
    let (packet, _) = receive(&ctx, &safe(HOST, 2, &receipt)).await;
    assert_eq!(packet.field_bits("packet/sequence"), Some(48..80));
    assert!(
        ctx.read()
            .await
            .get::<Session>()
            .unwrap()
            .pending
            .contains_key(&ready_sequence)
    );
    receive(&ctx, &receipt).await;
    assert!(
        ctx.read()
            .await
            .get::<Session>()
            .unwrap()
            .pending
            .is_empty()
    );
}
