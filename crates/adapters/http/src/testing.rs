use crate::{Api, LiveFeed};
use application::{
    Home,
    ports::{
        AutomationRepository, BoxFuture, Clock, DeviceGateway, DeviceRepository, NoResponse,
        StorageFailed,
    },
};
use domain::{Automation, AutomationId, Command, Device, DeviceId, LightValue};
use std::{sync::Arc, time::SystemTime};

struct Unused;

impl DeviceGateway for Unused {
    fn send<'a>(
        &'a self,
        _: &'a DeviceId,
        _: Command,
    ) -> BoxFuture<'a, Result<LightValue, NoResponse>> {
        unreachable!("no command reaches a device when storage fails")
    }
}

impl Clock for Unused {
    fn now(&self) -> SystemTime {
        SystemTime::UNIX_EPOCH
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

pub(crate) fn api_whose_storage_fails_with(reason: &str) -> Api {
    let feed = LiveFeed::default();
    let storage = Arc::new(FailingStorage(reason.into()));
    let home = Home::new(
        Arc::new(Unused),
        storage.clone(),
        storage,
        Arc::new(feed.clone()),
        Arc::new(Unused),
    );
    Api {
        home: Arc::new(home),
        feed,
    }
}
