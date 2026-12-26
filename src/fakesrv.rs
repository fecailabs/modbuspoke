#![allow(dead_code)]

use crate::mbap::{Header, HEADER_LEN, MAX_LENGTH};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

pub enum Rule {
    Frame(Vec<u8>),
    FrameRaw(Vec<u8>),
    Close,
    Hang,
}

pub struct FakeServer {
    addr: SocketAddr,
    tids: Arc<Mutex<Vec<u16>>>,
}

impl FakeServer {
    pub fn start(default: Rule, per_unit: HashMap<u8, Rule>) -> FakeServer {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind fake server");
        let addr = listener.local_addr().expect("local addr");
        let tids = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&tids);
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                while let Some(request) = read_frame(&mut stream) {
                    let transaction_id = u16::from_be_bytes([request[0], request[1]]);
                    let unit_id = request[6];
                    recorded.lock().expect("lock tids").push(transaction_id);
                    let rule = per_unit.get(&unit_id).unwrap_or(&default);
                    let patch_tid = matches!(rule, Rule::Frame(_));
                    match rule {
                        Rule::Frame(reply) | Rule::FrameRaw(reply) => {
                            let mut bytes = reply.clone();
                            if patch_tid {
                                bytes[0] = request[0];
                                bytes[1] = request[1];
                            }
                            let _ = stream.write_all(&bytes);
                        }
                        Rule::Close => break,
                        Rule::Hang => hang(&mut stream),
                    }
                }
            }
        });
        FakeServer { addr, tids }
    }

    pub fn single(unit: u8, rule: Rule) -> FakeServer {
        FakeServer::start(Rule::Close, HashMap::from([(unit, rule)]))
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    pub fn tids(&self) -> Vec<u16> {
        self.tids.lock().expect("lock tids").clone()
    }
}

fn hang(stream: &mut TcpStream) {
    let mut buffer = [0u8; 64];
    loop {
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            _ => {}
        }
    }
}

fn read_frame(stream: &mut TcpStream) -> Option<Vec<u8>> {
    let mut head = [0u8; HEADER_LEN];
    stream.read_exact(&mut head).ok()?;
    let length = u16::from_be_bytes([head[4], head[5]]);
    if !(2..=MAX_LENGTH).contains(&length) {
        return None;
    }
    let mut frame = head.to_vec();
    let mut body = vec![0u8; length as usize - 1];
    stream.read_exact(&mut body).ok()?;
    frame.extend_from_slice(&body);
    Some(frame)
}

pub fn frame(transaction_id: u16, unit: u8, pdu: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER_LEN + pdu.len());
    out.extend_from_slice(&Header::new(transaction_id, unit, pdu.len()).encode());
    out.extend_from_slice(pdu);
    out
}

pub fn regs_reply(transaction_id: u16, unit: u8, values: &[u16]) -> Vec<u8> {
    let mut pdu = vec![
        crate::codes::READ_HOLDING_REGISTERS_ID,
        (values.len() * 2) as u8,
    ];
    for value in values {
        pdu.extend_from_slice(&value.to_be_bytes());
    }
    frame(transaction_id, unit, &pdu)
}

pub fn bits_reply(transaction_id: u16, unit: u8, data: &[u8]) -> Vec<u8> {
    let mut pdu = vec![crate::codes::READ_COILS_ID, data.len() as u8];
    pdu.extend_from_slice(data);
    frame(transaction_id, unit, &pdu)
}

pub fn exception_reply(transaction_id: u16, unit: u8, function: u8, code: u8) -> Vec<u8> {
    frame(transaction_id, unit, &[function | 0x80, code])
}
