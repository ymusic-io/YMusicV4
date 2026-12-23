use std::io;
use std::net::{Ipv4Addr, Shutdown, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures::FutureExt;
use futures::future::BoxFuture;
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader, BufWriter};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;

use crate::byte_pipe::{BytePipe, MAX_FRAME_BYTES};
use crate::error::{PipeError, PipeResult};

/// A device record holds this many addresses at most.
pub(crate) const MAX_LAN_ADDRESSES: usize = 4;

/// Past a controller's ping interval and a host's answer to it: a peer silent this long is gone.
const READ_TIMEOUT: Duration = Duration::from_secs(35);
const ACCEPT_BACKLOG: i32 = 16;

/// A frame on TCP is a 4-byte big-endian length, then that many bytes.
pub(crate) struct TcpPipe {
    reader: Mutex<BufReader<OwnedReadHalf>>,
    writer: Mutex<BufWriter<OwnedWriteHalf>>,
    /// The socket itself, for a close that wakes a read or write under way.
    control: std::net::TcpStream,
    closed: AtomicBool,
}

impl TcpPipe {
    fn new(stream: TcpStream) -> io::Result<TcpPipe> {
        stream.set_nodelay(true)?;
        let std = stream.into_std()?;
        let control = std.try_clone()?;
        let (reader, writer) = TcpStream::from_std(std)?.into_split();
        Ok(TcpPipe {
            reader: Mutex::new(BufReader::new(reader)),
            writer: Mutex::new(BufWriter::new(writer)),
            control,
            closed: AtomicBool::new(false),
        })
    }

    fn closed_error(&self) -> PipeError {
        PipeError::Io(io::Error::new(io::ErrorKind::NotConnected, "the pipe is closed"))
    }

    async fn read_frame(&self) -> PipeResult<Option<Vec<u8>>> {
        let mut reader = self.reader.lock().await;
        let read = async {
            let mut length = [0u8; 4];
            let first = reader.read(&mut length[..1]).await?;
            if first == 0 {
                return Ok(None);
            }
            reader.read_exact(&mut length[1..]).await?;
            let length = i32::from_be_bytes(length);
            if length <= 0 || length as usize > MAX_FRAME_BYTES {
                return Err(PipeError::protocol(format!("frame of {length} bytes")));
            }
            let mut frame = vec![0u8; length as usize];
            reader.read_exact(&mut frame).await?;
            Ok(Some(frame))
        };
        let frame = tokio::time::timeout(READ_TIMEOUT, read)
            .await
            .map_err(|_| PipeError::Io(io::Error::new(io::ErrorKind::TimedOut, "Read timed out")))?;
        if self.closed.load(Ordering::Acquire) {
            return Err(self.closed_error());
        }
        frame
    }

    async fn write_frame(&self, frame: Vec<u8>) -> PipeResult<()> {
        if frame.len() > MAX_FRAME_BYTES {
            return Err(PipeError::protocol(format!("frame of {} bytes", frame.len())));
        }
        if self.closed.load(Ordering::Acquire) {
            return Err(self.closed_error());
        }
        let mut writer = self.writer.lock().await;
        writer.write_all(&(frame.len() as i32).to_be_bytes()).await?;
        writer.write_all(&frame).await?;
        writer.flush().await?;
        Ok(())
    }
}

impl BytePipe for TcpPipe {
    fn read(&self) -> BoxFuture<'_, PipeResult<Option<Vec<u8>>>> {
        self.read_frame().boxed()
    }

    fn write(&self, frame: Vec<u8>) -> BoxFuture<'_, PipeResult<()>> {
        self.write_frame(frame).boxed()
    }

    fn close(&self) {
        if !self.closed.swap(true, Ordering::AcqRel) {
            // closeQuietly: the socket is being thrown away.
            let _ = self.control.shutdown(Shutdown::Both);
        }
    }
}

/// A TCP port this device listens on for controllers on its local network.
pub(crate) struct LanListener {
    listener: TcpListener,
    port: u16,
}

