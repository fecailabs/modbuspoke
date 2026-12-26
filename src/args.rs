use crate::codes::FunctionCode;
use crate::hex;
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
            units: crate::validators::parse_units(
                flags
                    .units
                    .as_deref()
                    .ok_or(CliError::MissingFlag("--units"))?,
            )?,
        }),
        "raw" => Invocation::Raw(RawArgs {
            frame: crate::validators::network_frame(
                flags.hex.as_deref().ok_or(CliError::MissingFlag("--hex"))?,
            )?,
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
        Some(crate::codes::WRITE_SINGLE_COIL_ID) => {
            let value = flags.value.ok_or(CliError::MissingFlag("--value"))?;
            WritePayload::Coil(crate::validators::coil_value(value)?)
        }
        Some(crate::codes::WRITE_SINGLE_REGISTER_ID) | None => {
            WritePayload::Register(flags.value.ok_or(CliError::MissingFlag("--value"))?)
        }
        Some(crate::codes::WRITE_MULTIPLE_COILS_ID) => {
            let raw = flags
                .values
                .as_deref()
                .ok_or(CliError::MissingFlag("--values"))?;
            WritePayload::Coils(crate::validators::coil_list(raw)?)
        }
        Some(crate::codes::WRITE_MULTIPLE_REGISTERS_ID) => {
            let raw = flags
                .values
                .as_deref()
                .ok_or(CliError::MissingFlag("--values"))?;
            WritePayload::Registers(crate::validators::register_list(raw)?)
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

fn host_flag(flags: &RawFlags) -> Result<(), CliError> {
    if flags.host.is_none() {
        return Err(CliError::MissingFlag("--host"));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
