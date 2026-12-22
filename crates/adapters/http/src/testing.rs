use crate::{Api, LiveFeed};
use application::{
    Home, Place, Storage,
    ports::{
        AutomationRepository, BoxFuture, Calendar, Clock, DeviceGateway, DeviceRepository, History,
        HistoryQuery, NoResponse, PlaceRepository, SceneRepository, StorageFailed,
    },
};
use domain::{
    Automation, AutomationId, Command, Date, Device, DeviceId, Entry, LocalMoment, Scene, SceneId,
    Setting, TimeOfDay,
};
use std::{sync::Arc, time::SystemTime};

struct Unused;

impl DeviceGateway for Unused {
    fn send<'a>(
        &'a self,
        _: &'a DeviceId,
        _: Command,
    ) -> BoxFuture<'a, Result<Setting, NoResponse>> {
        unreachable!("no command reaches a device when storage fails")
    }
}

impl Clock for Unused {
    fn now(&self) -> SystemTime {
        SystemTime::UNIX_EPOCH
    }
}

impl Calendar for Unused {
    fn local_moment(&self, time_zone: Option<&str>, _: SystemTime) -> Option<LocalMoment> {
        (time_zone == Some("Europe/Paris")).then(|| LocalMoment {
            date: Date::new(2026, 12, 21).unwrap(),
            time: TimeOfDay::new(0, 0).unwrap(),
            utc_offset_minutes: 60,
        })
    }
}

struct FailingStorage(String);

impl FailingStorage {
    fn failure<T>(&self) -> Result<T, StorageFailed> {
        Err(StorageFailed(self.0.clone()))
    }
}

impl DeviceRepository for FailingStorage {
    fn all(&self) -> Result<Vec<Device>, StorageFailed> {
        self.failure()
    }
    fn find(&self, _: &DeviceId) -> Result<Option<Device>, StorageFailed> {
        self.failure()
    }
    fn save(&self, _: Device) -> Result<(), StorageFailed> {
        self.failure()
    }
}

impl AutomationRepository for FailingStorage {
    fn all(&self) -> Result<Vec<(AutomationId, Automation)>, StorageFailed> {
        self.failure()
    }
    fn add(&self, _: Automation) -> Result<AutomationId, StorageFailed> {
        self.failure()
    }
    fn replace(&self, _: AutomationId, _: Automation) -> Result<bool, StorageFailed> {
        self.failure()
    }
    fn remove(&self, _: AutomationId) -> Result<bool, StorageFailed> {
        self.failure()
    }
}

impl SceneRepository for FailingStorage {
    fn all(&self) -> Result<Vec<(SceneId, Scene)>, StorageFailed> {
        self.failure()
    }
    fn add(&self, _: Scene) -> Result<SceneId, StorageFailed> {
        self.failure()
    }
    fn replace(&self, _: SceneId, _: Scene) -> Result<bool, StorageFailed> {
        self.failure()
    }
    fn remove(&self, _: SceneId) -> Result<bool, StorageFailed> {
        self.failure()
    }
}

impl PlaceRepository for FailingStorage {
    fn get(&self) -> Result<Option<Place>, StorageFailed> {
        self.failure()
    }
    fn set(&self, _: Place) -> Result<(), StorageFailed> {
        self.failure()
    }
}

impl History for FailingStorage {
    fn record(&self, _: Entry) -> Result<(), StorageFailed> {
        self.failure()
    }
    fn latest(&self, _: &HistoryQuery) -> Result<Vec<(u64, Entry)>, StorageFailed> {
        self.failure()
    }
    fn forget_before(&self, _: SystemTime) -> Result<(), StorageFailed> {
        self.failure()
    }
}

pub(crate) fn api_whose_storage_fails_with(reason: &str) -> Api {
    let feed = LiveFeed::default();
    let storage = Arc::new(FailingStorage(reason.into()));
    let home = Home::new(
        Arc::new(Unused),
        Storage {
            devices: storage.clone(),
            automations: storage.clone(),
            scenes: storage.clone(),
            place: storage.clone(),
            history: storage,
        },
        Arc::new(feed.clone()),
        Arc::new(Unused),
        Arc::new(Unused),
    );
    Api {
        home: Arc::new(home),
        feed,
    }
}
