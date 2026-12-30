use super::{
    config::{Client, Endpoint, Paths},
    relay::Link,
};
use anyhow::{Result, anyhow, ensure};
use std::{net::Ipv4Addr, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpStream, UdpSocket},
    process::{Child, Command},
    task::JoinHandle,
    time::{sleep, timeout},
};

const LOCAL: Ipv4Addr = Ipv4Addr::LOCALHOST;

pub(super) struct Session {
    pub endpoint: Endpoint,
    child: Child,
    link: Link,
    relay: JoinHandle<Result<()>>,
    #[cfg(windows)]
    _job: std::os::windows::io::OwnedHandle,
    #[cfg(target_os = "macos")]
    watchdog: Child,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.relay.abort();
        let _ = self.child.start_kill();
    }
}

impl Session {
    pub async fn start(paths: &Paths) -> Result<Self> {
        let mut config = Client::read(&paths.config)?;
        paths.validate_client()?;
        let server = config.remote()?;
        let link = Link::find()?;
        let local = UdpSocket::bind((LOCAL, 0)).await?;
        let port = std::net::TcpListener::bind((LOCAL, 0))?.local_addr()?.port();
        let input = config.render(local.local_addr()?.port(), port)?;
        let mut cmd = Command::new(&paths.client);
        cmd.kill_on_drop(true)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .arg("-config");
        #[cfg(unix)]
        cmd.arg("/dev/stdin").stdin(Stdio::piped());
        #[cfg(windows)]
        let mut pipe = {
            use tokio::net::windows::named_pipe::ServerOptions;
            let path = format!(r"\\.\pipe\natsu-{}", nanoid::nanoid!());
            cmd.arg(&path).stdin(Stdio::null()).creation_flags(0x08000000);
            ServerOptions::new()
                .first_pipe_instance(true)
                .reject_remote_clients(true)
                .create(path)?
        };
        let child = cmd.spawn()?;
        #[cfg(unix)]
        let mut child = child;
        #[cfg(any(target_os = "macos", windows))]
        let pid = child.id().ok_or_else(|| anyhow!("process"))?;
        #[cfg(target_os = "macos")]
        let watchdog = Command::new("/bin/sh")
            .args([
                "-c",
                r#"read -r line || kill -KILL "$1" 2>/dev/null"#,
                "yamabiko-guard",
                &pid.to_string(),
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        #[cfg(windows)]
        let job = crate::core::manager::create_and_assign_sidecar_job(pid)?;
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle as _;
            use windows_sys::Win32::System::Pipes::GetNamedPipeClientProcessId;
            timeout(Duration::from_secs(5), pipe.connect()).await??;
            let mut peer = 0;
            ensure!(
                unsafe { GetNamedPipeClientProcessId(pipe.as_raw_handle(), &mut peer) } != 0 && peer == pid,
                "pipe peer"
            );
            timeout(Duration::from_secs(3), pipe.write_all(input.as_bytes())).await??;
            drop(pipe);
        }
        #[cfg(unix)]
        {
            let mut stdin = child.stdin.take().ok_or_else(|| anyhow!("stdin"))?;
            timeout(Duration::from_secs(3), stdin.write_all(input.as_bytes())).await??;
        }
        let mut session = Self {
            endpoint: Endpoint {
                port,
                targets: config.targets,
            },
            child,
            link,
            relay: tokio::spawn(link.relay(local, server)),
            #[cfg(target_os = "macos")]
            watchdog,
            #[cfg(windows)]
            _job: job,
        };
        timeout(Duration::from_secs(20), async {
            loop {
                ensure!(session.alive(), "process stopped");
                if session.handshake().await && session.alive() {
                    return Ok(session);
                }
                sleep(Duration::from_millis(250)).await;
            }
        })
        .await?
    }

    fn alive(&mut self) -> bool {
        #[cfg(target_os = "macos")]
        if !matches!(self.watchdog.try_wait(), Ok(None)) {
            return false;
        }
        !self.relay.is_finished() && matches!(self.child.try_wait(), Ok(None))
    }

    async fn handshake(&self) -> bool {
        let probe = async {
            let mut socket = TcpStream::connect((LOCAL, self.endpoint.port)).await?;
            socket.write_all(&[5, 1, 0]).await?;
            let mut response = [0; 2];
            socket.read_exact(&mut response).await?;
            Ok::<_, std::io::Error>(response == [5, 0])
        };
        matches!(timeout(Duration::from_secs(2), probe).await, Ok(Ok(true)))
    }

    pub async fn healthy(&mut self) -> bool {
        self.alive() && Link::find().is_ok_and(|link| link == self.link) && self.handshake().await
    }

    pub async fn stop(mut self) {
        self.relay.abort();
        let _ = self.child.kill().await;
        #[cfg(target_os = "macos")]
        let _ = self.watchdog.kill().await;
    }
}
