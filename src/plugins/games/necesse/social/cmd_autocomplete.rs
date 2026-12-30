use super::super::decode::handler;

// Suggestions are consecutive content packets with no leading count. Each can
// replace several command arguments.
handler!(|d| {
    let mut index = 0;
    while d.left() != 0 {
        d.content(&format!("suggestion_{index}"), |d| {
            d.i16("args_used")?;
            d.string("replacement")?;
            d.flag("ignore_wrap")?;
            Ok(())
        })?;
        index += 1;
    }
    Ok(())
});
