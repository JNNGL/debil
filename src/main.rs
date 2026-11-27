use crate::tokenizer::tokenizer::{tokenize, Token, TokenSink, TokenizationError};

pub mod tokenizer;
pub mod source;

struct PrintTokenPipe {
}

impl TokenSink for PrintTokenPipe {
    fn on_token(&mut self, token: Token) {
        println!("{:?}", token);
    }

    fn on_error(&mut self, error: TokenizationError) {
        println!("ERROR {:?}", error);
    }
}

fn main() {
    let mut pipe = source::file::FileSourcePipe::new(std::path::Path::new("test.ebi")).unwrap();
    let mut pipe = tokenizer::input::LookaheadSourcePipe::of(&mut pipe).unwrap();

    let mut sink = PrintTokenPipe{};

    tokenize(&mut pipe, &mut sink);
}
