use crate::tokenizer::input::SourcePipe;
use crate::tokenizer::input;

#[derive(Clone, Debug)]
pub enum PunctuationToken {
    Less,
    Greater,
    LessEqual,
    GreaterEqual,
    Equals,
    NotEquals,

    Plus,
    Minus,
    Multiply,
    Divide,
    BitOr,
    BitAnd,
    BitXor,
    BitShiftLeft,
    BitShiftRight,
    LogicalOr,
    LogicalAnd,
    LogicalNot,

    Assign,
    PlusAssign,
    MinusAssign,
    MultiplyAssign,
    DivideAssign,
    BitOrAssign,
    BitAndAssign,
    BitXorAssign,
    BitShiftLeftAssign,
    BitShiftRightAssign,
    LogicalOrAssign,
    LogicalAndAssign,

    ParenOpen,
    ParenClose,
    BracketOpen,
    BracketClose,
    CurlyOpen,
    CurlyClose,

    Comma,
    Dot,
    Colon,
    Semicolon,

    Lambda,
}

#[derive(Debug)]
pub enum KeywordToken {
    Interface,
    Class,
    Model,
    Public,
    Void,
    Byte,
    Char,
    Short,
    Ushort,
    Int,
    Uint,
    Long,
    Ulong,
    Float,
    Double,
    New,
}

#[derive(Debug)]
pub enum LiteralToken {
    Number(String),
    String(String),
}

#[derive(Debug)]
pub enum Token {
    Punctuation(PunctuationToken),
    Keyword(KeywordToken),
    Literal(LiteralToken),
    Identifier(String),
}

#[derive(Debug)]
pub enum TokenizationError {
    InputError(input::Error),
    UnterminatedStringLiteral,
    InvalidNumberFormat,
    UnexpectedDecimalPoint,
    UnexpectedHexadecimal,
    MissingNumberExponent,
    InvalidEscapeSequence,
    InvalidSymbol,
}

pub trait TokenSink {

    fn on_token(&mut self, token: Token);

    fn on_error(&mut self, error: TokenizationError);
}

#[inline]
fn is_identifier_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '$'
}

#[derive(Default)]
struct NumberScanState {
    active: bool,
    decimal: bool,
    can_be_hex: bool,
    exponential: bool,
    expect_exponent: bool,
}

static PUNCTUATION_TOKEN_MAP: [(&str, PunctuationToken); 40] = [
    ("<<=", PunctuationToken::BitShiftLeftAssign),
    (">>=", PunctuationToken::BitShiftRightAssign),

    ("<<", PunctuationToken::BitShiftLeft),
    (">>", PunctuationToken::BitShiftRight),
    ("!=", PunctuationToken::NotEquals),
    ("<=", PunctuationToken::LessEqual),
    (">=", PunctuationToken::GreaterEqual),
    ("==", PunctuationToken::Equals),
    ("||", PunctuationToken::LogicalOr),
    ("&&", PunctuationToken::LogicalAnd),
    ("+=", PunctuationToken::PlusAssign),
    ("-=", PunctuationToken::MinusAssign),
    ("*=", PunctuationToken::MultiplyAssign),
    ("/=", PunctuationToken::DivideAssign),
    ("|=", PunctuationToken::BitOrAssign),
    ("&=", PunctuationToken::BitAndAssign),
    ("^=", PunctuationToken::BitXorAssign),
    ("|=", PunctuationToken::LogicalOrAssign),
    ("&=", PunctuationToken::LogicalAndAssign),
    ("=>", PunctuationToken::Lambda),

    ("<", PunctuationToken::Less),
    (">", PunctuationToken::Greater),
    ("+", PunctuationToken::Plus),
    ("-", PunctuationToken::Minus),
    ("*", PunctuationToken::Multiply),
    ("/", PunctuationToken::Divide),
    ("|", PunctuationToken::BitOr),
    ("&", PunctuationToken::BitAnd),
    ("^", PunctuationToken::BitXor),
    ("!", PunctuationToken::LogicalNot),
    ("=", PunctuationToken::Assign),
    ("(", PunctuationToken::ParenOpen),
    (")", PunctuationToken::ParenClose),
    ("[", PunctuationToken::BracketOpen),
    ("]", PunctuationToken::BracketClose),
    ("{", PunctuationToken::CurlyOpen),
    ("}", PunctuationToken::CurlyClose),
    (",", PunctuationToken::Comma),
    (":", PunctuationToken::Colon),
    (";", PunctuationToken::Semicolon),
];

