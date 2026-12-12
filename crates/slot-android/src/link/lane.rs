//! The fast lane: home-console Multiplayer inputs also sent over UDP.
//!
//! TCP stays the link: every input still goes over it, in order, and the
//! game never depends on anything else. But on Wi-Fi a lost TCP segment
//! holds back every input behind it until it is sent again (a fifth of a
//! second and more), which is a wait on screen. So each console also sends
//! its last few inputs (up to [REPEAT]) in one UDP datagram per frame, as
//! RetroArch's netplay repeats its inputs: a lost datagram is covered by the
//! next one, 16 ms later. Whichever copy of an input comes first is used;
//! both are the same input.
//!
//! On a home network the datagrams go straight to the other console (its
//! address is the TCP link's). Over the Internet both consoles say hello to
//! the relay's UDP port, which tells each the other's public address: they
//! then send straight to each other (most home routers let that through
//! once both have sent), and through the relay, which forwards them, until
//! a datagram has come straight. A relay without UDP answers nothing: the
//! lane stays quiet and TCP carries the game alone, as before.
//!
//! Datagrams:
//!   `SLU0` pair u64, side u8                      console to relay (hello)
//!   `SLU0` pair u64, side u8, address             relay to console: the other
//!   `SLU1` token u64, first frame u64, n u8, n masks u16   inputs
//! `pair` is Host's token, `token` the receiving console's own, both sent
//! over the TCP link (cable packet 10) and never on UDP in the clear first.
//! Addresses: 4 (IPv4, 4 bytes) or 6 (IPv6, 16 bytes), then the port.
//!
//! Standard library only: the relay's own build includes this file.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

pub const HELLO: &[u8; 4] = b"SLU0";
pub const INPUTS: &[u8; 4] = b"SLU1";
/// Inputs repeated in each datagram: half a second of loss at the start of
/// a frame run is still covered by TCP; eight frames cover any Wi-Fi burst.
pub const REPEAT: usize = 8;
const INPUTS_HEAD: usize = 4 + 8 + 8 + 1;
#[allow(dead_code)] // The relay side: tools/slot-relay compiles this file.
pub const MAX_DATAGRAM: usize = INPUTS_HEAD + 2 * REPEAT;
/// The cable packet that carries a console's lane port and token over TCP.
pub const KIND_LANE: u8 = 10;
pub const LANE_PACKET_LEN: usize = 11;
/// Hellos to the relay, until it answers.
const HELLO_EVERY: Duration = Duration::from_millis(250);
const HELLO_FOR: Duration = Duration::from_secs(10);
/// Through the relay as well while nothing came straight for this long.
const DIRECT_FRESH: Duration = Duration::from_secs(2);
/// While waiting for the other console, its inputs are asked again this often.
const RESEND_EVERY: Duration = Duration::from_millis(20);

pub fn lane_packet(port: u16, token: u64) -> [u8; LANE_PACKET_LEN] {
    let mut out = [0u8; LANE_PACKET_LEN];
    out[0] = KIND_LANE;
    out[1..3].copy_from_slice(&port.to_le_bytes());
    out[3..].copy_from_slice(&token.to_le_bytes());
    out
}

pub fn read_lane_packet(buf: &[u8]) -> Option<(u16, u64)> {
    if buf.len() != LANE_PACKET_LEN || buf[0] != KIND_LANE { return None; }
    Some((u16::from_le_bytes([buf[1], buf[2]]), u64::from_le_bytes(buf[3..].try_into().ok()?)))
}

pub fn hello(pair: u64, side: u8) -> [u8; 13] {
    let mut out = [0u8; 13];
    out[..4].copy_from_slice(HELLO);
    out[4..12].copy_from_slice(&pair.to_le_bytes());
    out[12] = side;
    out
}

/// A hello from a console: its pair and side (0 Host, 1 Join).
#[allow(dead_code)] // The relay side: tools/slot-relay compiles this file.
pub fn read_hello(buf: &[u8]) -> Option<(u64, u8)> {
    if buf.len() != 13 || &buf[..4] != HELLO || buf[12] > 1 { return None; }
    Some((u64::from_le_bytes(buf[4..12].try_into().ok()?), buf[12]))
}

#[allow(dead_code)] // The relay side: tools/slot-relay compiles this file.
fn put_address(out: &mut Vec<u8>, addr: SocketAddr) {
    match addr.ip() {
        IpAddr::V4(ip) => { out.push(4); out.extend_from_slice(&ip.octets()); }
        IpAddr::V6(ip) => { out.push(6); out.extend_from_slice(&ip.octets()); }
    }
    out.extend_from_slice(&addr.port().to_be_bytes());
}

fn read_address(buf: &[u8]) -> Option<SocketAddr> {
    let (ip, rest): (IpAddr, &[u8]) = match buf.first()? {
        4 if buf.len() == 1 + 4 + 2 => {
            let o: [u8; 4] = buf[1..5].try_into().ok()?;
            (IpAddr::V4(Ipv4Addr::from(o)), &buf[5..])
        }
        6 if buf.len() == 1 + 16 + 2 => {
            let o: [u8; 16] = buf[1..17].try_into().ok()?;
            (IpAddr::V6(Ipv6Addr::from(o)), &buf[17..])
        }
        _ => return None,
    };
    Some(SocketAddr::new(ip, u16::from_be_bytes([rest[0], rest[1]])))
}

