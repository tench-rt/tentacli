use super::super::{decode::Decoder, mob::types::Position};
use anyhow::Result;

// Projectile dx and dy are a direction vector. Speed and range travel
// separately. The position and distance travelled are in world pixels.
pub(super) fn position(d: &mut Decoder<'_>) -> Result<()> {
    d.record::<Position>("position")?;
    d.f32("travelled")?;
    Ok(())
}
