//! Keeps devices in memory. SQLite replaces this in step 2.

use application::ports::DeviceRepository;
use domain::{Device, DeviceId};
use std::{
    collections::BTreeMap,
    sync::{Mutex, MutexGuard, PoisonError},
};

#[derive(Default)]
pub struct InMemoryDevices(Mutex<BTreeMap<DeviceId, Device>>);

impl InMemoryDevices {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<DeviceId, Device>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl DeviceRepository for InMemoryDevices {
    fn all(&self) -> Vec<Device> {
        self.lock().values().cloned().collect()
    }

    fn find(&self, id: &DeviceId) -> Option<Device> {
        self.lock().get(id).cloned()
    }

    fn save(&self, device: Device) {
        self.lock().insert(device.id().clone(), device);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::{LightValue, OnOff, State};
    use std::time::SystemTime;

    fn light(id: &str, on_off: OnOff) -> Device {
        let value = LightValue {
            on_off,
            brightness: None,
        };
        let reported_at = SystemTime::UNIX_EPOCH;
        Device::new(DeviceId::new(id), id, State { value, reported_at })
    }

    #[test]
    fn saving_replaces_the_device_and_listing_is_ordered() {
        let devices = InMemoryDevices::default();
        devices.save(light("kitchen", OnOff::Off));
        devices.save(light("attic", OnOff::Off));
        devices.save(light("kitchen", OnOff::On));

        assert_eq!(
            devices.all(),
            vec![light("attic", OnOff::Off), light("kitchen", OnOff::On)]
        );
        assert_eq!(devices.find(&DeviceId::new("cellar")), None);
    }
}