/// The relay's answer to a hello: the other console's public address.
#[allow(dead_code)] // The relay side: tools/slot-relay compiles this file.
pub fn hello_reply(pair: u64, side: u8, other: SocketAddr) -> Vec<u8> {
    let mut out = hello(pair, side).to_vec();
    put_address(&mut out, other);
    out
}

pub fn read_hello_reply(buf: &[u8]) -> Option<(u64, u8, SocketAddr)> {
    if buf.len() < 14 || &buf[..4] != HELLO { return None; }
    let pair = u64::from_le_bytes(buf[4..12].try_into().ok()?);
    Some((pair, buf[12], read_address(&buf[13..])?))
}

/// One datagram of inputs: `masks` are frames `first`, `first + 1`...
pub fn inputs(token: u64, first: u64, masks: &[u16]) -> Vec<u8> {
    let masks = &masks[masks.len().saturating_sub(REPEAT)..];
    let mut out = Vec::with_capacity(INPUTS_HEAD + 2 * masks.len());
    out.extend_from_slice(INPUTS);
    out.extend_from_slice(&token.to_le_bytes());
    out.extend_from_slice(&first.to_le_bytes());
    out.push(masks.len() as u8);
    for mask in masks { out.extend_from_slice(&mask.to_le_bytes()); }
    out
}

/// The inputs a datagram carries, when it is for `token`.
pub fn read_inputs(buf: &[u8], token: u64) -> Option<(u64, Vec<u16>)> {
    if buf.len() < INPUTS_HEAD || &buf[..4] != INPUTS { return None; }
    if u64::from_le_bytes(buf[4..12].try_into().ok()?) != token { return None; }
    let first = u64::from_le_bytes(buf[12..20].try_into().ok()?);
    let n = usize::from(buf[20]);
    if n > REPEAT || buf.len() != INPUTS_HEAD + 2 * n { return None; }
    let masks = buf[INPUTS_HEAD..].chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
    Some((first, masks))
}

/// The token a datagram of inputs is for (the relay forwards by sender).
#[allow(dead_code)] // The relay side: tools/slot-relay compiles this file.
pub fn is_inputs(buf: &[u8]) -> bool {
    buf.len() >= INPUTS_HEAD && buf.len() <= MAX_DATAGRAM && &buf[..4] == INPUTS
}

pub fn random_token() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut bytes = [0u8; 8];
    let from_os = std::fs::File::open("/dev/urandom")
        .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut bytes)).is_ok();
    if from_os && bytes != [0; 8] { return u64::from_le_bytes(bytes); }
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos()));
    h.finish() | 1
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route { Quiet, Relay, Direct }

/// One console's side of the lane.
pub struct Lane {
    socket: UdpSocket,
    /// This console's token: the other puts it in every datagram for us.
    token: u64,
    host: bool,
    /// The TCP link's other end: the other console on Wi-Fi, the relay
    /// over the Internet.
    tcp_peer: SocketAddr,
    internet: bool,
    /// From the other console's cable packet 10.
    peer_token: Option<u64>,
    peer_port: Option<u16>,
    /// Over the Internet, from the relay.
    public_peer: Option<SocketAddr>,
    hello_started: Instant,
    last_hello: Option<Instant>,
    last_direct: Option<Instant>,
    last_relay: Option<Instant>,
    last_send: Option<Instant>,
    /// Inputs that came by the lane before their TCP copy.
    pub first: u64,
    pub datagrams: u64,
}

impl Lane {
    /// A socket on any port; the packet for the other console comes back.
    pub fn open(host: bool, tcp_peer: SocketAddr, internet: bool)
        -> std::io::Result<(Lane, [u8; LANE_PACKET_LEN])> {
        let any: IpAddr = if tcp_peer.is_ipv6() { Ipv6Addr::UNSPECIFIED.into() } else { Ipv4Addr::UNSPECIFIED.into() };
        let socket = UdpSocket::bind(SocketAddr::new(any, 0))?;
        socket.set_nonblocking(true)?;
        let token = random_token();
        let port = socket.local_addr()?.port();
        Ok((Lane {
            socket, token, host, tcp_peer, internet, peer_token: None, peer_port: None,
            public_peer: None, hello_started: Instant::now(), last_hello: None,
            last_direct: None, last_relay: None, last_send: None, first: 0, datagrams: 0,
        }, lane_packet(port, token)))
    }

    /// The other console's cable packet 10.
    pub fn peer_said(&mut self, port: u16, token: u64) {
        self.peer_port = Some(port);
        self.peer_token = Some(token);
        self.hello_started = Instant::now();
    }

    /// The pair's name at the relay: Host's token.
    fn pair(&self) -> Option<u64> {
        if self.host { Some(self.token) } else { self.peer_token }
    }

