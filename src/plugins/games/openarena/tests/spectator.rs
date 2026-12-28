use super::super::config::Spectator;
use super::*;
use serde_json::json;

fn spectator(settings: &str) -> Result<Session> {
    let mut session = session(false);
    let config = Arc::get_mut(&mut session.config).unwrap();
    config.spectator = toml::from_str::<Spectator>(settings)?;
    config.validate()?;
    let mut game = GameState {
        client_id: 1,
        ..Default::default()
    };
    game.update(0, r"mapname\oa_dm1")?;
    game.update(544, r"n\^1Angel^7yss\t\0")?;
    game.update(545, r"n\Observer\t\3")?;
    game.update(546, r"n\Dark\t\2")?;
    game.update(547, r"n\Other spectator\t\3")?;
    session.game = Some(Arc::new(game));
    Ok(session)
}

fn camera(session: &mut Session, time: u32, following: Option<u16>) -> Result<Option<String>> {
    session.incoming += 1;
    session.server_time = time;
    let mut frame = world::Snapshot {
        sequence: session.incoming,
        ..Default::default()
    };
    if let Some(slot) = following {
        frame.player.insert("following_player".into(), true.into());
        frame.player.insert("client_id".into(), slot.into());
    }
    session.snapshots.push_back(Arc::new(frame));
    session.update_camera()?;
    let reply: Value = serde_json::from_str(&session.reply(false)?.content.json)?;
    if let Some(commands) = reply["commands"].as_array() {
        assert_eq!(commands.len(), 1);
        session.client_ack = commands[0]["sequence"].as_u64().unwrap() as u32;
        return Ok(commands[0]["text"].as_str().map(str::to_owned));
    }
    Ok(None)
}

#[test]
fn free_is_the_default_and_invalid_spectator_settings_are_rejected() -> Result<()> {
    let mut s = spectator("")?;
    assert_eq!(camera(&mut s, 0, None)?, None);
    assert_eq!(camera(&mut s, 10_000, None)?, None);
    for settings in [
        "switch_interval_secs = 0",
        "switch_interval_secs = 4294968",
        "nickname = '^1   '",
        "on_missing = 'first'",
        "targets = [{map='',nickname='Dark'}]",
        "targets = [{map='oa_dm1',nickname='^1'}]",
        "targets = [{map='oa_dm1',nickname='Dark'},{map='OA_DM1',nickname='Angel'}]",
    ] {
        assert!(spectator(settings).is_err(), "{settings}");
    }
    Ok(())
}

#[test]
fn rotate_only_after_confirmation_and_never_onto_a_spectator_or_the_current_player() -> Result<()> {
    let mut s = spectator("follow=true\nnickname='angelyss'\nswitch_interval_secs=2")?;
    assert_eq!(camera(&mut s, 50, None)?.as_deref(), Some("follow 0"));
    assert_eq!(camera(&mut s, 100, None)?, None);
    assert_eq!(camera(&mut s, 500, Some(0))?, None);
    assert_eq!(camera(&mut s, 2499, Some(0))?, None);
    assert_eq!(camera(&mut s, 2500, Some(0))?.as_deref(), Some("follow 2"));
    assert_eq!(camera(&mut s, 2550, Some(2))?, None);
    assert_eq!(camera(&mut s, 4550, Some(2))?.as_deref(), Some("follow 0"));
    assert_eq!(camera(&mut s, 4600, Some(0))?, None);

    let game = Arc::make_mut(s.game.as_mut().unwrap());
    game.update(546, r"n\Dark\t\3")?;
    assert_eq!(camera(&mut s, 6600, Some(0))?, None);
    Arc::make_mut(s.game.as_mut().unwrap()).update(548, r"n\Major\t\1")?;
    assert_eq!(camera(&mut s, 6700, Some(0))?.as_deref(), Some("follow 4"));
    s.reset_map();
    assert_eq!(camera(&mut s, 0, Some(4))?.as_deref(), Some("follow 0"));
    Ok(())
}

