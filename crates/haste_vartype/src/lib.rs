//! overengineered piece of crap.

mod parser;
mod tokenizer;

pub use parser::{Expr, Lit, ParserError, parse};
pub use tokenizer::{Token, TokenError, TokenKind, Tokenizer};
