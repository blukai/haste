use crate::{Span, Token, TokenError, TokenKind, Tokenizer};

#[derive(Debug)]
pub enum ParserError {
    TokenError(TokenError),
    UnexpectedToken(Token),
    ParseIntError {
        err: std::num::ParseIntError,
        token: Token,
    },
    // TODO: wrap an item index into it.
    UnexpectedItem,
}

impl std::error::Error for ParserError {}

impl std::fmt::Display for ParserError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self, f)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemKind {
    Ident,
    LitInt(i64),
    Pointer(Box<Item>),
    Template { base: Box<Item>, args: Box<[Item]> },
    Array { base: Box<Item>, len: Box<Item> },
    Path(Box<[Item]>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub kind: ItemKind,
    pub span: Span,
}

#[derive(Debug, Clone)]
struct Parser<'a> {
    src: &'a str,
    tokenizer: Tokenizer<'a>,
    peeked_token: Option<Token>,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            tokenizer: Tokenizer::new(src),
            peeked_token: None,
        }
    }

    #[inline]
    fn peek_token(&mut self) -> Token {
        *self
            .peeked_token
            .get_or_insert_with(|| self.tokenizer.next_token())
    }

    #[inline]
    fn next_token(&mut self) -> Token {
        self.peeked_token
            .take()
            .unwrap_or_else(|| self.tokenizer.next_token())
    }

    #[inline]
    fn expect_token<F>(&mut self, f: F) -> Result<Token, ParserError>
    where
        F: FnOnce(&TokenKind) -> bool,
    {
        let t = self.next_token();
        match t.kind {
            k if f(&k) => Ok(t),
            _ => Err(ParserError::UnexpectedToken(t)),
        }
    }

    #[inline]
    fn make_item(&self, kind: ItemKind, span: Span) -> Item {
        Item { kind, span }
    }

    fn parse_path(&mut self, init_token: Token) -> Result<Item, ParserError> {
        let first_segment = {
            let TokenKind::Ident = init_token.kind else {
                unreachable!();
            };
            self.make_item(ItemKind::Ident, init_token.span)
        };
        // TODO: don't return a single segment kind of thing; always return a path kind of thing.
        let maybe_separator_t = self.peek_token();
        match maybe_separator_t.kind {
            TokenKind::ColonColon => {
                self.next_token();
            }
            _ => return Ok(first_segment),
        }

        let mut segments = vec![first_segment];
        loop {
            let maybe_segment_t = self.peek_token();
            let segment = match maybe_segment_t.kind {
                TokenKind::Ident => {
                    self.next_token();
                    self.make_item(ItemKind::Ident, maybe_segment_t.span)
                }
                _ => break,
            };
            segments.push(segment);

            let maybe_separator_t = self.peek_token();
            match maybe_separator_t.kind {
                TokenKind::ColonColon => {
                    self.next_token();
                }
                _ => break,
            }
        }
        let span = Span::new(
            segments.first().unwrap().span.start,
            segments.last().unwrap().span.end,
        );
        Ok(self.make_item(ItemKind::Path(segments.into_boxed_slice()), span))
    }

    fn parse_args(
        &mut self,
        terminating_token_kind: TokenKind,
    ) -> Result<Box<[Item]>, ParserError> {
        let maybe_term_t = self.peek_token();
        if maybe_term_t.kind == terminating_token_kind {
            return Ok(Box::new([]));
        }

        // TODO: this parser thing is stupid ^_^
        let mut args = vec![];
        loop {
            let item = self.parse_item()?;
            args.push(item);

            let maybe_sep_or_term_t = self.peek_token();
            match maybe_sep_or_term_t.kind {
                TokenKind::Comma => {
                    self.next_token();
                }
                k if k == terminating_token_kind => {
                    break;
                }
                _ => {
                    return Err(ParserError::UnexpectedToken(maybe_sep_or_term_t));
                }
            }
        }
        Ok(args.into_boxed_slice())
    }

    fn parse_item(&mut self) -> Result<Item, ParserError> {
        // NOTE: prefix or early out.
        let prefix_t = self.next_token();
        let prefix_item = match prefix_t.kind {
            TokenKind::Ident => self.parse_path(prefix_t)?,
            TokenKind::Int => {
                let int = &self.src[prefix_t.span.to_index_range()];
                let int =
                    i64::from_str_radix(int, 10).map_err(|err| ParserError::ParseIntError {
                        err,
                        token: prefix_t,
                    })?;
                return Ok(self.make_item(ItemKind::LitInt(int), prefix_t.span));
            }
            TokenKind::Minus => {
                let int_t = self.expect_token(|k| matches!(k, TokenKind::Int))?;
                let int = &self.src[int_t.span.to_index_range()];
                let int = i64::from_str_radix(int, 10)
                    .map_err(|err| ParserError::ParseIntError { err, token: int_t })?;
                return Ok(self.make_item(
                    ItemKind::LitInt(-int),
                    Span::new(prefix_t.span.start, int_t.span.end),
                ));
            }
            _ => return Err(ParserError::UnexpectedToken(prefix_t)),
        };

        // NOTE: postfix, if we got here.
        //   but can be multi-postfix (T<bla>[N], etc.).
        let mut prefix_item = prefix_item;
        loop {
            let postfix_t = self.peek_token();
            match postfix_t.kind {
                TokenKind::LAngle => {
                    let langle_t = self.next_token();
                    let args = self.parse_args(TokenKind::RAngle)?;
                    let rangle_t = self.expect_token(|k| matches!(k, TokenKind::RAngle))?;
                    prefix_item = self.make_item(
                        ItemKind::Template {
                            base: Box::new(prefix_item),
                            args,
                        },
                        Span::new(langle_t.span.start, rangle_t.span.end),
                    );
                }
                TokenKind::LSquare => {
                    let lsquare_t = self.next_token();
                    let len = self.parse_item()?;
                    let rsquare_t = self.expect_token(|k| matches!(k, TokenKind::RSquare))?;
                    prefix_item = self.make_item(
                        ItemKind::Array {
                            base: Box::new(prefix_item),
                            len: Box::new(len),
                        },
                        Span::new(lsquare_t.span.start, rsquare_t.span.end),
                    );
                }
                TokenKind::Asterisk => {
                    let asterisk_t = self.next_token();
                    let span = Span::new(prefix_item.span.start, asterisk_t.span.end);
                    prefix_item = self.make_item(ItemKind::Pointer(Box::new(prefix_item)), span);
                }
                TokenKind::Error(err) => return Err(ParserError::TokenError(err)),
                TokenKind::Eof => return Ok(prefix_item),
                _ => return Ok(prefix_item),
            }
        }
    }
}

