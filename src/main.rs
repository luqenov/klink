use klink::{bot, config::Settings};

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let settings = match Settings::from_env() {
        Ok(settings) => settings,
        Err(error) => {
            eprintln!("Configuration error: {error}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let level = match settings.log_level.as_str() {
        "DEBUG" => "debug",
        "WARNING" => "warn",
        "ERROR" | "CRITICAL" => "error",
        _ => "info",
    };
    // Restrict dependency logs: HTTP debug output can contain request credentials.
    tracing_subscriber::fmt()
        .with_env_filter(format!("warn,klink={level}"))
        .with_target(true)
        .init();
    if bot::run(settings).await.is_err() {
        tracing::error!(
            "Bot stopped with an error; check the token, enabled intents and network connectivity"
        );
        std::process::ExitCode::FAILURE
    } else {
        std::process::ExitCode::SUCCESS
    }
}
