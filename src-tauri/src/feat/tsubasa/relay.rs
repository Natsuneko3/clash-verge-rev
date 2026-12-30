use anyhow::{Result, anyhow};
use network_interface::{Addr, NetworkInterface, NetworkInterfaceConfig as _};
use std::{
    collections::HashMap,
    net::{Ipv4Addr, SocketAddrV4},
    sync::Arc,
};
use tokio::{net::UdpSocket, task::JoinSet};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Link {
    ip: Ipv4Addr,
    index: u32,
}

#[cfg(target_os = "macos")]
fn hardware(interface: &NetworkInterface) -> bool {
    interface
        .name
        .strip_prefix("en")
        .is_some_and(|suffix| suffix.parse::<u32>().is_ok())
}

#[cfg(windows)]
fn hardware(interface: &NetworkInterface) -> bool {
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetIfEntry2, MIB_IF_ROW2};
    let mut row = MIB_IF_ROW2 {
        InterfaceIndex: interface.index,
        ..Default::default()
    };
    unsafe { GetIfEntry2(&mut row) == 0 && row.InterfaceAndOperStatusFlags._bitfield & 1 != 0 && row.OperStatus == 1 }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn hardware(_: &NetworkInterface) -> bool {
    false
}

impl Link {
    pub fn find() -> Result<Self> {
        let mut links = NetworkInterface::show()?;
        links.sort_by_key(|i| i.index);
        for link in links {
            if link.internal || link.index == 0 || !hardware(&link) {
                continue;
            }
            for address in link.addr {
                if let Addr::V4(addr) = address
                    && !(addr.ip.is_link_local() || addr.ip.is_loopback() || addr.ip.is_unspecified())
                {
                    return Ok(Self {
                        ip: addr.ip,
                        index: link.index,
                    });
                }
            }
        }
        Err(anyhow!("no physical interface"))
    }

    async fn connect(self, remote: SocketAddrV4) -> Result<Arc<UdpSocket>> {
        let local = std::net::UdpSocket::bind((self.ip, 0))?;
        #[cfg(target_os = "macos")]
        socket2::SockRef::from(&local).bind_device_by_index_v4(std::num::NonZeroU32::new(self.index))?;
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawSocket as _;
            use windows_sys::Win32::Networking::WinSock::{IP_UNICAST_IF, IPPROTO_IP, setsockopt};
            let index = self.index.to_be_bytes();
            if unsafe { setsockopt(local.as_raw_socket() as _, IPPROTO_IP, IP_UNICAST_IF, index.as_ptr(), 4) } != 0 {
                return Err(anyhow!("physical interface binding"));
            }
        }
        local.set_nonblocking(true)?;
        let socket = UdpSocket::from_std(local)?;
        socket.connect(remote).await?;
        Ok(Arc::new(socket))
    }

    pub async fn relay(self, local: UdpSocket, remote: SocketAddrV4) -> Result<()> {
        let local = Arc::new(local);
        let mut paths = HashMap::new();
        let mut replies = JoinSet::<std::io::Result<()>>::new();
        let mut buffer = vec![0; 65535];
        loop {
            tokio::select! {
                Some(_) = replies.join_next() => return Err(anyhow!("path lost")),
                packet = local.recv_from(&mut buffer) => {
                    let (size, peer) = packet?;
                    if !peer.ip().is_loopback() { continue; }
                    if let std::collections::hash_map::Entry::Vacant(entry) = paths.entry(peer) {
                        if replies.len() >= 32 { continue; }
                        let path = self.connect(remote).await?;
                        entry.insert(Arc::clone(&path));
                        let sink = Arc::clone(&local);
                        replies.spawn(async move {
                            let mut data = vec![0; 65535];
                            loop {
                                let n = path.recv(&mut data).await?;
                                sink.send_to(&data[..n], peer).await?;
                            }
                        });
                    }
                    paths[&peer].send(&buffer[..size]).await?;
                }
            }
        }
    }
}
