use std::fmt;

pub const READ_COILS_ID: u8 = 1;
pub const READ_DISCRETE_INPUTS_ID: u8 = 2;
pub const READ_HOLDING_REGISTERS_ID: u8 = 3;
pub const READ_INPUT_REGISTERS_ID: u8 = 4;
pub const WRITE_SINGLE_COIL_ID: u8 = 5;
pub const WRITE_SINGLE_REGISTER_ID: u8 = 6;
pub const WRITE_MULTIPLE_COILS_ID: u8 = 15;
pub const WRITE_MULTIPLE_REGISTERS_ID: u8 = 16;

pub const COIL_ON: u16 = 0xFF00;
pub const COIL_OFF: u16 = 0x0000;
pub const MAX_BIT_READ: u16 = 2000;
pub const MAX_REGISTER_READ: u16 = 125;
pub const MAX_WRITE_BITS: u16 = 1968;
pub const MAX_WRITE_REGISTERS: u16 = 123;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FunctionCode {
    ReadCoils,
    ReadDiscreteInputs,
    ReadHoldingRegisters,
    ReadInputRegisters,
    WriteSingleCoil,
    WriteSingleRegister,
    WriteMultipleCoils,
    WriteMultipleRegisters,
}

impl FunctionCode {
    pub const fn id(self) -> u8 {
        match self {
            FunctionCode::ReadCoils => READ_COILS_ID,
            FunctionCode::ReadDiscreteInputs => READ_DISCRETE_INPUTS_ID,
            FunctionCode::ReadHoldingRegisters => READ_HOLDING_REGISTERS_ID,
            FunctionCode::ReadInputRegisters => READ_INPUT_REGISTERS_ID,
            FunctionCode::WriteSingleCoil => WRITE_SINGLE_COIL_ID,
            FunctionCode::WriteSingleRegister => WRITE_SINGLE_REGISTER_ID,
            FunctionCode::WriteMultipleCoils => WRITE_MULTIPLE_COILS_ID,
            FunctionCode::WriteMultipleRegisters => WRITE_MULTIPLE_REGISTERS_ID,
        }
    }

    pub fn from_id(id: u8) -> Option<FunctionCode> {
        match id {
            READ_COILS_ID => Some(FunctionCode::ReadCoils),
            READ_DISCRETE_INPUTS_ID => Some(FunctionCode::ReadDiscreteInputs),
            READ_HOLDING_REGISTERS_ID => Some(FunctionCode::ReadHoldingRegisters),
            READ_INPUT_REGISTERS_ID => Some(FunctionCode::ReadInputRegisters),
            WRITE_SINGLE_COIL_ID => Some(FunctionCode::WriteSingleCoil),
            WRITE_SINGLE_REGISTER_ID => Some(FunctionCode::WriteSingleRegister),
            WRITE_MULTIPLE_COILS_ID => Some(FunctionCode::WriteMultipleCoils),
            WRITE_MULTIPLE_REGISTERS_ID => Some(FunctionCode::WriteMultipleRegisters),
            _ => None,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            FunctionCode::ReadCoils => "read coils",
            FunctionCode::ReadDiscreteInputs => "read discrete inputs",
            FunctionCode::ReadHoldingRegisters => "read holding registers",
            FunctionCode::ReadInputRegisters => "read input registers",
            FunctionCode::WriteSingleCoil => "write single coil",
            FunctionCode::WriteSingleRegister => "write single register",
            FunctionCode::WriteMultipleCoils => "write multiple coils",
            FunctionCode::WriteMultipleRegisters => "write multiple registers",
        }
    }

    pub const fn is_bit_read(self) -> bool {
        matches!(
            self,
            FunctionCode::ReadCoils | FunctionCode::ReadDiscreteInputs
        )
    }

    pub const fn is_register_read(self) -> bool {
        matches!(
            self,
            FunctionCode::ReadHoldingRegisters | FunctionCode::ReadInputRegisters
        )
    }

    pub const fn is_read(self) -> bool {
        self.is_bit_read() || self.is_register_read()
    }

