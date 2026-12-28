use super::*;
use domain::LocalMoment;
use domain::{Automation, AutomationId};
use domain::{Brightness, Command, CommandRequest, Kind, LightValue, OnOff, Press, Pressed};
use ports::{AutomationRepository, BoxFuture, Calendar, PlaceRepository, StorageFailed};
use std::{
    future::Future,
    pin::pin,
    task::{Context, Poll, Waker},
    time::{Duration, SystemTime},
};

const ON: Setting = Setting::Light(LightValue {
    on_off: OnOff::On,
    brightness: None,
    white: None,
});
const OFF: Setting = Setting::Light(LightValue {
    on_off: OnOff::Off,
    brightness: None,
    white: None,
});

struct FakeGateway(Result<Setting, NoResponse>);

impl DeviceGateway for FakeGateway {
    fn send<'a>(
        &'a self,
        _: &'a DeviceId,
        _: Command,
    ) -> BoxFuture<'a, Result<Setting, NoResponse>> {
        Box::pin(std::future::ready(self.0))
    }
}

struct OneDevice(Mutex<Device>);

impl DeviceRepository for OneDevice {
    fn all(&self) -> Result<Vec<Device>, StorageFailed> {
        Ok(vec![self.0.lock().unwrap().clone()])
    }
    fn find(&self, id: &DeviceId) -> Result<Option<Device>, StorageFailed> {
        Ok(self.all()?.into_iter().find(|device| device.id() == id))
    }
    fn save(&self, device: Device) -> Result<(), StorageFailed> {
        *self.0.lock().unwrap() = device;
        Ok(())
    }
}

struct FailingStorage;

impl DeviceRepository for FailingStorage {
    fn all(&self) -> Result<Vec<Device>, StorageFailed> {
        Err(StorageFailed("disk is full".into()))
    }
    fn find(&self, id: &DeviceId) -> Result<Option<Device>, StorageFailed> {
        let off = State {
            value: OFF,
            reported_at: SystemTime::UNIX_EPOCH,
        };
        Ok(Some(Device::controlled(id.clone(), "Kitchen", off)))
    }
    fn save(&self, _: Device) -> Result<(), StorageFailed> {
        Err(StorageFailed("disk is full".into()))
    }
}

struct NoAutomations;

impl AutomationRepository for NoAutomations {
    fn all(&self) -> Result<Vec<(AutomationId, Automation)>, StorageFailed> {
        Ok(vec![])
    }
    fn add(&self, _: Automation) -> Result<AutomationId, StorageFailed> {
        unreachable!("these tests add no automation")
    }
    fn replace(&self, _: AutomationId, _: Automation) -> Result<bool, StorageFailed> {
        unreachable!("these tests change no automation")
    }
    fn remove(&self, _: AutomationId) -> Result<bool, StorageFailed> {
        unreachable!("these tests remove no automation")
    }
}

struct NoScenes;

impl SceneRepository for NoScenes {
    fn all(&self) -> Result<Vec<(SceneId, Scene)>, StorageFailed> {
        unreachable!("these tests list no scene")
    }
    fn add(&self, _: Scene) -> Result<SceneId, StorageFailed> {
        unreachable!("these tests add no scene")
    }
    fn replace(&self, _: SceneId, _: Scene) -> Result<bool, StorageFailed> {
        unreachable!("these tests change no scene")
    }
    fn remove(&self, _: SceneId) -> Result<bool, StorageFailed> {
        unreachable!("these tests remove no scene")
    }
}

struct NoPlace;

impl PlaceRepository for NoPlace {
    fn get(&self) -> Result<Option<Place>, StorageFailed> {
        Ok(None)
    }
    fn set(&self, _: Place) -> Result<(), StorageFailed> {
        unreachable!("these tests set no place")
    }
}

struct NoCalendar;

impl Calendar for NoCalendar {
    fn local_moment(&self, _: Option<&str>, _: SystemTime) -> Option<LocalMoment> {
        unreachable!("these tests run no timed automation")
    }
}

#[derive(Default)]
struct Recorded(Mutex<Vec<Event>>);

impl EventPublisher for Recorded {
    fn publish(&self, event: Event) {
        self.0.lock().unwrap().push(event);
    }
}

struct FixedClock;

impl Clock for FixedClock {
    fn now(&self) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(60)
    }
}

fn kitchen() -> DeviceId {
    DeviceId::new("kitchen")
}

const DIM_TO_150: CommandRequest = CommandRequest::SetBrightness { percent: 150 };

fn light_state(device: &Device) -> State {
    let Kind::Controlled(state) = device.kind() else {
        panic!("{} is not a light", device.name());
    };
    state
}

fn home(answer: Result<Setting, NoResponse>) -> (Home, Arc<Recorded>) {
    home_with(OFF, answer)
}

fn home_with(value: Setting, answer: Result<Setting, NoResponse>) -> (Home, Arc<Recorded>) {
    let off = State {
        value,
        reported_at: SystemTime::UNIX_EPOCH,
    };
    home_of(Device::controlled(kitchen(), "Kitchen", off), answer)
}