pub fn tokenize(input: &mut dyn SourcePipe, sink: &mut dyn TokenSink) {
    let mut input = match input::LookaheadSourcePipe::of(input) {
        Ok(input) => input,
        Err(e) => {
            sink.on_error(TokenizationError::InputError(e));
            return;
        }
    };

    let mut word: Option<String> = None;
    let mut quote = false;
    let mut quote_char = char::default();
    let mut escaped = false;

    let mut number = NumberScanState::default();

    let mut identifier = false;

    loop {
        match input.get() {
            Ok(c) => {
                if quote {
                    if c == '\n' {
                        if escaped {
                            sink.on_error(TokenizationError::InvalidEscapeSequence);
                        }
                        sink.on_error(TokenizationError::UnterminatedStringLiteral);
                        quote = false;
                        escaped = false;
                        continue;
                    } else if escaped {
                        let target = word.as_mut().unwrap();
                        match c {
                            '\\' => target.push('\\'),
                            '"' => target.push('"'),
                            '\'' => target.push('\''),
                            '\n' => target.push('\n'),
                            '\r' => target.push('\r'),
                            '\t' => target.push('\t'),
                            '\0' => target.push('\0'),
                            _ => sink.on_error(TokenizationError::InvalidEscapeSequence),
                        }
                        escaped = false;
                    } else if c == '\\' {
                        escaped = true;
                    } else if c == quote_char {
                        sink.on_token(Token::Literal(LiteralToken::String(word.take().unwrap())));
                        quote = false;
                    } else {
                        word.as_mut().unwrap().push(c);
                    }
                    continue;
                }

                if number.active {
                    let mut valid_char = false;

                    if c == 'x' {
                        if !number.can_be_hex {
                            sink.on_error(TokenizationError::UnexpectedHexadecimal);
                        } else {
                            valid_char = true;
                        }
                    }

                    if c == '.' {
                        if number.decimal {
                            sink.on_error(TokenizationError::UnexpectedDecimalPoint);
                        } else {
                            valid_char = true;
                        }
                    }

                    if (c == '+' || c == '-') && number.expect_exponent {
                        valid_char = true;
                    }

                    number.expect_exponent = false;

                    if c == 'e' {
                        if !number.exponential {
                            number.exponential = true;
                            number.decimal = true;
                            number.expect_exponent = true;
                            valid_char = true;
                        }
                    }

                    if !valid_char && c.is_alphabetic() {
                        sink.on_error(TokenizationError::InvalidNumberFormat);
                    }

                    number.can_be_hex = false;

                    if valid_char || c.is_ascii_digit() {
                        word.as_mut().unwrap().push(c);
                        continue;
                    } else {
                        if number.expect_exponent {
                            sink.on_error(TokenizationError::MissingNumberExponent);
                            word.as_mut().unwrap().push('0');
                        }
                        sink.on_token(Token::Literal(LiteralToken::Number(word.take().unwrap())));
                        number.active = false;
                    }
                }

                if identifier {
                    if is_identifier_char(c) {
                        word.as_mut().unwrap().push(c);
                        continue;
                    } else {
                        identifier = false;
                    }
                }

                if word.is_some() {
                    sink.on_token(Token::Identifier(word.take().unwrap()));
                }

                match c {
                    '\'' | '"' => {
                        word = Some(String::new());
                        quote_char = c;
                        quote = true;
                        continue;
                    },
                    'a'..='z' | 'A'..='Z' | '_' | '$' => {
                        word = Some(c.to_string());
                        identifier = true;
                    },
                    '0'..='9' => {
                        word = Some(c.to_string());
                        number = NumberScanState {
                            active: true,
                            can_be_hex: c == '0',
                            ..NumberScanState::default()
                        };
                    },
                    '.' => {
                        match input.peek(0) {
                            Ok(c) => {
                                if c.is_ascii_digit() {
                                    word = Some(String::from("0."));
                                    number = NumberScanState {
                                        active: true,
                                        decimal: true,
                                        ..NumberScanState::default()
                                    };
                                } else {
                                    sink.on_token(Token::Punctuation(PunctuationToken::Dot))
                                }
                            },
                            _ => {
                                sink.on_token(Token::Punctuation(PunctuationToken::Dot));
                            },
                        }
                    },

                    ' ' | '\n' => {},

                    _ => {
                        for value in PUNCTUATION_TOKEN_MAP.iter() {
                            if c != value.0.chars().nth(0).unwrap() {
                                continue;
                            }

                            if value.0.len() == 1 {
                                sink.on_token(Token::Punctuation(value.1.clone()));
                                continue;
                            }
                        }
                    }
                }
            },
            Err(e) => match e {
                input::Error::EOF => break,
                _ => sink.on_error(TokenizationError::InputError(e)),
            },
        }
    }
}