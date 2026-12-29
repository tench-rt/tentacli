use super::*;

pub(super) fn snapshot(record: &Record<'_>, out: &mut PacketActivity) {
    out.traffic = Some("Snapshots");
    for (key, i, row) in ["updates", "inherited"].into_iter().flat_map(|key| {
        record.row[key]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .map(move |(i, row)| (key, i, row))
    }) {
        if row["unchanged"] == true {
            continue;
        }
        let base = format!("{}/{key}/{i}", record.base);
        let item = Record {
            packet: record.packet,
            base: &base,
            row,
        };
        let name = item.label();
        let Some(id) = row["object_id"].as_u64() else {
            continue;
        };
        let coords = position(row);
        let fields = row["fields"].as_object();
        let changed = fields.and_then(|m| m.keys().next());
        let axis = ["origin[0]", "origin[1]", "origin[2]"]
            .into_iter()
            .find(|key| row["fields"].get(*key).is_some());
        let mut event = if row["removed"] == true {
            let mut event = item.event("LEFT VIEW", name, "entity_id");
            event.transition = ActivityTransition::LeftView;
            event
        } else if row["appeared"] == true {
            let mut event = item.event("APPEARED", name, "entity_id");
            event.transition = ActivityTransition::Appeared;
            if row["kind"] == "Player" && row["unnamed"] == true {
                event.awaiting_name = Some(id);
            }
            event
        } else if axis.is_some() || row["moved"] == true {
            let text = format!("{name} · {}", coords.as_deref().unwrap_or("position reset"));
            let field = axis
                .map(|axis| format!("fields/{axis}"))
                .unwrap_or_default();
            let mut event = item.event("MOVEMENT", text, &field);
            event.group_by("MOVEMENT", id, name.into(), coords);
            event
        } else if key == "inherited" {
            item.detail("ENTITY", format!("{name} · inherited from base"), "")
        } else if let Some(field) = changed {
            let text = format!("{name} · {field} = {}", row["fields"][field]);
            item.detail("ENTITY", text, &format!("fields/{field}"))
        } else {
            continue;
        };
        if key == "inherited" {
            event.path = format!("{}/from", record.base);
        } else {
            event.details = &[
                ("Entity", "entity_id"),
                ("Model", "model"),
                ("Model index", "fields/modelindex"),
                ("Source player slot", "fields/owner"),
                ("X", "fields/origin[0]"),
                ("Y", "fields/origin[1]"),
                ("Z", "fields/origin[2]"),
            ];
        }
        out.events.push(event);
    }
    for (index, row) in record.row["omitted"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let base = format!("{}/omitted/{index}", record.base);
        let item = Record {
            packet: record.packet,
            base: &base,
            row,
        };
        let mut event = item.event("LEFT VIEW", item.label(), "");
        let source = if record.row["from"].is_number() {
            "from"
        } else {
            "count"
        };
        event.path = format!("{}/{source}", record.base);
        event.transition = ActivityTransition::LeftView;
        out.events.push(event);
    }
}
