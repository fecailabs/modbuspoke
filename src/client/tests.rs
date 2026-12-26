use super::*;
use crate::fakesrv::{self, FakeServer, Rule};
use std::time::Instant;

fn connect_client(port: u16, unit: u8, timeout: u64) -> Client {
    Client::connect("127.0.0.1", port, Duration::from_millis(timeout), unit).expect("connect")
}

#[test]
fn read_flow_returns_exact_values() {
    let server = FakeServer::single(
        1,
        Rule::Frame(fakesrv::regs_reply(1, 1, &[0x1234, 0xABCD, 0x0001])),
    );
    let mut client = connect_client(server.port(), 1, 1000);
    let values = client
        .read_registers(FunctionCode::ReadHoldingRegisters, 0, 3)
        .expect("read");
    assert_eq!(values, vec![0x1234, 0xABCD, 0x0001]);
}

#[test]
fn coil_read_trims_to_requested_count() {
    let server = FakeServer::single(1, Rule::Frame(fakesrv::bits_reply(1, 1, &[0xCB, 0x6B])));
    let mut client = connect_client(server.port(), 1, 1000);
    let bits = client
        .read_bits(FunctionCode::ReadCoils, 0, 10)
        .expect("read");
    assert_eq!(
        bits,
        vec![true, true, false, true, false, false, true, true, true, true]
    );
}

#[test]
fn write_single_register_roundtrip_echoes() {
    let echo = pdu::write_single_register_request(4, 1234);
    let server = FakeServer::single(1, Rule::Frame(fakesrv::frame(1, 1, &echo)));
    let mut client = connect_client(server.port(), 1, 1000);
    assert!(client.write_single_register(4, 1234).is_ok());
}

#[test]
fn write_single_coil_echo_is_verified() {
    let echo = pdu::write_single_coil_request(4, true);
    let server = FakeServer::single(1, Rule::Frame(fakesrv::frame(1, 1, &echo)));
    let mut client = connect_client(server.port(), 1, 1000);
    assert!(client.write_single_coil(4, true).is_ok());
    let wrong = fakesrv::frame(1, 1, &[0x05, 0x00, 0x04, 0x00, 0x00]);
    let server = FakeServer::single(1, Rule::Frame(wrong));
    let mut client = connect_client(server.port(), 1, 1000);
    assert!(client.write_single_coil(4, true).is_err());
}

#[test]
fn transaction_ids_increment_per_request() {
    let server = FakeServer::single(1, Rule::Frame(fakesrv::regs_reply(0, 1, &[7])));
    let mut client = connect_client(server.port(), 1, 1000);
    for _ in 0..3 {
        client
            .read_registers(FunctionCode::ReadHoldingRegisters, 0, 1)
            .expect("read");
    }
    assert_eq!(server.tids(), vec![1, 2, 3]);
}

#[test]
fn transaction_mismatch_is_detected() {
    let stray = fakesrv::regs_reply(0x9999, 1, &[1]);
    let server = FakeServer::single(1, Rule::FrameRaw(stray));
    let mut client = connect_client(server.port(), 1, 1000);
    match client.read_registers(FunctionCode::ReadHoldingRegisters, 0, 1) {
        Err(ClientError::TransactionMismatch { sent, got }) => {
            assert_eq!((sent, got), (1, 0x9999));
        }
        other => panic!("expected transaction mismatch, got {other:?}"),
    }
}

#[test]
fn exception_responses_surface_labeled() {
    let server = FakeServer::single(1, Rule::Frame(fakesrv::exception_reply(1, 1, 3, 2)));
    let mut client = connect_client(server.port(), 1, 1000);
    match client.read_registers(FunctionCode::ReadHoldingRegisters, 0, 1) {
        Err(ClientError::Exception(e)) => {
            assert_eq!((e.function, e.code), (3, 2));
            assert_eq!(e.label(), "Illegal Data Address");
            assert_eq!(
                ClientError::Exception(e).to_string(),
                "exception 02 (Illegal Data Address)"
            );
        }
        other => panic!("expected exception, got {other:?}"),
    }
}

#[test]
fn unresponsive_unit_times_out_quickly() {
    let server = FakeServer::single(1, Rule::Hang);
    let mut client = connect_client(server.port(), 1, 200);
    let started = Instant::now();
    match client.read_registers(FunctionCode::ReadHoldingRegisters, 0, 1) {
        Err(ClientError::Timeout) => {}
        other => panic!("expected timeout, got {other:?}"),
    }
    assert!(started.elapsed() < Duration::from_millis(1500));
}

#[test]
fn closed_connection_maps_to_closed() {
    let server = FakeServer::single(1, Rule::Close);
    let mut client = connect_client(server.port(), 1, 1000);
    assert!(matches!(
        client.read_registers(FunctionCode::ReadHoldingRegisters, 0, 1),
        Err(ClientError::Closed)
    ));
}

#[test]
fn raw_transact_roundtrips_exact_bytes() {
    let response = fakesrv::regs_reply(9, 1, &[0x1234]);
    let server = FakeServer::single(1, Rule::FrameRaw(response.clone()));
    let mut client = connect_client(server.port(), 1, 1000);
    let request = fakesrv::frame(9, 1, &[0x03, 0x00, 0x00, 0x00, 0x01]);
    let got = client.raw_transact(&request).expect("raw");
    assert_eq!(got, response);
}

#[test]
fn refused_connection_reports_connect_error() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    drop(listener);
    let err =
        Client::connect("127.0.0.1", port, Duration::from_millis(500), 1).expect_err("refused");
    assert!(matches!(err, ClientError::Connect(_)));
    assert_eq!(
        ClientError::Timeout.to_string(),
        "timed out waiting for response"
    );
}
