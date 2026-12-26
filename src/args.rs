use crate::codes::FunctionCode;
use crate::hex;
use crate::mbap::{HEADER_LEN, MAX_LENGTH};
use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

pub const DEFAULT_PORT: u16 = 502;
pub const DEFAULT_UNIT: u8 = 1;
pub const DEFAULT_TIMEOUT_SECS: f64 = 2.0;
pub const MAX_TIMEOUT_SECS: f64 = 3600.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invocation {
    Read(ReadArgs),
    Write(WriteArgs),
    Scan(ScanArgs),
    Raw(RawArgs),
    Decode(DecodeArgs),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadArgs {
    pub fc: FunctionCode,
    pub start: u16,
    pub count: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WriteArgs {
    pub fc: FunctionCode,
    pub address: u16,
    pub payload: WritePayload,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WritePayload {
    Coil(bool),
    Register(u16),
    Coils(Vec<bool>),
    Registers(Vec<u16>),
}

impl WritePayload {
    pub fn fc(&self) -> FunctionCode {
        match self {
            WritePayload::Coil(_) => FunctionCode::WriteSingleCoil,
            WritePayload::Register(_) => FunctionCode::WriteSingleRegister,
            WritePayload::Coils(_) => FunctionCode::WriteMultipleCoils,
            WritePayload::Registers(_) => FunctionCode::WriteMultipleRegisters,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanArgs {
    pub units: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawArgs {
    pub frame: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodeArgs {
    pub frame: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Globals {
    pub host: String,
    pub port: u16,
    pub unit: u8,
    pub timeout: Duration,
    pub json: bool,
    pub out: Option<PathBuf>,
    pub quiet: bool,
    pub no_color: bool,
    pub lab: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed {
    Command(Invocation, Globals),
    Help,
    Version,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliError {
    MissingFlag(&'static str),
    MissingValue(&'static str),
    UnknownFlag(String),
    UnknownMode(String),
    BadNumber {
        flag: &'static str,
        value: String,
        want: &'static str,
    },
    BadHex(hex::HexError),
    BadUnits(String),
    Usage(String),
    LabRequired,
}

const MODES: &str = "read, write, scan, raw, decode";

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CliError::MissingFlag(flag) => write!(f, "missing required flag {flag}"),
            CliError::MissingValue(flag) => write!(f, "flag {flag} needs a value"),
            CliError::UnknownFlag(flag) => {
                write!(f, "unknown flag {flag} (see modbuspoke -h)")
            }
            CliError::UnknownMode(mode) => {
                write!(f, "unknown mode {mode:?} (modes: {MODES})")
            }
            CliError::BadNumber { flag, value, want } => {
                write!(f, "flag {flag}: cannot parse {value:?} as {want}")
            }
            CliError::BadHex(e) => write!(f, "bad --hex: {e}"),
            CliError::BadUnits(e) => write!(f, "bad --units: {e}"),
            CliError::Usage(detail) => write!(f, "{detail}"),
            CliError::LabRequired => write!(
                f,
                "write refused: the --lab flag is required\n  writes change device state on the target. rerun with --lab\n  to confirm the target is an authorised lab device."
            ),
        }
    }
}

#[derive(Default)]
struct RawFlags {
    host: Option<String>,
    port: Option<u16>,
    unit: Option<u8>,
    function: Option<u8>,
    start: Option<u16>,
    count: Option<u16>,
    address: Option<u16>,
    value: Option<u16>,
    values: Option<String>,
    units: Option<String>,
    hex: Option<String>,
    timeout: Option<f64>,
    out: Option<PathBuf>,
    json: bool,
    quiet: bool,
    no_color: bool,
    lab: bool,
}

pub fn parse_args(args: &[String]) -> Result<Parsed, CliError> {
    let Some(mode) = args.first() else {
        return Err(CliError::Usage(format!(
            "no mode given (modes: {MODES}; see modbuspoke -h)"
        )));
    };
    match mode.as_str() {
        "-h" | "--help" => return Ok(Parsed::Help),
        "-version" | "--version" => return Ok(Parsed::Version),
        "read" | "write" | "scan" | "raw" | "decode" => {}
        other => return Err(CliError::UnknownMode(other.to_string())),
    }
    let flags = collect_flags(&args[1..])?;
    let globals = build_globals(&flags)?;
    let invocation = match mode.as_str() {
        "read" => Invocation::Read(parse_read(&flags)?),
        "write" => Invocation::Write(parse_write(&flags)?),
        "scan" => Invocation::Scan(ScanArgs {
            units: parse_units(
                flags
                    .units
                    .as_deref()
                    .ok_or(CliError::MissingFlag("--units"))?,
            )?,
        }),
        "raw" => Invocation::Raw(RawArgs {
            frame: network_frame(flags.hex.as_deref().ok_or(CliError::MissingFlag("--hex"))?)?,
        }),
        "decode" => Invocation::Decode(DecodeArgs {
            frame: hex::decode(flags.hex.as_deref().ok_or(CliError::MissingFlag("--hex"))?)
                .map_err(CliError::BadHex)?,
        }),
        _ => unreachable!("mode validated above"),
    };
    Ok(Parsed::Command(invocation, globals))
}

fn collect_flags(args: &[String]) -> Result<RawFlags, CliError> {
    let mut flags = RawFlags::default();
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "--host" => flags.host = Some(take(args, &mut index, "--host")?),
            "-p" => flags.port = Some(parse_num("-p", &take(args, &mut index, "-p")?, "tcp port")?),
            "-u" => {
                let unit = parse_num::<u8>("-u", &take(args, &mut index, "-u")?, "unit id")?;
                if unit == 0 {
                    return Err(CliError::Usage(
                        "unit id 0 is the broadcast address; use 1-247".to_string(),
                    ));
                }
                flags.unit = Some(unit);
            }
            "-f" => {
                flags.function = Some(parse_num(
                    "-f",
                    &take(args, &mut index, "-f")?,
                    "function code",
                )?)
            }
            "--fc" => {
                flags.function = Some(parse_num(
                    "--fc",
                    &take(args, &mut index, "--fc")?,
                    "function code",
                )?)
            }
            "--start" => {
                flags.start = Some(parse_num(
                    "--start",
                    &take(args, &mut index, "--start")?,
                    "address",
                )?)
            }
            "--count" => {
                flags.count = Some(parse_num(
                    "--count",
                    &take(args, &mut index, "--count")?,
                    "count",
                )?)
            }
            "--addr" => {
                flags.address = Some(parse_num(
                    "--addr",
                    &take(args, &mut index, "--addr")?,
                    "address",
                )?)
            }
            "--value" => {
                flags.value = Some(parse_num(
                    "--value",
                    &take(args, &mut index, "--value")?,
                    "register value",
                )?)
            }
            "--values" => flags.values = Some(take(args, &mut index, "--values")?),
            "--units" => flags.units = Some(take(args, &mut index, "--units")?),
            "--hex" => flags.hex = Some(take(args, &mut index, "--hex")?),
            "--lab" => flags.lab = true,
            "-t" => {
                let raw = take(args, &mut index, "-t")?;
                let secs: f64 = parse_num("-t", &raw, "timeout seconds")?;
                if !secs.is_finite() || secs <= 0.0 || secs > MAX_TIMEOUT_SECS {
                    return Err(CliError::Usage(format!(
                        "flag -t: timeout {raw} must be in (0, {MAX_TIMEOUT_SECS}] seconds"
                    )));
                }
                flags.timeout = Some(secs);
            }
            "--json" => flags.json = true,
            "-q" => flags.quiet = true,
            "-nc" => flags.no_color = true,
            "-o" => flags.out = Some(PathBuf::from(take(args, &mut index, "-o")?)),
            other => return Err(CliError::UnknownFlag(other.to_string())),
        }
        index += 1;
    }
    Ok(flags)
}

fn take(args: &[String], index: &mut usize, flag: &'static str) -> Result<String, CliError> {
    let value = args
        .get(*index + 1)
        .ok_or(CliError::MissingValue(flag))?
        .clone();
    *index += 1;
    Ok(value)
}

fn parse_num<T: std::str::FromStr>(
    flag: &'static str,
    raw: &str,
    want: &'static str,
) -> Result<T, CliError> {
    raw.parse::<T>().map_err(|_| CliError::BadNumber {
        flag,
        value: raw.to_string(),
        want,
    })
}

fn build_globals(flags: &RawFlags) -> Result<Globals, CliError> {
    let timeout = Duration::from_secs_f64(flags.timeout.unwrap_or(DEFAULT_TIMEOUT_SECS));
    Ok(Globals {
        host: flags.host.clone().unwrap_or_default(),
        port: flags.port.unwrap_or(DEFAULT_PORT),
        unit: flags.unit.unwrap_or(DEFAULT_UNIT),
        timeout,
        json: flags.json,
        out: flags.out.clone(),
        quiet: flags.quiet,
        no_color: flags.no_color,
        lab: flags.lab,
    })
}

fn parse_read(flags: &RawFlags) -> Result<ReadArgs, CliError> {
    host_flag(flags)?;
    let function = flags
        .function
        .unwrap_or(crate::codes::READ_HOLDING_REGISTERS_ID);
    let fc = FunctionCode::from_id(function)
        .ok_or_else(|| CliError::Usage(format!("mode read takes -f 1|2|3|4, got {function}")))?;
    if !fc.is_read() {
        return Err(CliError::Usage(format!(
            "mode read takes -f 1|2|3|4, got {} ({})",
            fc.id(),
            fc.name()
        )));
    }
    let count = flags.count.unwrap_or(1);
    if count == 0 {
        return Err(CliError::Usage("count must be at least 1".to_string()));
    }
    Ok(ReadArgs {
        fc,
        start: flags.start.unwrap_or(0),
        count,
    })
}

fn parse_write(flags: &RawFlags) -> Result<WriteArgs, CliError> {
    host_flag(flags)?;
    let address = flags.address.ok_or(CliError::MissingFlag("--addr"))?;
    let payload = match flags.function {
        Some(crate::codes::WRITE_SINGLE_COIL_ID) => WritePayload::Coil(coil_value(flags)?),
        Some(crate::codes::WRITE_SINGLE_REGISTER_ID) | None => {
            WritePayload::Register(flags.value.ok_or(CliError::MissingFlag("--value"))?)
        }
        Some(crate::codes::WRITE_MULTIPLE_COILS_ID) => {
            let raw = flags
                .values
                .as_deref()
                .ok_or(CliError::MissingFlag("--values"))?;
            WritePayload::Coils(coil_list(raw)?)
        }
        Some(crate::codes::WRITE_MULTIPLE_REGISTERS_ID) => {
            let raw = flags
                .values
                .as_deref()
                .ok_or(CliError::MissingFlag("--values"))?;
            WritePayload::Registers(register_list(raw)?)
        }
        Some(other) => {
            return Err(CliError::Usage(format!(
                "mode write takes --fc 5|6|15|16, got {other}"
            )));
        }
    };
    if !flags.lab {
        return Err(CliError::LabRequired);
    }
    Ok(WriteArgs {
        fc: payload.fc(),
        address,
        payload,
    })
}

fn coil_value(flags: &RawFlags) -> Result<bool, CliError> {
    let value = flags.value.ok_or(CliError::MissingFlag("--value"))?;
    match value {
        0 => Ok(false),
        1 => Ok(true),
        other => Err(CliError::Usage(format!(
            "fc5 coil value must be 0 or 1, got {other}"
        ))),
    }
}

fn coil_list(raw: &str) -> Result<Vec<bool>, CliError> {
    let values = register_list(raw)?;
    let mut bits = Vec::with_capacity(values.len());
    for value in values {
        match value {
            0 => bits.push(false),
            1 => bits.push(true),
            other => {
                return Err(CliError::Usage(format!(
                    "fc15 coil values must be 0 or 1, got {other}"
                )));
            }
        }
    }
    Ok(bits)
}

fn register_list(raw: &str) -> Result<Vec<u16>, CliError> {
    let mut values = Vec::new();
    for part in raw.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return Err(CliError::Usage("empty value in list".to_string()));
        }
        let value = part.parse::<u16>().map_err(|_| CliError::BadNumber {
            flag: "--values",
            value: part.to_string(),
            want: "register value 0-65535",
        })?;
        values.push(value);
    }
    if values.is_empty() {
        return Err(CliError::Usage("empty value list".to_string()));
    }
    Ok(values)
}

fn parse_units(spec: &str) -> Result<Vec<u8>, CliError> {
    let mut units = Vec::new();
    for part in spec.split(',') {
        let part = part.trim();
        let (first, last) = match part.split_once('-') {
            Some((a, b)) => (parse_unit(a)?, parse_unit(b)?),
            None => {
                let unit = parse_unit(part)?;
                (unit, unit)
            }
        };
        if first > last {
            return Err(CliError::BadUnits(format!(
                "descending range {first}-{last}"
            )));
        }
        units.extend(first..=last);
    }
    units.sort_unstable();
    units.dedup();
    if units.is_empty() {
        return Err(CliError::BadUnits("empty unit list".to_string()));
    }
    Ok(units)
}

fn parse_unit(raw: &str) -> Result<u8, CliError> {
    if raw.is_empty() {
        return Err(CliError::BadUnits("empty unit in list".to_string()));
    }
    let unit = raw
        .parse::<u8>()
        .map_err(|_| CliError::BadUnits(format!("cannot parse unit {raw:?} as a number 0-255")))?;
    if unit == 0 || unit > 247 {
        return Err(CliError::BadUnits(format!(
            "unit {unit} outside 1-247 (0 is broadcast)"
        )));
    }
    Ok(unit)
}

fn network_frame(spec: &str) -> Result<Vec<u8>, CliError> {
    let frame = hex::decode(spec).map_err(CliError::BadHex)?;
    if frame.len() < HEADER_LEN {
        return Err(CliError::Usage(format!(
            "raw frame must include a {HEADER_LEN} byte mbap header, got {} bytes",
            frame.len()
        )));
    }
    let length = u16::from_be_bytes([frame[4], frame[5]]);
    if length < 2 || length as usize != frame.len() - HEADER_LEN + 1 {
        return Err(CliError::Usage(format!(
            "raw mbap length field {length} does not match the frame body"
        )));
    }
    if length > MAX_LENGTH {
        return Err(CliError::Usage(format!(
            "raw mbap length field {length} exceeds {MAX_LENGTH}"
        )));
    }
    Ok(frame)
}

fn host_flag(flags: &RawFlags) -> Result<(), CliError> {
    if flags.host.is_none() {
        return Err(CliError::MissingFlag("--host"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn read_defaults_and_explicit_args() {
        let parsed = parse_args(&argv(&["read", "--host", "10.0.0.5"])).expect("parse");
        let Parsed::Command(Invocation::Read(args), globals) = parsed else {
            panic!("expected read command");
        };
        assert_eq!(
            args,
            ReadArgs {
                fc: FunctionCode::ReadHoldingRegisters,
                start: 0,
                count: 1
            }
        );
        assert_eq!(globals.port, 502);
        assert_eq!(globals.unit, 1);
        assert_eq!(globals.timeout, Duration::from_secs(2));

        let parsed = parse_args(&argv(&[
            "read", "--host", "10.0.0.5", "-p", "1502", "-u", "3", "-f", "1", "--start", "99",
            "--count", "8", "-t", "0.5",
        ]))
        .expect("parse");
        let Parsed::Command(Invocation::Read(args), globals) = parsed else {
            panic!("expected read command");
        };
        assert_eq!(
            args,
            ReadArgs {
                fc: FunctionCode::ReadCoils,
                start: 99,
                count: 8
            }
        );
        assert_eq!(globals.port, 1502);
        assert_eq!(globals.unit, 3);
        assert_eq!(globals.timeout, Duration::from_millis(500));
    }

    #[test]
    fn write_requires_lab_flag_at_parse_layer() {
        let refused = parse_args(&argv(&[
            "write", "--host", "10.0.0.5", "-u", "1", "--fc", "6", "--addr", "4", "--value", "1234",
        ]))
        .expect_err("must refuse");
        assert_eq!(refused, CliError::LabRequired);
        assert_eq!(
            refused.to_string(),
            "write refused: the --lab flag is required\n  writes change device state on the target. rerun with --lab\n  to confirm the target is an authorised lab device."
        );
        let allowed = parse_args(&argv(&[
            "write", "--host", "10.0.0.5", "-u", "1", "--fc", "6", "--addr", "4", "--value",
            "1234", "--lab",
        ]))
        .expect("parse");
        let Parsed::Command(Invocation::Write(args), _) = allowed else {
            panic!("expected write command");
        };
        assert_eq!(
            args,
            WriteArgs {
                fc: FunctionCode::WriteSingleRegister,
                address: 4,
                payload: WritePayload::Register(1234)
            }
        );
    }

    #[test]
    fn write_payloads_parse_per_function() {
        let parsed = parse_args(&argv(&[
            "write", "--host", "h", "--fc", "5", "--addr", "2", "--value", "1", "--lab",
        ]))
        .expect("parse");
        let Parsed::Command(Invocation::Write(args), _) = parsed else {
            panic!("expected write");
        };
        assert_eq!(args.payload, WritePayload::Coil(true));
        assert_eq!(args.fc, FunctionCode::WriteSingleCoil);

        let parsed = parse_args(&argv(&[
            "write", "--host", "h", "--fc", "15", "--addr", "0", "--values", "1,0,1", "--lab",
        ]))
        .expect("parse");
        let Parsed::Command(Invocation::Write(args), _) = parsed else {
            panic!("expected write");
        };
        assert_eq!(args.payload, WritePayload::Coils(vec![true, false, true]));

        let parsed = parse_args(&argv(&[
            "write",
            "--host",
            "h",
            "--fc",
            "16",
            "--addr",
            "0",
            "--values",
            "10, 20,30",
            "--lab",
        ]))
        .expect("parse");
        let Parsed::Command(Invocation::Write(args), _) = parsed else {
            panic!("expected write");
        };
        assert_eq!(args.payload, WritePayload::Registers(vec![10, 20, 30]));
    }

    #[test]
    fn write_rejects_bad_fc_and_coil_values() {
        assert!(parse_args(&argv(&[
            "write", "--host", "h", "--fc", "3", "--addr", "0", "--value", "1", "--lab"
        ]))
        .is_err());
        assert!(parse_args(&argv(&[
            "write", "--host", "h", "--fc", "5", "--addr", "0", "--value", "7", "--lab"
        ]))
        .is_err());
        assert!(parse_args(&argv(&["write", "--host", "h", "--addr", "0", "--lab"])).is_err());
        assert!(parse_args(&argv(&["write", "--host", "h", "--fc", "6", "--lab"])).is_err());
        assert!(parse_args(&argv(&["read", "--fc", "6", "--host", "h"])).is_err());
    }

    #[test]
    fn units_parse_ranges_and_lists() {
        let parsed = parse_args(&argv(&["scan", "--host", "h", "--units", "1-16"])).expect("parse");
        let Parsed::Command(Invocation::Scan(args), _) = parsed else {
            panic!("expected scan");
        };
        let expected: Vec<u8> = (1..=16).collect();
        assert_eq!(args.units, expected);

        let parsed =
            parse_args(&argv(&["scan", "--host", "h", "--units", "5,1-3,7"])).expect("parse");
        let Parsed::Command(Invocation::Scan(args), _) = parsed else {
            panic!("expected scan");
        };
        assert_eq!(args.units, vec![1, 2, 3, 5, 7]);

        assert_eq!(parse_units("247"), Ok(vec![247]));
        assert_eq!(
            parse_units("9-7"),
            Err(CliError::BadUnits("descending range 9-7".to_string()))
        );
        assert_eq!(
            parse_units("0"),
            Err(CliError::BadUnits(
                "unit 0 outside 1-247 (0 is broadcast)".to_string()
            ))
        );
        assert_eq!(
            parse_units("300"),
            Err(CliError::BadUnits(
                "cannot parse unit \"300\" as a number 0-255".to_string()
            ))
        );
    }

    #[test]
    fn raw_and_decode_hex_vectors() {
        let parsed = parse_args(&argv(&[
            "raw",
            "--host",
            "h",
            "--hex",
            "000100000006010300000001",
        ]))
        .expect("parse");
        let Parsed::Command(Invocation::Raw(args), _) = parsed else {
            panic!("expected raw");
        };
        assert_eq!(
            args.frame,
            vec![0x00, 0x01, 0x00, 0x00, 0x00, 0x06, 0x01, 0x03, 0x00, 0x00, 0x00, 0x01]
        );

        let parsed =
            parse_args(&argv(&["decode", "--hex", "000100000006010300000001"])).expect("parse");
        let Parsed::Command(Invocation::Decode(args), _) = parsed else {
            panic!("expected decode");
        };
        assert_eq!(args.frame.len(), 12);
    }

    #[test]
    fn malformed_hex_rejected() {
        let odd = parse_args(&argv(&["raw", "--host", "h", "--hex", "abc"]));
        assert_eq!(odd, Err(CliError::BadHex(hex::HexError::OddLength)));
        let bad = parse_args(&argv(&["decode", "--hex", "zz"]));
        assert_eq!(bad, Err(CliError::BadHex(hex::HexError::BadDigit('z'))));
        let empty = parse_args(&argv(&["decode", "--hex", "  "]));
        assert_eq!(empty, Err(CliError::BadHex(hex::HexError::Empty)));
        let short = parse_args(&argv(&["raw", "--host", "h", "--hex", "0001"]));
        assert!(matches!(short, Err(CliError::Usage(_))));
        let bad_length = parse_args(&argv(&[
            "raw",
            "--host",
            "h",
            "--hex",
            "000100000009010300000001",
        ]));
        assert!(matches!(bad_length, Err(CliError::Usage(_))));
    }

    #[test]
    fn usage_errors() {
        assert_eq!(
            parse_args(&argv(&["read", "-p", "502"])),
            Err(CliError::MissingFlag("--host"))
        );
        assert_eq!(
            parse_args(&argv(&["read", "--host", "h", "-p", "abc"])),
            Err(CliError::BadNumber {
                flag: "-p",
                value: "abc".to_string(),
                want: "tcp port"
            })
        );
        assert_eq!(
            parse_args(&argv(&["read", "--host", "h", "-u", "0"])),
            Err(CliError::Usage(
                "unit id 0 is the broadcast address; use 1-247".to_string()
            ))
        );
        assert!(matches!(
            parse_args(&argv(&["read", "--host"])),
            Err(CliError::MissingValue("--host"))
        ));
        assert!(matches!(
            parse_args(&argv(&["read", "--host", "h", "--bogus"])),
            Err(CliError::UnknownFlag(_))
        ));
        assert!(matches!(
            parse_args(&argv(&["frobnicate"])),
            Err(CliError::UnknownMode(_))
        ));
        assert!(matches!(parse_args(&argv(&[])), Err(CliError::Usage(_))));
    }

    #[test]
    fn help_and_version_parse() {
        assert_eq!(parse_args(&argv(&["-h"])), Ok(Parsed::Help));
        assert_eq!(parse_args(&argv(&["--help"])), Ok(Parsed::Help));
        assert_eq!(parse_args(&argv(&["-version"])), Ok(Parsed::Version));
        assert_eq!(parse_args(&argv(&["--version"])), Ok(Parsed::Version));
    }

    #[test]
    fn output_flags_reach_globals() {
        let parsed = parse_args(&argv(&[
            "read",
            "--host",
            "h",
            "--json",
            "-q",
            "-nc",
            "-o",
            "/tmp/out.json",
            "--lab",
        ]))
        .expect("parse");
        let Parsed::Command(_, globals) = parsed else {
            panic!("expected command");
        };
        assert!(globals.json);
        assert!(globals.quiet);
        assert!(globals.no_color);
        assert!(globals.lab);
        assert_eq!(globals.out, Some(PathBuf::from("/tmp/out.json")));
    }
}
