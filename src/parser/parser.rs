use std::fmt;

use super::ast::{
    AssignmentOperator, BinaryOperator, Expression, LambdaParameter, Type, UnaryOperator,
};
use crate::tokenizer::input::{self, SourcePipe};
use crate::tokenizer::tokenizer::{
    KeywordToken, LiteralToken, PunctuationToken, Token, TokenSink, TokenizationError, tokenize,
};

#[derive(Debug, PartialEq, Eq)]
pub struct ParseError {
    pub token_index: usize,
    pub kind: ParseErrorKind,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ParseErrorKind {
    UnexpectedToken {
        expected: &'static str,
        found: Option<Token>,
    },
    InvalidAssignmentTarget,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ParseErrorKind::UnexpectedToken { expected, found } => {
                write!(
                    f,
                    "at token {}: expected {expected}, found ",
                    self.token_index
                )?;
                match found {
                    Some(token) => write!(f, "{token:?}"),
                    None => write!(f, "end of input"),
                }
            }
            ParseErrorKind::InvalidAssignmentTarget => {
                write!(
                    f,
                    "at token {}: invalid assignment target",
                    self.token_index
                )
            }
        }
    }
}

impl std::error::Error for ParseError {}

#[derive(Debug)]
pub enum ExpressionError {
    Tokenization(Vec<TokenizationError>),
    Parse(ParseError),
}

impl fmt::Display for ExpressionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tokenization(errors) => write!(f, "tokenization errors: {errors:?}"),
            Self::Parse(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ExpressionError {}

#[derive(Clone, Copy)]
enum InfixOperator {
    Binary(BinaryOperator),
    Assignment(AssignmentOperator),
}

const ASSIGNMENT_BP: u8 = 1;
const PREFIX_BP: u8 = 22;
const POSTFIX_BP: u8 = 24;

pub struct Parser<'a> {
    tokens: &'a [Token],
    position: usize,
    pending_token: Option<Token>,
}

impl<'a> Parser<'a> {
    pub fn new(tokens: &'a [Token]) -> Self {
        Self {
            tokens,
            position: 0,
            pending_token: None,
        }
    }

    pub fn position(&self) -> usize {
        self.position - usize::from(self.pending_token.is_some())
    }

    pub fn parse_expression(&mut self) -> Result<Expression, ParseError> {
        self.parse_precedence(0)
    }

    pub fn parse_complete_expression(&mut self) -> Result<Expression, ParseError> {
        let expression = self.parse_expression()?;
        if self.peek_token().is_some() {
            return Err(self.unexpected("end of expression"));
        }
        Ok(expression)
    }

    pub fn parse_complete_type(&mut self) -> Result<Type, ParseError> {
        let parsed_type = self.parse_type()?;
        if self.peek_token().is_some() {
            return Err(self.unexpected("end of type"));
        }
        Ok(parsed_type)
    }

    fn parse_precedence(&mut self, min_bp: u8) -> Result<Expression, ParseError> {
        if min_bp <= ASSIGNMENT_BP && let Some(parameters) = self.parse_lambda_parameters()? {
            let body = self.parse_precedence(ASSIGNMENT_BP)?;
            return Ok(Expression::Lambda {
                parameters,
                body: Box::new(body),
            });
        }

        let mut left = self.parse_prefix()?;
        loop {
            if min_bp <= POSTFIX_BP {
                if self.peek_punctuation(PunctuationToken::ParenOpen) {
                    let arguments = self.parse_arguments()?;
                    left = Expression::Call {
                        callee: Box::new(left),
                        arguments,
                    };
                    continue;
                }
                if self.eat_punctuation(PunctuationToken::Dot) {
                    let name = self.expect_identifier("a member name after '.'")?;
                    left = Expression::Member {
                        object: Box::new(left),
                        name,
                    };
                    continue;
                }
                if self.eat_punctuation(PunctuationToken::BracketOpen) {
                    let index = self.parse_expression()?;
                    self.expect_punctuation(PunctuationToken::BracketClose, "']'")?;
                    left = Expression::Index {
                        object: Box::new(left),
                        index: Box::new(index),
                    };
                    continue;
                }
            }

            let Some((left_bp, right_bp, operator)) = self.peek_infix() else {
                break;
            };
            if left_bp < min_bp {
                break;
            }
            if matches!(operator, InfixOperator::Assignment(_))
                && !matches!(
                    left,
                    Expression::Identifier(_)
                        | Expression::Member { .. }
                        | Expression::Index { .. }
                )
            {
                return Err(ParseError {
                    token_index: self.position(),
                    kind: ParseErrorKind::InvalidAssignmentTarget,
                });
            }
            self.advance();
            let right = self.parse_precedence(right_bp)?;
            left = match operator {
                InfixOperator::Binary(operator) => Expression::Binary {
                    left: Box::new(left),
                    operator,
                    right: Box::new(right),
                },
                InfixOperator::Assignment(operator) => Expression::Assignment {
                    target: Box::new(left),
                    operator,
                    value: Box::new(right),
                },
            };
        }
        Ok(left)
    }

