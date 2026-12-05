use crate::{Span, Token, TokenError, TokenKind, Tokenizer};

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

// TODO: rename to ItemKind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExprKind {
    Ident,
    LitInt(i64),
    Pointer(Box<Expr>),
    Template { expr: Box<Expr>, args: Box<[Expr]> },
    Array { expr: Box<Expr>, len: Box<Expr> },
    Path(Box<[Expr]>),
}

// TODO: rename to ItemKind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expr {
    pub kind: ExprKind,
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
    fn make_expr(&self, kind: ExprKind, span: Span) -> Expr {
        Expr { kind, span }
    }

    fn parse_path(&mut self, init_token: Token) -> Result<Expr, ParserError> {
        let first_segment = {
            let TokenKind::Ident = init_token.kind else {
                unreachable!();
            };
            self.make_expr(ExprKind::Ident, init_token.span)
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
                    self.make_expr(ExprKind::Ident, maybe_segment_t.span)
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
        Ok(self.make_expr(ExprKind::Path(segments.into_boxed_slice()), span))
    }

    fn parse_args(
        &mut self,
        terminating_token_kind: TokenKind,
    ) -> Result<Box<[Expr]>, ParserError> {
        let maybe_term_t = self.peek_token();
        if maybe_term_t.kind == terminating_token_kind {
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
                    break;
                }
                _ => {
                    return Err(ParserError::UnexpectedToken(maybe_sep_or_term_t));
                }
            }
        }
        Ok(exprs.into_boxed_slice())
    }

    fn parse_expr(&mut self) -> Result<Expr, ParserError> {
        // NOTE: prefix or early out.
        let prefix_t = self.next_token();
        let prefix_expr = match prefix_t.kind {
            TokenKind::Ident => self.parse_path(prefix_t)?,
            TokenKind::Int => {
                let int = &self.src[prefix_t.span.to_index_range()];
                let int =
                    i64::from_str_radix(int, 10).map_err(|err| ParserError::ParseIntError {
                        err,
                        token: prefix_t,
                    })?;
                return Ok(self.make_expr(ExprKind::LitInt(int), prefix_t.span));
            }
            TokenKind::Minus => {
                let int_t = self.expect_token(|k| matches!(k, TokenKind::Int))?;
                let int = &self.src[int_t.span.to_index_range()];
                let int = i64::from_str_radix(int, 10)
                    .map_err(|err| ParserError::ParseIntError { err, token: int_t })?;
                return Ok(self.make_expr(
                    ExprKind::LitInt(-int),
                    Span::new(prefix_t.span.start, int_t.span.end),
                ));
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
                    let langle_t = self.next_token();
                    let args = self.parse_args(TokenKind::RAngle)?;
                    let rangle_t = self.expect_token(|k| matches!(k, TokenKind::RAngle))?;
                    prefix_expr = self.make_expr(
                        ExprKind::Template {
                            expr: Box::new(prefix_expr),
                            args,
                        },
                        Span::new(langle_t.span.start, rangle_t.span.end),
                    );
                }
                TokenKind::LSquare => {
                    let lsquare_t = self.next_token();
                    let len = self.parse_expr()?;
                    let rsquare_t = self.expect_token(|k| matches!(k, TokenKind::RSquare))?;
                    prefix_expr = self.make_expr(
                        ExprKind::Array {
                            expr: Box::new(prefix_expr),
                            len: Box::new(len),
                        },
                        Span::new(lsquare_t.span.start, rsquare_t.span.end),
                    );
                }
                TokenKind::Asterisk => {
                    let asterisk_t = self.next_token();
                    let span = Span::new(prefix_expr.span.start, asterisk_t.span.end);
                    prefix_expr = self.make_expr(ExprKind::Pointer(Box::new(prefix_expr)), span);
                }
                TokenKind::Error(err) => return Err(ParserError::TokenError(err)),
                TokenKind::Eof => return Ok(prefix_expr),
                _ => return Ok(prefix_expr),
            }
        }
    }
}

pub fn parse(input: &str) -> Result<Expr, ParserError> {
    match Parser::new(input).parse_expr() {
        // NOTE: you don't want lone lits.
        Ok(Expr {
            kind: ExprKind::LitInt(..),
            ..
        }) => Err(ParserError::UnexpectedExpr),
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

        let mut outputs: Vec<Result<Expr, ParserError>> = Vec::with_capacity(INPUTS.len());

        INPUTS.iter().for_each(|input| outputs.push(parse(input)));

        let expected = expect![[r#"
            [
                Ok(
                    Expr {
                        kind: Array {
                            expr: Expr {
                                kind: Ident,
                                span: Span { 0, 6 },
                            },
                            len: Expr {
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
                    Expr {
                        kind: Pointer(
                            Expr {
                                kind: Ident,
                                span: Span { 0, 16 },
                            },
                        ),
                        span: Span { 0, 17 },
                    },
                ),
                Ok(
                    Expr {
                        kind: Template {
                            expr: Expr {
                                kind: Ident,
                                span: Span { 0, 21 },
                            },
                            args: [
                                Expr {
                                    kind: Template {
                                        expr: Expr {
                                            kind: Ident,
                                            span: Span { 23, 30 },
                                        },
                                        args: [
                                            Expr {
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
                    Expr {
                        kind: Array {
                            expr: Expr {
                                kind: Template {
                                    expr: Expr {
                                        kind: Ident,
                                        span: Span { 0, 7 },
                                    },
                                    args: [
                                        Expr {
                                            kind: Ident,
                                            span: Span { 9, 33 },
                                        },
                                    ],
                                },
                                span: Span { 7, 35 },
                            },
                            len: Expr {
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
                    Expr {
                        kind: Array {
                            expr: Expr {
                                kind: Ident,
                                span: Span { 0, 30 },
                            },
                            len: Expr {
                                kind: Ident,
                                span: Span { 31, 58 },
                            },
                        },
                        span: Span { 30, 59 },
                    },
                ),
                Ok(
                    Expr {
                        kind: Path(
                            [
                                Expr {
                                    kind: Ident,
                                    span: Span { 0, 34 },
                                },
                                Expr {
                                    kind: Ident,
                                    span: Span { 36, 42 },
                                },
                            ],
                        ),
                        span: Span { 0, 42 },
                    },
                ),
                Ok(
                    Expr {
                        kind: Template {
                            expr: Expr {
                                kind: Ident,
                                span: Span { 0, 21 },
                            },
                            args: [
                                Expr {
                                    kind: Template {
                                        expr: Expr {
                                            kind: Ident,
                                            span: Span { 23, 44 },
                                        },
                                        args: [
                                            Expr {
                                                kind: Ident,
                                                span: Span { 46, 52 },
                                            },
                                            Expr {
                                                kind: Ident,
                                                span: Span { 54, 82 },
                                            },
                                            Expr {
                                                kind: LitInt(
                                                    -1,
                                                ),
                                                span: Span { 85, 87 },
                                            },
                                            Expr {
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
