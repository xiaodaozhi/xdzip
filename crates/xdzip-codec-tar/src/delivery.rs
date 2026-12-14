//! Reopen an admitted sequential TAR filter when an alias points behind its cursor.
use std::{
    cell::{Cell, RefCell},
    io::{self, Read, Seek, SeekFrom},
    rc::Rc,
};
use xdzip_codec_api::{Cancellation, ReadSource, ScanError};

use crate::{Filter, STREAM_LIMIT, Stream};

pub(crate) enum Source<'a> {
    Borrowed(&'a mut dyn ReadSource),
    Owned(Box<dyn ReadSource + 'a>),
}

impl<'a> Source<'a> {
    pub(crate) fn stream(
        self,
        filter: Filter,
        control: &'a Cancellation,
    ) -> Result<Stream<'a>, ScanError> {
        match self {
            Self::Borrowed(source) => {
                Stream::new(source, control, filter, STREAM_LIMIT, STREAM_LIMIT)
            }
            Self::Owned(source) => {
                Stream::new_owned(source, control, filter, STREAM_LIMIT, STREAM_LIMIT)
            }
        }
    }

    fn raw(&mut self) -> &mut dyn ReadSource {
        match self {
            Self::Borrowed(source) => *source,
            Self::Owned(source) => source.as_mut(),
        }
    }
}

pub(crate) type Restart<'a> = Box<dyn Fn() -> Result<Stream<'a>, ScanError> + 'a>;

pub(crate) fn restartable<'a>(
    source: Source<'a>,
    filter: Filter,
    control: &'a Cancellation,
    output_budget: Rc<Cell<u64>>,
) -> Restart<'a> {
    let source = Rc::new(RefCell::new(source));
    let input_budget = Rc::new(Cell::new(STREAM_LIMIT));
    Box::new(move || {
        let input = ReplayInput {
            source: Rc::clone(&source),
            remaining: Rc::clone(&input_budget),
        };
        Stream::new_owned(Box::new(input), control, filter, STREAM_LIMIT, STREAM_LIMIT)
            .map(|stream| stream.with_output_budget(Rc::clone(&output_budget)))
    })
}

struct ReplayInput<'a> {
    source: Rc<RefCell<Source<'a>>>,
    remaining: Rc<Cell<u64>>,
}

impl Read for ReplayInput<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        let admitted = (bytes.len() as u64).min(self.remaining.get()) as usize;
        if admitted == 0 && !bytes.is_empty() {
            return Err(io::Error::other(ScanError::Limit));
        }
        let count = self
            .source
            .borrow_mut()
            .raw()
            .read(&mut bytes[..admitted])?;
        if count > admitted {
            return Err(io::Error::other(ScanError::Io));
        }
        self.remaining.set(self.remaining.get() - count as u64);
        Ok(count)
    }
}

impl Seek for ReplayInput<'_> {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.source.borrow_mut().raw().seek(position)
    }
}

impl ReadSource for ReplayInput<'_> {}
