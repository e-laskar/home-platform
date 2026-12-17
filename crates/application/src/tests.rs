use super::*;
use domain::{Brightness, Event, OnOff};
use ports::BoxFuture;
use std::{
    future::Future,
    pin::pin,
    task::{Context, Poll, Waker},
    time::{Duration, SystemTime},
};

const ON: LightValue = LightValue {
    on_off: OnOff::On,
    brightness: None,
};
const OFF: LightValue = LightValue {
    on_off: OnOff::Off,
    brightness: None,
};

struct FakeGateway(Result<LightValue, NoResponse>);

impl DeviceGateway for FakeGateway {
    fn send<'a>(
        &'a self,
        _: &'a DeviceId,
        _: Command,
    ) -> BoxFuture<'a, Result<LightValue, NoResponse>> {
        Box::pin(std::future::ready(self.0))
    }
}

struct OneDevice(Mutex<Device>);

impl DeviceRepository for OneDevice {
    fn all(&self) -> Vec<Device> {
        vec![self.0.lock().unwrap().clone()]
    }
    fn find(&self, id: &DeviceId) -> Option<Device> {
        self.all().into_iter().find(|device| device.id() == id)
    }
    fn save(&self, device: Device) {
        *self.0.lock().unwrap() = device;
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

fn home(answer: Result<LightValue, NoResponse>) -> (Home, Arc<Recorded>) {
    let off = State {
        value: OFF,
        reported_at: SystemTime::UNIX_EPOCH,
    };
    let events = Arc::new(Recorded::default());
    let devices = OneDevice(Mutex::new(Device::new(kitchen(), "Kitchen", off)));
    let home = Home::new(
        Arc::new(FakeGateway(answer)),
        Arc::new(devices),
        events.clone(),
        Arc::new(FixedClock),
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

    let device = run(home.send_command(&kitchen(), Command::TurnOn)).unwrap();

    assert_eq!(device.state().value, ON);
    assert_eq!(device.state().reported_at, FixedClock.now());
    assert_eq!(home.devices(), vec![device]);
    assert_eq!(events.0.lock().unwrap().len(), 1);
}

#[test]
fn an_unconfirmed_command_fails_and_leaves_state_untouched() {
    let (home, events) = home(Err(NoResponse));

    let error = run(home.send_command(&kitchen(), Command::TurnOn)).unwrap_err();

    assert_eq!(error.to_string(), "Kitchen did not respond");
    assert_eq!(home.devices()[0].state().value, OFF);
    assert!(events.0.lock().unwrap().is_empty());
}

#[test]
fn a_change_made_at_the_device_is_recorded() {
    let (home, events) = home(Err(NoResponse));

    home.record_state(&kitchen(), ON).unwrap();

    assert_eq!(home.devices()[0].state().value, ON);
    assert_eq!(events.0.lock().unwrap().len(), 1);
}

#[test]
fn an_unknown_device_is_rejected() {
    let (home, _) = home(Ok(ON));
    let attic = DeviceId::new("attic");

    assert_eq!(
        run(home.send_command(&attic, Command::TurnOn)),
        Err(Error::UnknownDevice(attic))
    );
}

#[test]
fn a_command_the_device_does_not_support_is_not_sent() {
    let (home, events) = home(Ok(ON));
    let dim = Command::SetBrightness(Brightness::FULL);

    let error = run(home.send_command(&kitchen(), dim)).unwrap_err();

    assert_eq!(error.to_string(), "Kitchen does not support this command");
    assert_eq!(home.devices()[0].state().value, OFF);
    assert!(events.0.lock().unwrap().is_empty());
}