fn home_of(device: Device, answer: Result<Setting, NoResponse>) -> (Home, Arc<Recorded>) {
    let events = Arc::new(Recorded::default());
    let devices = OneDevice(Mutex::new(device));
    let home = Home::new(
        Arc::new(FakeGateway(answer)),
        Storage {
            devices: Arc::new(devices),
            automations: Arc::new(NoAutomations),
            scenes: Arc::new(NoScenes),
            place: Arc::new(NoPlace),
            history: Arc::new(crate::history_fake::MemoryHistory::default()),
        },
        events.clone(),
        Arc::new(FixedClock),
        Arc::new(NoCalendar),
    );
    (home, events)
}

/// The fakes never wait, so a single poll is enough and no runtime is needed.
fn run<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("the fakes should answer immediately"),
    }
}

#[test]
fn a_confirmed_command_updates_state_and_publishes_an_event() {
    let (home, events) = home(Ok(ON));

    let device =
        run(home.send_command(&kitchen(), CommandRequest::TurnOn, Cause::Dashboard)).unwrap();

    assert_eq!(light_state(&device).value, ON);
    assert_eq!(light_state(&device).reported_at, FixedClock.now());
    assert_eq!(home.devices().unwrap(), vec![device]);
    assert_eq!(events.0.lock().unwrap().len(), 1);
}

#[test]
fn an_unconfirmed_command_fails_and_leaves_state_untouched() {
    let (home, events) = home(Err(NoResponse));

    let error =
        run(home.send_command(&kitchen(), CommandRequest::TurnOn, Cause::Dashboard)).unwrap_err();

    assert_eq!(error.to_string(), "Kitchen did not respond");
    assert_eq!(light_state(&home.devices().unwrap()[0]).value, OFF);
    assert!(events.0.lock().unwrap().is_empty());
}

#[test]
fn a_change_made_at_the_device_is_recorded() {
    let (home, events) = home(Err(NoResponse));

    home.record_state(&kitchen(), ON).unwrap();

    assert_eq!(light_state(&home.devices().unwrap()[0]).value, ON);
    assert_eq!(events.0.lock().unwrap().len(), 1);
}

#[test]
fn an_unknown_device_is_rejected() {
    let (home, _) = home(Ok(ON));
    let attic = DeviceId::new("attic");

    assert_eq!(
        run(home.send_command(&attic, DIM_TO_150, Cause::Dashboard)),
        Err(Error::UnknownDevice(attic))
    );
}

#[test]
fn a_command_the_device_does_not_support_is_not_sent() {
    let (home, events) = home(Ok(ON));

    let error = run(home.send_command(&kitchen(), DIM_TO_150, Cause::Dashboard)).unwrap_err();

    assert_eq!(error.to_string(), "Kitchen does not support this command");
    assert_eq!(light_state(&home.devices().unwrap()[0]).value, OFF);
    assert!(events.0.lock().unwrap().is_empty());
}

#[test]
fn a_brightness_out_of_range_is_not_sent() {
    let dimmable_off = Setting::Light(LightValue {
        on_off: OnOff::Off,
        brightness: Some(Brightness::FULL),
        white: None,
    });
    let (home, events) = home_with(dimmable_off, Ok(ON));

    let error = run(home.send_command(&kitchen(), DIM_TO_150, Cause::Dashboard)).unwrap_err();

    assert_eq!(error.to_string(), "Brightness must be between 1% and 100%");
    assert_eq!(light_state(&home.devices().unwrap()[0]).value, dimmable_off);
    assert!(events.0.lock().unwrap().is_empty());
}

#[test]
fn a_storage_failure_is_reported_instead_of_stopping_the_home() {
    let events = Arc::new(Recorded::default());
    let home = Home::new(
        Arc::new(FakeGateway(Ok(ON))),
        Storage {
            devices: Arc::new(FailingStorage),
            automations: Arc::new(NoAutomations),
            scenes: Arc::new(NoScenes),
            place: Arc::new(NoPlace),
            history: Arc::new(crate::history_fake::MemoryHistory::default()),
        },
        events.clone(),
        Arc::new(FixedClock),
        Arc::new(NoCalendar),
    );
    let failed = "Storage failed: disk is full";

    assert_eq!(home.devices().unwrap_err().to_string(), failed);
    let sent = run(home.send_command(&kitchen(), CommandRequest::TurnOn, Cause::Dashboard));
    assert_eq!(sent.unwrap_err().to_string(), failed);
    let reported = home.record_state(&kitchen(), ON);
    assert_eq!(reported.unwrap_err().to_string(), failed);
    assert!(events.0.lock().unwrap().is_empty());
}

#[test]
fn a_rename_is_stored_and_published() {
    let (home, events) = home(Ok(ON));

    let device = home.rename(&kitchen(), " Pantry").unwrap();

    assert_eq!(device.name(), "Pantry");
    assert_eq!(home.devices().unwrap(), vec![device]);
    let renamed = Event::Renamed {
        device: kitchen(),
        name: "Pantry".into(),
    };
    assert_eq!(*events.0.lock().unwrap(), vec![renamed]);
}

