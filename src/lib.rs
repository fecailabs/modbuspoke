pub mod args;
pub mod cli;
pub mod client;
pub mod codes;
pub mod decode;
pub mod exceptions;
pub mod flagparse;
pub mod help;
pub mod hex;
pub mod jsonout;
pub mod mbap;
pub mod output;
pub mod pdu;
pub mod scan;
pub mod validators;

#[cfg(test)]
mod e2e;

#[cfg(test)]
mod fakesrv;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
