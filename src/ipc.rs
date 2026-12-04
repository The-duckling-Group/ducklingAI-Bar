use tokio::sync::mpsc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpcCommand {
    Toggle,
    Show,
    Hide,
}

impl IpcCommand {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Toggle => "toggle",
            Self::Show => "show",
            Self::Hide => "hide",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "toggle" => Some(Self::Toggle),
            "show" => Some(Self::Show),
            "hide" => Some(Self::Hide),
            _ => None,
        }
    }
}

#[cfg(unix)]
mod platform {
    use super::*;
    use std::path::PathBuf;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{UnixListener, UnixStream};

    fn socket_path() -> PathBuf {
        if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR") {
            return PathBuf::from(dir).join("ducklingai-bar.sock");
        }
        PathBuf::from(format!("/tmp/ducklingai-bar-{}.sock", unsafe {
            libc_uid_fallback()
        }))
    }

    fn libc_uid_fallback() -> String {
        std::env::var("USER").unwrap_or_else(|_| "user".to_string())
    }

    pub async fn try_send(cmd: IpcCommand) -> bool {
        let path = socket_path();
        let Ok(mut stream) = UnixStream::connect(&path).await else {
            return false;
        };
        stream.write_all(cmd.as_str().as_bytes()).await.is_ok()
    }

    pub async fn serve(tx: mpsc::UnboundedSender<IpcCommand>) {
        let path = socket_path();
        let _ = std::fs::remove_file(&path);
        let Ok(listener) = UnixListener::bind(&path) else {
            return;
        };
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                continue;
            };
            let tx = tx.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 64];
                if let Ok(n) = stream.read(&mut buf).await {
                    let msg = String::from_utf8_lossy(&buf[..n]);
                    if let Some(cmd) = IpcCommand::parse(&msg) {
                        let _ = tx.send(cmd);
                    }
                }
            });
        }
    }
}

#[cfg(not(unix))]
mod platform {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    const IPC_ADDR: &str = "127.0.0.1:49158";

    pub async fn try_send(cmd: IpcCommand) -> bool {
        let Ok(mut stream) = TcpStream::connect(IPC_ADDR).await else {
            return false;
        };
        stream.write_all(cmd.as_str().as_bytes()).await.is_ok()
    }

    pub async fn serve(tx: mpsc::UnboundedSender<IpcCommand>) {
        let Ok(listener) = TcpListener::bind(IPC_ADDR).await else {
            return;
        };
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                continue;
            };
            let tx = tx.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 64];
                if let Ok(n) = stream.read(&mut buf).await {
                    let msg = String::from_utf8_lossy(&buf[..n]);
                    if let Some(cmd) = IpcCommand::parse(&msg) {
                        let _ = tx.send(cmd);
                    }
                }
            });
        }
    }
}

pub async fn try_send_command(cmd: IpcCommand) -> bool {
    platform::try_send(cmd).await
}

pub async fn start_ipc_server(tx: mpsc::UnboundedSender<IpcCommand>) {
    platform::serve(tx).await;
}
