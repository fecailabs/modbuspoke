pub mod client;
pub mod decode;
pub mod hex;
pub mod mbap;
pub mod pdu;

#[cfg(test)]
mod fakesrv;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
