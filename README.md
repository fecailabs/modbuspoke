# modbuspoke

Modbus TCP master for authorised ICS lab assessments: register and coil
read/write, unit scan, raw frame codec. Written in Rust with the standard
library only, no external crates.

It speaks just enough MBAP + Modbus TCP to read and write coils and registers,
enumerate responsive unit ids on a PLC, and inspect or forge individual frames
during pipeline debugging.

## Warning

Writes change device state on Modbus equipment. modbuspoke refuses every write
unless you pass `--lab`, which asserts the target is a lab device you are
authorised to modify. Reads, scans, raw sends, and offline decodes run without
the flag.

Only use modbuspoke against systems you own or are explicitly permitted to
assess.

## Install

```bash
git clone https://github.com/fecailabs/modbuspoke
cd modbuspoke
cargo build --release
```

The binary lands in `target/release/modbuspoke`. A current Rust 2021 edition
toolchain is enough; there is nothing to install besides rustc and cargo.

## Modes

### read

Read coils (fc1), discrete inputs (fc2), holding registers (fc3), or input
registers (fc4) and print values with their addresses.

```console
$ modbuspoke read --host 10.0.0.5 -u 1 -f 3 --start 40 --count 4
unit 1 read holding registers start 40 count 4 via 10.0.0.5:502
0040  400
0041  410
0042  420
0043  430
```

`--json` switches to a machine-readable shape:

```json
{"mode":"read","host":"10.0.0.5","port":502,"unit":1,"function":3,"function_name":"read holding registers","start":0,"count":2,"values":[{"address":0,"value":100},{"address":1,"value":200}]}
```

### write

Write a single coil (fc5), single register (fc6), multiple coils (fc15), or
multiple registers (fc16). The device echo is compared against the request and
the verdict is printed; a mismatch or an exception response is reported
explicitly.

```console
$ modbuspoke write --host 10.0.0.5 -u 1 --fc 6 --addr 4 --value 1234 --lab
ok: register 4 = 1234 (echo confirmed)

$ modbuspoke write --host 10.0.0.5 -u 1 --fc 16 --addr 0 --values 10,20,30 --lab
ok: 3 registers at 0 (echo confirmed)

$ modbuspoke write --host 10.0.0.5 -u 1 --fc 5 --addr 2 --value 1 --lab
ok: coil 2 = on (echo confirmed)

$ modbuspoke write --host 10.0.0.5 -u 1 --fc 6 --addr 4 --value 1234
modbuspoke: write refused: the --lab flag is required
  writes change device state on the target. rerun with --lab
  to confirm the target is an authorised lab device.
```

fc5 and fc15 accept only `0` or `1` per coil. Without `--lab` the write exits
with code 2 before touching the network.

### scan

Probe every unit id in a list or range with an fc3 read of one register at
address 0. Responding units, exception codes, and silent units are all
reported, so the output doubles as a unit-id enumeration.

```console
$ modbuspoke scan --host 10.0.0.5 --units 1-16
scan 10.0.0.5:502
unit 1 responding: 0000=0
unit 2 exception 02 (Illegal Data Address)
unit 3 no response
```

`-q` drops the header and the `no response` lines. Unit specs accept ranges,
lists, and mixtures: `1-16`, `1,3,5`, `1-4,7`.

### raw

Send one hand-crafted MBAP+PDU frame and print the response hex. Useful for
replaying captures, poking odd unit ids, and pipeline debugging.

```console
$ modbuspoke raw --host 10.0.0.5 --hex 000100000006010300000001
response 11 bytes: 0001000000050103020000
```

The frame must carry a consistent MBAP length field; modbuspoke validates it
before sending.

### decode

Parse a frame offline and print its MBAP header and PDU fields. Pairs well
with `raw` in a pipe.

```console
$ modbuspoke decode --hex 000100000006010300000001
mbap  transaction=1 protocol=0 length=6 unit=1
pdu   function=03 (read holding registers) request start=0 count=1

$ modbuspoke raw --host 10.0.0.5 --hex 000100000006010300000001 -q | modbuspoke decode --hex "$(cat)"
```

decode recognises read requests, register and bit replies, write echoes and
acks, and exception responses (with the standard code label). It never touches
the network.

## Flags

| flag | meaning |
| --- | --- |
| `--host H` | target host or ip |
| `-p PORT` | tcp port (default 502) |
| `-u UNIT` | unit id 1-247 (default 1) |
| `-f FC` | function code: read 1\|2\|3\|4, write 5\|6\|15\|16 |
| `--start N` | read start address (default 0) |
| `--count N` | read quantity (default 1) |
| `--addr N` | write address |
| `--value V` | single write value (fc5: 0 or 1) |
| `--values LIST` | comma separated values for fc15/fc16 |
| `--units SPEC` | scan list: `1-16`, `1,3,5`, `1-4,7` |
| `--hex FRAME` | raw frame hex for `raw` and `decode` |
| `--lab` | confirm the target is an authorised lab device (required to write) |
| `-t SECONDS` | io timeout, fractions allowed (default 2) |
| `--json` | emit json instead of text |
| `-o FILE` | write output to file |
| `-q` | quiet: data lines only |
| `-nc` | disable ansi colors |
| `-h` | help |
| `-version` | print version |

Colors are applied to scan and write verdicts on terminals only; `-nc` forces
them off. Exit codes: `0` success, `1` runtime failure (timeout, exception
response, connection problem), `2` usage error or offline decode failure.

## Library use

The crate builds as a library too. The modules map one-to-one onto the
protocol layers:

- `mbap` header encode/decode with strict length and protocol checks
- `codes` function codes with read limits and names
- `pdu` request builders, response parser, bit packing
- `exceptions` exception codes 01-0B with standard labels
- `decode` offline whole-frame parser
- `client` TcpStream client with transaction id tracking and echo verification
- `scan` unit id enumeration
- `output` and `jsonout` text and json rendering
- `hex` frame hex codec
- `args`, `flagparse`, `validators`, `help` parsing, value and unit
  validation, the lab guard, and usage text
- `cli` dispatch over the modes

```rust
use modbuspoke::client::Client;
use modbuspoke::codes::FunctionCode;
use std::time::Duration;

let mut client = Client::connect("10.0.0.5", 502, Duration::from_secs(2), 1)?;
let values = client.read_registers(FunctionCode::ReadHoldingRegisters, 0, 5)?;
```

## Development

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

The test suite is offline and deterministic: exact byte vectors for the frame
codecs, canned responses, a scripted in-process Modbus TCP server
(`TcpListener`) driving end-to-end read/write/scan/raw/timeout flows, and
parser-level tests for the `--lab` guard. CI runs the same three checks.

## Scope

modbuspoke is for authorised security testing and research. Only use it
against systems you own or are explicitly permitted to assess.

## License

MIT, see [LICENSE](LICENSE).
