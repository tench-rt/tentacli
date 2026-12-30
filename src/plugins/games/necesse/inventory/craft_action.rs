use super::super::decode::handler;

// The recipe hash checks the recipe selected by index. The final flag selects
// inventory output.
handler!(|d| {
    d.i32("recipe_id")?;
    d.i32("recipe_hash")?;
    d.u16("amount")?;
    d.u8("result")?;
    d.flag("to_inventory")?;
    Ok(())
});
