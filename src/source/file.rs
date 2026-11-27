use utf8_chars::BufReadCharsExt;

use crate::tokenizer::input;

pub struct FileSourcePipe {
    reader: std::io::BufReader<std::fs::File>,
}

impl FileSourcePipe {

    pub fn new(path: &std::path::Path) -> Result<Self, std::io::Error> {
        let file = std::fs::File::open(path)?;
        Ok(FileSourcePipe {
            reader: std::io::BufReader::new(file),
        })
    }
}

impl input::SourcePipe for FileSourcePipe {

    fn get(&mut self) -> Result<char, input::Error> {
        match self.reader.read_char() {
            Ok(Some(c)) => Ok(c),
            Ok(None) => Err(input::Error::EOF),
            Err(e) => Err(input::Error::IO(e))
        }
    }
}