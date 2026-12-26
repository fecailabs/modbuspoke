use crate::args::{
    self, Globals, Invocation, Parsed, RawArgs, ReadArgs, ScanArgs, WriteArgs, WritePayload,
};
use crate::client::{Client, ClientError};
use crate::decode;
use crate::help;
use crate::jsonout;
use crate::output::{self, ReadOutput, WriteKind, WriteVerdict};
use crate::scan;
use crate::VERSION;
use std::io::IsTerminal;

pub const EXIT_OK: i32 = 0;
pub const EXIT_FAILURE: i32 = 1;
pub const EXIT_USAGE: i32 = 2;

pub fn run(argv: &[String]) -> i32 {
    match args::parse_args(argv) {
        Ok(Parsed::Help) => {
            println!("{}", help::help());
            EXIT_OK
        }
        Ok(Parsed::Version) => {
            println!("modbuspoke {VERSION}");
            EXIT_OK
        }
        Ok(Parsed::Command(invocation, globals)) => dispatch(invocation, &globals),
        Err(error) => {
            eprintln!("modbuspoke: {error}");
            EXIT_USAGE
        }
    }
}

fn dispatch(invocation: Invocation, globals: &Globals) -> i32 {
    let color = !globals.no_color && std::io::stdout().is_terminal();
    match invocation {
        Invocation::Read(args) => run_read(&args, globals, color),
        Invocation::Write(args) => run_write(&args, globals, color),
        Invocation::Scan(args) => run_scan(&args, globals, color),
        Invocation::Raw(args) => run_raw(&args, globals),
        Invocation::Decode(args) => run_decode(&args, globals),
    }
}

fn run_read(args: &ReadArgs, globals: &Globals, color: bool) -> i32 {
    let mut client = match open(globals) {
        Some(client) => client,
        None => return EXIT_FAILURE,
    };
    let rows = if args.fc.is_bit_read() {
        client
            .read_bits(args.fc, args.start, args.count)
            .map(|bits| {
                bits.iter()
                    .enumerate()
                    .map(|(offset, bit)| (args.start + offset as u16, u16::from(*bit)))
                    .collect::<Vec<(u16, u16)>>()
            })
    } else {
        client
            .read_registers(args.fc, args.start, args.count)
            .map(|values| {
                values
                    .iter()
                    .enumerate()
                    .map(|(offset, value)| (args.start + offset as u16, *value))
                    .collect::<Vec<(u16, u16)>>()
            })
    };
    match rows {
        Ok(rows) => {
            let view = ReadOutput {
                host: globals.host.clone(),
                port: globals.port,
                unit: globals.unit,
                fc: args.fc,
                start: args.start,
                rows,
            };
            finish_success(
                if globals.json {
                    jsonout::read(&view)
                } else {
                    output::render_read(&view, globals.quiet)
                },
                globals,
            )
        }
        Err(ClientError::Exception(exception)) => {
            eprintln!(
                "modbuspoke: unit {} replied {}",
                globals.unit,
                paint(color, "31", &output::exception_line(exception.code, false))
            );
            EXIT_FAILURE
        }
        Err(error) => {
            eprintln!("modbuspoke: {error}");
            EXIT_FAILURE
        }
    }
}

fn run_write(args: &WriteArgs, globals: &Globals, color: bool) -> i32 {
    let mut client = match open(globals) {
        Some(client) => client,
        None => return EXIT_FAILURE,
    };
    let outcome = match &args.payload {
        WritePayload::Coil(on) => client.write_single_coil(args.address, *on),
        WritePayload::Register(value) => client.write_single_register(args.address, *value),
        WritePayload::Coils(bits) => client.write_multiple_coils(args.address, bits),
        WritePayload::Registers(values) => client.write_multiple_registers(args.address, values),
    };
    let (verdict, failure) = match outcome {
        Ok(()) => (WriteVerdict::Ok, EXIT_OK),
        Err(ClientError::Exception(exception)) => {
            (WriteVerdict::Exception(exception.code), EXIT_FAILURE)
        }
        Err(ClientError::EchoMismatch { sent, got }) => {
            (WriteVerdict::EchoMismatch { sent, got }, EXIT_FAILURE)
        }
        Err(error) => {
            eprintln!("modbuspoke: {error}");
            return EXIT_FAILURE;
        }
    };
    let kind = write_kind(args);
    let text = if globals.json {
        jsonout::write(
            &globals.host,
            globals.port,
            globals.unit,
            args.fc.id(),
            &kind,
            &verdict,
        )
    } else {
        output::render_write(&kind, &verdict, globals.quiet, color)
    };
    if emit(text, globals.out.as_deref()).is_err() {
        eprintln!("modbuspoke: cannot write output");
        return EXIT_FAILURE;
    }
    failure
}

