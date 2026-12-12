//! Cart share on the home network (beta22): one cart, with its save and
//! label, from one handheld to another.
//!
//! A handheld on its carousel waits for a cart: it announces itself on the
//! network (`link_lan`'s mDNS, under its own key so a link never takes it
//! for a game) and takes one connection at a time. The one sending looks
//! for it, connects and says what it brings; nothing more goes until the
//! player there has said yes with A. Then the saves, then the game itself
//! unless the other already has it, then a word back once it is all there.
//!
//! On the wire every message is a frame: its length (4 bytes, big end
//! first) then that many bytes, JSON for what is said, the bytes of a file
//! for a file. The game goes last, as its length (8 bytes) then its bytes,
//! so its progress can be shown as it comes. Everything read here came from
//! the network: every size is bounded and a message that does not parse
//! ends the share.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::link::lan::{self as link_lan, Advertiser, HostInfo, Multicast};
use crate::link::net::Cancel;

/// What a handheld waiting for a cart announces instead of a game code.
pub const DISCOVERY_KEY: &str = "slot-cart-share";
const VERSION: u32 = 1;
const MAX_MESSAGE: usize = 64 * 1024;
const MAX_LABEL: usize = 8 * 1024 * 1024;
const MAX_SAVE: usize = 8 * 1024 * 1024;
const MAX_SAVES: usize = 16;
const MAX_ROM: u64 = 2 * 1024 * 1024 * 1024;
/// How long the one sending looks for a handheld waiting.
const LOOK_FOR: Duration = Duration::from_secs(8);
/// How long an answer (A or B) may take, a little past the invitation's own
/// end on the screen.
const ANSWER_WAIT: Duration = Duration::from_secs(24);
const IO_WAIT: Duration = Duration::from_secs(15);

/// What comes with a cart, said before anything is sent.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Offer {
    pub v: u32,
    /// The handheld sending, as its player named it.
    pub from: String,
    /// `Platform::dir_name`.
    pub platform: String,
    pub title: String,
    pub stem: String,
    /// The game's file name, as it is in the ROM folder.
    pub file: String,
    pub code: String,
    pub battery: bool,
    pub rom_size: u64,
    /// The cart's shell (Cart Studio), if it has one of its own.
    pub shell: Option<String>,
    /// The shell it is drawn with, its own or the one its game gets (a
    /// gold Zelda): the cart coming in looks as it will once read.
    #[serde(default)]
    pub drawn_shell: Option<String>,
    /// Bytes of the label that follows (0: none).
    pub label: u32,
    /// The saves: their path under Saves (core folder, file) and size.
    pub saves: Vec<SaveFile>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SaveFile {
    pub path: String,
    pub size: u32,
}

#[derive(Serialize, Deserialize)]
struct Answer {
    accept: bool,
    /// The game itself is wanted (the other does not have it).
    rom: bool,
}

#[derive(Serialize, Deserialize)]
struct Received {
    ok: bool,
}

/// The player's answer on the handheld receiving.
#[derive(Clone, Copy, Debug)]
pub struct Decision {
    pub accept: bool,
    pub want_rom: bool,
}

/// What the waiting handheld hears.
#[derive(Debug)]
pub enum InEvent {
    /// A cart is offered: its label, if any, already here.
    Offer(Offer, Option<Vec<u8>>),
    /// So much of what was accepted has come (0 to 1).
    Progress(f32),
    /// All of it is here: the saves under `dir/saves`, the game (if it
    /// was sent) at `rom`.
    Done { dir: PathBuf, rom: Option<PathBuf> },
    Failed(String),
}

/// What the handheld sending hears.
#[derive(Debug)]
pub enum OutEvent {
    /// Found and offered: waiting for A or B there.
    Offered,
    Accepted,
    Declined,
    Progress(f32),
    Done,
    Failed(String),
}

fn frame(stream: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    stream.write_all(&(bytes.len() as u32).to_be_bytes())?;
    stream.write_all(bytes)
}

fn read_frame(stream: &mut impl Read, max: usize) -> io::Result<Vec<u8>> {
    let mut len = [0u8; 4];
    stream.read_exact(&mut len)?;
    let len = u32::from_be_bytes(len) as usize;
    if len > max {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("message of {len} bytes")));
    }
    let mut bytes = vec![0u8; len];
    stream.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn say<T: Serialize>(stream: &mut impl Write, value: &T) -> io::Result<()> {
    let bytes = serde_json::to_vec(value).map_err(io::Error::other)?;
    frame(stream, &bytes)
}

