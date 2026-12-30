use super::super::decode::handler;

// Home is a tile coordinate. The inventory here holds work items, not gear.
handler!(|d| {
    d.i32("mob_uid")?;
    super::species::work(d)
});
