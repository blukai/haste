use crate::{Error, Span};

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum TokenKind<'a> {
    LAngle,         // <
    RAngle,         // >
    LSquare,        // [
    RSquare,        // ]
    Asterisk,       // *
    Comma,          // ,
    Minus,          // -
    Ident(&'a str), // uint64, MAX_ABILITY_DRAFT_ABILITIES, etc..
    Int(&'a str),   // 256
    ColonColon,     // ::
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Token<'a> {
    pub kind: TokenKind<'a>,
    pub span: Span,
}

impl<'a> Token<'a> {
    fn new(kind: TokenKind<'a>, span: Span) -> Self {
        Self { kind, span }
    }
}

#[derive(Debug, Clone)]
pub struct Tokenizer<'a> {
    input: &'a str,
    offset: usize,
}

#[inline(always)]
fn is_ident_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch == '_'
}

#[inline(always)]
fn is_ident_continue(ch: char) -> bool {
    ch.is_ascii_alphabetic() || ch.is_ascii_digit() || ch == '_'
}

impl<'a> Tokenizer<'a> {
    #[inline]
    pub fn new(input: &'a str) -> Self {
        Self { input, offset: 0 }
    }

    // ----

    #[inline]
    pub fn peek_char(&self) -> Option<char> {
        self.input[self.offset..].chars().next()
    }

    #[inline]
    pub fn next_char(&mut self) -> Option<char> {
        self.peek_char().map(|ch| {
            self.offset += ch.len_utf8();
            ch
        })
    }

    #[inline]
    pub fn prev_char(&self) -> Option<char> {
        self.input[..self.offset].chars().next_back()
    }

    pub fn eat_while(&mut self, func: impl Fn(char) -> bool) -> usize {
        let mut n = 0;
        while let Some(ch) = self.peek_char() {
            if !func(ch) {
                break;
            }
            n += 1;
            self.offset += ch.len_utf8();
        }
        n
    }

    #[inline]
    pub fn prev_offset(&self) -> usize {
        self.offset - self.prev_char().map_or(0, |ch| ch.len_utf8())
    }

    // ----

    #[inline]
    fn emit(&mut self, kind: TokenKind<'a>) -> Token<'a> {
        let start = self.prev_offset();
        let end = self.offset;
        Token::new(kind, Span::new(start as u16, end as u16))
    }

    #[inline]
    fn emit_ident(&mut self) -> Token<'a> {
        let start = self.prev_offset();
        self.eat_while(is_ident_continue);
        let end = self.offset;
        Token::new(
            TokenKind::Ident(&self.input[start..end]),
            Span::new(start as u16, end as u16),
        )
    }

    #[inline]
    fn emit_int(&mut self) -> Token<'a> {
        let start = self.prev_offset();
        self.eat_while(|ch| ch.is_ascii_digit());
        let end = self.offset;
        Token::new(
            TokenKind::Int(&self.input[start..end]),
            Span::new(start as u16, end as u16),
        )
    }

    #[inline]
    fn eat_whitespace(&mut self) {
        self.eat_while(|ch| ch.is_whitespace());
    }

    #[inline(always)]
    fn next_token(&mut self) -> Option<Result<Token<'a>, Error>> {
        loop {
            let Some(ch) = self.next_char() else {
                break None;
            };

            match ch {
                '<' => break Some(Ok(self.emit(TokenKind::LAngle))),
                '>' => break Some(Ok(self.emit(TokenKind::RAngle))),
                '[' => break Some(Ok(self.emit(TokenKind::LSquare))),
                ']' => break Some(Ok(self.emit(TokenKind::RSquare))),
                '*' => break Some(Ok(self.emit(TokenKind::Asterisk))),
                ',' => break Some(Ok(self.emit(TokenKind::Comma))),
                '-' => break Some(Ok(self.emit(TokenKind::Minus))),
                ':' if self.peek_char() == Some(':') => {
                    _ = self.next_char();
                    break Some(Ok(self.emit(TokenKind::ColonColon)));
                }
                ch if is_ident_start(ch) => break Some(Ok(self.emit_ident())),
                ch if ch.is_ascii_digit() => break Some(Ok(self.emit_int())),
                ch if ch.is_whitespace() => {
                    self.eat_whitespace();
                }
                _ => break Some(Err(Error::UnknownChar(ch))),
            }
        }
    }
}

impl<'a> Iterator for Tokenizer<'a> {
    type Item = Result<Token<'a>, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        self.next_token()
    }
}

#[cfg(test)]
mod tests {
    use expect_test::expect;

    use super::*;

