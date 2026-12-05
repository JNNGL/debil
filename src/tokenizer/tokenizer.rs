use crate::tokenizer::input;
use crate::tokenizer::input::SourcePipe;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeywordToken {
    Use,
    Generic,
    Interface,
    Class,
    Model,
    Public,
    Let,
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
    String,
    New,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LiteralToken {
    Number(String),
    String(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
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
    UnterminatedBlockComment,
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

fn classify_identifier(word: String) -> Token {
    let keyword = match word.as_str() {
        "use" => KeywordToken::Use,
        "generic" => KeywordToken::Generic,
        "interface" => KeywordToken::Interface,
        "class" => KeywordToken::Class,
        "model" => KeywordToken::Model,
        "pub" | "public" => KeywordToken::Public,
        "let" => KeywordToken::Let,
        "void" => KeywordToken::Void,
        "byte" => KeywordToken::Byte,
        "char" => KeywordToken::Char,
        "short" => KeywordToken::Short,
        "ushort" => KeywordToken::Ushort,
        "int" => KeywordToken::Int,
        "uint" => KeywordToken::Uint,
        "long" => KeywordToken::Long,
        "ulong" => KeywordToken::Ulong,
        "float" => KeywordToken::Float,
        "double" => KeywordToken::Double,
        "string" => KeywordToken::String,
        "new" => KeywordToken::New,
        _ => return Token::Identifier(word),
    };
    Token::Keyword(keyword)
}

fn skip_line_comment(input: &mut input::LookaheadSourcePipe<'_>) -> Result<(), input::Error> {
    input.get()?;
    loop {
        match input.get() {
            Ok('\n' | '\r') | Err(input::Error::EOF) => return Ok(()),
            Ok(_) => {}
            Err(error) => return Err(error),
        }
    }
}

fn skip_block_comment(input: &mut input::LookaheadSourcePipe<'_>) -> Result<bool, input::Error> {
    input.get()?;
    let mut previous_asterisk = false;
    loop {
        match input.get() {
            Ok('/') if previous_asterisk => return Ok(true),
            Ok(c) => previous_asterisk = c == '*',
            Err(input::Error::EOF) => return Ok(false),
            Err(error) => return Err(error),
        }
    }
}

fn scan_digits(
    input: &mut input::LookaheadSourcePipe<'_>,
    number: &mut String,
    hexadecimal: bool,
) -> Result<usize, input::Error> {
    let mut count = 0;
    while let Ok(c) = input.peek(0) {
        let is_digit = if hexadecimal {
            c.is_ascii_hexdigit()
        } else {
            c.is_ascii_digit()
        };
        if !is_digit {
            break;
        }
        number.push(input.get()?);
        count += 1;
    }
    Ok(count)
}

fn scan_number(
    first: char,
    input: &mut input::LookaheadSourcePipe<'_>,
    sink: &mut dyn TokenSink,
) -> Result<(), input::Error> {
    let mut number = if first == '.' {
        String::from("0.")
    } else {
        first.to_string()
    };
    let hexadecimal = first == '0' && matches!(input.peek(0), Ok('x' | 'X'));
    let mut decimal = first == '.';
    let mut exponent = false;
    let mut suffix = false;
    let mut invalid = false;

    if hexadecimal {
        number.push(input.get()?);
        if scan_digits(input, &mut number, true)? == 0 {
            sink.on_error(TokenizationError::InvalidNumberFormat);
            invalid = true;
        }
    } else {
        scan_digits(input, &mut number, false)?;

        if !decimal && matches!(input.peek(0), Ok('.')) {
            number.push(input.get()?);
            decimal = true;
            scan_digits(input, &mut number, false)?;
        }

        if matches!(input.peek(0), Ok('e' | 'E')) {
            exponent = true;
            number.push(input.get()?);
            if matches!(input.peek(0), Ok('+' | '-')) {
                number.push(input.get()?);
            }
            if scan_digits(input, &mut number, false)? == 0 {
                sink.on_error(TokenizationError::MissingNumberExponent);
                invalid = true;
            }
        }

        if !invalid && matches!(input.peek(0), Ok('f' | 'F' | 'd' | 'D')) {
            number.push(input.get()?);
            suffix = true;
        }
    }

    if !invalid {
        match input.peek(0) {
            Ok('.') if decimal || exponent || suffix => {
                sink.on_error(TokenizationError::UnexpectedDecimalPoint);
            }
            Ok('.') if hexadecimal && matches!(input.peek(1), Ok('0'..='9')) => {
                sink.on_error(TokenizationError::UnexpectedDecimalPoint);
            }
            Ok('x' | 'X') => sink.on_error(TokenizationError::UnexpectedHexadecimal),
            Ok(c) if is_identifier_char(c) || c.is_alphabetic() => {
                sink.on_error(TokenizationError::InvalidNumberFormat);
            }
            _ => {}
        }
    }

    sink.on_token(Token::Literal(LiteralToken::Number(number)));
    Ok(())
}

static PUNCTUATION_TOKEN_MAP: [(&str, PunctuationToken); 40] = [
    ("<<=", PunctuationToken::BitShiftLeftAssign),
    (">>=", PunctuationToken::BitShiftRightAssign),
    ("||=", PunctuationToken::LogicalOrAssign),
    ("&&=", PunctuationToken::LogicalAndAssign),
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
                        word = None;
                        continue;
                    } else if escaped {
                        let target = word.as_mut().unwrap();
                        match c {
                            '\\' => target.push('\\'),
                            '"' => target.push('"'),
                            '\'' => target.push('\''),
                            'n' => target.push('\n'),
                            'r' => target.push('\r'),
                            't' => target.push('\t'),
                            '0' => target.push('\0'),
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

                if identifier {
                    if is_identifier_char(c) {
                        word.as_mut().unwrap().push(c);
                        continue;
                    } else {
                        identifier = false;
                    }
                }

                if let Some(word) = word.take() {
                    sink.on_token(classify_identifier(word));
                }

                match c {
                    '/' if matches!(input.peek(0), Ok('/')) => {
                        if let Err(error) = skip_line_comment(&mut input) {
                            sink.on_error(TokenizationError::InputError(error));
                            return;
                        }
                    }
                    '/' if matches!(input.peek(0), Ok('*')) => {
                        match skip_block_comment(&mut input) {
                            Ok(true) => {}
                            Ok(false) => {
                                sink.on_error(TokenizationError::UnterminatedBlockComment);
                                return;
                            }
                            Err(error) => {
                                sink.on_error(TokenizationError::InputError(error));
                                return;
                            }
                        }
                    }
                    '\'' | '"' => {
                        word = Some(String::new());
                        quote_char = c;
                        quote = true;
                        continue;
                    }
                    'a'..='z' | 'A'..='Z' | '_' | '$' => {
                        word = Some(c.to_string());
                        identifier = true;
                    }
                    '0'..='9' => {
                        if let Err(e) = scan_number(c, &mut input, sink) {
                            sink.on_error(TokenizationError::InputError(e));
                            return;
                        }
                    }
                    '.' => match input.peek(0) {
                        Ok(c) => {
                            if c.is_ascii_digit() {
                                if let Err(e) = scan_number('.', &mut input, sink) {
                                    sink.on_error(TokenizationError::InputError(e));
                                    return;
                                }
                            } else {
                                sink.on_token(Token::Punctuation(PunctuationToken::Dot))
                            }
                        }
                        _ => {
                            sink.on_token(Token::Punctuation(PunctuationToken::Dot));
                        }
                    },

                    c if c.is_whitespace() => {}

                    _ => {
                        let mut found = false;
                        for value in PUNCTUATION_TOKEN_MAP.iter() {
                            let mut chars = value.0.chars();
                            if chars.next() != Some(c)
                                || !chars.enumerate().all(|(index, expected)| {
                                    matches!(input.peek(index), Ok(actual) if actual == expected)
                                })
                            {
                                continue;
                            }

                            if let Err(error) = input.skip(value.0.len() - 1) {
                                sink.on_error(TokenizationError::InputError(error));
                                return;
                            }
                            sink.on_token(Token::Punctuation(value.1));
                            found = true;
                            break;
                        }
                        if !found {
                            sink.on_error(TokenizationError::InvalidSymbol);
                        }
                    }
                }
            }
            Err(e) => match e {
                input::Error::EOF => {
                    if quote {
                        if escaped {
                            sink.on_error(TokenizationError::InvalidEscapeSequence);
                        }
                        sink.on_error(TokenizationError::UnterminatedStringLiteral);
                    } else if identifier {
                        sink.on_token(classify_identifier(word.take().unwrap()));
                    }
                    break;
                }
                _ => {
                    sink.on_error(TokenizationError::InputError(e));
                    return;
                }
            },
        }
    }
}
