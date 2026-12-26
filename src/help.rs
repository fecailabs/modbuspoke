use crate::VERSION;

pub fn help() -> String {
    format!(
        "\
modbuspoke {VERSION} - modbus tcp master for authorised ics lab assessments

usage:
  modbuspoke read   --host H [-p PORT] [-u UNIT] [-f FC] [--start N] [--count N] [flags]
  modbuspoke write  --host H [-p PORT] [-u UNIT] --fc FC --addr N (--value V | --values V,V,...) --lab
  modbuspoke scan   --host H [-p PORT] --units SPEC [flags]
  modbuspoke raw    --host H [-p PORT] --hex FRAME [flags]
  modbuspoke decode --hex FRAME [flags]
  modbuspoke -h | -version

modes:
  read    fc1 coils, fc2 discrete inputs, fc3 holding registers, fc4 input registers
  write   fc5 coil single, fc6 register single, fc15 coils multiple, fc16 registers multiple
  scan    probe unit ids with an fc3 read of one register at address 0
  raw     send a raw mbap+pdu frame and print the response hex
  decode  parse a frame offline and print mbap and pdu fields

flags:
  --host H      target host or ip
  -p PORT       tcp port (default 502)
  -u UNIT       unit id 1-247 (default 1)
  -f FC         function code: read 1|2|3|4, write 5|6|15|16
  --start N     read start address (default 0)
  --count N     read quantity (default 1)
  --addr N      write address
  --value V     single write value (fc5: 0 or 1)
  --values LIST comma separated values for fc15 and fc16 (fc15: 0 or 1)
  --units SPEC  unit scan list: 1-16, 1,3,5 or mixed 1-4,7
  --hex FRAME   raw frame hex, e.g. 000100000006010300000001
  --lab         confirm the target is an authorised lab device (required to write)
  -t SECONDS    io timeout, fractions allowed (default 2)
  --json        emit json instead of text
  -o FILE       write output to file
  -q            quiet: data lines only
  -nc           disable ansi colors
  -h            this help
  -version      print version

examples:
  modbuspoke read --host 10.0.0.5 -u 1 -f 3 --start 0 --count 5
  modbuspoke write --host 10.0.0.5 -u 1 --fc 6 --addr 4 --value 1234 --lab
  modbuspoke write --host 10.0.0.5 -u 1 --fc 16 --addr 0 --values 10,20,30 --lab
  modbuspoke scan --host 10.0.0.5 --units 1-16
  modbuspoke raw --host 10.0.0.5 --hex 000100000006010300000001
  modbuspoke decode --hex 000100000006010300000001

exit codes:
  0 success
  1 runtime failure: timeout, exception response, connection problem
  2 usage error or offline decode failure

writes change device state and are refused unless --lab is passed.

scope: authorised security testing and research only. use it only against
systems you own or are explicitly permitted to assess.
"
    )
}
