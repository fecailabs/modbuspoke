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
mod tests;
