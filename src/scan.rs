use crate::client::{Client, ClientError};
use crate::codes::FunctionCode;
use crate::exceptions::Exception;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanOutcome {
    Responding { values: Vec<u16> },
    Exception(Exception),
    NoResponse,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanEntry {
    pub unit: u8,
    pub outcome: ScanOutcome,
}

pub const SCAN_FUNCTION: FunctionCode = FunctionCode::ReadHoldingRegisters;
pub const SCAN_START: u16 = 0;
pub const SCAN_COUNT: u16 = 1;

pub fn scan(host: &str, port: u16, units: &[u8], timeout: Duration) -> Vec<ScanEntry> {
    units
        .iter()
        .map(|&unit| ScanEntry {
            unit,
            outcome: probe(host, port, unit, timeout),
        })
        .collect()
}

fn probe(host: &str, port: u16, unit: u8, timeout: Duration) -> ScanOutcome {
    let Ok(mut client) = Client::connect(host, port, timeout, unit) else {
        return ScanOutcome::NoResponse;
    };
    match client.read_registers(SCAN_FUNCTION, SCAN_START, SCAN_COUNT) {
        Ok(values) => ScanOutcome::Responding { values },
        Err(ClientError::Exception(exception)) => ScanOutcome::Exception(exception),
        Err(_) => ScanOutcome::NoResponse,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakesrv::{self, FakeServer, Rule};
    use std::collections::HashMap;

    #[test]
    fn finds_scripted_units_in_range() {
        let rules = HashMap::from([
            (3u8, Rule::Frame(fakesrv::regs_reply(1, 3, &[100]))),
            (5u8, Rule::Frame(fakesrv::regs_reply(1, 5, &[200]))),
            (7u8, Rule::Frame(fakesrv::exception_reply(1, 7, 3, 2))),
        ]);
        let server = FakeServer::start(Rule::Close, rules);
        let units: Vec<u8> = (1..=8).collect();
        let entries = scan(
            "127.0.0.1",
            server.port(),
            &units,
            Duration::from_millis(500),
        );
        assert_eq!(entries.len(), 8);
        for (index, entry) in entries.iter().enumerate() {
            assert_eq!(entry.unit, (index + 1) as u8);
        }
        assert_eq!(entries[0].outcome, ScanOutcome::NoResponse);
        assert_eq!(
            entries[2].outcome,
            ScanOutcome::Responding { values: vec![100] }
        );
        assert_eq!(
            entries[4].outcome,
            ScanOutcome::Responding { values: vec![200] }
        );
        assert_eq!(
            entries[6].outcome,
            ScanOutcome::Exception(Exception {
                function: 3,
                code: 2
            })
        );
        for index in [0usize, 1, 3, 5, 7] {
            assert_eq!(
                entries[index].outcome,
                ScanOutcome::NoResponse,
                "unit {} should not respond",
                entries[index].unit
            );
        }
    }

    #[test]
    fn every_unit_can_respond() {
        let rules: HashMap<u8, Rule> = (1u8..=4)
            .map(|unit| {
                (
                    unit,
                    Rule::Frame(fakesrv::regs_reply(1, unit, &[unit as u16 * 10])),
                )
            })
            .collect();
        let server = FakeServer::start(Rule::Close, rules);
        let entries = scan(
            "127.0.0.1",
            server.port(),
            &[1, 2, 3, 4],
            Duration::from_millis(500),
        );
        let values: Vec<u16> = entries
            .iter()
            .filter_map(|entry| match &entry.outcome {
                ScanOutcome::Responding { values } => values.first().copied(),
                _ => None,
            })
            .collect();
        assert_eq!(values, vec![10, 20, 30, 40]);
    }
}
