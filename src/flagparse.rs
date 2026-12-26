use crate::args::{CliError, MAX_TIMEOUT_SECS};
use std::path::PathBuf;

#[derive(Default)]
pub(crate) struct RawFlags {
    pub(crate) host: Option<String>,
    pub(crate) port: Option<u16>,
    pub(crate) unit: Option<u8>,
    pub(crate) function: Option<u8>,
    pub(crate) start: Option<u16>,
    pub(crate) count: Option<u16>,
    pub(crate) address: Option<u16>,
    pub(crate) value: Option<u16>,
    pub(crate) values: Option<String>,
    pub(crate) units: Option<String>,
    pub(crate) hex: Option<String>,
    pub(crate) timeout: Option<f64>,
    pub(crate) out: Option<PathBuf>,
    pub(crate) json: bool,
    pub(crate) quiet: bool,
    pub(crate) no_color: bool,
    pub(crate) lab: bool,
}

pub(crate) fn collect_flags(args: &[String]) -> Result<RawFlags, CliError> {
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
