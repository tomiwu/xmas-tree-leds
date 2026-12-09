//! The lexer of the program language.

use super::{ErrorKind, ProgError};

/// A punctuation token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sym {
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Bang,
    Lt,
    Le,
    Gt,
    Ge,
    EqEq,
    Ne,
    AndAnd,
    OrOr,
    Question,
    Colon,
    Assign,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    LParen,
    RParen,
    LBrace,
    RBrace,
    Comma,
    Semi,
}

/// The symbols. The two-character symbols come first.
const SYMBOLS: [(&str, Sym); 27] = [
    ("<=", Sym::Le),
    (">=", Sym::Ge),
    ("==", Sym::EqEq),
    ("!=", Sym::Ne),
    ("&&", Sym::AndAnd),
    ("||", Sym::OrOr),
    ("+=", Sym::PlusEq),
    ("-=", Sym::MinusEq),
    ("*=", Sym::StarEq),
    ("/=", Sym::SlashEq),
    ("+", Sym::Plus),
    ("-", Sym::Minus),
    ("*", Sym::Star),
    ("/", Sym::Slash),
    ("%", Sym::Percent),
    ("!", Sym::Bang),
    ("<", Sym::Lt),
    (">", Sym::Gt),
    ("?", Sym::Question),
    (":", Sym::Colon),
    ("=", Sym::Assign),
    ("(", Sym::LParen),
    (")", Sym::RParen),
    ("{", Sym::LBrace),
    ("}", Sym::RBrace),
    (",", Sym::Comma),
    (";", Sym::Semi),
];

/// The kind of a token.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tok<'a> {
    Num(f32),
    Name(&'a str),
    Sym(Sym),
    /// The end of the source.
    End,
}

/// A token and its place in the source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Token<'a> {
    pub tok: Tok<'a>,
    pub line: u16,
    pub col: u16,
}

/// The lexer. A copy of the lexer can look at the next token.
#[derive(Clone, Debug)]
pub struct Lexer<'a> {
    src: &'a str,
    pos: usize,
    line: u16,
    col: u16,
}

fn is_name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn is_number_char(c: char) -> bool {
    c.is_ascii_digit() || c == '.'
}

/// The length of the part of `text` where `pred` is true for each character.
fn span(text: &str, pred: fn(char) -> bool) -> usize {
    text.find(|c: char| !pred(c)).unwrap_or(text.len())
}

fn starts_number(rest: &str) -> bool {
    let mut bytes = rest.bytes();
    let first = bytes.next().unwrap_or_default();
    first.is_ascii_digit() || (first == b'.' && bytes.next().is_some_and(|b| b.is_ascii_digit()))
}

