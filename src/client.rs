use crate::codes::FunctionCode;
use crate::exceptions::Exception;
use crate::mbap::{FrameError, Header, HEADER_LEN, PROTOCOL_ID};
use crate::pdu::{self, PduError, Response};
use std::fmt;
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

pub const FIRST_TRANSACTION_ID: u16 = 1;

#[derive(Debug)]
pub enum ClientError {
    Resolve(String),
    Connect(std::io::Error),
    Io(std::io::Error),
    Timeout,
    Closed,
    Protocol(String),
    TransactionMismatch { sent: u16, got: u16 },
    ProtocolIdMismatch { got: u16 },
    UnitMismatch { sent: u8, got: u8 },
    Pdu(PduError),
    Exception(Exception),
    EchoMismatch { sent: (u16, u16), got: (u16, u16) },
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ClientError::Resolve(target) => write!(f, "cannot resolve {target}"),
            ClientError::Connect(e) => write!(f, "connect failed: {e}"),
            ClientError::Io(e) => write!(f, "io error: {e}"),
            ClientError::Timeout => write!(f, "timed out waiting for response"),
            ClientError::Closed => write!(f, "connection closed before a full response"),
            ClientError::Protocol(detail) => write!(f, "protocol violation: {detail}"),
            ClientError::TransactionMismatch { sent, got } => {
                write!(f, "transaction id mismatch: sent {sent}, got {got}")
            }
            ClientError::ProtocolIdMismatch { got } => {
                write!(f, "response protocol id must be 0, got {got}")
            }
            ClientError::UnitMismatch { sent, got } => {
                write!(f, "unit id mismatch: sent {sent}, got {got}")
            }
            ClientError::Pdu(e) => write!(f, "{e}"),
            ClientError::Exception(e) => write!(f, "exception {:02x} ({})", e.code, e.label()),
            ClientError::EchoMismatch { sent, got } => {
                write!(f, "echo mismatch: sent {}, got {}", pair(*sent), pair(*got))
            }
        }
    }
}

fn pair(values: (u16, u16)) -> String {
    format!("{}={}", values.0, values.1)
}

impl From<PduError> for ClientError {
    fn from(e: PduError) -> ClientError {
        ClientError::Pdu(e)
    }
}

#[derive(Debug)]
pub struct Client {
    stream: TcpStream,
    unit_id: u8,
    timeout: Duration,
    next_tid: u16,
}

impl Client {
    pub fn connect(
        host: &str,
        port: u16,
        timeout: Duration,
        unit_id: u8,
    ) -> Result<Client, ClientError> {
        let target = format!("{host}:{port}");
        let address: SocketAddr = (host, port)
            .to_socket_addrs()
            .map_err(|e| ClientError::Resolve(format!("{target}: {e}")))?
            .next()
            .ok_or_else(|| ClientError::Resolve(format!("{target}: no address found")))?;
        let stream = TcpStream::connect_timeout(&address, timeout).map_err(ClientError::Connect)?;
        stream
            .set_read_timeout(Some(timeout))
            .map_err(ClientError::Io)?;
        stream
            .set_write_timeout(Some(timeout))
            .map_err(ClientError::Io)?;
        stream.set_nodelay(true).map_err(ClientError::Io)?;
        Ok(Client {
            stream,
            unit_id,
            timeout,
            next_tid: FIRST_TRANSACTION_ID,
        })
    }

    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    fn take_tid(&mut self) -> u16 {
        let tid = self.next_tid;
        self.next_tid = self.next_tid.wrapping_add(1);
        tid
    }

    fn read_exact(&mut self, buffer: &mut [u8]) -> Result<(), ClientError> {
        self.stream.read_exact(buffer).map_err(map_io)
    }

    pub fn transact(&mut self, request: &[u8]) -> Result<Vec<u8>, ClientError> {
        let tid = self.take_tid();
        let mut frame = Vec::with_capacity(HEADER_LEN + request.len());
        frame.extend_from_slice(&Header::new(tid, self.unit_id, request.len()).encode());
        frame.extend_from_slice(request);
        self.stream.write_all(&frame).map_err(map_io)?;
        let mut head = [0u8; HEADER_LEN];
        self.read_exact(&mut head)?;
        let header = Header::decode(&head).map_err(|e| ClientError::Protocol(e.to_string()))?;
        verify_header(&header, tid, self.unit_id)?;
        let body_len = header.length as usize - 1;
        if body_len == 0 {
            return Err(ClientError::Protocol("empty response pdu".to_string()));
        }
        let mut body = vec![0u8; body_len];
        self.read_exact(&mut body)?;
        Ok(body)
    }

