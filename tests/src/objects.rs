//! S3 in memory, for tests only. It is as strict as the real one about uploads and tags.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use redthread_storage::{Bytes, ObjectError, ObjectWork, Objects};

#[derive(Debug, Default)]
struct Content {
    /// By key and upload ID.
    uploads: HashMap<(String, String), BTreeMap<u32, (String, Bytes)>>,
    files: HashMap<String, Bytes>,
}

/// Copies share their content, as two servers share one S3.
#[derive(Clone, Debug, Default)]
pub struct MemoryObjects {
    content: Arc<Mutex<Content>>,
    count: Arc<AtomicUsize>,
    down: Arc<AtomicBool>,
    waiting: Arc<AtomicBool>,
    holding: Arc<AtomicBool>,
    /// How many more files can be deleted before it goes down.
    deletions: Arc<Mutex<Option<usize>>>,
}

impl MemoryObjects {
    /// Parts only arrive when this is over.
    pub fn set_waiting(&self, waiting: bool) {
        self.waiting.store(waiting, Ordering::SeqCst);
    }

    /// Files are only read when this is over.
    pub fn hold_reads(&self, holding: bool) {
        self.holding.store(holding, Ordering::SeqCst);
    }

    /// Goes down in the middle of deleting several files.
    pub fn go_down_after(&self, deletions: usize) {
        *self.deletions.lock().unwrap() = Some(deletions);
    }

    pub fn set_down(&self, down: bool) {
        self.down.store(down, Ordering::SeqCst);
    }

    /// How many uploads and finished files there are.
    pub fn held(&self) -> (usize, usize) {
        let content = self.content.lock().unwrap();
        (content.uploads.len(), content.files.len())
    }

    pub fn keys(&self) -> Vec<String> {
        self.content.lock().unwrap().files.keys().cloned().collect()
    }

    /// Puts a whole file there, as a job does.
    pub fn put(&self, key: &str, data: Vec<u8>) {
        let mut content = self.content.lock().unwrap();
        content.files.insert(key.to_owned(), data.into());
    }

    fn open(&self) -> Result<MutexGuard<'_, Content>, ObjectError> {
        if self.down.load(Ordering::SeqCst) {
            return Err(ObjectError::Unavailable);
        }
        Ok(self.content.lock().unwrap())
    }

    fn next(&self) -> String {
        self.count.fetch_add(1, Ordering::SeqCst).to_string()
    }

    /// Puts the parts of every upload together without telling anyone, as when a server dies
    /// right after S3 answered it.
    pub fn finish_everything(&self) {
        let mut content = self.content.lock().unwrap();
        for ((key, _), parts) in std::mem::take(&mut content.uploads) {
            let data: Vec<u8> = parts.into_values().flat_map(|(_, data)| data).collect();
            content.files.insert(key, data.into());
        }
    }
}

fn upload_of(key: &str, upload: &str) -> (String, String) {
    (key.to_owned(), upload.to_owned())
}

impl Objects for MemoryObjects {
    fn start<'a>(&'a self, key: &'a str) -> ObjectWork<'a, String> {
        Box::pin(async move {
            let upload = self.next();
            let mut content = self.open()?;
            content
                .uploads
                .insert(upload_of(key, &upload), BTreeMap::new());
            Ok(upload)
        })
    }

    fn send_part<'a>(
        &'a self,
        key: &'a str,
        upload: &'a str,
        number: u32,
        data: Bytes,
    ) -> ObjectWork<'a, String> {
        Box::pin(async move {
            // Long enough for a second sender of the same part to get in.
            tokio::time::sleep(Duration::from_millis(20)).await;
            while self.waiting.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            let tag = self.next();
            let mut content = self.open()?;
            let parts = content
                .uploads
                .get_mut(&upload_of(key, upload))
                .ok_or(ObjectError::Refused)?;
            parts.insert(number, (tag.clone(), data));
            Ok(tag)
        })
    }

    fn finish<'a>(
        &'a self,
        key: &'a str,
        upload: &'a str,
        parts: &'a [(u32, String)],
    ) -> ObjectWork<'a, ()> {
        Box::pin(async move {
            let mut content = self.open()?;
            let held = content
                .uploads
                .get(&upload_of(key, upload))
                .ok_or(ObjectError::Refused)?;
            if parts.is_empty() || !parts.is_sorted_by_key(|(number, _)| *number) {
                return Err(ObjectError::Refused);
            }
            let mut data = Vec::new();
            for (number, tag) in parts {
                match held.get(number) {
                    Some((held_tag, part)) if held_tag == tag => data.extend_from_slice(part),
                    _ => return Err(ObjectError::Refused),
                }
            }
            content.uploads.remove(&upload_of(key, upload));
            content.files.insert(key.to_owned(), data.into());
            Ok(())
        })
    }

    fn abandon<'a>(&'a self, key: &'a str, upload: &'a str) -> ObjectWork<'a, ()> {
        Box::pin(async move {
            self.open()?.uploads.remove(&upload_of(key, upload));
            Ok(())
        })
    }

    fn size<'a>(&'a self, key: &'a str) -> ObjectWork<'a, Option<u64>> {
        Box::pin(async move { Ok(self.open()?.files.get(key).map(|data| data.len() as u64)) })
    }

    fn read<'a>(&'a self, key: &'a str, range: Range<u64>) -> ObjectWork<'a, Bytes> {
        Box::pin(async move {
            while self.holding.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            let content = self.open()?;
            let data = content.files.get(key).ok_or(ObjectError::Refused)?;
            let place = |byte: u64| usize::try_from(byte).unwrap().min(data.len());
            Ok(data.slice(place(range.start)..place(range.end)))
        })
    }

    fn list<'a>(&'a self, folder: &'a str) -> ObjectWork<'a, Vec<String>> {
        Box::pin(async move {
            let content = self.open()?;
            let inside = |key: &&String| {
                key.strip_prefix(folder)
                    .is_some_and(|rest| rest.starts_with('/'))
            };
            Ok(content.files.keys().filter(inside).cloned().collect())
        })
    }

    fn delete<'a>(&'a self, key: &'a str) -> ObjectWork<'a, ()> {
        Box::pin(async move {
            let mut deletions = self.deletions.lock().unwrap();
            match *deletions {
                Some(0) => {
                    *deletions = None;
                    self.set_down(true);
                }
                Some(more) => *deletions = Some(more - 1),
                None => {}
            }
            self.open()?.files.remove(key);
            Ok(())
        })
    }
}
