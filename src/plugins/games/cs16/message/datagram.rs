use anyhow::{Result, ensure};
use async_trait::async_trait;
use serde_json::{Value, json};

use super::Batch;
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::cs16::goldsrc::{
    channel::{Live, Phase, SEQUENCE},
    opcodes::Service,
    state::State,
    stream::Stream,
};
use crate::plugins::games::cs16::{Game, command_processors};

pub(super) struct Handler;

fn priority(code: u8) -> u8 {
    match code {
        Service::SVC_SERVERINFO => 6,
        Service::SVC_SPAWNBASELINE | Service::SVC_RESOURCELIST => 5,
        64.. => 4,
        Service::SVC_PACKETENTITIES | Service::SVC_DELTAPACKETENTITIES => 3,
        Service::SVC_TIME | Service::SVC_CLIENTDATA | Service::SVC_PINGS => 1,
        Service::SVC_NOP => 0,
        _ => 2,
    }
}

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> Result<Vec<HandlerOutput>> {
        ensure!(
            packet.content.body.len() >= 8,
            "Short GoldSrc channel header"
        );
        let mut input = Stream::new(std::mem::take(&mut packet.content.body));
        let sequence = input.number("sequence", 30)?;
        input.take(1)?;
        let reliable = input.number("reliable", 1)?;
        let ack = input.number("ack", 31)?;
        let ack_bit = input.number("ack_reliable", 1)?;
        let mut body = input.bytes[..8].to_vec();
        let local = SharedContext::default();
        {
            let ctx = context.read().await;
            let mut engine = ctx.get::<State>().cloned().unwrap_or_default();
            engine.playing = packet.content.json == super::super::goldsrc::network::PLAYER_LAYOUT;
            engine.sequence = sequence;
            let game = ctx.get::<Game>().cloned().unwrap_or_default();
            local.write().await.insert(Batch {
                input,
                engine,
                game,
                value: Value::Null,
            });
        }
        let mut processors = command_processors();
        let mut commands = Vec::new();
        let mut main = None;
        let mut outputs = Vec::new();
        let mut guard = local.write().await;
        while let Some(command) = guard
            .get_mut::<Batch>()
            .unwrap()
            .begin(commands.len(), body.len())?
        {
            let mut handler = None;
            for processor in &mut processors {
                if let Some(next) = processor.get_handlers(&command.opcode, &guard)?.pop() {
                    handler = Some(next);
                    break;
                }
            }
            drop(guard);
            let result = if command.truncated {
                Err(anyhow::anyhow!("Truncated user message"))
            } else if let Some(mut handler) = handler {
                handler.handle(packet, local.clone()).await.map(|_| ())
            } else if command.bounded() {
                Ok(())
            } else {
                Err(anyhow::anyhow!("Unknown service {}", command.code))
            };
            guard = local.write().await;
            let batch = guard.get_mut::<Batch>().unwrap();
            if command.code == Service::SVC_RESOURCELIST && result.is_ok() {
                super::super::models::resolve(&mut batch.engine).await;
            }
            let value = batch.finish(&command, result, &mut body, &mut outputs)?;
            if main.is_none_or(|old| priority(command.code) > priority(old)) {
                main = Some(command.code);
                packet.set_packet_name(command.name.clone());
                packet.set_opcode(command.code.into());
            }
            commands.push(json!({(command.name):value}));
        }
        let Batch {
            input,
            mut engine,
            mut game,
            ..
        } = guard.remove::<Batch>().unwrap();
        drop(guard);
        input.apply(packet);
        packet.set_body(body);
        packet.set_json(
            json!({
                "sequence":sequence, "reliable":reliable != 0,
                "ack":ack, "ack_reliable":ack_bit != 0, "commands":commands
            })
            .to_string(),
        );

        // TEN playback uses the recorded player layout without requiring
        // Steam or reading game files for a connection that no longer exists.
        if engine.response.checks.is_some() {
            let dir = context
                .read()
                .await
                .get::<Live>()
                .and_then(|l| l.steam.as_ref())
                .map(|session| session.game_dir());
            if let Some(dir) = dir
                && let Err(error) =
                    super::super::goldsrc::resources::prepare(&mut engine, dir).await
            {
                outputs.push(HandlerOutput::Messages(vec![Message {
                    msg_type: MsgType::Error,
                    text: format!("CS 1.6 admission: {error:#}"),
                }]));
                outputs.push(HandlerOutput::Requests(vec![Request::Disconnect(1)]));
                return Ok(outputs);
            }
        }
        let mut response = std::mem::take(&mut engine.response);
        let mut ctx = context.write().await;
        if let Some(live) = ctx.get_mut::<Live>() {
            let channel = &mut live.channel;
            channel.receive(
                sequence & SEQUENCE | (reliable << 31),
                ack | (ack_bit << 31),
            );
            if response.reconnect {
                live.phase = Phase::Signon;
                channel.stop_player();
            }
            if response.ready && live.phase == Phase::Signon {
                if live.config.team.is_player()
                    && let Err(error) = channel.start_player(&engine)
                {
                    outputs.push(HandlerOutput::Messages(vec![Message {
                        msg_type: MsgType::Error,
                        text: format!("Cannot enter the game: {error:#}"),
                    }]));
                    outputs.push(HandlerOutput::Requests(vec![Request::Disconnect(1)]));
                    return Ok(outputs);
                }
                live.phase = Phase::Running;
                game.joining.begin(live.config.team, &mut response);
            }
            if !live.config.team.is_player()
                && (response.ready || (live.phase == Phase::Running && game.retry_camera(&engine)))
            {
                // CS CBasePlayer::Radio skips roaming spectators. Request
                // OBS_IN_EYE after spectate. Observer_SetMode chooses a
                // valid player or falls back to the free camera.
                response.send("specmode 4");
            }
            channel.queue.extend(response.commands);
            channel.delta = engine
                .frames
                .back()
                .filter(|_| {
                    !engine.want_full && (!engine.playing || !engine.client_frames.is_empty())
                })
                .map(|f| f.sequence as u8);
            if let Some(reason) = response.join_error {
                outputs.push(HandlerOutput::Messages(vec![Message {
                    msg_type: MsgType::Error,
                    text: reason.into(),
                }]));
            }
            if response.disconnect.is_none() {
                outputs.push(HandlerOutput::Packets(vec![channel.reply()]));
            }
        }
        let mut requests = vec![Request::SetContext(Some(Box::new(move |ctx| {
            ctx.insert(engine);
            ctx.insert(game);
        })))];
        if response.ready {
            requests.push(Request::Ready);
        }
        if let Some(reason) = response.disconnect {
            requests.push(Request::Disconnect(reason));
        }
        outputs.push(HandlerOutput::Requests(requests));
        Ok(outputs)
    }
}
