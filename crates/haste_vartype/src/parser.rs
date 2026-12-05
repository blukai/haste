use crate::{Token, TokenError, TokenKind, Tokenizer};

#[derive(Debug)]
pub enum ParserError {
    TokenError(TokenError),
    UnexpectedToken(Token),
    ParseIntError {
        err: std::num::ParseIntError,
        token: Token,
    },
    // TODO: wrap an expr index into it.
    UnexpectedExpr,
}

impl std::error::Error for ParserError {}

impl std::fmt::Display for ParserError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self, f)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lit<'a> {
    Str(&'a str),
    Num(i64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr<'a> {
    Ident(&'a str),
    Lit(Lit<'a>),
    Pointer(Box<Expr<'a>>),
    Template {
        expr: Box<Expr<'a>>,
        args: Box<[Expr<'a>]>,
    },
    Array {
        expr: Box<Expr<'a>>,
        len: Box<Expr<'a>>,
    },
    Path(Box<[Expr<'a>]>),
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

    fn parse_path(&mut self, init_token: Token) -> Result<Expr<'a>, ParserError> {
        let first_segment = {
            let TokenKind::Ident = init_token.kind else {
                unreachable!();
            };
            Expr::Ident(&self.src[init_token.span.to_index_range()])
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
                    Expr::Ident(&self.src[maybe_segment_t.span.to_index_range()])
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
        Ok(Expr::Path(segments.into_boxed_slice()))
    }

    fn parse_args(
        &mut self,
        terminating_token_kind: TokenKind,
    ) -> Result<Box<[Expr<'a>]>, ParserError> {
        let maybe_term_t = self.peek_token();
        if maybe_term_t.kind == terminating_token_kind {
            self.next_token();
            return Ok(Box::new([]));
        }

        // TODO: this parser thing is stupid ^_^
        let mut exprs = vec![];
        loop {
            let expr = self.parse_expr()?;
            exprs.push(expr);

            let maybe_sep_or_term_t = self.peek_token();
            match maybe_sep_or_term_t.kind {
                TokenKind::Comma => {
                    self.next_token();
                }
                k if k == terminating_token_kind => {
                    self.next_token();
                    break;
                }
                _ => {
                    return Err(ParserError::UnexpectedToken(maybe_sep_or_term_t));
                }
            }
        }
        Ok(exprs.into_boxed_slice())
    }

    fn parse_expr(&mut self) -> Result<Expr<'a>, ParserError> {
        // NOTE: prefix or early out.
        let prefix_t = self.next_token();
        let prefix_expr = match prefix_t.kind {
            TokenKind::Ident => self.parse_path(prefix_t)?,
            TokenKind::Int => {
                let num = &self.src[prefix_t.span.to_index_range()];
                let num =
                    i64::from_str_radix(num, 10).map_err(|err| ParserError::ParseIntError {
                        err,
                        token: prefix_t,
                    })?;
                return Ok(Expr::Lit(Lit::Num(num)));
            }
            TokenKind::Minus => {
                let int_t = self.expect_token(|k| matches!(k, TokenKind::Int))?;
                let num = &self.src[int_t.span.to_index_range()];
                let num = i64::from_str_radix(num, 10)
                    .map_err(|err| ParserError::ParseIntError { err, token: int_t })?;
                return Ok(Expr::Lit(Lit::Num(-num)));
            }
            _ => return Err(ParserError::UnexpectedToken(prefix_t)),
        };

        // NOTE: postfix, if we got here.
        //   but can be multi-postfix (T<bla>[N], etc.).
        let mut prefix_expr = prefix_expr;
        loop {
            let postfix_t = self.peek_token();
            match postfix_t.kind {
                TokenKind::LAngle => {
                    self.next_token();
                    let args = self.parse_args(TokenKind::RAngle)?;
                    prefix_expr = Expr::Template {
                        expr: Box::new(prefix_expr),
                        args,
                    };
                }
                TokenKind::LSquare => {
                    self.next_token();
                    let len = self.parse_expr()?;
                    self.expect_token(|k| matches!(k, TokenKind::RSquare))?;
                    prefix_expr = Expr::Array {
                        expr: Box::new(prefix_expr),
                        len: Box::new(len),
                    };
                }
                TokenKind::Asterisk => {
                    self.next_token();
                    prefix_expr = Expr::Pointer(Box::new(prefix_expr));
                }
                TokenKind::Error(err) => return Err(ParserError::TokenError(err)),
                TokenKind::Eof => return Ok(prefix_expr),
                _ => return Ok(prefix_expr),
            }
        }
    }
}

pub fn parse(input: &str) -> Result<Expr<'_>, ParserError> {
    match Parser::new(input).parse_expr() {
        // NOTE: you don't want lone lits.
        Ok(Expr::Lit(..)) => Err(ParserError::UnexpectedExpr),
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
                UnexpectedExpr,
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

        let mut outputs: Vec<Result<Expr<'static>, ParserError>> = Vec::with_capacity(INPUTS.len());

        INPUTS.iter().for_each(|input| outputs.push(parse(input)));

        let expected = expect![[r#"
            [
                Ok(
                    Array {
                        expr: Ident(
                            "uint64",
                        ),
                        len: Lit(
                            Num(
                                256,
                            ),
                        ),
                    },
                ),
                Ok(
                    Pointer(
                        Ident(
                            "CDOTAGameManager",
                        ),
                    ),
                ),
                Ok(
                    Template {
                        expr: Ident(
                            "CNetworkUtlVectorBase",
                        ),
                        args: [
                            Template {
                                expr: Ident(
                                    "CHandle",
                                ),
                                args: [
                                    Ident(
                                        "CBasePlayerController",
                                    ),
                                ],
                            },
                        ],
                    },
                ),
                Ok(
                    Array {
                        expr: Template {
                            expr: Ident(
                                "CHandle",
                            ),
                            args: [
                                Ident(
                                    "CDOTASpecGraphPlayerData",
                                ),
                            ],
                        },
                        len: Lit(
                            Num(
                                24,
                            ),
                        ),
                    },
                ),
                Ok(
                    Array {
                        expr: Ident(
                            "CDOTA_AbilityDraftAbilityState",
                        ),
                        len: Ident(
                            "MAX_ABILITY_DRAFT_ABILITIES",
                        ),
                    },
                ),
                Ok(
                    Path(
                        [
                            Ident(
                                "CCitadel_Ability_Baba_BubblingBrew",
                            ),
                            Ident(
                                "EState",
                            ),
                        ],
                    ),
                ),
                Ok(
                    Template {
                        expr: Ident(
                            "CNetworkUtlVectorBase",
                        ),
                        args: [
                            Template {
                                expr: Ident(
                                    "CNetworkUtlVectorBase",
                                ),
                                args: [
                                    Ident(
                                        "EEvent",
                                    ),
                                    Ident(
                                        "NetworkVar_m_vecActiveEvents",
                                    ),
                                    Lit(
                                        Num(
                                            -1,
                                        ),
                                    ),
                                    Ident(
                                        "int",
                                    ),
                                ],
                            },
                        ],
                    },
                ),
            ]
        "#]];
        expected.assert_debug_eq(&outputs);

        Ok(())
    }
}
