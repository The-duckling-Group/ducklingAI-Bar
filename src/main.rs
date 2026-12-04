mod app;
mod ipc;
mod markdown;
mod models;
mod service;
mod theme;

use app::{DucklingAiBar, BAR_WIDTH, COMPACT_HEIGHT};
use iced::window;

#[tokio::main]
async fn main() -> iced::Result {
    let args: Vec<String> = std::env::args().collect();
    let mut daemon_mode = false;
    let mut ipc_cmd: Option<ipc::IpcCommand> = None;

    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--daemon" => daemon_mode = true,
            "--toggle" => ipc_cmd = Some(ipc::IpcCommand::Toggle),
            "--show" => ipc_cmd = Some(ipc::IpcCommand::Show),
            "--hide" => ipc_cmd = Some(ipc::IpcCommand::Hide),
            "--help" | "-h" => {
                println!(
                    "ducklingAI Bar - Native quick-access AI interface for ducklingOS\n\n\
                     USAGE:\n  ducklingai-bar [OPTIONS]\n\n\
                     OPTIONS:\n  --daemon    Start hidden in background for instant Alt+Space toggle\n  \
                     --toggle    Toggle running ducklingAI Bar (or launch if not running)\n  \
                     --show      Show running ducklingAI Bar\n  \
                     --hide      Hide running ducklingAI Bar\n  \
                     -h, --help  Show this help"
                );
                return Ok(());
            }
            _ => {}
        }
    }

    if let Some(cmd) = ipc_cmd {
        if ipc::try_send_command(cmd).await {
            return Ok(());
        }
        if cmd == ipc::IpcCommand::Hide {
            return Ok(());
        }
    }

    let window_settings = window::Settings {
        size: iced::Size::new(BAR_WIDTH, COMPACT_HEIGHT),
        position: window::Position::Centered,
        decorations: false,
        transparent: true,
        resizable: false,
        level: window::Level::AlwaysOnTop,
        visible: !daemon_mode,
        ..Default::default()
    };

    iced::application(
        DucklingAiBar::title,
        DucklingAiBar::update,
        DucklingAiBar::view,
    )
    .theme(DucklingAiBar::theme)
    .subscription(DucklingAiBar::subscription)
    .window(window_settings)
    .run_with(move || DucklingAiBar::new(daemon_mode))
}