impl LanListener {
    /// Listens on a free port of every local IPv4 interface.
    pub fn open() -> io::Result<LanListener> {
        let socket = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None)?;
        socket.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)).into())?;
        socket.listen(ACCEPT_BACKLOG)?;
        socket.set_nonblocking(true)?;
        let listener = TcpListener::from_std(socket.into())?;
        let port = listener.local_addr()?.port();
        Ok(LanListener { listener, port })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// The next connection. Fails with [`AcceptError::Connection`] when only that connection could not be set up (its
    /// socket is closed, the listener goes on), with [`AcceptError::Listener`] once the listener broke.
    pub async fn accept(&self) -> Result<TcpPipe, AcceptError> {
        let (stream, _) = self.listener.accept().await.map_err(|error| match error.kind() {
            // The waiting connection's own failure: Windows reports its reset here, Linux its network errors.
            io::ErrorKind::ConnectionAborted
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::NetworkDown
            | io::ErrorKind::NetworkUnreachable
            | io::ErrorKind::HostUnreachable => AcceptError::Connection(error),
            _ => AcceptError::Listener(error),
        })?;
        TcpPipe::new(stream).map_err(AcceptError::Connection)
    }
}

/// Why [`LanListener::accept`] gave no pipe (the JVM `LanConnectionException` and the listener's own `IOException`).
#[derive(Debug, thiserror::Error)]
pub(crate) enum AcceptError {
    /// An accepted connection failed before it became a pipe, as one whose peer reset it before the accept does.
    #[error("an accepted connection failed: {0}")]
    Connection(#[source] io::Error),
    #[error(transparent)]
    Listener(io::Error),
}

/// Connects to a [`LanListener`] at the IPv4 literal `address`. Fails when `address` is not one, and when nothing
/// answers within `timeout`.
pub(crate) async fn connect_lan(address: &str, port: u16, timeout: Duration) -> PipeResult<TcpPipe> {
    let ip: Ipv4Addr = address
        .parse()
        .map_err(|_| PipeError::Io(io::Error::new(io::ErrorKind::InvalidInput, "not an IPv4 literal")))?;
    let stream = tokio::time::timeout(timeout, TcpStream::connect(SocketAddr::from((ip, port))))
        .await
        .map_err(|_| PipeError::Io(io::Error::new(io::ErrorKind::TimedOut, "connect timed out")))??;
    Ok(TcpPipe::new(stream)?)
}

/// This device's IPv4 addresses on its local networks as literals, private ones first, at most
/// [`MAX_LAN_ADDRESSES`]. Up interfaces only, no loopback or point-to-point ones; no loopback, link-local, multicast
/// or wildcard address. Fails when the system's interface list cannot be read. Blocking.
pub(crate) fn lan_addresses() -> io::Result<Vec<String>> {
    let addresses: Vec<Ipv4Addr> = interface_addresses()?
        .into_iter()
        .filter(|address| {
            !address.is_loopback() && !address.is_link_local() && !address.is_multicast() && !address.is_unspecified()
        })
        .collect();
    let private = addresses.iter().filter(|address| address.is_private());
    let public = addresses.iter().filter(|address| !address.is_private());
    let mut ordered: Vec<String> = Vec::new();
    for address in private.chain(public) {
        let literal = address.to_string();
        if !ordered.contains(&literal) {
            ordered.push(literal);
        }
    }
    ordered.truncate(MAX_LAN_ADDRESSES);
    Ok(ordered)
}

/// A dotted quad of octets 0 to 255 without leading zeros, as the service's `isIPv4` and Kotlin's `isIpv4Literal`
/// read one.
pub(crate) fn is_ipv4_literal(address: &str) -> bool {
    address.parse::<Ipv4Addr>().is_ok()
}

#[cfg(unix)]
fn interface_addresses() -> io::Result<Vec<Ipv4Addr>> {
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs writes a list head into `list`, released below by freeifaddrs.
    if unsafe { libc::getifaddrs(&mut list) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let mut addresses = Vec::new();
    let mut entry = list;
    while !entry.is_null() {
        // SAFETY: `entry` is a node of the list getifaddrs made, alive until freeifaddrs.
        let node = unsafe { &*entry };
        entry = node.ifa_next;
        let flags = node.ifa_flags as libc::c_int;
        let up = flags & libc::IFF_UP != 0 && flags & libc::IFF_RUNNING != 0;
        if !up || flags & libc::IFF_LOOPBACK != 0 || flags & libc::IFF_POINTOPOINT != 0 || node.ifa_addr.is_null() {
            continue;
        }
        // SAFETY: a non-null ifa_addr points at a sockaddr whose family says its full type.
        let family = unsafe { (*node.ifa_addr).sa_family } as libc::c_int;
        if family == libc::AF_INET {
            // SAFETY: an AF_INET address is a sockaddr_in.
            let address = unsafe { &*(node.ifa_addr as *const libc::sockaddr_in) };
            addresses.push(Ipv4Addr::from(u32::from_be(address.sin_addr.s_addr)));
        }
    }
    // SAFETY: `list` came from getifaddrs and is freed once.
    unsafe { libc::freeifaddrs(list) };
    Ok(addresses)
}

#[cfg(windows)]
fn interface_addresses() -> io::Result<Vec<Ipv4Addr>> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, IF_TYPE_PPP,
        IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};