fn hear<T: for<'a> Deserialize<'a>>(stream: &mut impl Read) -> io::Result<T> {
    let bytes = read_frame(stream, MAX_MESSAGE)?;
    serde_json::from_slice(&bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// A path from the network kept inside its folder: plain names only.
fn inside(dir: &Path, path: &str) -> io::Result<PathBuf> {
    let rel = Path::new(path);
    let plain = rel.components().all(|c| matches!(c, Component::Normal(_)))
        && rel.components().count() == 2
        && !path.contains('\\');
    if !plain || path.len() > 300 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "a save outside its folder"));
    }
    Ok(dir.join(rel))
}

/// A file name from the network: one plain name.
fn plain_name(name: &str) -> io::Result<&str> {
    let ok = !name.is_empty() && name.len() <= 255 && !name.starts_with('.')
        && !name.chars().any(|c| c == '/' || c == '\\' || c.is_control());
    if ok { Ok(name) } else { Err(io::Error::new(io::ErrorKind::InvalidData, "an unsafe file name")) }
}

impl Offer {
    fn check(&self) -> io::Result<()> {
        if self.v != VERSION {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "another version of cart share"));
        }
        plain_name(&self.file)?;
        // The stem names folders here (Shared/Pending/<system>/<stem>):
        // one plain name, never a path that climbs out of them.
        plain_name(&self.stem)?;
        if slot_store::Platform::parse(&self.platform).is_none() || self.saves.len() > MAX_SAVES
            || self.label as usize > MAX_LABEL || self.rom_size > MAX_ROM
            || self.saves.iter().any(|s| s.size as usize > MAX_SAVE)
            || self.from.chars().count() > 60 || self.title.chars().count() > 200 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "an offer out of bounds"));
        }
        Ok(())
    }
}

/// A handheld waiting for a cart: announced and listening until dropped.
pub struct Listener {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    pub events: Receiver<InEvent>,
    pub decide: Sender<Decision>,
}

impl Listener {
    /// Listens on `local` (the Wi-Fi address), keeps what comes in under
    /// `incoming` (emptied first).
    pub fn start(local: Ipv4Addr, incoming: PathBuf) -> io::Result<Listener> {
        let wire = Multicast::open(local)?;
        let listener = TcpListener::bind(SocketAddrV4::new(local, 0))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let info = HostInfo { instance: link_lan::instance_name(), addr: local, port,
            game: DISCOVERY_KEY.to_owned() };
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, events) = mpsc::channel();
        let (decide, decisions) = mpsc::channel();
        let flag = stop.clone();
        let thread = std::thread::Builder::new().name("slot-share-in".into()).spawn(move || {
            let _advert = Advertiser::start_with(Box::new(wire), info);
            while !flag.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        // One at a time: the advert stays up, a second
                        // sender waits for its connection to be taken.
                        let result = receive(stream, &incoming, &tx, &decisions, &flag);
                        if let Err(error) = result {
                            if error.kind() != io::ErrorKind::Interrupted {
                                let _ = tx.send(InEvent::Failed(error.to_string()));
                            }
                        }
                        while decisions.try_recv().is_ok() {}
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(300)),
                }
            }
        })?;
        Ok(Listener { stop, thread: Some(thread), events, decide })
    }
}

impl Drop for Listener {
    /// Not waited for: a cart halfway in could hold the screen up to a read's
    /// time. The thread sees the flag within 100 ms and says goodbye.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        drop(self.thread.take());
    }
}

