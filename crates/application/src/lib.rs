//! Use cases. Depends only on `domain` and on the ports it defines.

mod access;
pub mod ports;

pub use access::{Access, AccessError, Token};

use domain::{
    Automation, AutomationId, AutomationRefusal, Cause, CommandRequest, Condition, Device,
    DeviceId, Entry, Event, InvalidBrightness, InvalidName, InvalidPosition, InvalidTarget, Kind,
    Level, LocalMoment, Location, Measure, Moved, Press, Pressed, Reading, Refusal, Retention,
    Sense, Sensed, Setting, State, Trigger, checked_name,
};
use ports::{
    AlertFailed, Alerts, AutomationRepository, Calendar, Clock, DeviceGateway, DeviceRepository,
    EventPublisher, History, HistoryQuery, NoResponse, PlaceRepository, StorageFailed,
};
use std::{
    collections::BTreeMap,
    fmt,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::SystemTime,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Announcement {
    pub id: DeviceId,
    pub name: String,
    pub kind: Announced,
    pub levels: BTreeMap<Measure, Option<Level>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Announced {
    Controlled(Setting),
    Button,
    Sensor {
        sense: Sense,
        reading: Option<Reading>,
    },
    Climate,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub location: Location,
    pub time_zone: String,
}

struct Situation {
    moment: LocalMoment,
    location: Option<Location>,
    automations: Vec<(AutomationId, Automation)>,
    devices: Vec<Device>,
}

pub struct Storage {
    pub devices: Arc<dyn DeviceRepository>,
    pub automations: Arc<dyn AutomationRepository>,
    pub place: Arc<dyn PlaceRepository>,
    pub history: Arc<dyn History>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    UnknownDevice(DeviceId),
    UnknownAutomation(AutomationId),
    NotAButton { name: String },
    NeitherOnNorOff { name: String },
    NeverReports { name: String },
    NotSupported { name: String },
    InvalidBrightness(InvalidBrightness),
    InvalidPosition(InvalidPosition),
    InvalidTarget(InvalidTarget),
    InvalidName(InvalidName),
    UnknownTimeZone(String),
    NoPlace,
    NoTrigger,
    NoAction,
    NoAlerts,
    AlertFailed(String),
    DidNotRespond { name: String },
    StorageFailed(StorageFailed),
}

impl From<StorageFailed> for Error {
    fn from(failure: StorageFailed) -> Self {
        Self::StorageFailed(failure)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownDevice(id) => write!(f, "Unknown device {}", id.as_str()),
            Self::UnknownAutomation(id) => write!(f, "Unknown automation {}", id.value()),
            Self::NotAButton { name } => write!(f, "{name} is not a button"),
            Self::NeverReports { name } => write!(f, "{name} does not report this"),
            Self::NeitherOnNorOff { name } => write!(f, "{name} is neither a light nor a plug"),
            Self::NotSupported { name } => write!(f, "{name} does not support this command"),
            Self::InvalidBrightness(invalid) => invalid.fmt(f),
            Self::InvalidPosition(invalid) => invalid.fmt(f),
            Self::InvalidTarget(invalid) => invalid.fmt(f),
            Self::InvalidName(invalid) => invalid.fmt(f),
            Self::UnknownTimeZone(name) => write!(f, "Unknown time zone {name}"),
            Self::NoPlace => f.write_str("Set where the home is to use sunrise or sunset"),
            Self::NoTrigger => f.write_str("An automation needs a trigger"),
            Self::NoAction => f.write_str("An automation needs a device or an alert"),
            Self::NoAlerts => f.write_str("Set HOME_PLATFORM_ALERTS to send alerts"),
            Self::AlertFailed(reason) => write!(f, "The alert was not sent: {reason}"),
            Self::DidNotRespond { name } => write!(f, "{name} did not respond"),
            Self::StorageFailed(failure) => failure.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

/// The application's use cases, called by driving adapters.
pub struct Home {
    gateway: Arc<dyn DeviceGateway>,
    devices: Arc<dyn DeviceRepository>,
    automations: Arc<dyn AutomationRepository>,
    place: Arc<dyn PlaceRepository>,
    history: Arc<dyn History>,
    events: Arc<dyn EventPublisher>,
    clock: Arc<dyn Clock>,
    calendar: Arc<dyn Calendar>,
    alerts: Option<Arc<dyn Alerts>>,
    /// Keeps find + save + publish atomic, so events follow state order.
    recording: Mutex<()>,
}

impl Home {
    pub fn new(
        gateway: Arc<dyn DeviceGateway>,
        storage: Storage,
        events: Arc<dyn EventPublisher>,
        clock: Arc<dyn Clock>,
        calendar: Arc<dyn Calendar>,
    ) -> Self {
        Self {
            gateway,
            devices: storage.devices,
            automations: storage.automations,
            place: storage.place,
            history: storage.history,
            events,
            clock,
            calendar,
            alerts: None,
            recording: Mutex::new(()),
        }
    }

    pub fn with_alerts(self, alerts: Option<Arc<dyn Alerts>>) -> Self {
        Self { alerts, ..self }
    }

    pub fn can_send_alerts(&self) -> bool {
        self.alerts.is_some()
    }

    pub async fn send_test_alert(&self) -> Result<(), Error> {
        self.send_alert("Home", "Alerts from the home work").await
    }

    async fn send_alert(&self, title: &str, message: &str) -> Result<(), Error> {
        let alerts = self.alerts.as_ref().ok_or(Error::NoAlerts)?;
        let sent = alerts.send(title, message).await;
        sent.map_err(|AlertFailed(reason)| Error::AlertFailed(reason))
    }

    pub fn devices(&self) -> Result<Vec<Device>, Error> {
        Ok(self.devices.all()?)
    }

    /// Sends a command, and records the new state only once the device confirms it.
    pub async fn send_command(
        &self,
        id: &DeviceId,
        request: CommandRequest,
        cause: Cause,
    ) -> Result<Device, Error> {
        let device = self.find(id)?;
        let command = device
            .command_for(request)
            .map_err(|refusal| refused(&device, refusal))?;
        let confirmed =
            self.gateway
                .send(id, command)
                .await
                .map_err(|NoResponse| Error::DidNotRespond {
                    name: device.name().to_owned(),
                })?;
        self.record_value(id, confirmed, cause)
    }

    pub fn rename(&self, id: &DeviceId, name: &str) -> Result<Device, Error> {
        let _guard = self.lock_recording();
        let mut device = self.find(id)?;
        let event = device.rename(name).map_err(Error::InvalidName)?;
        self.save_and_publish(device, event, Cause::Dashboard)
    }

    pub fn move_to_room(&self, id: &DeviceId, room: Option<&str>) -> Result<Device, Error> {
        let _guard = self.lock_recording();
        let mut device = self.find(id)?;
        let event = device.move_to(room).map_err(Error::InvalidName)?;
        self.save_and_publish(device, event, Cause::Dashboard)
    }

    /// Records a value reported by a device, whatever caused the change.
    pub fn record_state(&self, id: &DeviceId, value: Setting) -> Result<Device, Error> {
        self.record_value(id, value, Cause::Device)
    }

    fn record_value(&self, id: &DeviceId, value: Setting, cause: Cause) -> Result<Device, Error> {
        let _guard = self.lock_recording();
        let mut device = self.find(id)?;
        let reported = State {
            value,
            reported_at: self.clock.now(),
        };
        let event = device
            .record(reported)
            .map_err(|refusal| refused(&device, refusal))?;
        self.save_and_publish(device, event, cause)
    }

    pub fn announce(&self, announcement: Announcement) -> Result<Device, Error> {
        let Announcement {
            id,
            name,
            kind,
            levels,
        } = announcement;
        let name = checked_name(&name).map_err(Error::InvalidName)?;
        let _guard = self.lock_recording();
        let stored = self.devices.find(&id)?;
        let name = stored
            .as_ref()
            .map_or(name, |device| device.name())
            .to_owned();
        let room = stored
            .as_ref()
            .and_then(|device| device.room())
            .map(str::to_owned);
        let now = self.clock.now();
        let known = stored.filter(|device| announced_as(device.kind(), kind));
        let is_new = known.is_none();
        let device = known.unwrap_or_else(|| match kind {
            Announced::Controlled(value) => {
                let reported_at = now;
                Device::controlled(id.clone(), name, State { value, reported_at })
            }
            Announced::Button => Device::button(id.clone(), name, None),
            Announced::Sensor { sense, reading } => {
                let last = reading.map(|reading| Sensed { reading, at: now });
                Device::sensor(id.clone(), name, sense, last)
            }
            Announced::Climate => Device::climate(id.clone(), name),
        });
        let mut device = device.in_room(room);
        let recorded = match kind {
            Announced::Controlled(value) => device.record(State {
                value,
                reported_at: now,
            }),
            Announced::Sensor {
                reading: Some(reading),
                ..
            } => device.record_reading(Sensed { reading, at: now }),
            Announced::Button | Announced::Sensor { .. } | Announced::Climate => Ok(None),
        };
        let recorded = recorded.map_err(|refusal| refused(&device, refusal))?;
        let mut events: Vec<Event> = recorded.into_iter().collect();
        if device.declare(levels.keys().copied()) || is_new {
            events.push(Event::Appeared { device: id });
        }
        for level in levels.into_values().flatten() {
            let measured = device
                .record_level(level, now)
                .map_err(|refusal| refused(&device, refusal))?;
            events.extend(measured);
        }
        self.save_and_publish(device, events, Cause::Device)
    }

    pub fn record_press(&self, id: &DeviceId, press: Press) -> Result<Device, Error> {
        let _guard = self.lock_recording();
        let mut device = self.find(id)?;
        let pressed = Pressed {
            press,
            at: self.clock.now(),
        };
        let event = device
            .record_press(pressed)
            .map_err(|refusal| refused(&device, refusal))?;
        self.save_and_publish(device, Some(event), Cause::Device)
    }

    pub fn record_reading(&self, id: &DeviceId, reading: Reading) -> Result<bool, Error> {
        let _guard = self.lock_recording();
        let mut device = self.find(id)?;
        let sensed = Sensed {
            reading,
            at: self.clock.now(),
        };
        let event = device
            .record_reading(sensed)
            .map_err(|refusal| refused(&device, refusal))?;
        let changed = event.is_some();
        self.save_and_publish(device, event, Cause::Device)?;
        Ok(changed)
    }

    pub fn record_levels(&self, id: &DeviceId, levels: Vec<Level>) -> Result<Vec<Moved>, Error> {
        let _guard = self.lock_recording();
        let mut device = self.find(id)?;
        let now = self.clock.now();
        let mut events = Vec::new();
        let mut moves = Vec::new();
        for level in levels {
            let known = device.measured(level.measure());
            let measured = device
                .record_level(level, now)
                .map_err(|refusal| refused(&device, refusal))?;
            if let Some(event) = measured {
                events.push(event);
                let now_known = device.measured(level.measure());
                moves.extend(known.zip(now_known).map(|(from, to)| Moved {
                    device: id.clone(),
                    from,
                    to,
                }));
            }
        }
        if !events.is_empty() {
            self.save_and_publish(device, events, Cause::Device)?;
        }
        Ok(moves)
    }

    pub fn history(&self, query: &HistoryQuery) -> Result<Vec<(u64, Entry)>, Error> {
        if let Some(device) = &query.device {
            self.find(device)?;
        }
        Ok(self.history.latest(query)?)
    }

    pub fn forget_history(&self, at: SystemTime, retention: Retention) -> Result<(), Error> {
        Ok(self.history.forget_before(retention.oldest_kept(at))?)
    }

    pub fn automations(&self) -> Result<Vec<(AutomationId, Automation)>, Error> {
        Ok(self.automations.all()?)
    }

    pub fn add_automation(
        &self,
        automation: Automation,
    ) -> Result<(AutomationId, Automation), Error> {
        self.check(&automation)?;
        let id = self.automations.add(automation.clone())?;
        self.events.publish(Event::AutomationSaved { id });
        Ok((id, automation))
    }

    pub fn change_automation(
        &self,
        id: AutomationId,
        automation: Automation,
    ) -> Result<(AutomationId, Automation), Error> {
        self.check(&automation)?;
        if !self.automations.replace(id, automation.clone())? {
            return Err(Error::UnknownAutomation(id));
        }
        self.events.publish(Event::AutomationSaved { id });
        Ok((id, automation))
    }

    pub fn remove_automation(&self, id: AutomationId) -> Result<(), Error> {
        if !self.automations.remove(id)? {
            return Err(Error::UnknownAutomation(id));
        }
        self.events.publish(Event::AutomationRemoved { id });
        Ok(())
    }

    pub fn place(&self) -> Result<Option<Place>, Error> {
        Ok(self.place.get()?)
    }

    pub fn set_place(&self, place: Place) -> Result<Place, Error> {
        let now = self.clock.now();
        if self
            .calendar
            .local_moment(Some(&place.time_zone), now)
            .is_none()
        {
            return Err(Error::UnknownTimeZone(place.time_zone));
        }
        self.place.set(place.clone())?;
        self.events.publish(Event::PlaceChanged);
        Ok(place)
    }

    pub async fn run_automations(&self, happened: &Trigger) -> Vec<Error> {
        self.run_at(self.clock.now(), |automation, _| {
            automation.is_triggered_by(happened)
        })
        .await
    }

    pub async fn run_crossed_automations(&self, moved: &Moved) -> Vec<Error> {
        self.run_at(self.clock.now(), |automation, _| {
            automation.is_crossed_by(moved)
        })
        .await
    }

    pub async fn run_due_automations(&self, at: SystemTime) -> Vec<Error> {
        self.run_at(at, |automation, situation| {
            automation.is_due_at(&situation.moment, situation.location)
                || automation.has_waited_until(at, &situation.devices)
        })
        .await
    }

    async fn run_at(
        &self,
        at: SystemTime,
        due: impl Fn(&Automation, &Situation) -> bool,
    ) -> Vec<Error> {
        let situation = match self.situation_at(at) {
            Ok(situation) => situation,
            Err(failure) => return vec![failure],
        };
        let mut failures = Vec::new();
        let mut alerts = Vec::new();
        for (id, automation) in &situation.automations {
            if due(automation, &situation)
                && automation.conditions_hold(&situation.moment, &situation.devices)
            {
                let cause = Cause::Automation {
                    id: *id,
                    name: automation.name().to_owned(),
                };
                let action = &automation.action;
                for light in &action.devices {
                    let sent = self.send_command(light, action.command, cause.clone());
                    if let Err(error) = sent.await {
                        failures.push(error);
                    }
                }
                if let Some(alert) = &action.alert {
                    alerts.push((automation.name(), alert.as_str()));
                }
            }
        }
        for (title, message) in alerts {
            if let Err(error) = self.send_alert(title, message).await {
                failures.push(error);
            }
        }
        failures
    }

    fn situation_at(&self, at: SystemTime) -> Result<Situation, Error> {
        let place = self.place.get()?;
        let time_zone = place.as_ref().map(|place| place.time_zone.as_str());
        let moment = self
            .calendar
            .local_moment(time_zone, at)
            .ok_or_else(|| Error::UnknownTimeZone(time_zone.unwrap_or_default().to_owned()))?;
        let automations = self.automations.all()?;
        let devices = self.devices.all()?;
        Ok(Situation {
            moment,
            location: place.map(|place| place.location),
            automations,
            devices,
        })
    }

    fn check(&self, automation: &Automation) -> Result<(), Error> {
        let devices = self.devices.all()?;
        let name_of = |id: &DeviceId| {
            devices
                .iter()
                .find(|device| device.id() == id)
                .map(|device| device.name().to_owned())
                .unwrap_or_default()
        };
        automation
            .check(&devices)
            .map_err(|refusal| match refusal {
                AutomationRefusal::NoTrigger => Error::NoTrigger,
                AutomationRefusal::NoAction => Error::NoAction,
                AutomationRefusal::Unknown(id) => Error::UnknownDevice(id),
                AutomationRefusal::NotAButton(id) => Error::NotAButton { name: name_of(&id) },
                AutomationRefusal::NeverReports(id) => Error::NeverReports { name: name_of(&id) },
                AutomationRefusal::Command(id, refusal) => match refusal {
                    Refusal::NotSupported => Error::NotSupported { name: name_of(&id) },
                    Refusal::InvalidBrightness(invalid) => Error::InvalidBrightness(invalid),
                    Refusal::InvalidPosition(invalid) => Error::InvalidPosition(invalid),
                    Refusal::InvalidTarget(invalid) => Error::InvalidTarget(invalid),
                },
            })?;
        if automation.action.alert.is_some() && !self.can_send_alerts() {
            return Err(Error::NoAlerts);
        }
        if automation.uses_the_sun() && self.place.get()?.is_none() {
            return Err(Error::NoPlace);
        }
        for checked in automation.conditions.iter().filter_map(Condition::light) {
            let device = self.find(checked)?;
            if device.on_off().is_none() {
                return Err(Error::NeitherOnNorOff {
                    name: device.name().to_owned(),
                });
            }
        }
        Ok(())
    }

    fn lock_recording(&self) -> MutexGuard<'_, ()> {
        self.recording
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn save_and_publish(
        &self,
        device: Device,
        events: impl IntoIterator<Item = Event>,
        cause: Cause,
    ) -> Result<Device, Error> {
        self.devices.save(device.clone())?;
        for event in events {
            if let Some(entry) = Entry::of(&event, cause.clone()) {
                self.history.record(entry)?;
            }
            self.events.publish(event);
        }
        Ok(device)
    }

    fn find(&self, id: &DeviceId) -> Result<Device, Error> {
        self.devices
            .find(id)?
            .ok_or_else(|| Error::UnknownDevice(id.clone()))
    }
}

fn announced_as(known: Kind, announced: Announced) -> bool {
    match (known, announced) {
        (Kind::Controlled(state), Announced::Controlled(value)) => state.value.same_kind(value),
        (Kind::Button(_), Announced::Button) | (Kind::Climate, Announced::Climate) => true,
        (Kind::Sensor { sense: known, .. }, Announced::Sensor { sense, .. }) => known == sense,
        _ => false,
    }
}

fn refused(device: &Device, refusal: Refusal) -> Error {
    match refusal {
        Refusal::NotSupported => Error::NotSupported {
            name: device.name().to_owned(),
        },
        Refusal::InvalidBrightness(invalid) => Error::InvalidBrightness(invalid),
        Refusal::InvalidPosition(invalid) => Error::InvalidPosition(invalid),
        Refusal::InvalidTarget(invalid) => Error::InvalidTarget(invalid),
    }
}

#[cfg(test)]
mod access_tests;
#[cfg(test)]
mod automation_tests;
#[cfg(test)]
mod history_fake;
#[cfg(test)]
mod tests;