    const ERROR_BUFFER_OVERFLOW: u32 = 111;
    const ERROR_NO_DATA: u32 = 232;
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size: u32 = 16 * 1024;
    let mut buffer: Vec<u64> = Vec::new();
    for _ in 0..4 {
        buffer = vec![0u64; (size as usize).div_ceil(8)];
        // SAFETY: the buffer holds `size` writable bytes, 8-aligned, as GetAdaptersAddresses is told.
        let result = unsafe {
            GetAdaptersAddresses(
                AF_INET as u32,
                flags,
                std::ptr::null(),
                buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>(),
                &mut size,
            )
        };
        if result == 0 {
            break;
        }
        if result == ERROR_NO_DATA {
            return Ok(Vec::new());
        }
        if result != ERROR_BUFFER_OVERFLOW {
            return Err(io::Error::from_raw_os_error(result as i32));
        }
        buffer.clear();
    }
    if buffer.is_empty() {
        return Err(io::Error::other("the adapter list outgrew every buffer it was given"));
    }
    let mut addresses = Vec::new();
    let mut adapter = buffer.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    while !adapter.is_null() {
        // SAFETY: `adapter` is a node of the list GetAdaptersAddresses wrote into `buffer`, alive with it.
        let node = unsafe { &*adapter };
        adapter = node.Next;
        let point_to_point = node.IfType == IF_TYPE_PPP || node.IfType == IF_TYPE_TUNNEL;
        if node.OperStatus != IfOperStatusUp || node.IfType == IF_TYPE_SOFTWARE_LOOPBACK || point_to_point {
            continue;
        }
        let mut unicast = node.FirstUnicastAddress;
        while !unicast.is_null() {
            // SAFETY: a node of the adapter's unicast list, inside `buffer`.
            let address = unsafe { &*unicast };
            unicast = address.Next;
            let socket_address = address.Address.lpSockaddr;
            if socket_address.is_null() {
                continue;
            }
            // SAFETY: a non-null lpSockaddr points at a SOCKADDR whose family says its full type.
            let family = unsafe { (*socket_address).sa_family };
            if family == AF_INET {
                // SAFETY: an AF_INET address is a SOCKADDR_IN.
                let v4 = unsafe { std::ptr::read_unaligned(socket_address.cast::<SOCKADDR_IN>()) };
                // SAFETY: IN_ADDR is four bytes in network order whichever union member is read.
                let octets: [u8; 4] = unsafe { std::mem::transmute(v4.sin_addr) };
                addresses.push(Ipv4Addr::from(octets));
            }
        }
    }
    Ok(addresses)
}
