use super::super::decode::handler;

// A level interaction carries an aim point and an inline GND map specific to the
// item.
handler!(|d| {
    super::types::aim(d)?;
    super::types::weapon(d)?;
    d.extension(super::super::gnd::map);
    Ok(())
});