    pub const fn max_read_count(self) -> u16 {
        if self.is_bit_read() {
            MAX_BIT_READ
        } else {
            MAX_REGISTER_READ
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Exception {
    pub function: u8,
    pub code: u8,
}

pub fn exception_label(code: u8) -> Option<&'static str> {
    match code {
        0x01 => Some("Illegal Function"),
        0x02 => Some("Illegal Data Address"),
        0x03 => Some("Illegal Data Value"),
        0x04 => Some("Server Device Failure"),
        0x05 => Some("Acknowledge"),
        0x06 => Some("Server Device Busy"),
        0x07 => Some("Negative Acknowledge"),
        0x08 => Some("Memory Parity Error"),
        0x09 => Some("Reserved"),
        0x0A => Some("Gateway Path Unavailable"),
        0x0B => Some("Gateway Target Device Failed To Respond"),
        _ => None,
    }
}

impl Exception {
    pub fn label(&self) -> &'static str {
        exception_label(self.code).unwrap_or("unknown exception code")
    }
}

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
mod tests {
    use super::*;

    fn regs(values: &[u16]) -> Vec<u8> {
        let mut pdu = vec![READ_HOLDING_REGISTERS_ID, (values.len() * 2) as u8];
        for value in values {
            pdu.extend_from_slice(&value.to_be_bytes());
        }
        pdu
    }

    #[test]
    fn read_request_matches_task_vector() {
        let request = read_request(FunctionCode::ReadHoldingRegisters, 0, 1).expect("request");
        assert_eq!(request, [0x03, 0x00, 0x00, 0x00, 0x01]);
        let frame = crate::mbap::Header::new(1, 1, request.len()).encode();
        let mut full = Vec::from(frame);
        full.extend_from_slice(&request);
        assert_eq!(crate::hex::encode(&full), "000100000006010300000001");
    }

    #[test]
    fn read_request_rejects_out_of_range_counts() {
        assert_eq!(
            read_request(FunctionCode::ReadHoldingRegisters, 0, 0),
            Err(PduError::CountOutOfRange {
                fc: 3,
                count: 0,
                max: 125
            })
        );
        assert_eq!(
            read_request(FunctionCode::ReadHoldingRegisters, 0, 126)
                .unwrap_err()
                .to_string(),
            "function 3 count 126 outside 1..=125"
        );
        assert!(read_request(FunctionCode::ReadCoils, 0, 2000).is_ok());
        assert!(read_request(FunctionCode::ReadCoils, 0, 2001).is_err());
    }

    #[test]
    fn parses_canned_register_response_exact() {
        let canned = [0x03, 0x06, 0x12, 0x34, 0xAB, 0xCD, 0x00, 0x01];
        assert_eq!(
            parse_response(&canned),
            Ok(Response::Registers(vec![0x1234, 0xABCD, 0x0001]))
        );
        assert_eq!(
            parse_response(&regs(&[100, 200, 300])),
            Ok(Response::Registers(vec![100, 200, 300]))
        );
    }

    #[test]
    fn parses_canned_coil_response_lsb_first_exact() {
        let canned = [0x01, 0x02, 0xCB, 0x6B];
        assert_eq!(
            parse_response(&canned),
            Ok(Response::Bits(vec![
                true, true, false, true, false, false, true, true, true, true, false, true, false,
                true, true, false
            ]))
        );
    }

    #[test]
    fn pack_unpack_roundtrip_lsb_first() {
        let bits = [true, true, false, true, false, false, true, true];
        assert_eq!(pack_bits(&bits), vec![0xCB]);
        assert_eq!(unpack_bits(&[0xCB], 8), bits);
        assert_eq!(
            unpack_bits(&[0xCB, 0x6B], 10),
            [&bits[0..8], &[true, true]].concat()
        );
    }