    fn parse_prefix(&mut self) -> Result<Expression, ParseError> {
        let Some(token) = self.peek_token().cloned() else {
            return Err(self.unexpected("an expression"));
        };
        match token {
            Token::Punctuation(
                PunctuationToken::Plus | PunctuationToken::Minus | PunctuationToken::LogicalNot,
            ) => {
                self.advance();
                let operator = match token {
                    Token::Punctuation(PunctuationToken::Plus) => UnaryOperator::Plus,
                    Token::Punctuation(PunctuationToken::Minus) => UnaryOperator::Negate,
                    _ => UnaryOperator::LogicalNot,
                };
                let operand = self.parse_precedence(PREFIX_BP)?;
                Ok(Expression::Unary {
                    operator,
                    operand: Box::new(operand),
                })
            }
            Token::Punctuation(PunctuationToken::ParenOpen) => {
                self.advance();
                let expression = self.parse_expression()?;
                self.expect_punctuation(PunctuationToken::ParenClose, "')'")?;
                Ok(expression)
            }
            Token::Literal(LiteralToken::Number(number)) => {
                self.advance();
                Ok(Expression::Number(number))
            }
            Token::Literal(LiteralToken::String(string)) => {
                self.advance();
                Ok(Expression::String(string))
            }
            Token::Identifier(name) if name == "new" => {
                self.advance();
                self.parse_new()
            }
            Token::Keyword(KeywordToken::New) => {
                self.advance();
                self.parse_new()
            }
            Token::Identifier(name) => {
                self.advance();
                Ok(Expression::Identifier(name))
            }
            _ => Err(self.unexpected("an expression")),
        }
    }

    fn parse_new(&mut self) -> Result<Expression, ParseError> {
        let class = self.parse_type()?;
        let arguments = self.parse_arguments()?;
        Ok(Expression::New { class, arguments })
    }

    fn parse_arguments(&mut self) -> Result<Vec<Expression>, ParseError> {
        self.expect_punctuation(PunctuationToken::ParenOpen, "'('")?;
        let mut arguments = Vec::new();
        if self.eat_punctuation(PunctuationToken::ParenClose) {
            return Ok(arguments);
        }
        loop {
            arguments.push(self.parse_expression()?);
            if !self.eat_punctuation(PunctuationToken::Comma) {
                self.expect_punctuation(PunctuationToken::ParenClose, "')' or ','")?;
                return Ok(arguments);
            }
        }
    }

    fn parse_lambda_parameters(&mut self) -> Result<Option<Vec<LambdaParameter>>, ParseError> {
        if let Some(Token::Identifier(name)) = self.peek_token()
            && self.punctuation_at(self.position + 1, PunctuationToken::Lambda)
        {
            let parameter = LambdaParameter {
                name: name.clone(),
                type_annotation: None,
            };
            self.advance();
            self.advance();
            return Ok(Some(vec![parameter]));
        }
        if !self.starts_parenthesized_lambda() {
            return Ok(None);
        }

        self.advance();
        let mut parameters = Vec::new();
        if !self.eat_punctuation(PunctuationToken::ParenClose) {
            loop {
                let name = self.expect_identifier("a lambda parameter name")?;
                let type_annotation = if self.eat_punctuation(PunctuationToken::Colon) {
                    Some(self.parse_type()?)
                } else {
                    None
                };
                parameters.push(LambdaParameter {
                    name,
                    type_annotation,
                });
                if !self.eat_punctuation(PunctuationToken::Comma) {
                    self.expect_punctuation(PunctuationToken::ParenClose, "')' or ','")?;
                    break;
                }
            }
        }
        self.expect_punctuation(PunctuationToken::Lambda, "'=>'")?;
        Ok(Some(parameters))
    }

