use std::fmt::Debug;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: u16,
    pub end: u16,
}

// NOTE: custom implementation of Debug trait makes Span's debug printing more compact which
// improves readability.
impl Debug for Span {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_fmt(format_args!("Span {{ {}, {} }}", self.start, self.end))
    }
}

impl Span {
    #[inline]
    pub fn new(start: u16, end: u16) -> Self {
        debug_assert!(start <= end);
        Self { start, end }
    }

    #[inline]
    pub fn to(self, end: Self) -> Self {
        Self::new(self.start, end.end)
    }

    #[inline]
    pub fn to_index_range(self) -> std::ops::Range<usize> {
        self.start as usize..self.end as usize
    }
}
