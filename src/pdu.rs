use std::fmt;

use crate::codes::{
    FunctionCode, WRITE_MULTIPLE_COILS_ID, WRITE_MULTIPLE_REGISTERS_ID, WRITE_SINGLE_COIL_ID,
    WRITE_SINGLE_REGISTER_ID,
};
use crate::exceptions::Exception;

pub const COIL_ON: u16 = 0xFF00;
pub const COIL_OFF: u16 = 0x0000;
pub const MAX_WRITE_BITS: u16 = 1968;
pub const MAX_WRITE_REGISTERS: u16 = 123;

pub fn pack_bits(bits: &[bool]) -> Vec<u8> {
    let mut out = vec![0u8; bits.len().div_ceil(8)];
    for (index, bit) in bits.iter().enumerate() {
        if *bit {
            out[index / 8] |= 1 << (index % 8);
        }
    }
    out
}

pub fn unpack_bits(bytes: &[u8], wanted: usize) -> Vec<bool> {
    let mut bits = Vec::with_capacity(bytes.len() * 8);
    for byte in bytes {
        for shift in 0..8 {
            bits.push((byte >> shift) & 1 == 1);
        }
    }
    bits.truncate(wanted.min(bits.len()));
    bits
}

pub fn read_request(fc: FunctionCode, start: u16, count: u16) -> Result<Vec<u8>, PduError> {
    let max = fc.max_read_count();
    if count < 1 || count > max {
        return Err(PduError::CountOutOfRange {
            fc: fc.id(),
            count,
            max,
        });
    }
    let mut pdu = Vec::with_capacity(5);
    pdu.push(fc.id());
    pdu.extend_from_slice(&start.to_be_bytes());
    pdu.extend_from_slice(&count.to_be_bytes());
    Ok(pdu)
}

pub fn write_single_coil_request(address: u16, on: bool) -> Vec<u8> {
    let mut pdu = Vec::with_capacity(5);
    pdu.push(WRITE_SINGLE_COIL_ID);
    pdu.extend_from_slice(&address.to_be_bytes());
    pdu.extend_from_slice(&(if on { COIL_ON } else { COIL_OFF }).to_be_bytes());
    pdu
}

pub fn write_single_register_request(address: u16, value: u16) -> Vec<u8> {
    let mut pdu = Vec::with_capacity(5);
    pdu.push(WRITE_SINGLE_REGISTER_ID);
    pdu.extend_from_slice(&address.to_be_bytes());
    pdu.extend_from_slice(&value.to_be_bytes());
    pdu
}

pub fn write_multiple_coils_request(address: u16, bits: &[bool]) -> Result<Vec<u8>, PduError> {
    if bits.is_empty() || bits.len() > MAX_WRITE_BITS as usize {
        return Err(PduError::CountOutOfRange {
            fc: WRITE_MULTIPLE_COILS_ID,
            count: bits.len() as u16,
            max: MAX_WRITE_BITS,
        });
    }
    let packed = pack_bits(bits);
    let mut pdu = Vec::with_capacity(6 + packed.len());
    pdu.push(WRITE_MULTIPLE_COILS_ID);
    pdu.extend_from_slice(&address.to_be_bytes());
    pdu.extend_from_slice(&(bits.len() as u16).to_be_bytes());
    pdu.push(packed.len() as u8);
    pdu.extend_from_slice(&packed);
    Ok(pdu)
}

pub fn write_multiple_registers_request(address: u16, values: &[u16]) -> Result<Vec<u8>, PduError> {
    if values.is_empty() || values.len() > MAX_WRITE_REGISTERS as usize {
        return Err(PduError::CountOutOfRange {
            fc: WRITE_MULTIPLE_REGISTERS_ID,
            count: values.len() as u16,
            max: MAX_WRITE_REGISTERS,
        });
    }
    let mut pdu = Vec::with_capacity(6 + values.len() * 2);
    pdu.push(WRITE_MULTIPLE_REGISTERS_ID);
    pdu.extend_from_slice(&address.to_be_bytes());
    pdu.extend_from_slice(&(values.len() as u16).to_be_bytes());
    pdu.push((values.len() * 2) as u8);
    for value in values {
        pdu.extend_from_slice(&value.to_be_bytes());
    }
    Ok(pdu)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Response {
    Bits(Vec<bool>),
    Registers(Vec<u16>),
    WriteSingle { address: u16, value: u16 },
    WriteMultiple { address: u16, quantity: u16 },
    Exception(Exception),
}

impl Response {
    pub fn kind(&self) -> &'static str {
        match self {
            Response::Bits(_) => "bits",
            Response::Registers(_) => "registers",
            Response::WriteSingle { .. } => "single write",
            Response::WriteMultiple { .. } => "multiple write",
            Response::Exception(_) => "exception",
        }
    }
}