    #[test]
    fn parses_exception_and_all_standard_labels() {
        assert_eq!(
            parse_response(&[0x83, 0x02]),
            Ok(Response::Exception(Exception {
                function: 3,
                code: 2
            }))
        );
        let expected = [
            "Illegal Function",
            "Illegal Data Address",
            "Illegal Data Value",
            "Server Device Failure",
            "Acknowledge",
            "Server Device Busy",
            "Negative Acknowledge",
            "Memory Parity Error",
            "Reserved",
            "Gateway Path Unavailable",
            "Gateway Target Device Failed To Respond",
        ];
        for (index, label) in expected.iter().enumerate() {
            let code = (index + 1) as u8;
            assert_eq!(exception_label(code), Some(*label));
            let parsed = parse_response(&[0x83, code]).expect("parse");
            assert_eq!(parsed.kind(), "exception");
        }
        assert_eq!(exception_label(0x0C), None);
        assert_eq!(
            Exception {
                function: 3,
                code: 99
            }
            .label(),
            "unknown exception code"
        );
    }

    #[test]
    fn write_request_vectors_exact() {
        assert_eq!(
            write_single_coil_request(4, true),
            [0x05, 0x00, 0x04, 0xFF, 0x00]
        );
        assert_eq!(
            write_single_coil_request(4, false),
            [0x05, 0x00, 0x04, 0x00, 0x00]
        );
        assert_eq!(
            write_single_register_request(4, 1234),
            [0x06, 0x00, 0x04, 0x04, 0xD2]
        );
        assert_eq!(
            write_multiple_coils_request(0, &[true, false, true]).expect("request"),
            [0x0F, 0x00, 0x00, 0x00, 0x03, 0x01, 0x05]
        );
        assert_eq!(
            write_multiple_registers_request(0, &[10, 20, 30]).expect("request"),
            [0x10, 0x00, 0x00, 0x00, 0x03, 0x06, 0x00, 0x0A, 0x00, 0x14, 0x00, 0x1E]
        );
    }

    #[test]
    fn write_requests_reject_empty_and_oversized() {
        assert!(write_multiple_coils_request(0, &[]).is_err());
        assert!(write_multiple_registers_request(0, &[0u16; 124]).is_err());
        assert!(write_multiple_registers_request(0, &[0u16; 123]).is_ok());
        assert!(write_multiple_coils_request(0, &[false; 1968]).is_ok());
    }

    #[test]
    fn parses_write_echoes() {
        assert_eq!(
            parse_response(&[0x06, 0x00, 0x04, 0x04, 0xD2]),
            Ok(Response::WriteSingle {
                address: 4,
                value: 1234
            })
        );
        assert_eq!(
            parse_response(&[0x10, 0x00, 0x00, 0x00, 0x03]),
            Ok(Response::WriteMultiple {
                address: 0,
                quantity: 3
            })
        );
        assert_eq!(
            parse_response(&[0x05, 0x00, 0x04, 0xFF, 0x00]),
            Ok(Response::WriteSingle {
                address: 4,
                value: 0xFF00
            })
        );
    }

    #[test]
    fn rejects_malformed_pdus() {
        assert_eq!(parse_response(&[]), Err(PduError::ShortPdu));
        assert_eq!(
            parse_response(&[0x07, 0x00]),
            Err(PduError::UnknownFunction(7))
        );
        assert_eq!(
            parse_response(&[0x83, 0x02, 0x00]),
            Err(PduError::TrailingBytes(1))
        );
        assert_eq!(
            parse_response(&[0x03, 0x06, 0x00, 0x01]),
            Err(PduError::BadByteCount {
                declared: 6,
                got: 2
            })
        );
        assert_eq!(
            parse_response(&[0x03, 0x05, 0x00, 0x00, 0x00, 0x00, 0x00]),
            Err(PduError::OddRegisterBytes(5))
        );
        assert_eq!(
            parse_response(&[0x05, 0x00, 0x04, 0x12, 0x34]),
            Err(PduError::BadCoilValue(0x1234))
        );
        assert_eq!(
            parse_response(&[0x06, 0x00, 0x04]),
            Err(PduError::BodyLength(2))
        );
    }
}
