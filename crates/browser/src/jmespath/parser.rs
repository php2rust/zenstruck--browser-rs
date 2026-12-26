//! Upstream: mtdowling/jmespath.php src/Parser.php src/SyntaxErrorException.php

use php2rs_compatibility_tools::value::json::encode;
use php2rs_compatibility_tools::value::{Key, PhpString, Thrown, Value, ops};

use super::lexer::{Kind, Token, key, tokenize};

/// What a projection takes its values from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From {
    Array,
    Object,
}

/// A node of the abstract syntax tree.
#[derive(Clone, Debug)]
pub enum Node {
    Field(Key),
    Subexpression(Box<[Self; 2]>),
    Index(i64),
    Slice([Option<i64>; 3]),
    Projection(From, Box<[Self; 2]>),
    Flatten(Box<Self>),
    Condition(Box<[Self; 2]>),
    Literal(Value),
    Current,
    Variable(Key),
    Or(Box<[Self; 2]>),
    And(Box<[Self; 2]>),
    Not(Box<Self>),
    Pipe(Box<[Self; 2]>),
    Let(Vec<(Key, Self)>, Box<Self>),
    MultiSelectList(Vec<Self>),
    MultiSelectHash(Vec<(Key, Self)>),
    Comparator(PhpString, Box<[Self; 2]>),
    Function(Key, Vec<Self>),
    Expref(Box<Self>),
}

/// The binding power of a token.
const fn bp(kind: Kind) -> u8 {
    match kind {
        Kind::Pipe => 1,
        Kind::Or => 2,
        Kind::And => 3,
        Kind::Comparator => 5,
        Kind::Flatten => 9,
        Kind::Star => 20,
        Kind::Filter => 21,
        Kind::Dot => 40,
        Kind::Not => 45,
        Kind::Lbrace => 50,
        Kind::Lbracket => 55,
        Kind::Lparen => 60,
        _ => 0,
    }
}

const AFTER_DOT: &[Kind] = &[
    Kind::Identifier,       // foo.bar
    Kind::QuotedIdentifier, // foo."bar"
    Kind::Star,             // foo.*
    Kind::Lbrace,           // foo.{a: 0}
    Kind::Lbracket,         // foo.[1]
    Kind::Filter,           // foo.[?bar==10]
];
const KEYS: &[Kind] = &[Kind::QuotedIdentifier, Kind::Identifier];
const INDEX: &[Kind] = &[Kind::Number, Kind::Colon, Kind::Rbracket];

/// The tokens that can start an expression.
const NUD: &str = "\"identifier\", \"quoted_identifier\", \"variable\", \"current\", \"literal\", \
                   \"expref\", \"not\", \"lparen\", \"lbrace\", \"flatten\", \"filter\", \"star\", \
                   \"lbracket\"";
/// The tokens that can continue one.
const LED: &str = "\"lbracket\", \"flatten\", \"dot\", \"or\", \"and\", \"pipe\", \"lparen\", \
                   \"filter\", \"comparator\"";

struct Parser<'a> {
    expression: &'a str,
    tokens: Vec<Token>,
    at: usize,
}

/// `parse($expression)`.
pub fn parse(expression: &str) -> Result<Node, Thrown> {
    let mut parser = Parser {
        expression,
        tokens: tokenize(expression),
        at: 0,
    };
    let result = parser.expr(0)?;
    if parser.kind() == Kind::Eof {
        return Ok(result);
    }

    Err(parser.syntax("Did not reach the end of the token stream"))
}

