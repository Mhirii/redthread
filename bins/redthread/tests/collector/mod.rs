//! Just enough of an OTLP collector: it accepts every export and keeps the raw bytes.
//! Protobuf writes text as it is, so the tests can search them.
#![allow(clippy::unwrap_used, reason = "test helpers")]

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

// HTTP/2 frame types and flags, RFC 9113.
const DATA: u8 = 0;
const HEADERS: u8 = 1;
const SETTINGS: u8 = 4;
const PING: u8 = 6;
const WINDOW_UPDATE: u8 = 8;
const ACK: u8 = 1;
const END_STREAM: u8 = 1;
const END_HEADERS: u8 = 4;

pub struct Collector {
    pub address: SocketAddr,
    received: Arc<Mutex<Vec<u8>>>,
}

impl Collector {
    pub async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let received = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&received);
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(serve(stream, Arc::clone(&kept)));
            }
        });
        Self { address, received }
    }

    pub fn received(&self) -> String {
        String::from_utf8_lossy(&self.received.lock().unwrap()).into_owned()
    }
}

fn frame(kind: u8, flags: u8, stream: u32, payload: &[u8]) -> Vec<u8> {
    let length = u32::try_from(payload.len()).unwrap().to_be_bytes();
    let mut frame = length[1..].to_vec();
    frame.extend([kind, flags]);
    frame.extend(stream.to_be_bytes());
    frame.extend(payload);
    frame
}

/// One header, not compressed.
fn header(name: &str, value: &str) -> Vec<u8> {
    let mut header = vec![0];
    for text in [name, value] {
        header.push(u8::try_from(text.len()).unwrap());
        header.extend(text.as_bytes());
    }
    header
}

/// A gRPC success: headers, one empty message, then the status.
fn accepted(stream: u32) -> Vec<u8> {
    // 0x88 is `:status: 200`.
    let headers = [vec![0x88], header("content-type", "application/grpc")].concat();
    [
        frame(HEADERS, END_HEADERS, stream, &headers),
        frame(DATA, 0, stream, &[0; 5]),
        frame(
            HEADERS,
            END_HEADERS | END_STREAM,
            stream,
            &header("grpc-status", "0"),
        ),
    ]
    .concat()
}

async fn serve(mut stream: TcpStream, kept: Arc<Mutex<Vec<u8>>>) -> std::io::Result<()> {
    let mut preface = [0; 24];
    stream.read_exact(&mut preface).await?;
    // No header compression table, and large windows so nobody waits for more room.
    let settings = [0, 4, 0x3f, 0xff, 0xff, 0xff];
    stream.write_all(&frame(SETTINGS, 0, 0, &settings)).await?;
    let window = 0x3fff_0000_u32.to_be_bytes();
    stream
        .write_all(&frame(WINDOW_UPDATE, 0, 0, &window))
        .await?;
    loop {
        let mut head = [0; 9];
        stream.read_exact(&mut head).await?;
        let [a, b, c, kind, flags, stream_id @ ..] = head;
        let mut payload = vec![0; u32::from_be_bytes([0, a, b, c]) as usize];
        stream.read_exact(&mut payload).await?;
        match kind {
            SETTINGS if flags & ACK == 0 => {
                stream.write_all(&frame(SETTINGS, ACK, 0, &[])).await?;
            }
            PING if flags & ACK == 0 => {
                stream.write_all(&frame(PING, ACK, 0, &payload)).await?;
            }
            DATA | HEADERS => {
                kept.lock().unwrap().extend(&payload);
                if flags & END_STREAM != 0 {
                    let id = u32::from_be_bytes(stream_id);
                    stream.write_all(&accepted(id)).await?;
                }
            }
            _ => {}
        }
    }
}
