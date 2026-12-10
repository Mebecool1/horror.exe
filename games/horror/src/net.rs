//! Multiplayer over iroh. The host runs the game; friends move themselves and report where they
//! are (see `predict`), and get snapshots back. Reports are numbered and every update says how
//! many the host has used, so a friend can tell which of its button presses are still on the way.
//! Networking lives on its own thread and talks to the game through channels.

use crate::sim::{Event, MAX_PLAYERS, Report, Snapshot};
use iroh::endpoint::{Connection, RecvStream, SendStream, presets};
use iroh::{Endpoint, EndpointAddr, EndpointId};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

/// Bump the number when the messages change, so old and new builds refuse each other.
const ALPN: &[u8] = b"renderscythe/horror/6";
const MAX_MESSAGE: usize = 64 * 1024;
const FULL: &[u8] = b"full";

/// Sent from each friend to the host once per game tick. The number counts up, so the host can
/// say how far it has got and the friend can replay whatever is still on its way.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, Default, PartialEq)]
pub struct Control {
    pub seq: u32,
    pub report: Report,
}

/// Sent from the host to each friend.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Update {
    pub you: u8,
    pub players: u8,
    /// The last of this friend's controls the host has used. The snapshot already includes them.
    pub ack: u32,
    /// `None` while still in the lobby.
    pub snapshot: Option<Snapshot>,
    pub events: Vec<Event>,
    /// A custom map's number and layout, sent once so the friend can draw it.
    pub layout: Option<(u32, String)>,
}

pub enum HostEvent {
    Ready { code: String, local: EndpointAddr },
    Joined(u8, mpsc::Sender<Update>),
    Input(u8, Control),
    Left(u8),
    Failed(String),
}

pub enum ClientEvent {
    Update(Box<Update>),
    Lost(&'static str),
}

const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
pub const CODE_LENGTH: usize = 52;

/// The join code is the host's public key in base32, which the HUD font can show.
pub fn encode(id: EndpointId) -> String {
    let (mut bits, mut count, mut code) = (0u32, 0, String::new());
    for &byte in id.as_bytes() {
        bits = (bits << 8) | u32::from(byte);
        count += 8;
        while count >= 5 {
            count -= 5;
            code.push(ALPHABET[(bits >> count) as usize & 31].into());
        }
    }
    if count > 0 {
        code.push(ALPHABET[(bits << (5 - count)) as usize & 31].into());
    }
    code
}

/// Accepts lower case, and ignores spaces, dashes and line breaks.
pub fn decode(code: &str) -> Option<EndpointId> {
    let (mut bits, mut count, mut bytes) = (0u32, 0, Vec::new());
    let mut length = 0;
    for c in code.chars().filter(|c| !c.is_whitespace() && *c != '-') {
        let value = ALPHABET.iter().position(|&a| char::from(a) == c.to_ascii_uppercase())?;
        length += 1;
        bits = ((bits << 5) | value as u32) & 0xffff;
        count += 5;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8);
        }
    }
    if length != CODE_LENGTH {
        return None;
    }
    EndpointId::from_bytes(&bytes.try_into().ok()?).ok()
}

async fn write_message(send: &mut SendStream, value: &impl Serialize) -> Option<()> {
    let body = postcard::to_stdvec(value).ok()?;
    let length = u32::try_from(body.len()).ok()?;
    send.write_all(&length.to_le_bytes()).await.ok()?;
    send.write_all(&body).await.ok()
}

async fn read_message<T: DeserializeOwned>(recv: &mut RecvStream) -> Option<T> {
    let mut length = [0; 4];
    recv.read_exact(&mut length).await.ok()?;
    let length = u32::from_le_bytes(length) as usize;
    if length > MAX_MESSAGE {
        return None;
    }
    let mut body = vec![0; length];
    recv.read_exact(&mut body).await.ok()?;
    postcard::from_bytes(&body).ok()
}

/// `local` skips relays and discovery, for tests on one machine.
async fn bind(local: bool) -> Result<Endpoint, String> {
    let builder = if local {
        Endpoint::builder(presets::Minimal)
    } else {
        Endpoint::builder(presets::N0)
    };
    builder.alpns(vec![ALPN.to_vec()]).bind().await.map_err(|e| e.to_string())
}

