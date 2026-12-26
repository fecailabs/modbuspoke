pub const READ_COILS_ID: u8 = 1;
pub const READ_DISCRETE_INPUTS_ID: u8 = 2;
pub const READ_HOLDING_REGISTERS_ID: u8 = 3;
pub const READ_INPUT_REGISTERS_ID: u8 = 4;
pub const WRITE_SINGLE_COIL_ID: u8 = 5;
pub const WRITE_SINGLE_REGISTER_ID: u8 = 6;
pub const WRITE_MULTIPLE_COILS_ID: u8 = 15;
pub const WRITE_MULTIPLE_REGISTERS_ID: u8 = 16;

pub const MAX_BIT_READ: u16 = 2000;
pub const MAX_REGISTER_READ: u16 = 125;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_roundtrip_for_every_code() {
        let all = [
            FunctionCode::ReadCoils,
            FunctionCode::ReadDiscreteInputs,
            FunctionCode::ReadHoldingRegisters,
            FunctionCode::ReadInputRegisters,
            FunctionCode::WriteSingleCoil,
            FunctionCode::WriteSingleRegister,
            FunctionCode::WriteMultipleCoils,
            FunctionCode::WriteMultipleRegisters,
        ];
        let expected_ids = [1, 2, 3, 4, 5, 6, 15, 16];
        for (fc, id) in all.iter().zip(expected_ids.iter()) {
            assert_eq!(fc.id(), *id);
            assert_eq!(FunctionCode::from_id(*id), Some(*fc));
        }
        assert_eq!(FunctionCode::from_id(0), None);
        assert_eq!(FunctionCode::from_id(7), None);
        assert_eq!(FunctionCode::from_id(17), None);
    }

    #[test]
    fn names_are_stable() {
        assert_eq!(FunctionCode::ReadCoils.name(), "read coils");
        assert_eq!(
            FunctionCode::ReadDiscreteInputs.name(),
            "read discrete inputs"
        );
        assert_eq!(
            FunctionCode::ReadHoldingRegisters.name(),
            "read holding registers"
        );
        assert_eq!(
            FunctionCode::ReadInputRegisters.name(),
            "read input registers"
        );
        assert_eq!(FunctionCode::WriteSingleCoil.name(), "write single coil");
        assert_eq!(
            FunctionCode::WriteSingleRegister.name(),
            "write single register"
        );
        assert_eq!(
            FunctionCode::WriteMultipleCoils.name(),
            "write multiple coils"
        );
        assert_eq!(
            FunctionCode::WriteMultipleRegisters.name(),
            "write multiple registers"
        );
    }

    #[test]
    fn read_classification_and_limits() {
        assert!(FunctionCode::ReadCoils.is_bit_read());
        assert!(FunctionCode::ReadDiscreteInputs.is_bit_read());
        assert!(FunctionCode::ReadHoldingRegisters.is_register_read());
        assert!(FunctionCode::ReadInputRegisters.is_register_read());
        assert!(FunctionCode::ReadHoldingRegisters.is_read());
        assert!(!FunctionCode::WriteSingleRegister.is_read());
        assert_eq!(FunctionCode::ReadCoils.max_read_count(), 2000);
        assert_eq!(FunctionCode::ReadHoldingRegisters.max_read_count(), 125);
    }
}