impl Parser<'_> {
    /// The current token: none after the end of the input.
    fn token(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn kind(&self) -> Kind {
        self.token().map_or(Kind::Eof, |token| token.kind)
    }

    fn value(&self) -> Value {
        self.token()
            .map_or(Value::Null, |token| token.value.clone())
    }

    fn next(&mut self) {
        self.at = (self.at + 1).min(self.tokens.len());
    }

    fn next_of(&mut self, valid: &[Kind]) -> Result<(), Thrown> {
        self.next();
        if valid.contains(&self.kind()) {
            return Ok(());
        }
        let value = self.value();
        let value = if self.kind() == Kind::Literal
            && !matches!(value, Value::Int(_) | Value::Float(_) | Value::String(_))
        {
            json(&value)
        } else {
            ops::to_string(&value)?.to_string_lossy().into_owned()
        };
        let names: Vec<_> = valid.iter().map(|kind| kind.name()).collect();

        Err(self.syntax(&format!(
            "Expected one of the following: {}; found {} \"{value}\"",
            names.join(", "),
            self.kind().name(),
        )))
    }

    fn lookahead(&self) -> Kind {
        self.tokens
            .get(self.at + 1)
            .map_or(Kind::Eof, |token| token.kind)
    }

    fn syntax(&self, message: &str) -> Thrown {
        let pos = self
            .token()
            .map_or_else(|| self.expression.chars().count(), |token| token.pos);

        Thrown::new(
            "JmesPath\\SyntaxErrorException",
            format!(
                "Syntax error at character {pos}\n{}\n{}^\n{message}",
                self.expression,
                " ".repeat(pos),
            ),
            0,
        )
    }

    fn unexpected(&self, prefix: &str, expected: &str) -> Thrown {
        let token = self.kind().name();

        self.syntax(&format!(
            "Unexpected \"{token}\" token ({prefix}_{token}). Expected one of the following \
             tokens: {expected}"
        ))
    }

    fn assert_not(&self, kind: Kind) -> Result<(), Thrown> {
        if self.kind() == kind {
            return Err(self.syntax(&format!(
                "Token {} not allowed to be {}",
                self.at,
                kind.name()
            )));
        }

        Ok(())
    }

    /// "let" is only a keyword before a variable; elsewhere it is a field.
    fn is_let(&self) -> bool {
        self.kind() == Kind::Identifier
            && self
                .value()
                .as_string()
                .is_some_and(|name| name.as_bytes() == b"let")
            && self.lookahead() == Kind::Variable
    }

    fn expr(&mut self, rbp: u8) -> Result<Node, Thrown> {
        let mut left = self.nud()?;
        while rbp < bp(self.kind()) {
            left = self.led(left)?;
        }

        Ok(left)
    }

    fn pair(&mut self, left: Node, kind: Kind) -> Result<Box<[Node; 2]>, Thrown> {
        self.next();

        Ok(Box::new([left, self.expr(bp(kind))?]))
    }

    fn nud(&mut self) -> Result<Node, Thrown> {
        let value = self.value();
        Ok(match self.kind() {
            Kind::Identifier if self.is_let() => self.parse_let()?,
            Kind::Identifier => {
                self.next();
                Node::Field(key(&value))
            }
            Kind::QuotedIdentifier => {
                self.next();
                self.assert_not(Kind::Lparen)?;
                Node::Field(key(&value))
            }
            Kind::Variable => {
                self.next();
                Node::Variable(key(&value))
            }
            Kind::Current => {
                self.next();
                Node::Current
            }
            Kind::Literal => {
                self.next();
                Node::Literal(value)
            }
            Kind::Expref => {
                self.next();
                Node::Expref(Box::new(self.expr(bp(Kind::Expref))?))
            }
            Kind::Not => {
                self.next();
                Node::Not(Box::new(self.expr(bp(Kind::Not))?))
            }
            Kind::Lparen => {
                self.next();
                let result = self.expr(0)?;
                if self.kind() != Kind::Rparen {
                    return Err(self.syntax("Unclosed `(`"));
                }
                self.next();
                result
            }
            Kind::Lbrace => self.parse_multi_select_hash()?,
            Kind::Flatten | Kind::Filter => self.led(Node::Current)?,
            Kind::Star => self.parse_wildcard_object(Node::Current)?,
            Kind::Lbracket => {
                self.next();
                match self.kind() {
                    Kind::Number | Kind::Colon => self.parse_array_index_expression()?,
                    Kind::Star if self.lookahead() == Kind::Rbracket => {
                        self.parse_wildcard_array(Node::Current)?
                    }
                    _ => self.parse_multi_select_list()?,
                }
            }
            _ => return Err(self.unexpected("nud", NUD)),
        })
    }

    fn led(&mut self, left: Node) -> Result<Node, Thrown> {
        Ok(match self.kind() {
            Kind::Lbracket => {
                self.next_of(&[Kind::Number, Kind::Colon, Kind::Star])?;
                if self.kind() == Kind::Star {
                    self.parse_wildcard_array(left)?
                } else {
                    Node::Subexpression(Box::new([left, self.parse_array_index_expression()?]))
                }
            }
            Kind::Flatten => {
                self.next();
                let right = self.parse_projection(bp(Kind::Flatten))?;
                Node::Projection(
                    From::Array,
                    Box::new([Node::Flatten(Box::new(left)), right]),
                )
            }
            Kind::Dot => {
                self.next_of(AFTER_DOT)?;
                if self.kind() == Kind::Star {
                    self.parse_wildcard_object(left)?
                } else {
                    Node::Subexpression(Box::new([left, self.parse_dot(bp(Kind::Dot))?]))
                }
            }
            Kind::Or => Node::Or(self.pair(left, Kind::Or)?),
            Kind::And => Node::And(self.pair(left, Kind::And)?),
            Kind::Pipe => Node::Pipe(self.pair(left, Kind::Pipe)?),
            Kind::Lparen => {
                let Node::Field(name) = left else {
                    return Err(self.syntax("Invalid function name"));
                };
                let mut args = Vec::new();
                self.next();
                while self.kind() != Kind::Rparen {
                    args.push(self.expr(0)?);
                    if self.kind() == Kind::Comma {
                        self.next();
                    }
                }
                self.next();
                Node::Function(name, args)
            }
            Kind::Filter => {
                self.next();
                let expression = self.expr(0)?;
                if self.kind() != Kind::Rbracket {
                    return Err(self.syntax("Expected a closing rbracket for the filter"));
                }
                self.next();
                let rhs = self.parse_projection(bp(Kind::Filter))?;
                Node::Projection(
                    From::Array,
                    Box::new([left, Node::Condition(Box::new([expression, rhs]))]),
                )
            }
            Kind::Comparator => {
                let operator = ops::to_string(&self.value())?;
                Node::Comparator(operator, self.pair(left, Kind::Comparator)?)
            }
            _ => return Err(self.unexpected("led", LED)),
        })
    }

    fn parse_projection(&mut self, rbp: u8) -> Result<Node, Thrown> {
        match self.kind() {
            kind if bp(kind) < 10 => Ok(Node::Current),
            Kind::Dot => {
                self.next_of(AFTER_DOT)?;
                self.parse_dot(rbp)
            }
            Kind::Lbracket | Kind::Filter => self.expr(rbp),
            _ => Err(self.syntax("Syntax error after projection")),
        }
    }

    fn parse_dot(&mut self, rbp: u8) -> Result<Node, Thrown> {
        match self.kind() {
            Kind::Lbracket => {
                self.next();
                self.parse_multi_select_list()
            }
            // Like the multi-select list above, a multi-select hash ends any
            // projection: tokens that follow apply to the projected list.
            Kind::Lbrace => self.parse_multi_select_hash(),
            _ if self.is_let() => Err(self.syntax("A let expression is not allowed after a dot")),
            _ => self.expr(rbp),
        }
    }

    /// `nud_lbrace()`.
    fn parse_multi_select_hash(&mut self) -> Result<Node, Thrown> {
        self.next_of(KEYS)?;
        let mut pairs = Vec::new();
        loop {
            let name = key(&self.value());
            self.next_of(&[Kind::Colon])?;
            self.next();
            pairs.push((name, self.expr(0)?));
            if self.kind() == Kind::Comma {
                self.next_of(KEYS)?;
            }
            if self.kind() == Kind::Rbrace {
                break;
            }
        }
        self.next();

        Ok(Node::MultiSelectHash(pairs))
    }

    fn parse_let(&mut self) -> Result<Node, Thrown> {
        let mut bindings = Vec::new();
        loop {
            self.next_of(&[Kind::Variable])?;
            let name = key(&self.value());
            self.next_of(&[Kind::Assign])?;
            self.next();
            bindings.push((name, self.expr(0)?));
            if self.kind() != Kind::Comma {
                break;
            }
        }
        if self.kind() != Kind::Identifier
            || self
                .value()
                .as_string()
                .is_none_or(|name| name.as_bytes() != b"in")
        {
            return Err(self.syntax("Expected \"in\" after the let bindings"));
        }
        self.next();

        Ok(Node::Let(bindings, Box::new(self.expr(0)?)))
    }

    fn parse_wildcard_object(&mut self, left: Node) -> Result<Node, Thrown> {
        self.next();
        let right = self.parse_projection(bp(Kind::Star))?;

        Ok(Node::Projection(From::Object, Box::new([left, right])))
    }

    fn parse_wildcard_array(&mut self, left: Node) -> Result<Node, Thrown> {
        self.next_of(&[Kind::Rbracket])?;
        self.next();
        let right = self.parse_projection(bp(Kind::Star))?;

        Ok(Node::Projection(From::Array, Box::new([left, right])))
    }

    /// Parses an array index expression (e.g., `[0]`, `[1:2:3]`)
    fn parse_array_index_expression(&mut self) -> Result<Node, Thrown> {
        let mut pos = 0;
        let mut parts = [None; 3];
        let mut expected = INDEX;
        loop {
            match self.value() {
                _ if self.kind() == Kind::Colon => {
                    pos += 1;
                    expected = INDEX;
                }
                Value::Int(number) if self.kind() == Kind::Number => {
                    if let Some(part) = parts.get_mut(pos) {
                        *part = Some(number);
                    }
                    expected = &[Kind::Colon, Kind::Rbracket];
                }
                _ => {}
            }
            self.next_of(expected)?;
            if self.kind() == Kind::Rbracket {
                break;
            }
        }
        // Consume the closing bracket
        self.next();
        if pos == 0 {
            // No colons were found so this is a simple index extraction
            return Ok(Node::Index(parts[0].unwrap_or(0)));
        }
        if pos > 2 {
            return Err(self.syntax("Invalid array slice syntax: too many colons"));
        }
        let right = self.parse_projection(bp(Kind::Star))?;

        // Sliced array from start (e.g., [2:])
        Ok(Node::Projection(
            From::Array,
            Box::new([Node::Slice(parts), right]),
        ))
    }

    fn parse_multi_select_list(&mut self) -> Result<Node, Thrown> {
        let mut nodes = Vec::new();
        loop {
            nodes.push(self.expr(0)?);
            if self.kind() == Kind::Comma {
                self.next();
                self.assert_not(Kind::Rbracket)?;
            }
            if self.kind() == Kind::Rbracket {
                break;
            }
        }
        self.next();

        Ok(Node::MultiSelectList(nodes))
    }
}

/// `json_encode($value)`; an empty text where PHP gives `false`.
pub fn json(value: &Value) -> String {
    encode(value, 0, 512)
        .ok()
        .and_then(|encoded| encoded.json)
        .unwrap_or_default()
}
