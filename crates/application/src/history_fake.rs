use crate::ports::{History, HistoryQuery, StorageFailed};
use domain::Entry;
use std::{sync::Mutex, time::SystemTime};

#[derive(Default)]
pub(crate) struct MemoryHistory {
    pub(crate) entries: Mutex<Vec<Entry>>,
    pub(crate) forgotten_before: Mutex<Option<SystemTime>>,
}

impl History for MemoryHistory {
    fn record(&self, entry: Entry) -> Result<(), StorageFailed> {
        self.entries.lock().unwrap().push(entry);
        Ok(())
    }

    fn latest(&self, query: &HistoryQuery) -> Result<Vec<(u64, Entry)>, StorageFailed> {
        let entries = self.entries.lock().unwrap();
        let numbered = (1..).zip(entries.iter().cloned());
        let mut latest: Vec<_> = numbered
            .filter(|(_, entry)| query.device.as_ref().is_none_or(|id| &entry.device == id))
            .filter(|(id, _)| query.before.is_none_or(|before| *id < before))
            .collect();
        latest.reverse();
        latest.truncate(query.limit);
        Ok(latest)
    }

    fn forget_before(&self, at: SystemTime) -> Result<(), StorageFailed> {
        *self.forgotten_before.lock().unwrap() = Some(at);
        Ok(())
    }
}

pub(crate) struct FailingHistory;

impl History for FailingHistory {
    fn record(&self, _: Entry) -> Result<(), StorageFailed> {
        Err(StorageFailed("history is full".into()))
    }

    fn latest(&self, _: &HistoryQuery) -> Result<Vec<(u64, Entry)>, StorageFailed> {
        Err(StorageFailed("history is full".into()))
    }

    fn forget_before(&self, _: SystemTime) -> Result<(), StorageFailed> {
        Err(StorageFailed("history is full".into()))
    }
}
