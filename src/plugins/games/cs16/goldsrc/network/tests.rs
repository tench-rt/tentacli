use super::super::channel::{Channel, Command, Phase};
use super::super::opcodes::{Client, Service};
use super::*;
use crate::plugins::games::cs16::config::Config;
use bzip2::{Compression, write::BzEncoder};
use std::io::Write;

fn compress(plain: &[u8]) -> Result<Vec<u8>> {
    let mut encoder = BzEncoder::new(b"BZ2\0".to_vec(), Compression::fast());
    encoder.write_all(plain)?;
    Ok(encoder.finish()?)
}

#[test]
fn final_fragment_can_be_retransmitted_after_bad_compression() -> Result<()> {
    let mut fragments = Fragments::default();
    let payload = b"\x08Welcome\0";
    let bytes = compress(payload)?;
    let cut = bytes.len() / 2;
    assert!(fragments.push(1, 2, &bytes[..cut])?.is_empty());
    assert!(fragments.push(2, 2, &[0]).is_err());
    assert_eq!(fragments.push(2, 2, &bytes[cut..])?, payload);
    assert!(fragments.push(2, 2, &bytes[cut..]).is_err());
    let oversized = compress(&vec![Service::SVC_NOP; MAX_PAYLOAD + 1])?;
    assert!(fragments.push(1, 1, &oversized).is_err());
    assert!(
        fragments
            .push(1, MAX_NORMAL_FRAGMENTS + 1, payload)
            .is_err()
    );
    assert_eq!(fragments.push(1, 1, payload)?, payload);
    Ok(())
}

#[test]
fn file_fragments_stay_out_of_the_command_stream() -> Result<()> {
    let mut fragments = Fragments::default();
    // Two stream descriptors followed by a normal fragment, an unrelated
    // file payload and an unreliable command. Offsets start after both headers.
    let mut frame = vec![];
    for (offset, len) in [(0u16, 2u16), (2, 3)] {
        frame.push(1);
        for value in [1u16, 1, offset, len] {
            frame.extend(value.to_le_bytes());
        }
    }
    frame.extend([
        Service::SVC_SETPAUSE,
        1,
        Service::SVC_DISCONNECT,
        0,
        0,
        Service::SVC_NOP,
    ]);
    assert_eq!(
        fragments.unpack(&frame)?,
        [Service::SVC_SETPAUSE, 1, Service::SVC_NOP]
    );
    frame[14] = 1; // File range overlaps the first stream.
    assert!(fragments.unpack(&frame).is_err());
    Ok(())
}

#[test]
fn split_datagrams_allow_reordering_and_ignore_duplicates() -> Result<()> {
    let config: Config = toml::from_str(include_str!("../../connection.toml"))?;
    let mut ctx = CtxMap::new();
    let mut live = Live::new(config.connection);
    live.phase = Phase::Running;
    ctx.insert(live);
    let mut reader = PacketReader::default();
    let mut buffer = vec![];
    let seq = 23u32;
    let mut frame = seq.to_le_bytes().to_vec();
    frame.extend(4u32.to_le_bytes());
    frame.extend(b"\x08Test\0");
    let clear = frame.clone();
    munge::encode(&mut frame[8..], seq as u8);
    let split = |piece: u8, payload: &[u8]| {
        let mut bytes = SPLIT.to_vec();
        bytes.extend(5u32.to_le_bytes());
        bytes.push((piece << 4) | 2);
        bytes.extend(payload);
        bytes
    };
    let second = split(1, &frame[10..]);
    reader.append(&mut buffer, &second, &ctx)?;
    reader.append(&mut buffer, &second, &ctx)?;
    assert!(buffer.is_empty());
    reader.append(&mut buffer, &split(0, &frame[..10]), &ctx)?;
    assert_eq!(buffer, clear);
    reader.append(&mut buffer, &frame, &ctx)?;
    assert_eq!(buffer, clear);
    Ok(())
}

fn decoded(packet: Packet) -> Result<(u32, u32, Vec<u8>)> {
    let wire = packet.outgoing_body()?;
    let sequence = u32::from_le_bytes(wire[..4].try_into()?);
    let ack = u32::from_le_bytes(wire[4..8].try_into()?);
    let mut body = wire[8..].to_vec();
    munge::decode(&mut body, sequence as u8);
    Ok((sequence, ack, body))
}

#[test]
fn reliable_commands_wait_for_the_matching_ack_bit() -> Result<()> {
    let mut ch = Channel::default();
    ch.queue.push(Command::String("new".into()));
    let (seq, ack, new) = decoded(ch.reply())?;
    assert_eq!((seq, ack), (RELIABLE | 1, 0));
    assert!(new.starts_with(b"\x03new\0"));
    ch.queue.push(Command::String("sendres".into()));
    // A stale ACK has the right bit but predates the first transmission.
    ch.receive(RELIABLE | 1, RELIABLE);
    let (seq, ack, keepalive) = decoded(ch.reply())?;
    assert_eq!((seq, ack), (2, RELIABLE | 1));
    assert!(keepalive.iter().all(|&b| b == Client::CLC_NOP));
    // The peer saw a later datagram with the wrong ACK bit. Repeat "new"
    // without changing its bit or letting "sendres" overtake it.
    ch.receive(2, 2);
    let (seq, _, repeated) = decoded(ch.reply())?;
    assert_eq!(seq, RELIABLE | 3);
    assert_eq!(new, repeated);
    ch.receive(RELIABLE | 3, RELIABLE | 3);
    let (seq, ack, next) = decoded(ch.reply())?;
    assert_eq!((seq, ack), (RELIABLE | 4, 3));
    assert!(next.starts_with(b"\x03sendres\0"));
    ch.receive(4, 4);
    ch.delta = Some(254);
    let (seq, ack, delta) = decoded(ch.reply())?;
    assert_eq!((seq, ack), (5, 4));
    assert!(delta.starts_with(&[Client::CLC_DELTA, 254]));
    assert!(delta[2..].iter().all(|&b| b == Client::CLC_NOP));
    Ok(())
}
