#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let initial_path = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    tracing::info!(?initial_path, "Starting QuarkCode");

    quark_ui::run(initial_path).map_err(|err| anyhow::anyhow!("UI error: {err}"))?;
    Ok(())
}
