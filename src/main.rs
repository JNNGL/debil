use debil::parser::parse_str;
use debil::tokenizer::tokenizer::{Token, TokenSink, TokenizationError, tokenize};

struct PrintTokenPipe {}

impl TokenSink for PrintTokenPipe {
    fn on_token(&mut self, token: Token) {
        println!("{:?}", token);
    }

    fn on_error(&mut self, error: TokenizationError) {
        println!("ERROR {:?}", error);
    }
}

fn main() {
    println!("{:?}", parse_str("fsf("));
}
