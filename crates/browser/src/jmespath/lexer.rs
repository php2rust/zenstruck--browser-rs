//! Upstream: mtdowling/jmespath.php src/Lexer.php

use php2rs_compatibility_tools::value::json::decode_assoc;
use php2rs_compatibility_tools::value::string::str_replace;
use php2rs_compatibility_tools::value::{Key, Value};

/// The type of a token, `Lexer::T_*`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Dot,
    Star,
    Comma,
    Colon,
    Assign,
    Current,
    Expref,
    Lparen,
    Rparen,
    Lbrace,
    Rbrace,
    Lbracket,
    Rbracket,
    Flatten,
    Identifier,
    Variable,
    Number,
    QuotedIdentifier,
    Unknown,
    Pipe,
    Or,
    And,
    Not,
    Filter,
    Literal,
    Eof,
    Comparator,
}

impl Kind {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Dot => "dot",
            Self::Star => "star",
            Self::Comma => "comma",
            Self::Colon => "colon",
            Self::Assign => "assign",
            Self::Current => "current",
            Self::Expref => "expref",
            Self::Lparen => "lparen",
            Self::Rparen => "rparen",
            Self::Lbrace => "lbrace",
            Self::Rbrace => "rbrace",
            Self::Lbracket => "lbracket",
            Self::Rbracket => "rbracket",
            Self::Flatten => "flatten",
            Self::Identifier => "identifier",
            Self::Variable => "variable",
            Self::Number => "number",
            Self::QuotedIdentifier => "quoted_identifier",
            Self::Unknown => "unknown",
            Self::Pipe => "pipe",
            Self::Or => "or",
            Self::And => "and",
            Self::Not => "not",
            Self::Filter => "filter",
            Self::Literal => "literal",
            Self::Eof => "eof",
            Self::Comparator => "comparator",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Token {
    pub kind: Kind,
    /// The byte where the token starts; the end of the input has the number
    /// of characters, and an operator at the end of the input has 0.
    pub pos: usize,
    pub value: Value,
}

impl Token {
    fn new(kind: Kind, pos: usize, value: impl Into<Vec<u8>>) -> Self {
        Self {
            kind,
            pos,
            value: Value::string(value.into()),
        }
    }
}

/// `tokenize($input)`: the tokens, the last one of the kind [`Kind::Eof`].
pub fn tokenize(input: &str) -> Vec<Token> {
    let mut lexer = Lexer {
        chars: input.as_bytes(),
        at: 0,
    };
    let mut tokens = Vec::new();
    while let Some(current) = lexer.current() {
        if let Some(token) = lexer.token(current) {
            tokens.push(token);
        }
    }
    tokens.push(Token {
        kind: Kind::Eof,
        pos: input.chars().count(),
        value: Value::Null,
    });

    tokens
}

const fn simple(byte: u8) -> Option<Kind> {
    Some(match byte {
        b'.' => Kind::Dot,
        b'*' => Kind::Star,
        b']' => Kind::Rbracket,
        b',' => Kind::Comma,
        b':' => Kind::Colon,
        b'@' => Kind::Current,
        b'(' => Kind::Lparen,
        b')' => Kind::Rparen,
        b'{' => Kind::Lbrace,
        b'}' => Kind::Rbrace,
        _ => return None,
    })
}

const fn is_identifier(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

struct Lexer<'a> {
    chars: &'a [u8],
    at: usize,
}

impl Lexer<'_> {
    fn current(&self) -> Option<u8> {
        self.chars.get(self.at).copied()
    }

    fn next(&mut self) -> Option<u8> {
        self.at += 1;
        self.current()
    }