    /// Straight to the other console, when its address is known.
    fn direct(&self) -> Option<SocketAddr> {
        if self.internet { self.public_peer }
        else { self.peer_port.map(|port| SocketAddr::new(self.tcp_peer.ip(), port)) }
    }

    pub fn route(&self) -> Route {
        let fresh = |at: Option<Instant>| at.is_some_and(|at| at.elapsed() < DIRECT_FRESH);
        if fresh(self.last_direct) { Route::Direct }
        else if fresh(self.last_relay) { Route::Relay }
        else { Route::Quiet }
    }

    /// Over the Internet: hello to the relay until it gives the other's address.
    pub fn tick(&mut self) {
        if !self.internet || self.public_peer.is_some() { return; }
        let Some(pair) = self.pair() else { return };
        if self.hello_started.elapsed() > HELLO_FOR { return; }
        if self.last_hello.is_some_and(|at| at.elapsed() < HELLO_EVERY) { return; }
        self.last_hello = Some(Instant::now());
        let _ = self.socket.send_to(&hello(pair, u8::from(!self.host)), self.tcp_peer);
    }

    /// Whether to send again while waiting: the last datagram may be lost.
    pub fn resend_due(&self) -> bool {
        self.last_send.map_or(true, |at| at.elapsed() >= RESEND_EVERY)
    }

    /// Sends this console's last inputs, frames `first`...
    pub fn send(&mut self, first: u64, masks: &[u16]) {
        let Some(peer_token) = self.peer_token else { return };
        if masks.is_empty() { return; }
        let datagram = inputs(peer_token, first + masks.len().saturating_sub(REPEAT) as u64, masks);
        self.last_send = Some(Instant::now());
        if let Some(direct) = self.direct() {
            let _ = self.socket.send_to(&datagram, direct);
        }
        // Through the relay too until a datagram has come straight.
        if self.internet && self.public_peer.is_some() && self.route() != Route::Direct {
            let _ = self.socket.send_to(&datagram, self.tcp_peer);
        }
    }

    /// Every datagram waiting: the other console's inputs, frame and mask.
    pub fn receive(&mut self, out: &mut Vec<(u64, u16)>) {
        let mut buf = [0u8; 64];
        for _ in 0..64 {
            let Ok((len, from)) = self.socket.recv_from(&mut buf) else { break };
            let datagram = &buf[..len];
            if self.internet && from == self.tcp_peer {
                if let Some((pair, side, other)) = read_hello_reply(datagram) {
                    if Some(pair) == self.pair() && side != u8::from(!self.host) {
                        self.public_peer = Some(other);
                    }
                    continue;
                }
            }
            let Some((first, masks)) = read_inputs(datagram, self.token) else { continue };
            self.datagrams += 1;
            if self.internet && from == self.tcp_peer { self.last_relay = Some(Instant::now()); }
            else if Some(from.ip()) == self.direct().map(|d| d.ip()) { self.last_direct = Some(Instant::now()); }
            else { continue; }
            out.extend(masks.into_iter().enumerate().map(|(i, mask)| (first + i as u64, mask)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inputs_carry_the_last_eight_frames_and_only_for_their_token() {
        let masks: Vec<u16> = (1..=11).collect();
        let datagram = inputs(7, 3, &masks);
        assert_eq!(datagram.len(), MAX_DATAGRAM);
        assert_eq!(read_inputs(&datagram, 7), Some((3, (4..=11).collect())));
        assert_eq!(read_inputs(&datagram, 8), None, "another console's");
        assert!(read_inputs(&datagram[..datagram.len() - 1], 7).is_none());
        assert!(is_inputs(&datagram));
    }

    #[test]
    fn hello_and_its_reply_name_the_pair_and_the_other_address() {
        assert_eq!(read_hello(&hello(42, 1)), Some((42, 1)));
        assert_eq!(read_hello(&hello(42, 2)), None);
        for other in ["203.0.113.5:40001", "[2001:db8::7]:5000"] {
            let other: SocketAddr = other.parse().unwrap();
            assert_eq!(read_hello_reply(&hello_reply(42, 0, other)), Some((42, 0, other)));
        }
        assert_eq!(read_lane_packet(&lane_packet(5555, 9)), Some((5555, 9)));
    }

    #[test]
    fn two_consoles_on_one_network_send_straight_to_each_other() {
        let tcp_a: SocketAddr = "127.0.0.1:1".parse().unwrap();
        let (mut a, a_says) = Lane::open(true, tcp_a, false).unwrap();
        let (mut b, b_says) = Lane::open(false, tcp_a, false).unwrap();
        let (port, token) = read_lane_packet(&b_says).unwrap();
        a.peer_said(port, token);
        let (port, token) = read_lane_packet(&a_says).unwrap();
        b.peer_said(port, token);
        a.send(10, &[1, 2, 3]);
        let mut got = Vec::new();
        for _ in 0..100 {
            b.receive(&mut got);
            if !got.is_empty() { break; }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(got, vec![(10, 1), (11, 2), (12, 3)]);
        assert_eq!(b.route(), Route::Direct);
    }
}
