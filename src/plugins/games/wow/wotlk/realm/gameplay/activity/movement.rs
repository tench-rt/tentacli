use super::{Activity, Opcode, Value, event, label, named};

pub(super) fn point(value: &Value) -> Option<String> {
    let (x, y, z) = (
        value["x"].as_f64()?,
        value["y"].as_f64()?,
        value["z"].as_f64()?,
    );
    Some(format!("({x:.1}, {y:.1}, {z:.1})"))
}

pub(super) fn monster(row: &Value) -> Option<Activity> {
    let id = row["guid"].as_u64().filter(|&id| id != 0)?;
    let mut name = label(row, id);
    if row.get("transport_guid").is_some() {
        name.push_str(" · on transport");
    }
    // A stop carries only the current point. A cyclic path has no destination.
    let (kind, path, text) = if row["move_type"] == "STOP" {
        (
            "MOVE_STOP",
            "move_type",
            format!("{name} · {}", point(&row["start_point"])?),
        )
    } else {
        let duration = row["duration"].as_u64()?;
        let cyclic = row["spline_flags"]
            .as_str()?
            .split('|')
            .any(|flag| flag == "CYCLIC");
        let route = if cyclic {
            format!("loop · {} nodes", row["path_size"].as_u64()?)
        } else {
            let destination = row
                .get("destination_point")
                .or_else(|| row["catmull_points"].as_array()?.last())?;
            format!("→ {}", point(destination)?)
        };
        (
            "MONSTER_MOVE",
            "duration",
            format!("{name} {route} · {duration} ms"),
        )
    };
    // The optional target determines final facing. Only the mover changed position.
    let mut entry = event(kind, path, text, &[id]);
    let position = row
        .get("destination_point")
        .or_else(|| row["catmull_points"].as_array()?.last())
        .and_then(point)
        .or_else(|| point(&row["start_point"]));
    entry.group_by("MOVEMENT", id, label(row, id), position);
    entry.details = &[
        ("Mover", "guid"),
        ("Transport", "transport_guid"),
        ("Seat", "transport_seat"),
        ("Route", "spline_id"),
        ("Facing", "move_type"),
        ("Duration (ms)", "duration"),
        ("Path size", "path_size"),
        ("Flags", "spline_flags"),
    ];
    Some(entry)
}

pub fn action(op: u16) -> Option<&'static str> {
    Some(match op {
        Opcode::MSG_MOVE_HEARTBEAT => "HEARTBEAT",
        Opcode::MSG_MOVE_TELEPORT | Opcode::MSG_MOVE_TELEPORT_ACK => "TELEPORT",
        Opcode::MSG_MOVE_START_FORWARD => "FORWARD",
        Opcode::MSG_MOVE_START_BACKWARD => "BACKWARD",
        Opcode::MSG_MOVE_START_STRAFE_RIGHT => "STRAFE_RIGHT",
        Opcode::MSG_MOVE_START_STRAFE_LEFT => "STRAFE_LEFT",
        Opcode::MSG_MOVE_JUMP => "JUMP",
        Opcode::MSG_MOVE_START_TURN_LEFT => "TURN_LEFT",
        Opcode::MSG_MOVE_START_TURN_RIGHT => "TURN_RIGHT",
        Opcode::MSG_MOVE_STOP => "MOVE_STOP",
        Opcode::MSG_MOVE_STOP_STRAFE => "STRAFE_STOP",
        Opcode::MSG_MOVE_STOP_TURN => "TURN_STOP",
        Opcode::MSG_MOVE_START_PITCH_UP => "PITCH_UP",
        Opcode::MSG_MOVE_START_PITCH_DOWN => "PITCH_DOWN",
        Opcode::MSG_MOVE_STOP_PITCH => "PITCH_STOP",
        Opcode::MSG_MOVE_FALL_LAND => "LAND",
        Opcode::MSG_MOVE_START_SWIM => "SWIM",
        Opcode::MSG_MOVE_STOP_SWIM => "SWIM_STOP",
        Opcode::MSG_MOVE_SET_FACING => "TURN",
        Opcode::MSG_MOVE_SET_PITCH => "PITCH",
        _ => return None,
    })
}

pub(super) fn player(action: &'static str, row: &Value) -> Option<Activity> {
    let id = row["guid"].as_u64().filter(|&id| id != 0)?;
    let location = &row["movement_info"]["location"];
    if action == "TELEPORT" {
        let destination = point(&location["point"])?;
        let actor =
            if row.get("counter").is_some() && row["object_names"].get(id.to_string()).is_none() {
                "You".into()
            } else {
                label(row, id)
            };
        let mut entry = event(
            "TELEPORT",
            "guid",
            format!("{actor} → {destination}"),
            &[id],
        );
        entry.details = &[
            ("Mover", "guid"),
            ("Order", "counter"),
            ("X", "movement_info/location/point/x"),
            ("Y", "movement_info/location/point/y"),
            ("Z", "movement_info/location/point/z"),
            ("Direction", "movement_info/location/direction"),
        ];
        return Some(entry);
    }
    let (path, description) = match action {
        "TURN" => {
            let degrees = location["direction"]
                .as_f64()?
                .to_degrees()
                .rem_euclid(360.0);
            ("movement_info/location/direction", format!("{degrees:.1}°"))
        }
        "PITCH" => {
            let degrees = row["movement_info"]["pitch"].as_f64()?.to_degrees();
            ("movement_info/pitch", format!("{degrees:.1}°"))
        }
        _ => ("movement_info/movement_flags", point(&location["point"])?),
    };
    let mut entry = event(
        action,
        path,
        format!("{} · {description}", label(row, id)),
        &[id],
    );
    entry.group_by("MOVEMENT", id, label(row, id), point(&location["point"]));
    entry.details = &[
        ("Flags", "movement_flags"),
        ("Pitch", "pitch"),
        ("Direction", "direction"),
    ];
    Some(entry)
}

pub(super) fn transfer(row: &Value) -> Option<Activity> {
    let map = named(row, "map_id", "map_name")?;
    let mut entry = event(
        "NEW_WORLD",
        "map_id",
        format!("You → {map} · {}", point(row)?),
        &[],
    );
    entry.details = &[
        ("Name", "map_name"),
        ("Map", "map_id"),
        ("X", "x"),
        ("Y", "y"),
        ("Z", "z"),
        ("Direction", "direction"),
    ];
    Some(entry)
}

pub(super) fn summon(row: &Value, response: bool) -> Option<Activity> {
    let id = row["summoner_guid"].as_u64()?;
    let name = label(row, id);
    let (kind, path, text) = if response {
        let kind = if row["accepted"].as_bool()? {
            "SUMMON_ACCEPT"
        } else {
            "SUMMON_DECLINE"
        };
        (kind, "accepted", format!("You → {name}"))
    } else {
        let zone = named(row, "zone_id", "zone_name")?;
        (
            "SUMMON_REQUEST",
            "summoner_guid",
            format!("{name} → You · {zone}"),
        )
    };
    let mut entry = event(kind, path, text, &[id]);
    entry.details = &[
        ("Summoner", "summoner_guid"),
        ("Zone", "zone_name"),
        ("Zone ID", "zone_id"),
        ("Timeout (ms)", "timeout_ms"),
        ("Accepted", "accepted"),
    ];
    Some(entry)
}