fn receive(mut stream: TcpStream, incoming: &Path, tx: &Sender<InEvent>,
           decisions: &Receiver<Decision>, stop: &AtomicBool) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(IO_WAIT))?;
    stream.set_write_timeout(Some(IO_WAIT))?;
    let _ = stream.set_nodelay(true);
    let offer: Offer = hear(&mut stream)?;
    offer.check()?;
    let label = if offer.label > 0 { Some(read_frame(&mut stream, MAX_LABEL)?) } else { None };
    let _ = tx.send(InEvent::Offer(offer.clone(), label));
    let deadline = Instant::now() + ANSWER_WAIT;
    let decision = loop {
        // The one sending called it back (B): its end is closed.
        stream.set_nonblocking(true)?;
        let closed = matches!(stream.peek(&mut [0u8; 1]), Ok(0));
        stream.set_nonblocking(false)?;
        if closed {
            return Err(io::Error::new(io::ErrorKind::ConnectionAborted, "cancelled by the other handheld"));
        }
        if stop.load(Ordering::SeqCst) {
            let _ = say(&mut stream, &Answer { accept: false, rom: false });
            return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped listening"));
        }
        match decisions.recv_timeout(Duration::from_millis(100)) {
            Ok(d) => break d,
            Err(RecvTimeoutError::Timeout) if Instant::now() < deadline => continue,
            _ => break Decision { accept: false, want_rom: false },
        }
    };
    let want_rom = decision.accept && decision.want_rom;
    say(&mut stream, &Answer { accept: decision.accept, rom: want_rom })?;
    if !decision.accept { return Err(io::Error::new(io::ErrorKind::Interrupted, "declined")); }
    let _ = std::fs::remove_dir_all(incoming);
    let saves_dir = incoming.join("saves");
    std::fs::create_dir_all(&saves_dir)?;
    let total = offer.saves.iter().map(|s| s.size as u64).sum::<u64>()
        + if want_rom { offer.rom_size } else { 0 };
    let mut done = 0u64;
    let report = |done: u64| { if total > 0 { let _ = tx.send(InEvent::Progress(done as f32 / total as f32)); } };
    for save in &offer.saves {
        let bytes = read_frame(&mut stream, MAX_SAVE)?;
        if bytes.len() != save.size as usize {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "a save of another size"));
        }
        let path = inside(&saves_dir, &save.path)?;
        if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)?; }
        std::fs::write(&path, &bytes)?;
        done += bytes.len() as u64;
        report(done);
    }
    let rom = if want_rom {
        let mut len = [0u8; 8];
        stream.read_exact(&mut len)?;
        let len = u64::from_be_bytes(len);
        if len != offer.rom_size {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "a game of another size"));
        }
        let rom_dir = incoming.join("rom");
        std::fs::create_dir_all(&rom_dir)?;
        let path = rom_dir.join(plain_name(&offer.file)?);
        let mut file = io::BufWriter::new(std::fs::File::create(&path)?);
        let mut left = len;
        let mut buf = vec![0u8; 64 * 1024];
        let mut told = Instant::now();
        while left > 0 {
            if stop.load(Ordering::SeqCst) {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped listening"));
            }
            let want = left.min(buf.len() as u64) as usize;
            let n = stream.read(&mut buf[..want])?;
            if n == 0 { return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the game was cut")); }
            file.write_all(&buf[..n])?;
            left -= n as u64;
            done += n as u64;
            if told.elapsed() >= Duration::from_millis(50) { told = Instant::now(); report(done); }
        }
        file.flush()?;
        drop(file);
        Some(path)
    } else { None };
    report(total);
    say(&mut stream, &Received { ok: true })?;
    let _ = tx.send(InEvent::Done { dir: incoming.to_path_buf(), rom });
    Ok(())
}

/// What a handheld sends: the offer and where its files are.
pub struct Outgoing {
    pub offer: Offer,
    pub label: Option<Vec<u8>>,
    /// Each save's bytes, in the offer's order.
    pub saves: Vec<Vec<u8>>,
    /// The game, copied where it can be read.
    pub rom: PathBuf,
}

/// A cart being sent.
pub struct Sending {
    cancel: Cancel,
    /// Its connection, closed when it is called back so the other end knows
    /// at once.
    stream: Arc<std::sync::Mutex<Option<TcpStream>>>,
    pub events: Receiver<OutEvent>,
}