pub fn parse(input: &str) -> Result<Item, ParserError> {
    match Parser::new(input).parse_item() {
        // NOTE: you don't want lone lits.
        Ok(Item {
            kind: ItemKind::LitInt(..),
            ..
        }) => Err(ParserError::UnexpectedItem),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use expect_test::expect;

    use super::*;

    #[test]
    fn unexpected_eof() {
        let result = parse("");
        let expected = expect![[r#"
            Err(
                UnexpectedToken(
                    Token {
                        kind: Eof,
                        span: Span { 0, 0 },
                    },
                ),
            )
        "#]];
        expected.assert_debug_eq(&result);
    }

    #[test]
    fn unexpected_token() {
        let result = parse("42");
        let expected = expect![[r#"
            Err(
                UnexpectedItem,
            )
        "#]];
        expected.assert_debug_eq(&result);
    }

    #[test]
    fn it_works() -> Result<(), ParserError> {
        const INPUTS: &[&'static str] = &[
            "uint64[256]",
            "CDOTAGameManager*",
            "CNetworkUtlVectorBase< CHandle< CBasePlayerController > >",
            "CHandle< CDOTASpecGraphPlayerData >[24]",
            "CDOTA_AbilityDraftAbilityState[MAX_ABILITY_DRAFT_ABILITIES]",
            "CCitadel_Ability_Baba_BubblingBrew::EState",
            "CNetworkUtlVectorBase< CNetworkUtlVectorBase< EEvent, NetworkVar_m_vecActiveEvents , -1, int > >",
        ];

        let mut outputs: Vec<Result<Item, ParserError>> = Vec::with_capacity(INPUTS.len());

        INPUTS.iter().for_each(|input| outputs.push(parse(input)));

        let expected = expect![[r#"
            [
                Ok(
                    Item {
                        kind: Array {
                            base: Item {
                                kind: Ident,
                                span: Span { 0, 6 },
                            },
                            len: Item {
                                kind: LitInt(
                                    256,
                                ),
                                span: Span { 7, 10 },
                            },
                        },
                        span: Span { 6, 11 },
                    },
                ),
                Ok(
                    Item {
                        kind: Pointer(
                            Item {
                                kind: Ident,
                                span: Span { 0, 16 },
                            },
                        ),
                        span: Span { 0, 17 },
                    },
                ),
                Ok(
                    Item {
                        kind: Template {
                            base: Item {
                                kind: Ident,
                                span: Span { 0, 21 },
                            },
                            args: [
                                Item {
                                    kind: Template {
                                        base: Item {
                                            kind: Ident,
                                            span: Span { 23, 30 },
                                        },
                                        args: [
                                            Item {
                                                kind: Ident,
                                                span: Span { 32, 53 },
                                            },
                                        ],
                                    },
                                    span: Span { 30, 55 },
                                },
                            ],
                        },
                        span: Span { 21, 57 },
                    },
                ),
                Ok(
                    Item {
                        kind: Array {
                            base: Item {
                                kind: Template {
                                    base: Item {
                                        kind: Ident,
                                        span: Span { 0, 7 },
                                    },
                                    args: [
                                        Item {
                                            kind: Ident,
                                            span: Span { 9, 33 },
                                        },
                                    ],
                                },
                                span: Span { 7, 35 },
                            },
                            len: Item {
                                kind: LitInt(
                                    24,
                                ),
                                span: Span { 36, 38 },
                            },
                        },
                        span: Span { 35, 39 },
                    },
                ),
                Ok(
                    Item {
                        kind: Array {
                            base: Item {
                                kind: Ident,
                                span: Span { 0, 30 },
                            },
                            len: Item {
                                kind: Ident,
                                span: Span { 31, 58 },
                            },
                        },
                        span: Span { 30, 59 },
                    },
                ),
                Ok(
                    Item {
                        kind: Path(
                            [
                                Item {
                                    kind: Ident,
                                    span: Span { 0, 34 },
                                },
                                Item {
                                    kind: Ident,
                                    span: Span { 36, 42 },
                                },
                            ],
                        ),
                        span: Span { 0, 42 },
                    },
                ),
                Ok(
                    Item {
                        kind: Template {
                            base: Item {
                                kind: Ident,
                                span: Span { 0, 21 },
                            },
                            args: [
                                Item {
                                    kind: Template {
                                        base: Item {
                                            kind: Ident,
                                            span: Span { 23, 44 },
                                        },
                                        args: [
                                            Item {
                                                kind: Ident,
                                                span: Span { 46, 52 },
                                            },
                                            Item {
                                                kind: Ident,
                                                span: Span { 54, 82 },
                                            },
                                            Item {
                                                kind: LitInt(
                                                    -1,
                                                ),
                                                span: Span { 85, 87 },
                                            },
                                            Item {
                                                kind: Ident,
                                                span: Span { 89, 92 },
                                            },
                                        ],
                                    },
                                    span: Span { 44, 94 },
                                },
                            ],
                        },
                        span: Span { 21, 96 },
                    },
                ),
            ]
        "#]];
        expected.assert_debug_eq(&outputs);

        Ok(())
    }
}