#[test]
fn random_stand_ins_do_not_cancel_the_preferred_nickname() -> Result<()> {
    let mut s = spectator("follow=true\nnickname='Major'\nswitch_interval_secs=1")?;
    let first = camera(&mut s, 0, None)?.unwrap();
    let (a, b) = match first.as_str() {
        "follow 0" => (0, 2),
        "follow 2" => (2, 0),
        command => panic!("unexpected initial camera command {command}"),
    };
    assert_eq!(camera(&mut s, 100, Some(a))?, None);
    assert_eq!(camera(&mut s, 1100, Some(a))?, Some(format!("follow {b}")));
    assert_eq!(camera(&mut s, 1150, Some(b))?, None);
    Arc::make_mut(s.game.as_mut().unwrap()).update(548, r"n\Major\t\1")?;
    assert_eq!(camera(&mut s, 1200, Some(b))?.as_deref(), Some("follow 4"));
    Ok(())
}

#[test]
fn wait_for_a_participant_and_never_switch_teams() -> Result<()> {
    let mut s = spectator("follow=true")?;
    let game = Arc::make_mut(s.game.as_mut().unwrap());
    game.update(544, "")?;
    game.update(546, r"n\Dark\t\3")?;
    assert_eq!(camera(&mut s, 0, None)?, None);
    Arc::make_mut(s.game.as_mut().unwrap()).update(546, r"n\Dark\t\0")?;
    assert_eq!(camera(&mut s, 50, None)?.as_deref(), Some("follow 2"));
    Arc::make_mut(s.game.as_mut().unwrap()).update(545, r"n\Observer\t\1")?;
    assert_eq!(camera(&mut s, 2000, None)?, None);
    Ok(())
}

#[test]
fn map_rules_lock_the_player_and_replace_the_global_missing_policy() -> Result<()> {
    let mut s = spectator(
        r#"
        follow = true
        nickname = "Major"
        on_missing = "random"
        switch_interval_secs = 1
        [[targets]]
        map = "OA_DM1"
        nickname = "DaRk"
        on_missing = "free"
        [[targets]]
        map = "oa_dm3"
        nickname = "Angelyss"
    "#,
    )?;
    assert_eq!(camera(&mut s, 50, None)?.as_deref(), Some("follow 2"));
    assert_eq!(camera(&mut s, 100, Some(2))?, None);
    assert_eq!(camera(&mut s, 9900, Some(2))?, None);
    // A replacement in the same slot must not inherit a nickname lock.
    Arc::make_mut(s.game.as_mut().unwrap()).update(546, r"n\Major\t\0")?;
    assert_eq!(camera(&mut s, 10_000, Some(2))?.as_deref(), Some("follow"));
    assert_eq!(camera(&mut s, 10_100, None)?, None);
    Arc::make_mut(s.game.as_mut().unwrap()).update(548, r"n\Dark\t\0")?;
    assert_eq!(camera(&mut s, 10_200, None)?.as_deref(), Some("follow 4"));

    s.reset_map();
    let game = Arc::make_mut(s.game.as_mut().unwrap());
    game.update(0, r"mapname\oa_dm3")?;
    game.update(544, "")?;
    game.update(548, "")?;
    assert_eq!(camera(&mut s, 0, None)?.as_deref(), Some("follow 2"));
    assert_eq!(camera(&mut s, 2000, Some(2))?, None);
    Arc::make_mut(s.game.as_mut().unwrap()).update(544, r"n\Angelyss\t\1")?;
    assert_eq!(camera(&mut s, 2050, Some(2))?.as_deref(), Some("follow 0"));
    assert_eq!(camera(&mut s, 2100, Some(0))?, None);
    assert_eq!(camera(&mut s, 3200, Some(0))?, None);
    Ok(())
}

#[tokio::test]
async fn camera_requests_use_existing_reliable_commands_only_on_active_frames() -> Result<()> {
    let s = spectator("follow=true\nnickname='Dark'")?;
    let ctx = Arc::new(RwLock::new(context(s)));
    for (seq, flags) in [(1, 2), (2, 0), (50, 0)] {
        let (_, reply, _) = handle(&ctx, snapshot(seq, 0, flags, |_| {})).await?;
        let data: Value = serde_json::from_str(&reply.content.json)?;
        if flags == 2 {
            assert!(data.get("commands").is_none());
        } else {
            // No ack in this fixture. Resend the same sequence, never a new command.
            assert_eq!(data["commands"], json!([{"sequence":1,"text":"follow 2"}]));
        }
    }
    Ok(())
}