impl Sending {
    pub fn start(local: Ipv4Addr, out: Outgoing) -> io::Result<Sending> {
        let cancel = Cancel::new();
        let (tx, events) = mpsc::channel();
        let stop = cancel.clone();
        let stream_slot: Arc<std::sync::Mutex<Option<TcpStream>>> = Arc::default();
        let slot = stream_slot.clone();
        std::thread::Builder::new().name("slot-share-out".into()).spawn(move || {
            let result = (|| {
                let mut wire = Multicast::open(local)?;
                let stream = link_lan::find(&mut wire, DISCOVERY_KEY, &stop, LOOK_FOR, |addr| {
                    TcpStream::connect_timeout(&SocketAddr::V4(addr), Duration::from_secs(3))
                })?;
                drop(wire);
                if let Ok(clone) = stream.try_clone() {
                    *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(clone);
                }
                if stop.is_cancelled() { return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled")); }
                send(stream, &out, &tx, &stop)
            })();
            match result {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::ConnectionRefused && e.to_string() == "declined" => {
                    let _ = tx.send(OutEvent::Declined);
                }
                Err(e) => { let _ = tx.send(OutEvent::Failed(e.to_string())); }
            }
        })?;
        Ok(Sending { cancel, stream: stream_slot, events })
    }
}

impl Drop for Sending {
    fn drop(&mut self) {
        self.cancel.cancel();
        if let Some(stream) = self.stream.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
    }
}

fn send(mut stream: TcpStream, out: &Outgoing, tx: &Sender<OutEvent>, cancel: &Cancel) -> io::Result<()> {
    stream.set_write_timeout(Some(IO_WAIT))?;
    let _ = stream.set_nodelay(true);
    say(&mut stream, &out.offer)?;
    if let Some(label) = out.label.as_ref() { frame(&mut stream, label)?; }
    let _ = tx.send(OutEvent::Offered);
    stream.set_read_timeout(Some(ANSWER_WAIT + Duration::from_secs(4)))?;
    let answer: Answer = hear(&mut stream)?;
    if !answer.accept {
        return Err(io::Error::new(io::ErrorKind::ConnectionRefused, "declined"));
    }
    let _ = tx.send(OutEvent::Accepted);
    stream.set_read_timeout(Some(IO_WAIT))?;
    let total = out.saves.iter().map(|s| s.len() as u64).sum::<u64>()
        + if answer.rom { out.offer.rom_size } else { 0 };
    let mut done = 0u64;
    let report = |done: u64| { if total > 0 { let _ = tx.send(OutEvent::Progress(done as f32 / total as f32)); } };
    for save in &out.saves {
        frame(&mut stream, save)?;
        done += save.len() as u64;
        report(done);
    }
    if answer.rom {
        let mut file = std::fs::File::open(&out.rom)?;
        let len = file.metadata()?.len();
        if len != out.offer.rom_size {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "the game changed size"));
        }
        stream.write_all(&len.to_be_bytes())?;
        let mut buf = vec![0u8; 64 * 1024];
        let mut told = Instant::now();
        loop {
            if cancel.is_cancelled() {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
            }
            let n = file.read(&mut buf)?;
            if n == 0 { break; }
            stream.write_all(&buf[..n])?;
            done += n as u64;
            if told.elapsed() >= Duration::from_millis(50) { told = Instant::now(); report(done); }
        }
    }
    stream.flush()?;
    report(total);
    // The other end writes the game before it answers: a large one takes a
    // moment.
    stream.set_read_timeout(Some(Duration::from_secs(60)))?;
    let received: Received = hear(&mut stream)?;
    if !received.ok { return Err(io::Error::other("the other handheld could not keep it")); }
    let _ = tx.send(OutEvent::Done);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer() -> Offer {
        Offer { v: VERSION, from: "Siham's KPA".into(), platform: "GBA".into(), title: "Mother 3".into(),
            stem: "Mother 3".into(), file: "Mother 3.gba".into(), code: "A3UJ".into(), battery: true,
            rom_size: 5, shell: None, drawn_shell: None, label: 3, saves: vec![SaveFile { path: "mGBA/Mother 3.srm".into(), size: 4 }] }
    }

    #[test]
    fn an_offer_whose_stem_is_a_path_is_refused() {
        for stem in ["../../../Saves", "..", "Saves/mGBA", "a\\b", ".hidden", ""] {
            let bad = Offer { stem: stem.into(), ..offer() };
            assert!(bad.check().is_err(), "{stem:?} must be refused");
        }
        assert!(offer().check().is_ok());
    }

    #[test]
    fn a_cart_goes_whole_from_one_handheld_to_the_other() {
        let dir = std::env::temp_dir().join(format!("slot-share-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let rom = dir.join("out.gba");
        std::fs::write(&rom, b"GAME!").unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = mpsc::channel();
        let (decide, decisions) = mpsc::channel();
        let incoming = dir.join("in");
        let stop = AtomicBool::new(false);
        std::thread::scope(|s| {
            let incoming = &incoming;
            let stop = &stop;
            s.spawn(move || {
                let (stream, _) = listener.accept().unwrap();
                receive(stream, incoming, &tx, &decisions, stop).unwrap();
            });
            let (otx, orx) = mpsc::channel();
            let out = Outgoing { offer: offer(), label: Some(b"PNG".to_vec()), saves: vec![b"SAVE".to_vec()], rom: rom.clone() };
            s.spawn(move || {
                let stream = TcpStream::connect(addr).unwrap();
                send(stream, &out, &otx, &Cancel::new()).unwrap();
            });
            match rx.recv().unwrap() {
                InEvent::Offer(o, label) => { assert_eq!(o, offer()); assert_eq!(label.as_deref(), Some(&b"PNG"[..])); }
                other => panic!("{other:?}"),
            }
            decide.send(Decision { accept: true, want_rom: true }).unwrap();
            let done = rx.iter().find_map(|e| match e { InEvent::Done { dir, rom } => Some((dir, rom)), _ => None }).unwrap();
            assert_eq!(std::fs::read(done.1.unwrap()).unwrap(), b"GAME!");
            assert_eq!(std::fs::read(done.0.join("saves/mGBA/Mother 3.srm")).unwrap(), b"SAVE");
            assert!(orx.iter().any(|e| matches!(e, OutEvent::Done)));
        });
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nothing_from_the_network_lands_outside_its_folder() {
        let dir = Path::new("/tmp/x");
        assert!(inside(dir, "../etc/passwd").is_err());
        assert!(inside(dir, "/etc/passwd").is_err());
        assert!(inside(dir, "mGBA/a/b.srm").is_err());
        assert!(inside(dir, "mGBA/Game.srm").is_ok());
        assert!(plain_name("../x.gba").is_err());
        assert!(plain_name(".hidden").is_err());
        assert!(plain_name("Mother 3.gba").is_ok());
    }
}
