use super::*;
use config::Team;
use goldsrc::channel::{Live, Phase, RELIABLE};
use serde_json::json;

async fn configured(team: Team) -> anyhow::Result<SharedContext> {
    let ctx = SharedContext::default();
    let mut profile: Config = toml::from_str(include_str!("../connection.toml"))?;
    profile.connection.team = team;
    let mut live = Live::new(profile.connection);
    live.phase = Phase::Signon;
    ctx.write().await.insert(live);
    Ok(ctx)
}

fn menu(number: Option<u8>, keys: u16, text: &str) -> Vec<u8> {
    let mut body = Vec::from_iter(number);
    body.extend(keys.to_le_bytes());
    body.extend([255, 0]); // Wait indefinitely, no further text chunks.
    body.extend(text.bytes().chain([0]));
    let kind = if number.is_some() { 128 } else { 129 };
    [vec![kind, body.len() as u8], body].concat()
}

#[tokio::test]
async fn cs16_player_waits_for_matching_menus_and_never_uses_spectator_commands()
-> anyhow::Result<()> {
    // HLDS sends a blank VGUI caption. Older clients receive ShowMenu
    // with the stock localization key and no numeric menu identifier.
    for (team, choose, class, expected) in [
        (
            Team::Ct,
            menu(Some(2), 51, " "),
            menu(Some(27), 31, " "),
            "jointeam 2",
        ),
        (
            Team::T,
            menu(None, 51, "#Team_Select_Spect"),
            menu(None, 31, "#Terrorist_Select"),
            "jointeam 1",
        ),
    ] {
        let ctx = configured(team).await?;
        let setup = [
            server_info("maps/cs_estate.bsp"),
            register(97, "TextMsg", 255),
            register(128, "VGUIMenu", 255),
            register(129, "ShowMenu", 255),
            description("usercmd_t", &[("msec", 1, 8, 1)]),
            vec![Op::SVC_SIGNONNUM, 1],
        ]
        .concat();
        let mut bit = 0;
        // Simulate each reliable ACK before delivering the next menu.
        // Early class, disabled choice, mod menu and duplicates are inert.
        let cases = [
            (setup.clone(), vec!["sendres", "sendents", "VModEnable 0"]),
            (class.clone(), vec![]),
            (menu(None, 31, "#Custom_Menu"), vec![]),
            (menu(Some(2), 0, " "), vec![]),
            (choose.clone(), vec![expected]),
            (choose.clone(), vec![]),
            (
                menu(Some(if team == Team::Ct { 26 } else { 27 }), 31, " "),
                vec![],
            ),
            (class.clone(), vec!["joinclass 1"]),
            (class.clone(), vec![]),
            (center("#Spec_NoTarget"), vec![]),
            // A level change starts a fresh sign-on on the same socket.
            (
                [vec![Op::SVC_STUFFTEXT], b"reconnect\n\0".to_vec()].concat(),
                vec!["new"],
            ),
            (setup, vec!["sendres", "sendents", "VModEnable 0"]),
            (choose.clone(), vec![expected]),
            // A full team must not cause another attempt or a class
            // selection if an old appearance message turns up later.
            (
                center(if team == Team::Ct {
                    "#CTs_Full"
                } else {
                    "#Terrorists_Full"
                }),
                vec![],
            ),
            (choose, vec![]),
            (class, vec![]),
        ];
        for (i, (incoming, expected)) in cases.into_iter().enumerate() {
            let seq = i as u32 + 1;
            let (received, sent) = exchange(&ctx, seq, incoming, false).await?;
            assert!(!received.content.json.contains("decode_error"));
            if received.content.json.contains("_Full") {
                let activity = Processors.activity_source().unwrap()(&received);
                let event = activity.events.iter().find(|e| e.kind == "TEAM").unwrap();
                assert!(event.text.ends_with("team is full."));
                assert!(received.field_bits(&event.path).is_some());
            }
            assert_eq!(sent.len(), 1);
            let packet: Value = serde_json::from_str(&sent[0].content.json)?;
            assert_eq!(packet["commands"], json!(expected));
            if packet["reliable"] == true {
                bit ^= RELIABLE;
            }
            ctx.write()
                .await
                .get_mut::<Live>()
                .unwrap()
                .channel
                .receive(seq, seq | bit);
        }
    }
    Ok(())
}