#[test]
fn an_invalid_name_is_refused_and_nothing_is_published() {
    let (home, events) = home(Ok(ON));

    let error = home.rename(&kitchen(), "  ").unwrap_err();

    assert_eq!(error, Error::InvalidName(InvalidName));
    assert_eq!(
        error.to_string(),
        "A name must have between 1 and 40 characters"
    );
    assert_eq!(home.devices().unwrap()[0].name(), "Kitchen");
    assert!(events.0.lock().unwrap().is_empty());
}

#[test]
fn a_move_to_a_room_is_stored_and_published() {
    let (home, events) = home(Ok(ON));

    let device = home.move_to_room(&kitchen(), Some("Upstairs")).unwrap();

    assert_eq!(device.room(), Some("Upstairs"));
    assert_eq!(home.devices().unwrap(), vec![device]);
    let moved = Event::Moved {
        device: kitchen(),
        room: Some("Upstairs".into()),
    };
    assert_eq!(*events.0.lock().unwrap(), vec![moved]);
    let too_long = home.move_to_room(&kitchen(), Some(&"a".repeat(41)));
    assert_eq!(too_long, Err(Error::InvalidName(InvalidName)));
}

#[test]
fn a_device_stays_in_its_room_when_announced_again_even_as_another_kind() {
    let (home, _) = home(Ok(ON));
    home.move_to_room(&kitchen(), Some("Upstairs")).unwrap();

    for kind in [
        Announced::Button(vec![]),
        Announced::Climate,
        Announced::Climate,
    ] {
        let announced = home.announce(Announcement {
            id: kitchen(),
            name: "Kitchen".into(),
            kind,
            levels: Default::default(),
        });
        assert_eq!(announced.unwrap().room(), Some("Upstairs"));
    }
}

#[test]
fn keeping_the_same_name_publishes_nothing() {
    let (home, events) = home(Ok(ON));

    home.rename(&kitchen(), "Kitchen").unwrap();

    assert!(events.0.lock().unwrap().is_empty());
}

#[test]
fn renaming_an_unknown_device_or_with_failing_storage_is_reported() {
    let (home, _) = home(Ok(ON));
    let attic = DeviceId::new("attic");
    assert_eq!(
        home.rename(&attic, "Loft"),
        Err(Error::UnknownDevice(attic))
    );

    let home = Home::new(
        Arc::new(FakeGateway(Ok(ON))),
        Storage {
            devices: Arc::new(FailingStorage),
            automations: Arc::new(NoAutomations),
            scenes: Arc::new(NoScenes),
            place: Arc::new(NoPlace),
            history: Arc::new(crate::history_fake::MemoryHistory::default()),
        },
        Arc::new(Recorded::default()),
        Arc::new(FixedClock),
        Arc::new(NoCalendar),
    );
    let renamed = home.rename(&kitchen(), "Pantry");
    assert_eq!(
        renamed.unwrap_err().to_string(),
        "Storage failed: disk is full"
    );
}

fn hall_button() -> DeviceId {
    DeviceId::new("hall-button")
}

fn home_with_a_button() -> (Home, Arc<Recorded>) {
    home_of(Device::button(hall_button(), "Hall button", None), Ok(ON))
}

#[test]
fn a_press_is_stored_with_its_time_and_published() {
    let (home, events) = home_with_a_button();

    let device = home
        .record_press(&hall_button(), None, Press::Double)
        .unwrap();

    let pressed = Pressed {
        press: Press::Double,
        which: None,
        at: FixedClock.now(),
    };
    assert_eq!(device.kind(), Kind::Button(Some(pressed.clone())));
    assert_eq!(home.devices().unwrap(), vec![device]);
    let event = Event::Pressed {
        device: hall_button(),
        pressed,
    };
    assert_eq!(*events.0.lock().unwrap(), vec![event]);
}

#[test]
fn a_report_of_another_kind_of_device_is_refused() {
    let (home, events) = home(Ok(ON));
    let not_a_button = home.record_press(&kitchen(), None, Press::Short);
    let kitchen_refuses = Error::NotSupported {
        name: "Kitchen".into(),
    };
    assert_eq!(not_a_button, Err(kitchen_refuses));

    let (home_of_a_button, button_events) = home_with_a_button();
    let not_a_light = home_of_a_button.record_state(&hall_button(), ON);
    let button_refuses = Error::NotSupported {
        name: "Hall button".into(),
    };
    assert_eq!(not_a_light, Err(button_refuses));

    assert!(events.0.lock().unwrap().is_empty());
    assert!(button_events.0.lock().unwrap().is_empty());
    let untouched = Device::button(hall_button(), "Hall button", None);
    assert_eq!(home_of_a_button.devices().unwrap(), vec![untouched]);
}

#[test]
fn a_press_of_an_unknown_device_is_rejected() {
    let (home, _) = home_with_a_button();
    let attic = DeviceId::new("attic");

    let pressed = home.record_press(&attic, None, Press::Long);

    assert_eq!(pressed, Err(Error::UnknownDevice(attic)));
}