/// The network thread. Dropping this closes the connections.
struct Worker {
    stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    fn spawn<F>(run: impl FnOnce(oneshot::Receiver<()>) -> F + Send + 'static) -> Self
    where
        F: Future<Output = ()>,
    {
        let (stop, stopped) = oneshot::channel();
        let thread = std::thread::spawn(move || {
            match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(runtime) => runtime.block_on(run(stopped)),
                Err(e) => eprintln!("could not start networking: {e}"),
            }
        });
        Worker { stop: Some(stop), thread: Some(thread) }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub struct Host {
    pub events: Receiver<HostEvent>,
    _worker: Worker,
}

impl Host {
    pub fn start(local: bool) -> Self {
        let (events, receiver) = channel();
        let worker = Worker::spawn(move |stopped| serve(local, events, stopped));
        Host { events: receiver, _worker: worker }
    }
}

async fn serve(local: bool, events: Sender<HostEvent>, mut stopped: oneshot::Receiver<()>) {
    let endpoint = tokio::select! {
        bound = bind(local) => bound,
        _ = &mut stopped => return,
    };
    let endpoint = match endpoint {
        Ok(endpoint) => endpoint,
        Err(e) => {
            let _ = events.send(HostEvent::Failed(e));
            return;
        }
    };
    let accept = async {
        if !local {
            // Wait until friends elsewhere can find us.
            if tokio::time::timeout(Duration::from_secs(20), endpoint.online()).await.is_err() {
                let _ = events.send(HostEvent::Failed("could not reach a relay".into()));
                return;
            }
        }
        let port = endpoint.bound_sockets().into_iter().find(SocketAddr::is_ipv4).map_or(0, |s| s.port());
        let local = EndpointAddr::new(endpoint.id())
            .with_ip_addr(SocketAddr::from((Ipv4Addr::LOCALHOST, port)));
        let _ = events.send(HostEvent::Ready { code: encode(endpoint.id()), local });
        // Slot 0 is the host.
        let taken = Arc::new(Mutex::new([false; MAX_PLAYERS]));
        while let Some(incoming) = endpoint.accept().await {
            let (events, taken) = (events.clone(), taken.clone());
            tokio::spawn(async move {
                let Ok(connection) = incoming.await else { return };
                let slot = {
                    let mut taken = taken.lock().unwrap_or_else(|e| e.into_inner());
                    let free = (1..MAX_PLAYERS).find(|&i| !taken[i]);
                    if let Some(i) = free {
                        taken[i] = true;
                    }
                    free
                };
                let Some(slot) = slot else {
                    connection.close(1u32.into(), FULL);
                    return;
                };
                serve_friend(&connection, slot as u8, &events).await;
                connection.close(0u32.into(), b"bye");
                taken.lock().unwrap_or_else(|e| e.into_inner())[slot] = false;
            });
        }
    };
    tokio::select! {
        _ = accept => {}
        _ = &mut stopped => {}
    }
    let _ = tokio::time::timeout(Duration::from_secs(1), endpoint.close()).await;
}

async fn serve_friend(connection: &Connection, slot: u8, events: &Sender<HostEvent>) {
    let opened = tokio::time::timeout(Duration::from_secs(10), connection.accept_bi()).await;
    let Ok(Ok((mut send, mut recv))) = opened else { return };
    let (updates, mut outgoing) = mpsc::channel::<Update>(4);
    if events.send(HostEvent::Joined(slot, updates)).is_err() {
        return;
    }
    let write = async {
        while let Some(update) = outgoing.recv().await {
            if write_message(&mut send, &update).await.is_none() {
                break;
            }
        }
    };
    let read = async {
        while let Some(control) = read_message::<Control>(&mut recv).await {
            if events.send(HostEvent::Input(slot, control)).is_err() {
                break;
            }
        }
    };
    tokio::select! {
        _ = write => {}
        _ = read => {}
    }
    let _ = events.send(HostEvent::Left(slot));
}

pub struct Client {
    pub events: Receiver<ClientEvent>,
    controls: mpsc::UnboundedSender<Control>,
    _worker: Worker,
}

impl Client {
    pub fn connect(host: impl Into<EndpointAddr>, local: bool) -> Self {
        let host = host.into();
        let (events, receiver) = channel();
        let (controls, queued) = mpsc::unbounded_channel();
        let worker = Worker::spawn(move |stopped| join(host, local, events, queued, stopped));
        Client { events: receiver, controls, _worker: worker }
    }

    /// Call once per game tick. Every one is sent, in order.
    pub fn send(&self, control: Control) {
        let _ = self.controls.send(control);
    }
}

/// If the line stalls, controls pile up. Past this many, only the newest are worth sending.
const MAX_QUEUED: usize = 8;

async fn join(
    host: EndpointAddr,
    local: bool,
    events: Sender<ClientEvent>,
    mut queued: mpsc::UnboundedReceiver<Control>,
    mut stopped: oneshot::Receiver<()>,
) {
    let endpoint = tokio::select! {
        bound = bind(local) => bound,
        _ = &mut stopped => return,
    };
    let Ok(endpoint) = endpoint else {
        let _ = events.send(ClientEvent::Lost("NO NETWORK"));
        return;
    };
    let play = async {
        let connecting = endpoint.connect(host, ALPN);
        let connection = match tokio::time::timeout(Duration::from_secs(25), connecting).await {
            Ok(Ok(connection)) => connection,
            _ => return "COULD NOT CONNECT",
        };
        let Ok((mut send, mut recv)) = connection.open_bi().await else {
            return "COULD NOT CONNECT";
        };
        let write = async {
            // The first write is what tells the host the stream exists.
            if write_message(&mut send, &Control::default()).await.is_none() {
                return;
            }
            let mut batch = Vec::new();
            while queued.recv_many(&mut batch, 256).await > 0 {
                let stale = batch.len().saturating_sub(MAX_QUEUED);
                batch.drain(..stale);
                for control in batch.drain(..) {
                    if write_message(&mut send, &control).await.is_none() {
                        return;
                    }
                }
            }
        };
        let read = async {
            while let Some(update) = read_message::<Update>(&mut recv).await {
                if events.send(ClientEvent::Update(Box::new(update))).is_err() {
                    break;
                }
            }
        };
        tokio::select! {
            _ = write => {}
            _ = read => {}
        }
        // Give the reason for closing a moment to arrive.
        let reason = tokio::time::timeout(Duration::from_secs(1), connection.closed()).await;
        match reason {
            Ok(iroh::endpoint::ConnectionError::ApplicationClosed(c)) if c.reason.as_ref() == FULL => {
                "GAME IS FULL"
            }
            _ => "CONNECTION LOST",
        }
    };
    tokio::select! {
        reason = play => { let _ = events.send(ClientEvent::Lost(reason)); }
        _ = &mut stopped => {}
    }
    let _ = tokio::time::timeout(Duration::from_secs(1), endpoint.close()).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn wait<T, E>(events: &Receiver<E>, mut pick: impl FnMut(E) -> Option<T>) -> T {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if let Some(found) = pick(events.recv_timeout(left).expect("timed out")) {
                return found;
            }
        }
    }

    #[test]
    fn codes_round_trip_and_reject_junk() {
        let id = iroh::SecretKey::from_bytes(&[7; 32]).public();
        let code = encode(id);
        assert_eq!(code.len(), CODE_LENGTH);
        assert_eq!(decode(&code), Some(id));
        assert_eq!(decode(&format!(" {} \n", code.to_lowercase())), Some(id));
        assert_eq!(decode(&code[1..]), None);
        assert_eq!(decode("HELLO"), None);
    }

    /// Real iroh connections over loopback: three friends fit, a fourth does not.
    #[test]
    fn three_friends_join_and_a_fourth_is_refused() {
        let host = Host::start(true);
        let address = wait(&host.events, |e| match e {
            HostEvent::Ready { local, .. } => Some(local),
            _ => None,
        });
        let mut friends = Vec::new();
        let mut slots = Vec::new();
        for _ in 0..3 {
            let friend = Client::connect(address.clone(), true);
            let (slot, updates) = wait(&host.events, |e| match e {
                HostEvent::Joined(slot, updates) => Some((slot, updates)),
                _ => None,
            });
            let hello = Update { you: slot, players: 2, ack: 0, snapshot: None, events: vec![Event::Key], layout: None };
            updates.blocking_send(hello).unwrap();
            let got = wait(&friend.events, |e| match e {
                ClientEvent::Update(u) => Some(u),
                ClientEvent::Lost(why) => panic!("{why}"),
            });
            assert_eq!((got.you, got.events.len()), (slot, 1));
            slots.push(slot);
            friends.push((friend, updates));
        }
        assert_eq!(slots, [1, 2, 3]);

        let control = Control { seq: 7, report: Report { shots: 5, ..Report::default() } };
        friends[0].0.send(control);
        wait(&host.events, |e| matches!(e, HostEvent::Input(1, c) if c == control).then_some(()));

        let extra = Client::connect(address.clone(), true);
        let why = wait(&extra.events, |e| match e {
            ClientEvent::Lost(why) => Some(why),
            ClientEvent::Update(_) => None,
        });
        assert_eq!(why, "GAME IS FULL");

        // Leaving frees the slot.
        drop(friends.remove(0));
        wait(&host.events, |e| matches!(e, HostEvent::Left(1)).then_some(()));
    }
}