#[test]
fn cs16_disabled_team_stays_unassigned() {
    let mut join = teams::Join::default();
    let mut response = goldsrc::channel::Response::default();
    join.begin(Team::Ct, &mut response);
    response.commands.clear();
    join.team_menu(1, 0, &mut response);
    assert!(response.join_error.unwrap().contains("disabled"));
    join.team_menu(3, 0, &mut response);
    join.class_menu(Team::Ct, 31, 0, &mut response);
    assert!(response.commands.is_empty());
}

fn client_update(base: Option<u8>, x: Option<u16>, clip: bool) -> Vec<u8> {
    let mut bits = Bits::default();
    bits.push(u32::from(base.is_some()), 1);
    if let Some(base) = base {
        bits.push(base.into(), 8);
    }
    if let Some(x) = x {
        bits.push(1, 3);
        bits.push(1, 8); // Only origin[0], in eighths of a map unit.
        bits.push(u32::from(x) * 8, 16);
    } else {
        bits.push(0, 3);
    }
    if clip {
        bits.push(1, 1);
        bits.push(16, 6); // USP weapon slot, followed by its own delta.
        bits.push(1, 3);
        bits.push(1, 8);
        bits.push(12, 8);
    }
    bits.push(0, 1);
    [
        vec![Op::SVC_CLIENTDATA],
        bits.finish(),
        vec![Op::SVC_TIME],
        1f32.to_le_bytes().to_vec(),
    ]
    .concat()
}

#[tokio::test]
async fn cs16_player_clientdata_tracks_own_position_and_weapon_ranges() -> anyhow::Result<()> {
    let ctx = configured(Team::Ct).await?;
    let source = Processors.object_source().unwrap();
    let activity = Processors.activity_source().unwrap();
    let replay = cfg!(any(feature = "recording", feature = "replay"));
    let setup = [
        server_info("maps/cs_estate.bsp"),
        player(16, "Local"),
        description("clientdata_t", &[("origin[0]", 4, 16, 8)]),
        description("weapon_data_t", &[("m_iClip", 8, 8, 1)]),
    ]
    .concat();
    feed(&ctx, 1, setup, replay).await?;
    let packet = feed(&ctx, 2, client_update(None, Some(12), true), replay).await?;
    let data: Value = serde_json::from_str(&packet.content.json)?;
    let row = &data["commands"][0]["SVC_CLIENTDATA"];
    assert_eq!(row["player_id"], 16);
    assert_eq!(row["weapons"][0]["fields"]["m_iClip"], 12);
    assert!(data["commands"][1].get("SVC_TIME").is_some());
    let clip = packet
        .field_bits("commands/0/SVC_CLIENTDATA/weapons/0/fields/m_iClip")
        .unwrap();
    assert_eq!(clip, 110..118);
    let id = row["object_id"].as_u64().unwrap();
    let events = activity(&packet).events;
    let movement = events.iter().find(|e| e.kind == "MOVEMENT").unwrap();
    assert!(movement.objects.contains(&id));
    assert_eq!(packet.field_bits(&movement.path), Some(76..92));
    // A delayed ACK refers back to frame 2, skipping a newer origin.
    for (seq, base, x, expected) in [(3, 2, Some(20), 20.), (4, 2, None, 12.)] {
        feed(&ctx, seq, client_update(Some(base), x, false), replay).await?;
        let guard = ctx.read().await;
        let card = (source.inspect)(&guard, id).unwrap();
        assert_eq!(card["local_player"], true);
        assert_eq!(card["position"][0], expected);
    }
    feed(&ctx, 5, client_update(Some(99), None, false), replay).await?;
    assert!(
        ctx.read()
            .await
            .get::<State>()
            .unwrap()
            .client_position()
            .is_none()
    );
    feed(&ctx, 6, server_info("maps/de_dust2.bsp"), replay).await?;
    assert!((source.inspect)(&*ctx.read().await, id).is_none());
    Ok(())
}