fn run_scan(args: &ScanArgs, globals: &Globals, color: bool) -> i32 {
    let entries = scan::scan(&globals.host, globals.port, &args.units, globals.timeout);
    let text = if globals.json {
        jsonout::scan(&globals.host, globals.port, &entries)
    } else {
        output::render_scan(&entries, &globals.host, globals.port, globals.quiet, color)
    };
    if emit(text, globals.out.as_deref()).is_err() {
        eprintln!("modbuspoke: cannot write output");
        return EXIT_FAILURE;
    }
    EXIT_OK
}

fn run_raw(args: &RawArgs, globals: &Globals) -> i32 {
    let unit = args.frame[6];
    let mut client = match Client::connect(&globals.host, globals.port, globals.timeout, unit) {
        Ok(client) => client,
        Err(error) => {
            eprintln!("modbuspoke: {error}");
            return EXIT_FAILURE;
        }
    };
    let response = match client.raw_transact(&args.frame) {
        Ok(bytes) => Some(bytes),
        Err(ClientError::Closed) => None,
        Err(error) => {
            eprintln!("modbuspoke: {error}");
            return EXIT_FAILURE;
        }
    };
    let text = if globals.json {
        jsonout::raw(&args.frame, response.as_deref())
    } else {
        output::render_raw(response.as_deref(), globals.quiet)
    };
    if emit(text, globals.out.as_deref()).is_err() {
        return EXIT_FAILURE;
    }
    EXIT_OK
}

fn run_decode(args: &args::DecodeArgs, globals: &Globals) -> i32 {
    match decode::decode_frame(&args.frame) {
        Ok(decoded) => {
            let text = if globals.json {
                jsonout::decode(&decoded)
            } else {
                output::render_decode(&decoded, globals.quiet)
            };
            if emit(text, globals.out.as_deref()).is_err() {
                return EXIT_FAILURE;
            }
            EXIT_OK
        }
        Err(error) => {
            eprintln!("modbuspoke: decode failed: {error}");
            EXIT_USAGE
        }
    }
}

fn write_kind(args: &WriteArgs) -> WriteKind {
    match &args.payload {
        WritePayload::Coil(on) => WriteKind::SingleCoil {
            address: args.address,
            on: *on,
        },
        WritePayload::Register(value) => WriteKind::SingleRegister {
            address: args.address,
            value: *value,
        },
        WritePayload::Coils(bits) => WriteKind::MultiCoil {
            address: args.address,
            quantity: bits.len(),
        },
        WritePayload::Registers(values) => WriteKind::MultiRegister {
            address: args.address,
            quantity: values.len(),
        },
    }
}

fn open(globals: &Globals) -> Option<Client> {
    match Client::connect(&globals.host, globals.port, globals.timeout, globals.unit) {
        Ok(client) => Some(client),
        Err(error) => {
            eprintln!("modbuspoke: {error}");
            None
        }
    }
}

fn finish_success(text: String, globals: &Globals) -> i32 {
    if emit(text, globals.out.as_deref()).is_err() {
        eprintln!("modbuspoke: cannot write output");
        return EXIT_FAILURE;
    }
    EXIT_OK
}

fn emit(text: String, out: Option<&std::path::Path>) -> std::io::Result<()> {
    let mut text = text;
    output::emit(&mut text, out)
}

fn paint(enabled: bool, code: &str, text: &str) -> String {
    if enabled {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.to_string()
    }
}