pub fn parse_response(pdu: &[u8]) -> Result<Response, PduError> {
    let Some((&function, rest)) = pdu.split_first() else {
        return Err(PduError::ShortPdu);
    };
    if function & 0x80 != 0 {
        let Some((&code, extra)) = rest.split_first() else {
            return Err(PduError::ShortPdu);
        };
        if !extra.is_empty() {
            return Err(PduError::TrailingBytes(extra.len()));
        }
        return Ok(Response::Exception(Exception {
            function: function & 0x7F,
            code,
        }));
    }
    let Some(fc) = FunctionCode::from_id(function) else {
        return Err(PduError::UnknownFunction(function));
    };
    match fc {
        FunctionCode::ReadCoils | FunctionCode::ReadDiscreteInputs => {
            let (byte_count, data) = byte_count(rest)?;
            Ok(Response::Bits(unpack_bits(data, byte_count * 8)))
        }
        FunctionCode::ReadHoldingRegisters | FunctionCode::ReadInputRegisters => {
            let (byte_count, data) = byte_count(rest)?;
            if byte_count % 2 != 0 {
                return Err(PduError::OddRegisterBytes(byte_count));
            }
            let values = data
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_be_bytes(*pair))
                .collect();
            Ok(Response::Registers(values))
        }
        FunctionCode::WriteSingleCoil | FunctionCode::WriteSingleRegister => {
            if rest.len() != 4 {
                return Err(PduError::BodyLength(rest.len()));
            }
            let address = u16::from_be_bytes([rest[0], rest[1]]);
            let value = u16::from_be_bytes([rest[2], rest[3]]);
            if fc == FunctionCode::WriteSingleCoil && value != COIL_ON && value != COIL_OFF {
                return Err(PduError::BadCoilValue(value));
            }
            Ok(Response::WriteSingle { address, value })
        }
        FunctionCode::WriteMultipleCoils | FunctionCode::WriteMultipleRegisters => {
            if rest.len() != 4 {
                return Err(PduError::BodyLength(rest.len()));
            }
            Ok(Response::WriteMultiple {
                address: u16::from_be_bytes([rest[0], rest[1]]),
                quantity: u16::from_be_bytes([rest[2], rest[3]]),
            })
        }
    }
}

fn byte_count(rest: &[u8]) -> Result<(usize, &[u8]), PduError> {
    let Some((&count, data)) = rest.split_first() else {
        return Err(PduError::ShortPdu);
    };
    if count as usize != data.len() {
        return Err(PduError::BadByteCount {
            declared: count as usize,
            got: data.len(),
        });
    }
    Ok((count as usize, data))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PduError {
    ShortPdu,
    TrailingBytes(usize),
    UnknownFunction(u8),
    CountOutOfRange { fc: u8, count: u16, max: u16 },
    BadByteCount { declared: usize, got: usize },
    OddRegisterBytes(usize),
    BadCoilValue(u16),
    BodyLength(usize),
}

impl fmt::Display for PduError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PduError::ShortPdu => write!(f, "pdu too short for its function code"),
            PduError::TrailingBytes(n) => write!(f, "{n} trailing bytes after exception pdu"),
            PduError::UnknownFunction(fc) => write!(f, "unsupported function code {fc}"),
            PduError::CountOutOfRange { fc, count, max } => {
                write!(f, "function {fc} count {count} outside 1..={max}")
            }
            PduError::BadByteCount { declared, got } => {
                write!(f, "byte count {declared} but {got} data bytes follow")
            }
            PduError::OddRegisterBytes(count) => {
                write!(f, "register byte count {count} is odd")
            }
            PduError::BadCoilValue(value) => {
                write!(f, "coil value {value:#06x} must be 0x0000 or 0xff00")
            }
            PduError::BodyLength(n) => write!(f, "pdu body length {n} unexpected"),
        }
    }
}

#[cfg(test)]
mod tests;
