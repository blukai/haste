#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: u16,
    pub end: u16,
}

// NOTE: custom implementation of Debug trait makes Span's debug printing more compact which
// improves readability.
impl std::fmt::Debug for Span {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_fmt(format_args!("Span {{ {}, {} }}", self.start, self.end))
    }
}

impl Span {
    #[inline]
    pub const fn new(start: u16, end: u16) -> Self {
        debug_assert!(start <= end);
        Self { start, end }
    }

    #[inline]
    pub fn to_index_range(self) -> std::ops::Range<usize> {
        self.start as usize..self.end as usize
    }
}

pub const EOF_CHAR: char = '\0';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenError {
    UnknownChar(char),
}

impl std::error::Error for TokenError {}

impl std::fmt::Display for TokenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self, f)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    LAngle,     // <
    RAngle,     // >
    LSquare,    // [
    RSquare,    // ]
    Asterisk,   // *
    Comma,      // ,
    Minus,      // -
    Ident,      // uint64, MAX_ABILITY_DRAFT_ABILITIES, etc..
    Int,        // 256
    ColonColon, // ::
    Error(TokenError),
    Eof,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

impl Token {
    #[inline]
    const fn new(kind: TokenKind, span: Span) -> Self {
        Self { kind, span }
    }
}

#[derive(Debug, Clone)]
pub struct Tokenizer<'a> {
    src: &'a str,
    pos: u16,
}

#[inline]
fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

#[inline]
fn is_ident_continue(c: char) -> bool {
    c.is_ascii_alphabetic() || c.is_ascii_digit() || c == '_'
}

impl<'a> Tokenizer<'a> {
    #[inline]
    pub fn new(src: &'a str) -> Self {
        Self { src, pos: 0 }
    }

    #[inline]
    fn peek_char(&self) -> char {
        self.src[self.pos as usize..]
            .chars()
            .next()
            .unwrap_or(EOF_CHAR)
    }

    #[inline]
    fn next_char(&mut self) -> char {
        self.src[self.pos as usize..]
            .chars()
            .next()
            .inspect(|c| self.pos += c.len_utf8() as u16)
            .unwrap_or(EOF_CHAR)
    }

    fn eat_while(&mut self, func: impl Fn(char) -> bool) {
        loop {
            let c = self.next_char();
            if !func(c) {
                let w = if c == EOF_CHAR { 0 } else { c.len_utf8() };
                self.pos -= w as u16;
                break;
            }
        }
    }

    #[inline]
    fn eat_whitespace(&mut self) {
        self.eat_while(char::is_whitespace);
    }

    #[inline]
    fn lex_ident(&mut self, start: u16) -> Token {
        self.eat_while(is_ident_continue);
        let end = self.pos;
        Token::new(TokenKind::Ident, Span::new(start, end))
    }

    #[inline]
    fn lex_int(&mut self, start: u16) -> Token {
        self.eat_while(|ch| ch.is_ascii_digit());
        let end = self.pos;
        Token::new(TokenKind::Int, Span::new(start, end))
    }

    #[inline(always)]
    pub fn next_token(&mut self) -> Token {
        loop {
            let start = self.pos;
            match self.next_char() {
                '<' => return Token::new(TokenKind::LAngle, Span::new(start, self.pos)),
                '>' => return Token::new(TokenKind::RAngle, Span::new(start, self.pos)),
                '[' => return Token::new(TokenKind::LSquare, Span::new(start, self.pos)),
                ']' => return Token::new(TokenKind::RSquare, Span::new(start, self.pos)),
                '*' => return Token::new(TokenKind::Asterisk, Span::new(start, self.pos)),
                ',' => return Token::new(TokenKind::Comma, Span::new(start, self.pos)),
                '-' => return Token::new(TokenKind::Minus, Span::new(start, self.pos)),
                ':' if self.peek_char() == ':' => {
                    _ = self.next_char();
                    return Token::new(TokenKind::ColonColon, Span::new(start, self.pos));
                }
                c if is_ident_start(c) => return self.lex_ident(start),
                c if c.is_ascii_digit() => return self.lex_int(start),
                c if c.is_whitespace() => {
                    self.eat_whitespace();
                }
                EOF_CHAR => return Token::new(TokenKind::Eof, Span::new(start, self.pos)),
                c => {
                    return Token::new(
                        TokenKind::Error(TokenError::UnknownChar(c)),
                        Span::new(start, self.pos),
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_works() {
        const VARTYPES: &str = r#"
uint64[256]
CDOTAGameManager*
CNetworkUtlVectorBase< CHandle< CBasePlayerController > >
CHandle< CDOTASpecGraphPlayerData >[24]
CDOTA_AbilityDraftAbilityState[MAX_ABILITY_DRAFT_ABILITIES]
CCitadel_Ability_Baba_BubblingBrew::EState
CNetworkUtlVectorBase< CNetworkUtlVectorBase< EEvent, NetworkVar_m_vecActiveEvents , -1, int > >
            "#;

        let mut tokenizer = Tokenizer::new(VARTYPES);
        loop {
            let t = tokenizer.next_token();
            match t.kind {
                TokenKind::Eof => break,
                TokenKind::Error(err) => panic!("bad token: {err}"),
                _ => {}
            }
        }
    }
}
