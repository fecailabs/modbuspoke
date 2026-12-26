# Changelog

## 0.1.0

Initial release.

- Modbus TCP master over a raw `TcpStream` client with transaction id
  tracking, unit and protocol verification, and device echo checking.
- `read` mode for coils (fc1), discrete inputs (fc2), holding registers
  (fc3), and input registers (fc4) with addressed text or json output.
- `write` mode for single coil (fc5), single register (fc6), multiple coils
  (fc15), and multiple registers (fc16), gated behind the `--lab` authorised
  lab flag.
- `scan` mode enumerating unit ids with fc3 probes, reporting responding
  units, exception codes, and silent units.
- `raw` mode sending hand-crafted frames and printing response hex.
- `decode` mode parsing frames offline: MBAP header, read requests, register
  and bit replies, write echoes and acks, exception codes 01-0B with labels.
- Standard-library-only Rust implementation; deterministic offline test
  suite including a scripted in-process Modbus TCP server.