    #[test]
    fn it_works() {
        const INPUT: &str = r#"
uint64[256]
CDOTAGameManager*
CNetworkUtlVectorBase< CHandle< CBasePlayerController > >
CHandle< CDOTASpecGraphPlayerData >[24]
CDOTA_AbilityDraftAbilityState[MAX_ABILITY_DRAFT_ABILITIES]
CCitadel_Ability_Baba_BubblingBrew::EState
CNetworkUtlVectorBase< CNetworkUtlVectorBase< EEvent, NetworkVar_m_vecActiveEvents , -1, int > >
            "#;

        let tokenizer = Tokenizer::new(INPUT);
        let tokens: Vec<Result<Token, Error>> = tokenizer.collect();

        let expected = expect![[r#"
            [
                Ok(
                    Token {
                        kind: Ident(
                            "uint64",
                        ),
                        span: Span { 1, 7 },
                    },
                ),
                Ok(
                    Token {
                        kind: LSquare,
                        span: Span { 7, 8 },
                    },
                ),
                Ok(
                    Token {
                        kind: Int(
                            "256",
                        ),
                        span: Span { 8, 11 },
                    },
                ),
                Ok(
                    Token {
                        kind: RSquare,
                        span: Span { 11, 12 },
                    },
                ),
                Ok(
                    Token {
                        kind: Ident(
                            "CDOTAGameManager",
                        ),
                        span: Span { 13, 29 },
                    },
                ),
                Ok(
                    Token {
                        kind: Asterisk,
                        span: Span { 29, 30 },
                    },
                ),
                Ok(
                    Token {
                        kind: Ident(
                            "CNetworkUtlVectorBase",
                        ),
                        span: Span { 31, 52 },
                    },
                ),
                Ok(
                    Token {
                        kind: LAngle,
                        span: Span { 52, 53 },
                    },
                ),
                Ok(
                    Token {
                        kind: Ident(
                            "CHandle",
                        ),
                        span: Span { 54, 61 },
                    },
                ),
                Ok(
                    Token {
                        kind: LAngle,
                        span: Span { 61, 62 },
                    },
                ),
                Ok(
                    Token {
                        kind: Ident(
                            "CBasePlayerController",
                        ),
                        span: Span { 63, 84 },
                    },
                ),
                Ok(
                    Token {
                        kind: RAngle,
                        span: Span { 85, 86 },
                    },
                ),
                Ok(
                    Token {
                        kind: RAngle,
                        span: Span { 87, 88 },
                    },
                ),
                Ok(
                    Token {
                        kind: Ident(
                            "CHandle",
                        ),
                        span: Span { 89, 96 },
                    },
                ),
                Ok(
                    Token {
                        kind: LAngle,
                        span: Span { 96, 97 },
                    },
                ),
                Ok(
                    Token {
                        kind: Ident(
                            "CDOTASpecGraphPlayerData",
                        ),
                        span: Span { 98, 122 },
                    },
                ),
                Ok(
                    Token {
                        kind: RAngle,
                        span: Span { 123, 124 },
                    },
                ),
                Ok(
                    Token {
                        kind: LSquare,
                        span: Span { 124, 125 },
                    },
                ),
                Ok(
                    Token {
                        kind: Int(
                            "24",
                        ),
                        span: Span { 125, 127 },
                    },
                ),
                Ok(
                    Token {
                        kind: RSquare,
                        span: Span { 127, 128 },
                    },
                ),
                Ok(
                    Token {
                        kind: Ident(
                            "CDOTA_AbilityDraftAbilityState",
                        ),
                        span: Span { 129, 159 },
                    },
                ),
                Ok(
                    Token {
                        kind: LSquare,
                        span: Span { 159, 160 },
                    },
                ),
                Ok(
                    Token {
                        kind: Ident(
                            "MAX_ABILITY_DRAFT_ABILITIES",
                        ),
                        span: Span { 160, 187 },
                    },
                ),
                Ok(
                    Token {
                        kind: RSquare,
                        span: Span { 187, 188 },
                    },
                ),
                Ok(
                    Token {
                        kind: Ident(
                            "CCitadel_Ability_Baba_BubblingBrew",
                        ),
                        span: Span { 189, 223 },
                    },
                ),
                Ok(
                    Token {
                        kind: ColonColon,
                        span: Span { 224, 225 },
                    },
                ),
                Ok(
                    Token {
                        kind: Ident(
                            "EState",
                        ),
                        span: Span { 225, 231 },
                    },
                ),
                Ok(
                    Token {
                        kind: Ident(
                            "CNetworkUtlVectorBase",
                        ),
                        span: Span { 232, 253 },
                    },
                ),
                Ok(
                    Token {
                        kind: LAngle,
                        span: Span { 253, 254 },
                    },
                ),
                Ok(
                    Token {
                        kind: Ident(
                            "CNetworkUtlVectorBase",
                        ),
                        span: Span { 255, 276 },
                    },
                ),
                Ok(
                    Token {
                        kind: LAngle,
                        span: Span { 276, 277 },
                    },
                ),
                Ok(
                    Token {
                        kind: Ident(
                            "EEvent",
                        ),
                        span: Span { 278, 284 },
                    },
                ),
                Ok(
                    Token {
                        kind: Comma,
                        span: Span { 284, 285 },
                    },
                ),
                Ok(
                    Token {
                        kind: Ident(
                            "NetworkVar_m_vecActiveEvents",
                        ),
                        span: Span { 286, 314 },
                    },
                ),
                Ok(
                    Token {
                        kind: Comma,
                        span: Span { 315, 316 },
                    },
                ),
                Ok(
                    Token {
                        kind: Minus,
                        span: Span { 317, 318 },
                    },
                ),
                Ok(
                    Token {
                        kind: Int(
                            "1",
                        ),
                        span: Span { 318, 319 },
                    },
                ),
                Ok(
                    Token {
                        kind: Comma,
                        span: Span { 319, 320 },
                    },
                ),
                Ok(
                    Token {
                        kind: Ident(
                            "int",
                        ),
                        span: Span { 321, 324 },
                    },
                ),
                Ok(
                    Token {
                        kind: RAngle,
                        span: Span { 325, 326 },
                    },
                ),
                Ok(
                    Token {
                        kind: RAngle,
                        span: Span { 327, 328 },
                    },
                ),
            ]
        "#]];
        expected.assert_debug_eq(&tokens);
    }
}