    fn starts_parenthesized_lambda(&self) -> bool {
        if !self.peek_punctuation(PunctuationToken::ParenOpen) {
            return false;
        }
        for position in self.position + 1..self.tokens.len() {
            match self.tokens.get(position) {
                Some(Token::Punctuation(PunctuationToken::ParenOpen)) => return false,
                Some(Token::Punctuation(PunctuationToken::ParenClose)) => {
                    return self.punctuation_at(position + 1, PunctuationToken::Lambda);
                }
                _ => {}
            }
        }
        false
    }

    pub fn parse_type(&mut self) -> Result<Type, ParseError> {
        let mut name = self.expect_type_name_part()?;
        while self.eat_punctuation(PunctuationToken::Dot) {
            name.push('.');
            name.push_str(&self.expect_type_name_part()?);
        }

        let mut generic_arguments = Vec::new();
        if self.eat_punctuation(PunctuationToken::Less) {
            loop {
                generic_arguments.push(self.parse_type()?);
                if !self.eat_punctuation(PunctuationToken::Comma) {
                    self.expect_generic_close()?;
                    break;
                }
            }
        }

        let mut array_dimensions = 0;
        while self.eat_punctuation(PunctuationToken::BracketOpen) {
            self.expect_punctuation(PunctuationToken::BracketClose, "']'")?;
            array_dimensions += 1;
        }

        Ok(Type {
            name,
            generic_arguments,
            array_dimensions,
        })
    }

    fn expect_generic_close(&mut self) -> Result<(), ParseError> {
        use PunctuationToken as P;

        let remaining = match self.peek_token() {
            Some(Token::Punctuation(P::Greater)) => None,
            Some(Token::Punctuation(P::BitShiftRight)) => Some(P::Greater),
            Some(Token::Punctuation(P::GreaterEqual)) => Some(P::Assign),
            Some(Token::Punctuation(P::BitShiftRightAssign)) => Some(P::GreaterEqual),
            _ => return Err(self.unexpected("'>' or ','")),
        };
        self.advance();
        self.pending_token = remaining.map(Token::Punctuation);
        Ok(())
    }

    fn expect_type_name_part(&mut self) -> Result<String, ParseError> {
        let name = match self.peek_token() {
            Some(Token::Identifier(name)) => name.clone(),
            Some(Token::Keyword(keyword)) => match keyword {
                KeywordToken::Void => "void",
                KeywordToken::Byte => "byte",
                KeywordToken::Char => "char",
                KeywordToken::Short => "short",
                KeywordToken::Ushort => "ushort",
                KeywordToken::Int => "int",
                KeywordToken::Uint => "uint",
                KeywordToken::Long => "long",
                KeywordToken::Ulong => "ulong",
                KeywordToken::Float => "float",
                KeywordToken::Double => "double",
                KeywordToken::String => "string",
                _ => return Err(self.unexpected("a type name")),
            }
            .to_owned(),
            _ => return Err(self.unexpected("a type name")),
        };
        self.advance();
        Ok(name)
    }

    fn peek_infix(&self) -> Option<(u8, u8, InfixOperator)> {
        use AssignmentOperator as A;
        use BinaryOperator as B;
        use InfixOperator::{Assignment, Binary};
        use PunctuationToken as P;

        let Token::Punctuation(punctuation) = self.peek_token()? else {
            return None;
        };
        let (binding_power, operator) = match punctuation {
            P::Assign => (1, Assignment(A::Assign)),
            P::PlusAssign => (1, Assignment(A::Add)),
            P::MinusAssign => (1, Assignment(A::Subtract)),
            P::MultiplyAssign => (1, Assignment(A::Multiply)),
            P::DivideAssign => (1, Assignment(A::Divide)),
            P::BitShiftLeftAssign => (1, Assignment(A::ShiftLeft)),
            P::BitShiftRightAssign => (1, Assignment(A::ShiftRight)),
            P::BitAndAssign => (1, Assignment(A::BitAnd)),
            P::BitXorAssign => (1, Assignment(A::BitXor)),
            P::BitOrAssign => (1, Assignment(A::BitOr)),
            P::LogicalAndAssign => (1, Assignment(A::LogicalAnd)),
            P::LogicalOrAssign => (1, Assignment(A::LogicalOr)),
            P::LogicalOr => (2, Binary(B::LogicalOr)),
            P::LogicalAnd => (4, Binary(B::LogicalAnd)),
            P::BitOr => (6, Binary(B::BitOr)),
            P::BitXor => (8, Binary(B::BitXor)),
            P::BitAnd => (10, Binary(B::BitAnd)),
            P::Equals => (12, Binary(B::Equal)),
            P::NotEquals => (12, Binary(B::NotEqual)),
            P::Less => (14, Binary(B::Less)),
            P::LessEqual => (14, Binary(B::LessEqual)),
            P::Greater => (14, Binary(B::Greater)),
            P::GreaterEqual => (14, Binary(B::GreaterEqual)),
            P::BitShiftLeft => (16, Binary(B::ShiftLeft)),
            P::BitShiftRight => (16, Binary(B::ShiftRight)),
            P::Plus => (18, Binary(B::Add)),
            P::Minus => (18, Binary(B::Subtract)),
            P::Multiply => (20, Binary(B::Multiply)),
            P::Divide => (20, Binary(B::Divide)),
            _ => return None,
        };
        let right_bp = match operator {
            Assignment(_) => binding_power,
            Binary(_) => binding_power + 1,
        };
        Some((binding_power, right_bp, operator))
    }

