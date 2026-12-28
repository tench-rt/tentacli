use tentacli::{Client, client::SharedContext};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let context = SharedContext::default();
    let mut args = std::env::args_os().skip(1).peekable();
    #[cfg(feature = "replay")]
    let mut input = tentacli::plugins::utils::replay::Input::default();
    while let Some(cmd) = args.next() {
        match cmd.to_str() {
            Some("doctor") => return Client::doctor(),
            #[cfg(all(feature = "recording", not(feature = "replay")))]
            Some("--record") => {
                use tentacli::plugins::utils::recording::RecordTo;
                let path = args
                    .next_if(|p| !p.to_string_lossy().starts_with('-'))
                    .map(Into::into);
                anyhow::ensure!(
                    context.write().await.insert(RecordTo(path)).is_none(),
                    "Specify --record once"
                );
            }
            #[cfg(feature = "replay")]
            Some("--replay") => {
                let path = args
                    .next_if(|p| !p.to_string_lossy().starts_with('-'))
                    .ok_or_else(|| anyhow::anyhow!("Expected a session file after --replay"))?;
                anyhow::ensure!(
                    input.path.replace(path.into()).is_none(),
                    "Specify --replay once"
                );
            }
            #[cfg(feature = "replay")]
            Some("--fast" | "--realtime") => {
                anyhow::ensure!(
                    input.realtime.replace(cmd == "--realtime").is_none(),
                    "Choose one replay speed"
                );
            }
            #[cfg(not(all(feature = "recording", not(feature = "replay"))))]
            Some("--record") => {
                anyhow::bail!("--record requires a live build with the recording or tui feature")
            }
            #[cfg(not(feature = "replay"))]
            Some("--replay" | "--fast" | "--realtime") => {
                anyhow::bail!(
                    "Offline playback requires the replay feature. \
                     Run: cargo run --features replay -- --replay <file.ten>"
                )
            }
            Some("-h" | "--help") => {
                println!(
                    "tentacli [doctor]\nLive (recording)    tentacli --record [file.ten]\nOffline (replay)    tentacli --replay file.ten [--fast|--realtime]"
                );
                return Ok(());
            }
            _ => anyhow::bail!("Unknown argument. Use --help for available options."),
        }
    }
    #[cfg(feature = "replay")]
    context.write().await.insert(input);
    Client::run(Some(context)).await
}
