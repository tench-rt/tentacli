use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};

use super::{ObjectRow, ObjectSource};
use crate::client::{
    ActivitySource, HandlerOutput, ObjectLookup, OrderedOutput, Packet, PacketActivity,
    PluginLoader, ProcessorPlugin, ServerLabel, SharedContext,
};

/// One entry per packet, in broadcast order. Capture at the producer because
/// the world may already be many packets ahead when a TUI receives the batch.
#[derive(Clone, Default)]
pub(crate) struct PacketObjects {
    pub ids: Vec<u64>,
    pub activity: PacketActivity,
    pub states: Vec<(ObjectRow, Vec<u8>)>,
}

impl PacketObjects {
    pub async fn capture(
        source: ObjectSource,
        lookup: Option<ObjectLookup>,
        packet: &Packet,
        activity: PacketActivity,
        context: &SharedContext,
    ) -> Self {
        let ids = serde_json::from_str(&packet.content.json)
            .map(|json| source.references(&json))
            .unwrap_or_default();
        let mut keys = ids.clone();
        for event in &activity.events {
            keys.extend_from_slice(&event.objects);
        }
        let mut states = Vec::new();
        if !keys.is_empty() {
            keys.sort_unstable();
            keys.dedup();
            let ctx = context.read().await;
            let values: Vec<_> = if let Some(lookup) = lookup {
                keys.into_iter().filter_map(|id| lookup(&ctx, id)).collect()
            } else {
                (source.list)(&ctx)
                    .into_iter()
                    .filter(|row| keys.binary_search(&row.id).is_ok())
                    .filter_map(|row| (source.inspect)(&ctx, row.id).map(|value| (row, value)))
                    .collect()
            };
            drop(ctx);
            states = values
                .into_iter()
                .filter_map(|(row, value)| Some((row, serde_json::to_vec(&value).ok()?)))
                .collect();
        }
        Self {
            ids,
            activity,
            states,
        }
    }
}

impl OrderedOutput {
    pub(crate) async fn capture_objects(mut self, context: &SharedContext) -> Self {
        type Sources =
            BTreeMap<ServerLabel, (ObjectSource, Option<ObjectLookup>, Option<ActivitySource>)>;
        static SOURCES: LazyLock<Sources> = LazyLock::new(|| {
            inventory::iter::<PluginLoader<dyn ProcessorPlugin>>
                .into_iter()
                .filter_map(|loader| {
                    let plugin = (loader.load)();
                    Some((
                        plugin.label(),
                        (
                            plugin.object_source()?,
                            plugin.object_lookup(),
                            plugin.activity_source(),
                        ),
                    ))
                })
                .collect()
        });
        let Some(&(source, lookup, activity)) = SOURCES.get(self.label) else {
            return self;
        };
        let mut frames = Vec::new();
        for output in self.outputs.iter() {
            if let HandlerOutput::Packets(packets) = output {
                for packet in packets {
                    let events = activity.map(|project| project(packet)).unwrap_or_default();
                    frames.push(
                        PacketObjects::capture(source, lookup, packet, events, context).await,
                    );
                }
            }
        }
        if !frames.is_empty() {
            self.objects = Some(Arc::new(frames));
        }
        self
    }
}