    fn punctuation_at(&self, position: usize, expected: PunctuationToken) -> bool {
        matches!(self.tokens.get(position), Some(Token::Punctuation(actual)) if *actual == expected)
    }

    fn peek_punctuation(&self, expected: PunctuationToken) -> bool {
        matches!(self.peek_token(), Some(Token::Punctuation(actual)) if *actual == expected)
    }

    fn eat_punctuation(&mut self, expected: PunctuationToken) -> bool {
        if self.peek_punctuation(expected) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn expect_punctuation(
        &mut self,
        punctuation: PunctuationToken,
        expected: &'static str,
    ) -> Result<(), ParseError> {
        if self.eat_punctuation(punctuation) {
            Ok(())
        } else {
            Err(self.unexpected(expected))
        }
    }

    fn expect_identifier(&mut self, expected: &'static str) -> Result<String, ParseError> {
        if let Some(Token::Identifier(name)) = self.peek_token() {
            let name = name.clone();
            self.advance();
            Ok(name)
        } else {
            Err(self.unexpected(expected))
        }
    }

    pub fn peek_token(&self) -> Option<&Token> {
        self.pending_token
            .as_ref()
            .or_else(|| self.tokens.get(self.position))
    }

    pub fn next_token(&mut self) -> Option<Token> {
        let token = self.peek_token()?.clone();
        self.advance();
        Some(token)
    }

    fn advance(&mut self) {
        if self.pending_token.take().is_none() && self.position < self.tokens.len() {
            self.position += 1;
        }
    }

    fn unexpected(&self, expected: &'static str) -> ParseError {
        ParseError {
            token_index: self.position(),
            kind: ParseErrorKind::UnexpectedToken {
                expected,
                found: self.peek_token().cloned(),
            },
        }
    }
}

pub fn parse_tokens(tokens: &[Token]) -> Result<Expression, ParseError> {
    Parser::new(tokens).parse_complete_expression()
}

pub fn parse_type_tokens(tokens: &[Token]) -> Result<Type, ParseError> {
    Parser::new(tokens).parse_complete_type()
}

fn collect_tokens(source: &mut dyn SourcePipe) -> Result<Vec<Token>, ExpressionError> {
    #[derive(Default)]
    struct Collector {
        tokens: Vec<Token>,
        errors: Vec<TokenizationError>,
    }

    impl TokenSink for Collector {
        fn on_token(&mut self, token: Token) {
            self.tokens.push(token);
        }

        fn on_error(&mut self, error: TokenizationError) {
            self.errors.push(error);
        }
    }

    let mut collector = Collector::default();
    tokenize(source, &mut collector);
    if !collector.errors.is_empty() {
        return Err(ExpressionError::Tokenization(collector.errors));
    }
    Ok(collector.tokens)
}

pub fn parse_source(source: &mut dyn SourcePipe) -> Result<Expression, ExpressionError> {
    let tokens = collect_tokens(source)?;
    parse_tokens(&tokens).map_err(ExpressionError::Parse)
}

pub fn parse_type_source(source: &mut dyn SourcePipe) -> Result<Type, ExpressionError> {
    let tokens = collect_tokens(source)?;
    parse_type_tokens(&tokens).map_err(ExpressionError::Parse)
}

struct StringSource<'a>(std::str::Chars<'a>);

impl SourcePipe for StringSource<'_> {
    fn get(&mut self) -> Result<char, input::Error> {
        self.0.next().ok_or(input::Error::EOF)
    }
}

pub fn parse_str(source: &str) -> Result<Expression, ExpressionError> {
    parse_source(&mut StringSource(source.chars()))
}

pub fn parse_type_str(source: &str) -> Result<Type, ExpressionError> {
    parse_type_source(&mut StringSource(source.chars()))
}
