#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("unknown char {0}")]
    UnknownChar(char),
    #[error("unexpected eof")]
    UnexpectedEof,
    #[error("unexpected token at {0}")]
    UnexpectedToken(u16),
    #[error("bad num at {0}")]
    BadNum(u16),
}
