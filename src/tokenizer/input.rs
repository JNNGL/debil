#[derive(Debug)]
pub enum Error {
    IO(std::io::Error),
    EOF,
}

pub trait SourcePipe {
    fn get(&mut self) -> Result<char, Error>;

    fn skip(&mut self, n: usize) -> Result<(), Error> {
        for _ in 0..n {
            match self.get() {
                Ok(_) => continue,
                Err(e) => return Err(e),
            }
        }

        Ok(())
    }
}

const LA_SIZE: usize = 3;

pub struct LookaheadSourcePipe<'a> {
    input: &'a mut dyn SourcePipe,
    ring: [char; LA_SIZE],
    index: usize,
    left: usize,
    eof: bool,
}

impl LookaheadSourcePipe<'_> {

    pub fn of<'a>(input: &'a mut dyn SourcePipe) -> Result<LookaheadSourcePipe<'a>, Error> {
        let mut ring = ['\0'; LA_SIZE];
        let mut left = 0;
        let mut eof = false;

        for i in 0..LA_SIZE {
            let result = input.get();
            if result.is_err() {
                let err = result.err().unwrap();
                if matches!(err, Error::EOF) {
                    eof = true;
                    break;
                }

                return Err(err);
            }

            ring[i] = result?;
            left += 1;
        }

        Ok(LookaheadSourcePipe {
            input,
            ring,
            index: 0,
            left,
            eof,
        })
    }

    pub fn peek(&self, offset: usize) -> Result<char, Error> {
        if offset >= self.left  {
            Err(Error::EOF)
        } else {
            Ok(self.ring[(self.index + offset) % LA_SIZE])
        }
    }

}

impl SourcePipe for LookaheadSourcePipe<'_> {

    fn get(&mut self) -> Result<char, Error> {
        if self.left == 0 {
            return Err(Error::EOF);
        }

        let data = self.ring[self.index];

        self.ring[self.index] = match self.eof {
            true => '\0',
            false => match self.input.get() {
                Ok(data) => data,
                Err(e) => match e {
                    Error::EOF => {
                        self.eof = true;

                        '\0'
                    },
                    _ => return Err(e),
                }
            }
        };

        if self.eof {
            self.left -= 1;
        }

        self.index = (self.index + 1) % LA_SIZE;

        Ok(data)
    }
}