    /// The token that starts with `current`; none for white space.
    fn token(&mut self, current: u8) -> Option<Token> {
        let start = self.at;
        if let Some(kind) = simple(current) {
            self.at += 1;
            return Some(Token::new(kind, start, [current]));
        }

        Some(match current {
            b' ' | b'\t' | b'\n' | b'\r' => {
                self.at += 1;
                return None;
            }
            b'_' | b'a'..=b'z' | b'A'..=b'Z' => {
                self.skip(is_identifier);
                Token::new(Kind::Identifier, start, &self.chars[start..self.at])
            }
            b'$' => {
                if self.next().is_some_and(|byte| !byte.is_ascii_digit()) {
                    self.skip(is_identifier);
                }
                match &self.chars[start + 1..self.at] {
                    b"" => Token::new(Kind::Unknown, start, "$"),
                    name => Token::new(Kind::Variable, start, name),
                }
            }
            b'[' => match self.next() {
                Some(b']') => {
                    self.at += 1;
                    Token::new(Kind::Flatten, start, "[]")
                }
                Some(b'?') => {
                    self.at += 1;
                    Token::new(Kind::Filter, start, "[?")
                }
                _ => Token::new(Kind::Lbracket, start, "["),
            },
            b'\'' => {
                let (closed, value) = self.inside(b'\'');
                let value = unescape(&value, b'\'');
                Token::new(
                    if closed { Kind::Literal } else { Kind::Unknown },
                    start,
                    value,
                )
            }
            b'`' => {
                let (closed, value) = self.inside(b'`');
                if closed {
                    json(Kind::Literal, start, unescape(&value, b'`'))
                } else {
                    Token::new(Kind::Unknown, start, value)
                }
            }
            b'"' => {
                let (closed, value) = self.inside(b'"');
                if closed {
                    json(Kind::QuotedIdentifier, start, quote(&value))
                } else {
                    Token::new(Kind::Unknown, start, value)
                }
            }
            b'-' | b'0'..=b'9' => {
                self.at += 1;
                self.skip(|byte| byte.is_ascii_digit());
                let text = &self.chars[start..self.at];
                str::from_utf8(text)
                    .ok()
                    .and_then(|text| text.parse().ok())
                    .map_or_else(
                        || Token::new(Kind::Unknown, start, text),
                        |number| Token {
                            kind: Kind::Number,
                            pos: start,
                            value: Value::Int(number),
                        },
                    )
            }
            b'|' => self.match_or(current, b'|', Kind::Or, Kind::Pipe),
            b'=' => self.match_or(current, b'=', Kind::Comparator, Kind::Assign),
            b'&' => self.match_or(current, b'&', Kind::And, Kind::Expref),
            b'!' => self.match_or(current, b'=', Kind::Comparator, Kind::Not),
            b'<' | b'>' => self.match_or(current, b'=', Kind::Comparator, Kind::Comparator),
            // Every character must be in the transition character table.
            _ => {
                self.at += 1;
                Token::new(Kind::Unknown, start, [current])
            }
        })
    }

    fn skip(&mut self, valid: impl Fn(u8) -> bool) {
        while self.current().is_some_and(&valid) {
            self.at += 1;
        }
    }

    fn match_or(&mut self, current: u8, expected: u8, kind: Kind, or_else: Kind) -> Token {
        let matched = self.next() == Some(expected);
        if matched {
            self.at += 1;
        }
        // `key($chars) - 1`: at the end of the input, `key()` is null.
        let pos = if self.at < self.chars.len() {
            self.at - 1
        } else {
            0
        };
        if matched {
            Token::new(kind, pos, [current, expected])
        } else {
            Token::new(or_else, pos, [current])
        }
    }

    /// The text up to `delimiter`, and whether the delimiter is there.
    fn inside(&mut self, delimiter: u8) -> (bool, Vec<u8>) {
        let mut buffer = Vec::new();
        let mut current = self.next();
        while current != Some(delimiter) {
            if current == Some(b'\\') {
                buffer.push(b'\\');
                current = self.next();
            }
            // Unclosed delimiter
            let Some(byte) = current else {
                return (false, buffer);
            };
            buffer.push(byte);
            current = self.next();
        }
        self.at += 1;

        (true, buffer)
    }
}

/// `str_replace("\\{$delimiter}", $delimiter, $text)`.
fn unescape(text: &[u8], delimiter: u8) -> Vec<u8> {
    str_replace(&[b'\\', delimiter], &[delimiter], text).0
}

fn quote(text: &[u8]) -> Vec<u8> {
    [b"\"", text, b"\""].concat()
}

/// A token with the JSON value `text`.
fn json(kind: Kind, pos: usize, text: Vec<u8>) -> Token {
    // Legacy support for elided quotes. Try to parse again by adding
    // quotes around the bad input value.
    let value = decode_assoc(&text, 512, false);
    let value = value
        .or_else(|_| decode_assoc(&quote(&text), 512, false))
        .ok();

    value.map_or_else(
        || Token::new(Kind::Unknown, pos, text),
        |value| Token { kind, pos, value },
    )
}

/// The key that a token names: `$array[$token['value']]`.
pub fn key(value: &Value) -> Key {
    Key::from_value(value).unwrap_or_else(|| Key::from_bytes(b""))
}
