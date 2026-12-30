use super::super::decode::handler;

// A full membership snapshot starts with the shared policy followed by level mob
// UIDs.
handler!(|d| {
    super::types::policy(d)?;
    let n = d.u16("member_count")?;
    d.list("members", n.into(), |d, _| {
        d.i32("mob_uid")?;
        Ok(())
    })?;
    Ok(())
});
