//! Stands in for S3 until its client is chosen, see decision 3 in docs/plans/06-upload.md.
//! Everything that needs a file answers that the storage can't be reached.

use std::ops::Range;

use redthread_storage::{Bytes, ObjectError, ObjectWork, Objects};

#[derive(Debug)]
pub struct NoObjects;

fn unavailable<'a, T: Send + 'a>() -> ObjectWork<'a, T> {
    Box::pin(async { Err(ObjectError::Unavailable) })
}

impl Objects for NoObjects {
    fn start<'a>(&'a self, _: &'a str) -> ObjectWork<'a, String> {
        unavailable()
    }

    fn send_part<'a>(&'a self, _: &'a str, _: &'a str, _: u32, _: Bytes) -> ObjectWork<'a, String> {
        unavailable()
    }

    fn finish<'a>(&'a self, _: &'a str, _: &'a str, _: &'a [(u32, String)]) -> ObjectWork<'a, ()> {
        unavailable()
    }

    fn abandon<'a>(&'a self, _: &'a str, _: &'a str) -> ObjectWork<'a, ()> {
        unavailable()
    }

    fn size<'a>(&'a self, _: &'a str) -> ObjectWork<'a, Option<u64>> {
        unavailable()
    }

    fn read<'a>(&'a self, _: &'a str, _: Range<u64>) -> ObjectWork<'a, Bytes> {
        unavailable()
    }

    fn delete<'a>(&'a self, _: &'a str) -> ObjectWork<'a, ()> {
        unavailable()
    }
}