    pub fn raw_transact(&mut self, frame: &[u8]) -> Result<Vec<u8>, ClientError> {
        if frame.len() < HEADER_LEN {
            return Err(ClientError::Protocol(
                "frame shorter than an mbap header".to_string(),
            ));
        }
        self.stream.write_all(frame).map_err(map_io)?;
        let mut head = [0u8; HEADER_LEN];
        self.read_exact(&mut head)?;
        let header =
            Header::decode(&head).map_err(|e: FrameError| ClientError::Protocol(e.to_string()))?;
        let body_len = header.length as usize - 1;
        if body_len == 0 {
            return Err(ClientError::Protocol("empty response pdu".to_string()));
        }
        let mut body = vec![0u8; body_len];
        self.read_exact(&mut body)?;
        let mut response = Vec::with_capacity(HEADER_LEN + body.len());
        response.extend_from_slice(&head);
        response.extend_from_slice(&body);
        Ok(response)
    }

    fn round_trip(&mut self, request: &[u8]) -> Result<Response, ClientError> {
        let body = self.transact(request)?;
        match pdu::parse_response(&body)? {
            Response::Exception(e) => Err(ClientError::Exception(e)),
            response => Ok(response),
        }
    }

    fn expect(response: Response, want: &str) -> Result<Response, ClientError> {
        if response.kind() == want {
            Ok(response)
        } else {
            Err(ClientError::Protocol(format!(
                "expected {want} response, got {}",
                response.kind()
            )))
        }
    }

    pub fn read_bits(
        &mut self,
        fc: FunctionCode,
        start: u16,
        count: u16,
    ) -> Result<Vec<bool>, ClientError> {
        let request = pdu::read_request(fc, start, count)?;
        match Self::expect(self.round_trip(&request)?, "bits")? {
            Response::Bits(mut bits) => {
                bits.truncate(count as usize);
                Ok(bits)
            }
            _ => unreachable!("expect guarantees bits"),
        }
    }

    pub fn read_registers(
        &mut self,
        fc: FunctionCode,
        start: u16,
        count: u16,
    ) -> Result<Vec<u16>, ClientError> {
        let request = pdu::read_request(fc, start, count)?;
        match Self::expect(self.round_trip(&request)?, "registers")? {
            Response::Registers(values) => Ok(values),
            _ => unreachable!("expect guarantees registers"),
        }
    }

    pub fn write_single_coil(&mut self, address: u16, on: bool) -> Result<(), ClientError> {
        let request = pdu::write_single_coil_request(address, on);
        let expected = (address, if on { pdu::COIL_ON } else { pdu::COIL_OFF });
        match Self::expect(self.round_trip(&request)?, "single write")? {
            Response::WriteSingle { address, value } => {
                verify_echo(expected, (address, value))?;
                Ok(())
            }
            _ => unreachable!("expect guarantees single write"),
        }
    }

    pub fn write_single_register(&mut self, address: u16, value: u16) -> Result<(), ClientError> {
        let request = pdu::write_single_register_request(address, value);
        match Self::expect(self.round_trip(&request)?, "single write")? {
            Response::WriteSingle { address, value } => {
                verify_echo((address, value), (address, value))?;
                Ok(())
            }
            _ => unreachable!("expect guarantees single write"),
        }
    }

    pub fn write_multiple_coils(&mut self, address: u16, bits: &[bool]) -> Result<(), ClientError> {
        let request = pdu::write_multiple_coils_request(address, bits)?;
        match Self::expect(self.round_trip(&request)?, "multiple write")? {
            Response::WriteMultiple { address, quantity } => {
                verify_echo((address, bits.len() as u16), (address, quantity))?;
                Ok(())
            }
            _ => unreachable!("expect guarantees multiple write"),
        }
    }

    pub fn write_multiple_registers(
        &mut self,
        address: u16,
        values: &[u16],
    ) -> Result<(), ClientError> {
        let request = pdu::write_multiple_registers_request(address, values)?;
        match Self::expect(self.round_trip(&request)?, "multiple write")? {
            Response::WriteMultiple { address, quantity } => {
                verify_echo((address, values.len() as u16), (address, quantity))?;
                Ok(())
            }
            _ => unreachable!("expect guarantees multiple write"),
        }
    }
}

fn verify_echo(expected: (u16, u16), got: (u16, u16)) -> Result<(), ClientError> {
    if expected == got {
        Ok(())
    } else {
        Err(ClientError::EchoMismatch {
            sent: expected,
            got,
        })
    }
}

fn verify_header(header: &Header, tid: u16, unit: u8) -> Result<(), ClientError> {
    if header.transaction_id != tid {
        return Err(ClientError::TransactionMismatch {
            sent: tid,
            got: header.transaction_id,
        });
    }
    if header.protocol_id != PROTOCOL_ID {
        return Err(ClientError::ProtocolIdMismatch {
            got: header.protocol_id,
        });
    }
    if header.unit_id != unit {
        return Err(ClientError::UnitMismatch {
            sent: unit,
            got: header.unit_id,
        });
    }
    Ok(())
}

fn map_io(e: std::io::Error) -> ClientError {
    match e.kind() {
        ErrorKind::WouldBlock | ErrorKind::TimedOut => ClientError::Timeout,
        ErrorKind::UnexpectedEof => ClientError::Closed,
        _ => ClientError::Io(e),
    }
}

#[cfg(test)]
mod tests {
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
}
