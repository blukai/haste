use crate::{Error, Token, TokenKind, Tokenizer};

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Lit<'a> {
    Str(&'a str),
    Num(i64),
}

#[derive(Debug, PartialEq, Eq, Clone)]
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
    tokenizer: Tokenizer<'a>,
    prev_token: Option<Token<'a>>,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            tokenizer: Tokenizer::new(input),
            prev_token: None,
        }
    }

    #[inline(always)]
    fn next_token(&mut self) -> Result<Option<Token<'a>>, Error> {
        if let Some(token) = self.prev_token.take() {
            Ok(Some(token))
        } else {
            self.tokenizer.next().transpose()
        }
    }

    #[inline(always)]
    fn expect_token<F>(&mut self, f: F) -> Result<Token<'a>, Error>
    where
        F: FnOnce(&TokenKind<'a>) -> bool,
    {
        match self.next_token()? {
            Some(token) if f(&token.kind) => Ok(token),
            Some(token) => Err(Error::UnexpectedToken(token.span.start)),
            None => Err(Error::UnexpectedEof),
        }
    }

    fn parse_path(&mut self, init_token: Token<'a>) -> Result<Expr<'a>, Error> {
        let segment = {
            let TokenKind::Ident(ident) = init_token.kind else {
                unreachable!();
            };
            Expr::Ident(ident)
        };
        // TODO: don't return a single segment kind of thing; always return a path kind of thing.
        match self.next_token()? {
            Some(Token {
                kind: TokenKind::ColonColon,
                ..
            }) => {}
            Some(token) => {
                self.prev_token = Some(token);
                return Ok(segment);
            }
            None => return Ok(segment),
        }

        let mut segments = vec![segment];
        loop {
            let segment = match self.next_token()? {
                Some(Token {
                    kind: TokenKind::Ident(ident),
                    ..
                }) => Expr::Ident(ident),
                Some(token) => {
                    self.prev_token = Some(token);
                    break;
                }
                None => break,
            };
            segments.push(segment);
            match self.next_token()? {
                Some(Token {
                    kind: TokenKind::ColonColon,
                    ..
                }) => {}
                Some(next) => {
                    self.prev_token = Some(next);
                    break;
                }
                None => break,
            }
        }
        Ok(Expr::Path(segments.into_boxed_slice()))
    }

    fn parse_args(&mut self, terminating_token_kind: TokenKind) -> Result<Box<[Expr<'a>]>, Error> {
        {
            let t0 = self.expect_token(|_| true)?;
            if t0.kind == terminating_token_kind {
                return Ok(Box::new([]));
            }
            self.prev_token = Some(t0);
        }

        // TODO: this parser thing is stupid ^_^
        let mut exprs = vec![];
        loop {
            let expr = self.parse_expr()?;
            exprs.push(expr);

            {
                let t0 = self.expect_token(|_| true)?;
                match t0.kind {
                    TokenKind::Comma => {}
                    tk if tk == terminating_token_kind => break,
                    _ => return Err(Error::UnexpectedToken(t0.span.start)),
                }
            }
        }
        Ok(exprs.into_boxed_slice())
    }

    fn parse_expr(&mut self) -> Result<Expr<'a>, Error> {
        // NOTE: prefix or early out.
        let prefix_t = self.expect_token(|_| true)?;
        let prefix_expr = match prefix_t.kind {
            TokenKind::Ident(..) => self.parse_path(prefix_t)?,
            TokenKind::Int(int) => {
                let num =
                    i64::from_str_radix(int, 10).map_err(|_| Error::BadNum(prefix_t.span.start))?;
                return Ok(Expr::Lit(Lit::Num(num)));
            }
            TokenKind::Minus => {
                let int_t = self.expect_token(|k| matches!(k, TokenKind::Int(..)))?;
                let TokenKind::Int(lit) = int_t.kind else {
                    unreachable!();
                };
                let num =
                    i64::from_str_radix(lit, 10).map_err(|_| Error::BadNum(int_t.span.start))?;
                return Ok(Expr::Lit(Lit::Num(-num)));
            }
            _ => return Err(Error::UnexpectedToken(prefix_t.span.start)),
        };

        // NOTE: postfix, if we got here.
        //   but can be multi-postfix (T<bla>[N], etc.).
        let mut prefix_expr = prefix_expr;
        loop {
            let Some(postfix_t) = self.next_token()? else {
                return Ok(prefix_expr);
            };
            match postfix_t.kind {
                TokenKind::LAngle => {
                    let args = self.parse_args(TokenKind::RAngle)?;
                    prefix_expr = Expr::Template {
                        expr: Box::new(prefix_expr),
                        args,
                    };
                }
                TokenKind::LSquare => {
                    let len = self.parse_expr()?;
                    let _rsquare = self.expect_token(|k| matches!(k, TokenKind::RSquare))?;
                    prefix_expr = Expr::Array {
                        expr: Box::new(prefix_expr),
                        len: Box::new(len),
                    };
                }
                TokenKind::Asterisk => {
                    prefix_expr = Expr::Pointer(Box::new(prefix_expr));
                }
                _ => {
                    // NOTE: there's nothing postfix'y about it.
                    self.prev_token = Some(postfix_t);
                    return Ok(prefix_expr);
                }
            }
        }
    }
}

pub fn parse(input: &str) -> Result<Expr<'_>, Error> {
    match Parser::new(input).parse_expr() {
        // NOTE: you don't want lone lits.
        Ok(Expr::Lit(..)) => Err(Error::UnexpectedToken(0)),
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
                UnexpectedEof,
            )
        "#]];
        expected.assert_debug_eq(&result);
    }

    #[test]
    fn unexpected_token() {
        let result = parse("42");
        let expected = expect![[r#"
            Err(
                UnexpectedToken(
                    0,
                ),
            )
        "#]];
        expected.assert_debug_eq(&result);
    }

    #[test]
    fn it_works() -> Result<(), Error> {
        const INPUTS: &[&'static str] = &[
            "uint64[256]",
            "CDOTAGameManager*",
            "CNetworkUtlVectorBase< CHandle< CBasePlayerController > >",
            "CHandle< CDOTASpecGraphPlayerData >[24]",
            "CDOTA_AbilityDraftAbilityState[MAX_ABILITY_DRAFT_ABILITIES]",
            "CCitadel_Ability_Baba_BubblingBrew::EState",
            "CNetworkUtlVectorBase< CNetworkUtlVectorBase< EEvent, NetworkVar_m_vecActiveEvents , -1, int > >",
        ];

        let mut outputs: Vec<Result<Expr<'static>, Error>> = Vec::with_capacity(INPUTS.len());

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
