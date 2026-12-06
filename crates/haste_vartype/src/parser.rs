use crate::{Span, Token, TokenError, TokenKind, Tokenizer};

#[derive(Debug)]
pub enum ParserError {
    TokenError(TokenError),
    UnexpectedToken(Token),
    ParseIntError {
        err: std::num::ParseIntError,
        token: Token,
    },
    UnexpectedItem(ItemIndex),
}

impl std::error::Error for ParserError {}

impl std::fmt::Display for ParserError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self, f)
    }
}

pub type ItemIndex = u16;

#[inline]
pub fn small_item_index(big: usize) -> u16 {
    u16::try_from(big).expect("index overflow")
}

#[inline]
pub fn big_item_index(smol: u16) -> usize {
    smol as usize
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemRange {
    pub start: ItemIndex,
    pub end: ItemIndex,
}

impl ItemRange {
    #[inline]
    pub fn new(start: u16, end: u16) -> Self {
        debug_assert!(start <= end);
        Self { start, end }
    }

    #[inline]
    pub fn to_index_range(self) -> std::ops::Range<usize> {
        self.start as usize..self.end as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Ident,
    LitInt(i64),
    Pointer(ItemIndex),
    Template { base: ItemIndex, args: ItemRange },
    Array { base: ItemIndex, len: ItemIndex },
    Path(ItemRange),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    pub kind: ItemKind,
    pub span: Span,
}

impl Item {
    #[inline]
    const fn new(kind: ItemKind, span: Span) -> Self {
        Self { kind, span }
    }
}

#[derive(Debug)]
struct Parser<'a> {
    src: &'a str,
    items: &'a mut Vec<Item>,
    item_indices: &'a mut Vec<ItemIndex>,
    tokenizer: Tokenizer<'a>,
    peeked_token: Option<Token>,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str, items: &'a mut Vec<Item>, item_indices: &'a mut Vec<ItemIndex>) -> Self {
        Self {
            src,
            items,
            item_indices,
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
    fn push_item(&mut self, kind: ItemKind, span: Span) -> ItemIndex {
        let i = small_item_index(self.items.len());
        self.items.push(Item::new(kind, span));
        i
    }

    #[inline]
    fn push_item_indices(&mut self, indices: &[ItemIndex]) -> ItemRange {
        let start = self.item_indices.len();
        self.item_indices.extend_from_slice(indices);
        let end = self.item_indices.len();
        ItemRange::new(small_item_index(start), small_item_index(end))
    }

    fn parse_path(&mut self, first_segment_t: Token) -> Result<ItemIndex, ParserError> {
        let first_segment_i = self.push_item(ItemKind::Ident, first_segment_t.span);
        let maybe_sep_t = self.peek_token();
        match maybe_sep_t.kind {
            TokenKind::ColonColon => {
                self.next_token();
            }
            _ => {
                let item_range = self.push_item_indices(&[first_segment_i]);
                return Ok(self.push_item(ItemKind::Path(item_range), first_segment_t.span));
            }
        }

        let mut temp = [first_segment_i; 8];
        let mut count = 1;
        loop {
            let maybe_segment_t = self.peek_token();
            temp[count] = match maybe_segment_t.kind {
                TokenKind::Ident => {
                    self.next_token();
                    self.push_item(ItemKind::Ident, maybe_segment_t.span)
                }
                _ => break,
            };
            count += 1;

            let maybe_sep_t = self.peek_token();
            match maybe_sep_t.kind {
                TokenKind::ColonColon => {
                    self.next_token();
                }
                _ => break,
            }
        }
        let item_range = self.push_item_indices(&temp[..count]);
        let span = Span::new(
            self.items[big_item_index(first_segment_i)].span.start,
            self.items[big_item_index(temp[count - 1])].span.end,
        );
        Ok(self.push_item(ItemKind::Path(item_range), span))
    }

    fn parse_args(&mut self, terminating_token_kind: TokenKind) -> Result<ItemRange, ParserError> {
        let maybe_term_t = self.peek_token();
        if maybe_term_t.kind == terminating_token_kind {
            return Ok(ItemRange::new(0, 0));
        }

        let mut temp = [0; 8];
        let mut count = 0;
        loop {
            let item = self.parse_item()?;
            temp[count] = item;
            count += 1;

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
        Ok(self.push_item_indices(&temp[..count]))
    }

    fn parse_int(&self, token: Token) -> Result<i64, ParserError> {
        let s = &self.src[token.span.to_index_range()];
        i64::from_str_radix(s, 10).map_err(|err| ParserError::ParseIntError { err, token })
    }

    fn parse_item(&mut self) -> Result<ItemIndex, ParserError> {
        // NOTE: prefix or early out.
        let prefix_t = self.next_token();
        let prefix_item_i = match prefix_t.kind {
            TokenKind::Ident => self.parse_path(prefix_t)?,
            TokenKind::Int => {
                let int = self.parse_int(prefix_t)?;
                return Ok(self.push_item(ItemKind::LitInt(int), prefix_t.span));
            }
            TokenKind::Minus => {
                let int_t = self.expect_token(|k| matches!(k, TokenKind::Int))?;
                let int = -self.parse_int(int_t)?;
                return Ok(self.push_item(
                    ItemKind::LitInt(int),
                    Span::new(prefix_t.span.start, int_t.span.end),
                ));
            }
            _ => return Err(ParserError::UnexpectedToken(prefix_t)),
        };

        // NOTE: postfix, if we got here.
        //   but can be multi-postfix (T<bla>[N], etc.).
        let start = prefix_t.span.start;
        let mut prefix_item_i = prefix_item_i;
        loop {
            let postfix_t = self.peek_token();
            match postfix_t.kind {
                TokenKind::LAngle => {
                    let _langle_t = self.next_token();
                    let args = self.parse_args(TokenKind::RAngle)?;
                    let rangle_t = self.expect_token(|k| matches!(k, TokenKind::RAngle))?;
                    prefix_item_i = self.push_item(
                        ItemKind::Template {
                            base: prefix_item_i,
                            args,
                        },
                        Span::new(start, rangle_t.span.end),
                    );
                }
                TokenKind::LSquare => {
                    let _lsquare_t = self.next_token();
                    let len = self.parse_item()?;
                    let rsquare_t = self.expect_token(|k| matches!(k, TokenKind::RSquare))?;
                    prefix_item_i = self.push_item(
                        ItemKind::Array {
                            base: prefix_item_i,
                            len,
                        },
                        Span::new(start, rsquare_t.span.end),
                    );
                }
                TokenKind::Asterisk => {
                    let asterisk_t = self.next_token();
                    let span = Span::new(
                        self.items[big_item_index(prefix_item_i)].span.start,
                        asterisk_t.span.end,
                    );
                    prefix_item_i = self.push_item(ItemKind::Pointer(prefix_item_i), span);
                }
                TokenKind::Error(err) => return Err(ParserError::TokenError(err)),
                TokenKind::Eof => return Ok(prefix_item_i),
                _ => return Ok(prefix_item_i),
            }
        }
    }
}

pub fn parse(
    src: &str,
    items: &mut Vec<Item>,
    item_indices: &mut Vec<ItemIndex>,
) -> Result<ItemIndex, ParserError> {
    match Parser::new(src, items, item_indices).parse_item() {
        // NOTE: you don't want lone lits.
        Ok(i) if matches!(items[big_item_index(i)].kind, ItemKind::LitInt(..)) => {
            Err(ParserError::UnexpectedItem(i))
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy)]
    pub struct DebugItem<'a> {
        src: &'a str,
        items: &'a [Item],
        item_indices: &'a [ItemIndex],
        item_i: ItemIndex,
    }

    impl<'a> DebugItem<'a> {
        fn child(&self, item_i: ItemIndex) -> Self {
            Self { item_i, ..*self }
        }

        fn write_range(
            &self,
            f: &mut std::fmt::Formatter<'_>,
            range: ItemRange,
            sep: &str,
        ) -> std::fmt::Result {
            let item_indices = &self.item_indices[range.to_index_range()];
            let mut first = true;
            for &item_i in item_indices {
                if first {
                    first = false;
                } else {
                    f.write_str(sep)?;
                }
                write!(f, "{:?}", self.child(item_i))?;
            }
            Ok(())
        }
    }

    impl std::fmt::Debug for DebugItem<'_> {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            let item = self.items[big_item_index(self.item_i)];
            match item.kind {
                ItemKind::Ident => f.write_str(&self.src[item.span.to_index_range()]),
                ItemKind::LitInt(int) => write!(f, "LitInt({int})"),
                ItemKind::Pointer(base) => write!(f, "Ptr({:?})", self.child(base)),
                ItemKind::Array { base, len } => {
                    write!(f, "Array({:?}, {:?})", self.child(base), self.child(len))
                }
                ItemKind::Template { base, args } => {
                    write!(f, "Template({:?}, [", self.child(base))?;
                    self.write_range(f, args, ", ")?;
                    f.write_str("])")
                }
                ItemKind::Path(segments) => {
                    f.write_str("Path(")?;
                    self.write_range(f, segments, "::")?;
                    f.write_str(")")
                }
            }
        }
    }

    #[test]
    fn unexpected_eof() {
        let mut items = Vec::new();
        let mut item_indices = Vec::new();
        let result = parse("", &mut items, &mut item_indices);
        std::assert_matches!(result, Err(ParserError::UnexpectedToken(..)));
    }

    #[test]
    fn unexpected_token() {
        let mut items = Vec::new();
        let mut item_indices = Vec::new();
        let result = parse("42", &mut items, &mut item_indices);
        std::assert_matches!(result, Err(ParserError::UnexpectedItem(..)));
    }

    #[test]
    fn it_works() {
        const VARTYPES: &[&'static str] = &[
            "uint64[256]",
            "CDOTAGameManager*",
            "CNetworkUtlVectorBase< CHandle< CBasePlayerController > >",
            "CHandle< CDOTASpecGraphPlayerData >[24]",
            "CDOTA_AbilityDraftAbilityState[MAX_ABILITY_DRAFT_ABILITIES]",
            "CCitadel_Ability_Baba_BubblingBrew::EState",
            "CNetworkUtlVectorBase< CNetworkUtlVectorBase< EEvent, NetworkVar_m_vecActiveEvents , -1, int > >",
        ];

        let mut items = Vec::new();
        let mut item_indices = Vec::new();
        let mut roots = Vec::new();
        for &src in VARTYPES {
            // NOTE: just don't fail.
            let item_i = parse(src, &mut items, &mut item_indices).expect("could not parse");
            roots.push(item_i);
        }
        let debugtems = roots
            .iter()
            .enumerate()
            .map(|(i, &item_i)| DebugItem {
                src: VARTYPES[i],
                items: &items,
                item_indices: &item_indices,
                item_i,
            })
            .collect::<Vec<DebugItem<'_>>>();

        let expected = expect_test::expect![[r#"
            [
                Array(Path(uint64), LitInt(256)),
                Ptr(Path(CDOTAGameManager)),
                Template(Path(CNetworkUtlVectorBase), [Template(Path(CHandle), [Path(CBasePlayerController)])]),
                Array(Template(Path(CHandle), [Path(CDOTASpecGraphPlayerData)]), LitInt(24)),
                Array(Path(CDOTA_AbilityDraftAbilityState), Path(MAX_ABILITY_DRAFT_ABILITIES)),
                Path(CCitadel_Ability_Baba_BubblingBrew::EState),
                Template(Path(CNetworkUtlVectorBase), [Template(Path(CNetworkUtlVectorBase), [Path(EEvent), Path(NetworkVar_m_vecActiveEvents), LitInt(-1), Path(int)])]),
            ]
        "#]];
        expected.assert_debug_eq(&debugtems);
    }
}
