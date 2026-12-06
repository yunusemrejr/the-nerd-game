//! nerd-json: a small, strict JSON parser and a streaming writer. No dependencies.
//!
//! The parser keeps object key order and reports errors with byte offset, line and column.
//! The writer appends to one reusable `String`, so a steady-state frame message allocates nothing.

mod parse;
mod value;
mod write;

pub use parse::{parse, ParseError, MAX_DEPTH};
pub use value::Value;
pub use write::JsonWriter;
