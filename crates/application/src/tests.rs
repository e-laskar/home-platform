use super::*;
use domain::Event;
use ports::BoxFuture;
use std::{
    future::Future,
    pin::pin,
    task::{Context, Poll, Waker},
    time::{Duration, SystemTime},
};

struct FakeGateway(Result<OnOff, NoResponse>);

impl DeviceGateway for FakeGateway {
    fn send<'a>(&'a self, _: &'a DeviceId, _: Command) -> BoxFuture<'a, Result<OnOff, NoResponse>> {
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

fn home(answer: Result<OnOff, NoResponse>) -> (Home, Arc<Recorded>) {
    let off = State {
        value: OnOff::Off,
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
    let (home, events) = home(Ok(OnOff::On));

    let device = run(home.send_command(&kitchen(), Command::TurnOn)).unwrap();

    assert_eq!(device.state().value, OnOff::On);
    assert_eq!(device.state().reported_at, FixedClock.now());
    assert_eq!(home.devices(), vec![device]);
    assert_eq!(events.0.lock().unwrap().len(), 1);
}

#[test]
fn an_unconfirmed_command_fails_and_leaves_state_untouched() {
    let (home, events) = home(Err(NoResponse));

    let error = run(home.send_command(&kitchen(), Command::TurnOn)).unwrap_err();

    assert_eq!(error.to_string(), "Kitchen did not respond");
    assert_eq!(home.devices()[0].state().value, OnOff::Off);
    assert!(events.0.lock().unwrap().is_empty());
}

#[test]
fn a_change_made_at_the_device_is_recorded() {
    let (home, events) = home(Err(NoResponse));

    home.record_state(&kitchen(), OnOff::On).unwrap();

    assert_eq!(home.devices()[0].state().value, OnOff::On);
    assert_eq!(events.0.lock().unwrap().len(), 1);
}

#[test]
fn an_unknown_device_is_rejected() {
    let (home, _) = home(Ok(OnOff::On));
    let attic = DeviceId::new("attic");

    assert_eq!(
        run(home.send_command(&attic, Command::TurnOn)),
        Err(Error::UnknownDevice(attic))
    );
}