impl<'a> Lexer<'a> {
    /// Make a lexer at the start of `src`.
    pub fn new(src: &'a str) -> Self {
        Self {
            src,
            pos: 0,
            line: 1,
            col: 1,
        }
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn error(&self, kind: ErrorKind) -> ProgError {
        ProgError::new(kind, self.line, self.col)
    }

    /// Move over `len` bytes. Count the lines and the columns.
    fn advance(&mut self, len: usize) {
        for c in self.rest()[..len].chars() {
            if c == '\n' {
                self.line = self.line.saturating_add(1);
                self.col = 1;
            } else {
                self.col = self.col.saturating_add(1);
            }
        }
        self.pos += len;
    }

    /// The length of the comment or the space at the start, or 0.
    fn trivia_len(&self) -> Result<usize, ProgError> {
        let rest = self.rest();
        if rest.starts_with("//") {
            return Ok(rest.find('\n').unwrap_or(rest.len()));
        }
        if rest.starts_with("/*") {
            let end = rest
                .find("*/")
                .ok_or(self.error(ErrorKind::UnclosedComment))?;
            return Ok(end + 2);
        }
        Ok(span(rest, char::is_whitespace))
    }

    fn skip_trivia(&mut self) -> Result<(), ProgError> {
        loop {
            let len = self.trivia_len()?;
            if len == 0 {
                return Ok(());
            }
            self.advance(len);
        }
    }

    fn number(&self, rest: &'a str) -> Result<(Tok<'a>, usize), ProgError> {
        let len = span(rest, is_number_char);
        let value: f32 = rest[..len]
            .parse()
            .map_err(|_| self.error(ErrorKind::BadNumber))?;
        Ok((Tok::Num(value), len))
    }

    fn symbol(&self, rest: &str) -> Result<(Tok<'a>, usize), ProgError> {
        SYMBOLS
            .iter()
            .find(|(text, _)| rest.starts_with(text))
            .map(|(text, sym)| (Tok::Sym(*sym), text.len()))
            .ok_or(self.error(ErrorKind::BadChar))
    }

    /// Read the token at the start of the rest. The rest is not empty.
    fn token(&self, rest: &'a str) -> Result<(Tok<'a>, usize), ProgError> {
        if starts_number(rest) {
            return self.number(rest);
        }
        if rest.starts_with(is_name_start) {
            let len = span(rest, is_name_char);
            return Ok((Tok::Name(&rest[..len]), len));
        }
        self.symbol(rest)
    }

    /// Return the next token. At the end of the source the token is `End`.
    pub fn next_token(&mut self) -> Result<Token<'a>, ProgError> {
        self.skip_trivia()?;
        let (line, col) = (self.line, self.col);
        let rest = self.rest();
        let (tok, len) = match rest.is_empty() {
            true => (Tok::End, 0),
            false => self.token(rest)?,
        };
        self.advance(len);
        Ok(Token { tok, line, col })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::vec::Vec;

    fn tokens(src: &str) -> Result<Vec<Tok<'_>>, ProgError> {
        let mut lexer = Lexer::new(src);
        let mut out = Vec::new();
        loop {
            let token = lexer.next_token()?;
            if token.tok == Tok::End {
                return Ok(out);
            }
            out.push(token.tok);
        }
    }

    #[test]
    fn reads_numbers_names_and_symbols() {
        assert_eq!(
            tokens("x1 += .5*2.25; a<=b != !c").unwrap(),
            [
                Tok::Name("x1"),
                Tok::Sym(Sym::PlusEq),
                Tok::Num(0.5),
                Tok::Sym(Sym::Star),
                Tok::Num(2.25),
                Tok::Sym(Sym::Semi),
                Tok::Name("a"),
                Tok::Sym(Sym::Le),
                Tok::Name("b"),
                Tok::Sym(Sym::Ne),
                Tok::Sym(Sym::Bang),
                Tok::Name("c"),
            ]
        );
    }

    #[test]
    fn skips_comments_and_counts_lines_and_columns() {
        let mut lexer = Lexer::new("// one\n  /* two\n */ _b");
        let token = lexer.next_token().unwrap();
        assert_eq!(
            token,
            Token {
                tok: Tok::Name("_b"),
                line: 3,
                col: 5
            }
        );
        assert_eq!(lexer.next_token().unwrap().tok, Tok::End);
        assert_eq!(tokens("a // end").unwrap(), [Tok::Name("a")]);
    }

    #[test]
    fn reports_errors_with_the_place() {
        assert_eq!(
            tokens("a\n 1.2.3"),
            Err(ProgError::new(ErrorKind::BadNumber, 2, 2))
        );
        assert_eq!(
            tokens("a /* b"),
            Err(ProgError::new(ErrorKind::UnclosedComment, 1, 3))
        );
        assert_eq!(
            tokens("a # b"),
            Err(ProgError::new(ErrorKind::BadChar, 1, 3))
        );
        assert_eq!(tokens(". 1"), Err(ProgError::new(ErrorKind::BadChar, 1, 1)));
        assert_eq!(tokens("é"), Err(ProgError::new(ErrorKind::BadChar, 1, 1)));
    }

    proptest! {
        #[test]
        fn random_text_never_panics(src in "\\PC{0,200}") {
            let _ = tokens(&src);
        }
    }
}
