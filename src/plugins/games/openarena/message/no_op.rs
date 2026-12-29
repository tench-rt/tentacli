use anyhow::Result;

use super::{Service, ServiceHandler};

// SVC_NOP is exactly one service tag. It has no body and does not terminate the stream, so
// the very next bit can belong to another tag.
pub(super) struct Handler;

impl ServiceHandler for Handler {
    fn handle(&self, service: Service<'_, '_>) -> Result<()> {
        service.append("no_ops", |_, _, _| Ok("SVC_NOP".into()))
    }
}
