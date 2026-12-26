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

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_LABELS: [&str; 11] = [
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

    #[test]
    fn every_standard_code_is_mapped_in_order() {
        for (index, label) in ALL_LABELS.iter().enumerate() {
            let code = (index + 1) as u8;
            assert_eq!(exception_label(code), Some(*label));
        }
        assert_eq!(exception_label(0x0C), None);
        assert_eq!(exception_label(0), None);
        assert_eq!(exception_label(0x63), None);
    }

    #[test]
    fn label_falls_back_for_unknown_codes() {
        assert_eq!(
            Exception {
                function: 3,
                code: 99
            }
            .label(),
            "unknown exception code"
        );
        assert_eq!(
            Exception {
                function: 3,
                code: 2
            }
            .label(),
            "Illegal Data Address"
        );
    }
}
