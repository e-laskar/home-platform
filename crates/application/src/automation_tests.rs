mod room_tests;
mod scene_tests;
mod weather_tests;

use super::*;
use crate::history_fake::{FailingHistory, MemoryHistory};
use crate::{Announced, Announcement};
use domain::{
    Action, AlertText, Automation, AutomationId, Brightness, Command, CommandRequest, Condition,
    Crossing, Date, Days, Kind, Lasting, Level, LightValue, LocalMoment, Location, Measure,
    Measured, Moved, OnOff, Press, Reading, Sense, SunEvent, SunOffset, TimeOfDay, TimeWindow,
    Trigger, Weekday, sun_time_in_utc_minutes,
};
use domain::{Cause, Change, Entry, Retention};
use ports::{
    AlertFailed, Alerts, AutomationRepository, BoxFuture, Calendar, History, HistoryQuery,
    PlaceRepository,
};
use std::{
    collections::BTreeMap,
    future::Future,
    pin::pin,
    task::{Context, Poll, Waker},
    time::{Duration, SystemTime},
};

struct Lights {
    sent: Mutex<Vec<(DeviceId, Command)>>,
}

impl DeviceGateway for Lights {
    fn send<'a>(
        &'a self,
        device: &'a DeviceId,
        command: Command,
    ) -> BoxFuture<'a, Result<Setting, NoResponse>> {
        self.sent.lock().unwrap().push((device.clone(), command));
        let confirmed = match command {
            _ if device.as_str() == "attic" => Err(NoResponse),
            Command::TurnOn => Ok(on_at(None)),
            Command::TurnOff => Ok(Setting::Light(LightValue {
                on_off: OnOff::Off,
                brightness: None,
                white: None,
            })),
            Command::SetBrightness(brightness) => Ok(on_at(Some(brightness))),
            other => panic!("no light takes {other:?}"),
        };
        Box::pin(std::future::ready(confirmed))
    }
}

fn on_at(brightness: Option<Brightness>) -> Setting {
    Setting::Light(LightValue {
        on_off: OnOff::On,
        brightness,
        white: None,
    })
}

struct Devices(Mutex<Vec<Device>>);

impl DeviceRepository for Devices {
    fn all(&self) -> Result<Vec<Device>, StorageFailed> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn find(&self, id: &DeviceId) -> Result<Option<Device>, StorageFailed> {
        Ok(self.all()?.into_iter().find(|device| device.id() == id))
    }
    fn save(&self, device: Device) -> Result<(), StorageFailed> {
        let mut devices = self.0.lock().unwrap();
        match devices.iter_mut().find(|stored| stored.id() == device.id()) {
            Some(stored) => *stored = device,
            None => devices.push(device),
        }
        Ok(())
    }
}

#[derive(Default)]
struct InMemoryAutomations(Mutex<Vec<(AutomationId, Automation)>>);

impl AutomationRepository for InMemoryAutomations {
    fn all(&self) -> Result<Vec<(AutomationId, Automation)>, StorageFailed> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn add(&self, automation: Automation) -> Result<AutomationId, StorageFailed> {
        let mut automations = self.0.lock().unwrap();
        let id = AutomationId::new(automations.len() as u64 + 1);
        automations.push((id, automation));
        Ok(id)
    }
    fn replace(&self, id: AutomationId, automation: Automation) -> Result<bool, StorageFailed> {
        let mut automations = self.0.lock().unwrap();
        let stored = automations.iter_mut().find(|(stored, _)| *stored == id);
        Ok(stored.map(|(_, stored)| *stored = automation).is_some())
    }
    fn remove(&self, id: AutomationId) -> Result<bool, StorageFailed> {
        let mut automations = self.0.lock().unwrap();
        let before = automations.len();
        automations.retain(|(stored, _)| *stored != id);
        Ok(automations.len() < before)
    }
}

#[derive(Default)]
struct InMemoryScenes(Mutex<Vec<(SceneId, Scene)>>);

impl SceneRepository for InMemoryScenes {
    fn all(&self) -> Result<Vec<(SceneId, Scene)>, StorageFailed> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn add(&self, scene: Scene) -> Result<SceneId, StorageFailed> {
        let mut scenes = self.0.lock().unwrap();
        let id = SceneId::new(scenes.len() as u64 + 1);
        scenes.push((id, scene));
        Ok(id)
    }
    fn replace(&self, id: SceneId, scene: Scene) -> Result<bool, StorageFailed> {
        let mut scenes = self.0.lock().unwrap();
        let stored = scenes.iter_mut().find(|(stored, _)| *stored == id);
        Ok(stored.map(|(_, stored)| *stored = scene).is_some())
    }
    fn remove(&self, id: SceneId) -> Result<bool, StorageFailed> {
        let mut scenes = self.0.lock().unwrap();
        let before = scenes.len();
        scenes.retain(|(stored, _)| *stored != id);
        Ok(scenes.len() < before)
    }
}

struct FailingAutomations;

impl AutomationRepository for FailingAutomations {
    fn all(&self) -> Result<Vec<(AutomationId, Automation)>, StorageFailed> {
        Err(StorageFailed("disk is full".into()))
    }
    fn add(&self, _: Automation) -> Result<AutomationId, StorageFailed> {
        Err(StorageFailed("disk is full".into()))
    }
    fn replace(&self, _: AutomationId, _: Automation) -> Result<bool, StorageFailed> {
        Err(StorageFailed("disk is full".into()))
    }
    fn remove(&self, _: AutomationId) -> Result<bool, StorageFailed> {
        Err(StorageFailed("disk is full".into()))
    }
}

#[derive(Default)]
struct Recorded(Mutex<Vec<Event>>);

impl EventPublisher for Recorded {
    fn publish(&self, event: Event) {
        self.0.lock().unwrap().push(event);
    }
}

#[derive(Default)]
struct InMemoryPlace(Mutex<Option<Place>>);

impl PlaceRepository for InMemoryPlace {
    fn get(&self) -> Result<Option<Place>, StorageFailed> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn set(&self, place: Place) -> Result<(), StorageFailed> {
        *self.0.lock().unwrap() = Some(place);
        Ok(())
    }
}

struct FailingPlace;

impl PlaceRepository for FailingPlace {
    fn get(&self) -> Result<Option<Place>, StorageFailed> {
        Err(StorageFailed("place is lost".into()))
    }
    fn set(&self, _: Place) -> Result<(), StorageFailed> {
        Err(StorageFailed("place is lost".into()))
    }
}

struct OnTheShortestDay;

impl Calendar for OnTheShortestDay {
    fn local_moment(&self, time_zone: Option<&str>, at: SystemTime) -> Option<LocalMoment> {
        let utc_offset_minutes = match time_zone {
            None => 0,
            Some("Europe/Paris") => 60,
            Some(_) => return None,
        };
        let utc_minutes = at.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs() / 60;
        let local = (utc_minutes as i32 + utc_offset_minutes).rem_euclid(24 * 60);
        Some(LocalMoment {
            date: shortest_day(),
            time: TimeOfDay::new((local / 60) as u8, (local % 60) as u8).unwrap(),
            utc_offset_minutes,
        })
    }
}

fn shortest_day() -> Date {
    Date::new(2026, 12, 21).unwrap()
}

fn utc(hour: u64, minute: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs((hour * 60 + minute) * 60)
}

fn paris() -> Place {
    Place {
        location: Location::new(48.8566, 2.3522).unwrap(),
        time_zone: "Europe/Paris".into(),
    }
}

struct FixedClock;

impl Clock for FixedClock {
    fn now(&self) -> SystemTime {
        SystemTime::UNIX_EPOCH
    }
}

fn devices() -> Vec<Device> {
    let light = |id: &str, name: &str, brightness| {
        let value = Setting::Light(LightValue {
            on_off: OnOff::Off,
            brightness,
            white: None,
        });
        let reported_at = SystemTime::UNIX_EPOCH;
        Device::controlled(DeviceId::new(id), name, State { value, reported_at })
    };
    vec![
        light("attic", "Attic", None),
        Device::button(DeviceId::new("hall-button"), "Hall button", None),
        light("kitchen", "Kitchen", None),
        light("living-room", "Living room", Some(Brightness::FULL)),
    ]
}

struct Fixture {
    home: Home,
    lights: Arc<Lights>,
    events: Arc<Recorded>,
    history: Arc<MemoryHistory>,
}

fn fixture_with(automations: Arc<dyn AutomationRepository>) -> Fixture {
    fixture_of(automations, Arc::new(InMemoryPlace::default()))
}

fn fixture_of(
    automations: Arc<dyn AutomationRepository>,
    place: Arc<dyn PlaceRepository>,
) -> Fixture {
    let history = Arc::new(MemoryHistory::default());
    let mut fixture = fixture_keeping(automations, place, history.clone());
    fixture.history = history;
    fixture
}

fn fixture_keeping(
    automations: Arc<dyn AutomationRepository>,
    place: Arc<dyn PlaceRepository>,
    history: Arc<dyn History>,
) -> Fixture {
    let lights = Arc::new(Lights {
        sent: Mutex::default(),
    });
    let events = Arc::new(Recorded::default());
    let home = Home::new(
        lights.clone(),
        Storage {
            devices: Arc::new(Devices(Mutex::new(devices()))),
            automations,
            scenes: Arc::new(InMemoryScenes::default()),
            place,
            history,
        },
        events.clone(),
        Arc::new(FixedClock),
        Arc::new(OnTheShortestDay),
    );
    Fixture {
        home,
        lights,
        events,
        history: Arc::default(),
    }
}

fn fixture() -> Fixture {
    fixture_with(Arc::new(InMemoryAutomations::default()))
}

fn gets(button: &str, press: Press) -> Trigger {
    Trigger::Press {
        button: DeviceId::new(button),
        which: None,
        press,
    }
}

fn hall_button_gets(press: Press) -> Trigger {
    gets("hall-button", press)
}

fn when(button: &str, press: Press, light: &str, command: CommandRequest) -> Automation {
    let trigger = gets(button, press);
    timed(trigger, light, command)
}

fn timed(trigger: Trigger, light: &str, command: CommandRequest) -> Automation {
    on_all(vec![trigger], &[light], command)
}

fn on_all(triggers: Vec<Trigger>, lights: &[&str], command: CommandRequest) -> Automation {
    let action = Action {
        devices: lights.iter().map(|light| DeviceId::new(*light)).collect(),
        command,
        alert: None,
        scene: None,
    };
    Automation::new("Hall light", triggers, action).unwrap()
}

fn at(hour: u8, minute: u8) -> Trigger {
    Trigger::At(TimeOfDay::new(hour, minute).unwrap())
}

fn after_sunset(minutes: i16) -> Trigger {
    Trigger::Sun {
        event: SunEvent::Sunset,
        offset: SunOffset::new(minutes).unwrap(),
    }
}

fn sent_by(fixture: &Fixture) -> Vec<(DeviceId, Command)> {
    fixture.lights.sent.lock().unwrap().clone()
}

fn run<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("the fakes should answer immediately"),
    }
}

fn events_of(fixture: &Fixture) -> Vec<Event> {
    fixture.events.0.lock().unwrap().clone()
}

#[test]
fn an_automation_that_can_work_is_stored_and_published() {
    let fixture = fixture();
    let automation = when(
        "hall-button",
        Press::Double,
        "kitchen",
        CommandRequest::TurnOn,
    );

    let added = fixture.home.add_automation(automation.clone()).unwrap();

    let id = AutomationId::new(1);
    assert_eq!(added, (id, automation.clone()));
    assert_eq!(fixture.home.automations(), Ok(vec![(id, automation)]));
    assert_eq!(events_of(&fixture), [Event::AutomationSaved { id }]);
}

#[test]
fn an_automation_that_cannot_work_is_refused_and_not_stored() {
    let fixture = fixture();
    let dim_to = |percent| CommandRequest::SetBrightness { percent };
    let refused = [
        (
            when(
                "kitchen",
                Press::Short,
                "living-room",
                CommandRequest::TurnOn,
            ),
            "Kitchen is not a button",
        ),
        (
            when("hall-button", Press::Short, "kitchen", dim_to(40)),
            "Kitchen does not support this command",
        ),
        (
            when("hall-button", Press::Short, "living-room", dim_to(150)),
            "Brightness must be between 1% and 100%",
        ),
        (
            when(
                "cellar-button",
                Press::Short,
                "kitchen",
                CommandRequest::TurnOn,
            ),
            "Unknown device cellar-button",
        ),
        (
            when(
                "hall-button",
                Press::Short,
                "cellar",
                CommandRequest::TurnOn,
            ),
            "Unknown device cellar",
        ),
    ];

    for (automation, message) in refused {
        let error = fixture.home.add_automation(automation).unwrap_err();
        assert_eq!(error.to_string(), message);
    }

    let not_a_button = when("kitchen", Press::Short, "kitchen", CommandRequest::TurnOn);
    let expected = Error::NotAButton {
        name: "Kitchen".into(),
    };
    assert_eq!(fixture.home.add_automation(not_a_button), Err(expected));
    assert_eq!(fixture.home.automations(), Ok(vec![]));
    assert!(events_of(&fixture).is_empty());
}

#[test]
fn an_automation_is_changed_only_into_one_that_can_work() {
    let fixture = fixture();
    let first = when(
        "hall-button",
        Press::Double,
        "kitchen",
        CommandRequest::TurnOn,
    );
    let (id, _) = fixture.home.add_automation(first).unwrap();
    let changed = when(
        "hall-button",
        Press::Long,
        "kitchen",
        CommandRequest::TurnOff,
    );

    let saved = fixture.home.change_automation(id, changed.clone());

    assert_eq!(saved, Ok((id, changed.clone())));
    let cannot_work = when("kitchen", Press::Long, "kitchen", CommandRequest::TurnOff);
    let refused = fixture.home.change_automation(id, cannot_work);
    assert!(matches!(refused, Err(Error::NotAButton { .. })));
    assert_eq!(fixture.home.automations(), Ok(vec![(id, changed)]));
    let saved = Event::AutomationSaved { id };
    assert_eq!(events_of(&fixture), [saved.clone(), saved]);
}

#[test]
fn an_unknown_automation_cannot_be_changed_or_removed() {
    let fixture = fixture();
    let unknown = AutomationId::new(9);
    let automation = when(
        "hall-button",
        Press::Long,
        "kitchen",
        CommandRequest::TurnOff,
    );

    let changed = fixture.home.change_automation(unknown, automation);
    let removed = fixture.home.remove_automation(unknown);

    assert_eq!(changed, Err(Error::UnknownAutomation(unknown)));
    assert_eq!(removed, Err(Error::UnknownAutomation(unknown)));
    assert_eq!(
        Error::UnknownAutomation(unknown).to_string(),
        "Unknown automation 9"
    );
    assert!(events_of(&fixture).is_empty());
}

#[test]
fn a_removed_automation_is_gone_and_published() {
    let fixture = fixture();
    let automation = when(
        "hall-button",
        Press::Double,
        "kitchen",
        CommandRequest::TurnOn,
    );
    let (id, _) = fixture.home.add_automation(automation).unwrap();

    fixture.home.remove_automation(id).unwrap();

    assert_eq!(fixture.home.automations(), Ok(vec![]));
    let expected = [
        Event::AutomationSaved { id },
        Event::AutomationRemoved { id },
    ];
    assert_eq!(events_of(&fixture), expected);
}

#[test]
fn a_press_sends_the_command_to_every_light_of_its_automation_even_when_one_fails() {
    let fixture = fixture();
    let press = Trigger::Press {
        button: DeviceId::new("hall-button"),
        which: None,
        press: Press::Long,
    };
    let everything_on = on_all(
        vec![at(7, 30), press],
        &["attic", "kitchen", "living-room"],
        CommandRequest::TurnOn,
    );
    fixture.home.add_automation(everything_on).unwrap();

    let failures = run(fixture.home.run_automations(&hall_button_gets(Press::Long)));

    let attic = Error::DidNotRespond {
        name: "Attic".into(),
    };
    assert_eq!(failures, [attic]);
    let sent = [
        (DeviceId::new("attic"), Command::TurnOn),
        (DeviceId::new("kitchen"), Command::TurnOn),
        (DeviceId::new("living-room"), Command::TurnOn),
    ];
    assert_eq!(*fixture.lights.sent.lock().unwrap(), sent);
}

#[test]
fn an_automation_needs_a_trigger_and_a_light() {
    let fixture = fixture();
    let no_trigger = on_all(vec![], &["kitchen"], CommandRequest::TurnOn);
    let no_light = on_all(vec![at(7, 30)], &[], CommandRequest::TurnOn);

    let refused = [no_trigger, no_light].map(|automation| {
        fixture
            .home
            .add_automation(automation)
            .unwrap_err()
            .to_string()
    });

    assert_eq!(
        refused,
        [
            "An automation needs a trigger",
            "An automation needs a device, a scene or an alert"
        ]
    );
    assert_eq!(fixture.home.automations(), Ok(vec![]));
}

#[test]
fn a_press_sends_the_commands_of_its_automations_even_when_one_fails() {
    let fixture = fixture();
    let dim_to_40 = CommandRequest::SetBrightness { percent: 40 };
    for automation in [
        when(
            "hall-button",
            Press::Double,
            "attic",
            CommandRequest::TurnOn,
        ),
        when(
            "hall-button",
            Press::Double,
            "kitchen",
            CommandRequest::TurnOn,
        ),
        when("hall-button", Press::Short, "living-room", dim_to_40),
    ] {
        fixture.home.add_automation(automation).unwrap();
    }

    let failures = run(fixture
        .home
        .run_automations(&hall_button_gets(Press::Double)));

    let attic = Error::DidNotRespond {
        name: "Attic".into(),
    };
    assert_eq!(failures, [attic]);
    let sent = [
        (DeviceId::new("attic"), Command::TurnOn),
        (DeviceId::new("kitchen"), Command::TurnOn),
    ];
    assert_eq!(*fixture.lights.sent.lock().unwrap(), sent);
    let kitchen = &fixture.home.devices().unwrap()[2];
    let Kind::Controlled(state) = kitchen.kind() else {
        panic!("the kitchen is a light");
    };
    assert_eq!(state.value, on_at(None));
}

#[test]
fn a_storage_failure_is_reported_instead_of_running_or_saving_automations() {
    let fixture = fixture_with(Arc::new(FailingAutomations));
    let failed = Error::StorageFailed(StorageFailed("disk is full".into()));
    let automation = when(
        "hall-button",
        Press::Double,
        "kitchen",
        CommandRequest::TurnOn,
    );
    let id = AutomationId::new(1);

    assert_eq!(fixture.home.automations(), Err(failed.clone()));
    let added = fixture.home.add_automation(automation.clone());
    assert_eq!(added, Err(failed.clone()));
    assert_eq!(
        fixture.home.change_automation(id, automation),
        Err(failed.clone())
    );
    assert_eq!(fixture.home.remove_automation(id), Err(failed.clone()));
    assert_eq!(
        run(fixture
            .home
            .run_automations(&hall_button_gets(Press::Double))),
        [failed]
    );
    assert!(fixture.lights.sent.lock().unwrap().is_empty());
    assert!(events_of(&fixture).is_empty());
}

#[test]
fn the_place_of_the_home_is_kept_and_published_only_with_a_known_time_zone() {
    let fixture = fixture();
    assert_eq!(fixture.home.place(), Ok(None));

    assert_eq!(fixture.home.set_place(paris()), Ok(paris()));

    let atlantis = Place {
        time_zone: "Europe/Atlantis".into(),
        ..paris()
    };
    let refused = fixture.home.set_place(atlantis);
    assert_eq!(
        refused,
        Err(Error::UnknownTimeZone("Europe/Atlantis".into()))
    );
    assert_eq!(
        refused.unwrap_err().to_string(),
        "Unknown time zone Europe/Atlantis"
    );
    assert_eq!(fixture.home.place(), Ok(Some(paris())));
    assert_eq!(events_of(&fixture), [Event::PlaceChanged]);
}

#[test]
fn sunrise_and_sunset_need_the_place_of_the_home_but_a_time_of_day_does_not() {
    let fixture = fixture();
    let at_sunset = timed(after_sunset(0), "kitchen", CommandRequest::TurnOn);
    let at_half_past_seven = timed(at(7, 30), "kitchen", CommandRequest::TurnOn);

    let refused = fixture.home.add_automation(at_sunset.clone());
    assert_eq!(refused, Err(Error::NoPlace));
    assert_eq!(
        Error::NoPlace.to_string(),
        "Set where the home is to use sunrise or sunset"
    );
    assert!(fixture.home.add_automation(at_half_past_seven).is_ok());
    let also_at_sunset = on_all(
        vec![at(7, 30), after_sunset(0)],
        &["kitchen"],
        CommandRequest::TurnOn,
    );
    assert_eq!(
        fixture.home.add_automation(also_at_sunset),
        Err(Error::NoPlace)
    );
    fixture.home.set_place(paris()).unwrap();
    assert!(fixture.home.add_automation(at_sunset).is_ok());
    let not_a_light = timed(at(7, 30), "hall-button", CommandRequest::TurnOn);
    assert_eq!(
        fixture
            .home
            .add_automation(not_a_light)
            .unwrap_err()
            .to_string(),
        "Hall button does not support this command"
    );
}

#[test]
fn automations_run_at_their_minute_in_the_time_zone_of_the_home() {
    let fixture = fixture();
    let dim_to_40 = CommandRequest::SetBrightness { percent: 40 };
    for automation in [
        timed(at(7, 30), "attic", CommandRequest::TurnOn),
        timed(at(7, 30), "kitchen", CommandRequest::TurnOn),
        timed(at(8, 30), "living-room", dim_to_40),
        when(
            "hall-button",
            Press::Short,
            "kitchen",
            CommandRequest::TurnOff,
        ),
    ] {
        fixture.home.add_automation(automation).unwrap();
    }

    let failures = run(fixture.home.run_due_automations(utc(7, 30)));

    let attic = Error::DidNotRespond {
        name: "Attic".into(),
    };
    assert_eq!(failures, [attic]);
    let kitchen_on = (DeviceId::new("kitchen"), Command::TurnOn);
    let attic_on = (DeviceId::new("attic"), Command::TurnOn);
    assert_eq!(sent_by(&fixture), [attic_on.clone(), kitchen_on.clone()]);

    fixture.home.set_place(paris()).unwrap();
    run(fixture.home.run_due_automations(utc(6, 30)));
    run(fixture.home.run_due_automations(utc(7, 30)));
    let dimmed = (
        DeviceId::new("living-room"),
        Command::SetBrightness(Brightness::new(40).unwrap()),
    );
    assert_eq!(
        sent_by(&fixture),
        [
            attic_on.clone(),
            kitchen_on.clone(),
            attic_on,
            kitchen_on,
            dimmed
        ]
    );
}

#[test]
fn a_sun_automation_runs_once_on_the_day_at_the_minute_the_sun_sets_plus_its_offset() {
    let fixture = fixture();
    fixture.home.set_place(paris()).unwrap();
    let after_sunset = timed(after_sunset(15), "kitchen", CommandRequest::TurnOn);
    fixture.home.add_automation(after_sunset).unwrap();

    let sent_at: Vec<_> = (0..24 * 60)
        .filter(|minute| {
            let before = sent_by(&fixture).len();
            run(fixture
                .home
                .run_due_automations(utc(minute / 60, minute % 60)));
            sent_by(&fixture).len() > before
        })
        .collect();

    let sunset = sun_time_in_utc_minutes(SunEvent::Sunset, shortest_day(), paris().location);
    let expected = sunset.unwrap().round() as u64 + 15;
    assert_eq!(sent_at, [expected]);
}

#[test]
fn a_time_zone_the_calendar_no_longer_knows_is_reported_instead_of_running_automations() {
    let place = InMemoryPlace(Mutex::new(Some(Place {
        time_zone: "Europe/Atlantis".into(),
        ..paris()
    })));
    let fixture = fixture_of(Arc::new(InMemoryAutomations::default()), Arc::new(place));
    let at_midnight = timed(at(0, 0), "kitchen", CommandRequest::TurnOn);
    fixture.home.add_automation(at_midnight).unwrap();

    let failures = run(fixture.home.run_due_automations(utc(0, 0)));

    assert_eq!(failures, [Error::UnknownTimeZone("Europe/Atlantis".into())]);
    assert!(sent_by(&fixture).is_empty());
}

#[test]
fn a_storage_failure_is_reported_instead_of_running_timed_automations() {
    let failed = |reason: &str| Error::StorageFailed(StorageFailed(reason.into()));
    let fixture = fixture_with(Arc::new(FailingAutomations));
    assert_eq!(
        run(fixture.home.run_due_automations(utc(0, 0))),
        [failed("disk is full")]
    );

    let fixture = fixture_of(
        Arc::new(InMemoryAutomations::default()),
        Arc::new(FailingPlace),
    );
    assert_eq!(fixture.home.place(), Err(failed("place is lost")));
    assert_eq!(
        fixture.home.set_place(paris()),
        Err(failed("place is lost"))
    );
    let at_sunset = timed(after_sunset(0), "kitchen", CommandRequest::TurnOn);
    assert_eq!(
        fixture.home.add_automation(at_sunset),
        Err(failed("place is lost"))
    );
    assert_eq!(
        run(fixture.home.run_due_automations(utc(0, 0))),
        [failed("place is lost")]
    );
    assert!(sent_by(&fixture).is_empty());
    assert!(events_of(&fixture).is_empty());
}

fn living_room_is(on_off: OnOff) -> Condition {
    Condition::Light {
        device: DeviceId::new("living-room"),
        on_off,
    }
}

#[test]
fn a_press_acts_only_if_the_lights_its_automation_checks_are_as_expected() {
    let fixture = fixture();
    let only_if_living_room_is_on = when(
        "hall-button",
        Press::Short,
        "kitchen",
        CommandRequest::TurnOn,
    )
    .only_when(vec![living_room_is(OnOff::On)]);
    fixture
        .home
        .add_automation(only_if_living_room_is_on)
        .unwrap();
    assert!(
        run(fixture
            .home
            .run_automations(&hall_button_gets(Press::Short)))
        .is_empty()
    );
    assert!(sent_by(&fixture).is_empty());

    let living_room = DeviceId::new("living-room");
    run(fixture
        .home
        .send_command(&living_room, CommandRequest::TurnOn, Cause::Dashboard))
    .unwrap();
    run(fixture
        .home
        .run_automations(&hall_button_gets(Press::Short)));

    let kitchen_on = (DeviceId::new("kitchen"), Command::TurnOn);
    assert_eq!(
        sent_by(&fixture),
        [(living_room, Command::TurnOn), kitchen_on]
    );
}

#[test]
fn a_timed_automation_acts_only_within_its_window_and_on_its_days() {
    let fixture = fixture();
    let night = TimeWindow::new(
        TimeOfDay::new(22, 0).unwrap(),
        TimeOfDay::new(6, 0).unwrap(),
    );
    let mondays = Days::new(&[Weekday::Monday]).unwrap();
    let sundays = Days::new(&[Weekday::Sunday]).unwrap();
    for (light, days) in [("kitchen", mondays), ("living-room", sundays)] {
        let automation = timed(at(23, 0), light, CommandRequest::TurnOn).only_when(vec![
            Condition::Between(night.unwrap()),
            Condition::Days(days),
        ]);
        fixture.home.add_automation(automation).unwrap();
    }
    let at_seven = timed(at(7, 0), "attic", CommandRequest::TurnOn)
        .only_when(vec![Condition::Between(night.unwrap())]);
    fixture.home.add_automation(at_seven).unwrap();

    run(fixture.home.run_due_automations(utc(7, 0)));
    run(fixture.home.run_due_automations(utc(23, 0)));

    assert_eq!(
        sent_by(&fixture),
        [(DeviceId::new("kitchen"), Command::TurnOn)]
    );
}

#[test]
fn only_a_light_known_to_the_home_can_be_checked() {
    let fixture = fixture();
    let checking = |device: &str| {
        timed(at(7, 0), "kitchen", CommandRequest::TurnOn).only_when(vec![Condition::Light {
            device: DeviceId::new(device),
            on_off: OnOff::On,
        }])
    };

    let refused = fixture.home.add_automation(checking("hall-button"));
    assert_eq!(
        refused,
        Err(Error::NeitherOnNorOff {
            name: "Hall button".into()
        })
    );
    assert_eq!(
        refused.unwrap_err().to_string(),
        "Hall button is neither a light nor a plug"
    );
    assert_eq!(
        fixture.home.add_automation(checking("cellar")),
        Err(Error::UnknownDevice(DeviceId::new("cellar")))
    );
    assert!(fixture.home.add_automation(checking("living-room")).is_ok());
    assert_eq!(fixture.home.automations().unwrap().len(), 1);
}

#[test]
fn a_press_is_seen_in_the_time_zone_of_the_home() {
    let fixture = fixture();
    fixture.home.set_place(paris()).unwrap();
    let before_one = TimeWindow::new(TimeOfDay::new(0, 0).unwrap(), TimeOfDay::new(1, 0).unwrap());
    let only_before_one = when(
        "hall-button",
        Press::Short,
        "kitchen",
        CommandRequest::TurnOn,
    )
    .only_when(vec![Condition::Between(before_one.unwrap())]);
    fixture.home.add_automation(only_before_one).unwrap();

    run(fixture
        .home
        .run_automations(&hall_button_gets(Press::Short)));

    assert!(sent_by(&fixture).is_empty());
}

fn everything(limit: usize) -> HistoryQuery {
    HistoryQuery {
        device: None,
        before: None,
        limit,
    }
}

fn entry(device: &str, change: Change, cause: Cause) -> Entry {
    Entry {
        device: DeviceId::new(device),
        at: FixedClock.now(),
        change,
        cause,
    }
}

fn kept(fixture: &Fixture, query: &HistoryQuery) -> Vec<Entry> {
    let latest = fixture.home.history(query).unwrap();
    latest.into_iter().map(|(_, entry)| entry).collect()
}

#[test]
fn each_change_of_a_device_is_kept_with_what_caused_it() {
    let fixture = fixture();
    let hall_light = when(
        "hall-button",
        Press::Short,
        "kitchen",
        CommandRequest::TurnOn,
    );
    let (id, _) = fixture.home.add_automation(hall_light).unwrap();
    let living_room = DeviceId::new("living-room");
    let hall_button = DeviceId::new("hall-button");

    let turned_on =
        fixture
            .home
            .send_command(&living_room, CommandRequest::TurnOn, Cause::Dashboard);
    run(turned_on).unwrap();
    let off = Setting::Light(LightValue {
        on_off: OnOff::Off,
        brightness: None,
        white: None,
    });
    fixture.home.record_state(&living_room, off).unwrap();
    fixture
        .home
        .record_press(&hall_button, None, Press::Short)
        .unwrap();
    assert_eq!(
        run(fixture
            .home
            .run_automations(&hall_button_gets(Press::Short))),
        []
    );

    let by_hall_light = Cause::Automation {
        id,
        name: "Hall light".into(),
    };
    let living_room_off = Setting::Light(LightValue {
        on_off: OnOff::Off,
        brightness: Some(Brightness::FULL),
        white: None,
    });
    assert_eq!(
        kept(&fixture, &everything(10)),
        [
            entry("kitchen", Change::Setting(on_at(None)), by_hall_light),
            entry(
                "hall-button",
                Change::Press(Press::Short, None),
                Cause::Device
            ),
            entry(
                "living-room",
                Change::Setting(living_room_off),
                Cause::Device
            ),
            entry(
                "living-room",
                Change::Setting(on_at(Some(Brightness::FULL))),
                Cause::Dashboard
            ),
        ]
    );
    assert_eq!(kept(&fixture, &everything(1)).len(), 1);
}

#[test]
fn what_does_not_change_a_light_and_renames_are_not_kept() {
    let fixture = fixture();
    let kitchen = DeviceId::new("kitchen");

    for _ in 0..2 {
        let turned_on =
            fixture
                .home
                .send_command(&kitchen, CommandRequest::TurnOn, Cause::Dashboard);
        run(turned_on).unwrap();
    }
    fixture.home.rename(&kitchen, "Pantry").unwrap();

    assert_eq!(
        kept(&fixture, &everything(10)),
        [entry(
            "kitchen",
            Change::Setting(on_at(None)),
            Cause::Dashboard
        )]
    );
}

#[test]
fn the_history_of_one_device_is_asked_only_of_a_device_the_home_knows() {
    let fixture = fixture();
    let hall_button = DeviceId::new("hall-button");
    fixture
        .home
        .record_press(&hall_button, None, Press::Long)
        .unwrap();
    fixture
        .home
        .record_state(&DeviceId::new("kitchen"), on_at(None))
        .unwrap();

    let of_the_button = HistoryQuery {
        device: Some(hall_button),
        ..everything(10)
    };
    assert_eq!(
        kept(&fixture, &of_the_button),
        [entry(
            "hall-button",
            Change::Press(Press::Long, None),
            Cause::Device
        )]
    );
    let attic = HistoryQuery {
        device: Some(DeviceId::new("cellar")),
        ..everything(10)
    };
    assert_eq!(
        fixture.home.history(&attic),
        Err(Error::UnknownDevice(DeviceId::new("cellar")))
    );
}

#[test]
fn history_older_than_what_is_kept_is_forgotten() {
    let fixture = fixture();
    let retention = Retention::new(2).unwrap();
    let at = utc(12, 0) + Duration::from_secs(10 * 24 * 60 * 60);

    fixture.home.forget_history(at, retention).unwrap();

    let forgotten_before = *fixture.history.forgotten_before.lock().unwrap();
    assert_eq!(forgotten_before, Some(retention.oldest_kept(at)));
}

#[test]
fn a_history_that_cannot_be_kept_is_reported() {
    let fixture = fixture_keeping(
        Arc::new(InMemoryAutomations::default()),
        Arc::new(InMemoryPlace::default()),
        Arc::new(FailingHistory),
    );
    let failed = Err(Error::StorageFailed(StorageFailed(
        "history is full".into(),
    )));

    let kitchen = DeviceId::new("kitchen");
    assert_eq!(
        fixture.home.record_state(&kitchen, on_at(None)).map(|_| ()),
        failed
    );
    assert_eq!(fixture.home.history(&everything(10)).map(|_| ()), failed);
    let forgotten = fixture.home.forget_history(utc(0, 0), Retention::DEFAULT);
    assert_eq!(forgotten, failed);
    assert_eq!(events_of(&fixture), []);
}

fn announced_light(id: &str, name: &str, value: Setting) -> Announcement {
    Announcement {
        levels: BTreeMap::new(),
        id: DeviceId::new(id),
        name: name.into(),
        kind: Announced::Controlled(value),
    }
}

fn device_named(fixture: &Fixture, id: &str) -> Device {
    let devices = fixture.home.devices().unwrap();
    let found = devices
        .into_iter()
        .find(|device| device.id().as_str() == id);
    found.expect("the device is kept")
}

#[test]
fn a_device_the_home_does_not_know_is_kept_with_its_announced_name_and_state() {
    let fixture = fixture();

    let porch = fixture
        .home
        .announce(announced_light("porch", " Porch ", on_at(None)))
        .unwrap();

    let state = State {
        value: on_at(None),
        reported_at: FixedClock.now(),
    };
    let expected = Device::controlled(DeviceId::new("porch"), "Porch", state);
    assert_eq!(porch, expected);
    assert_eq!(device_named(&fixture, "porch"), expected);
    let gate = Announcement {
        levels: BTreeMap::new(),
        id: DeviceId::new("gate-button"),
        name: "Gate button".into(),
        kind: Announced::Button(vec![]),
    };
    let gate_button = fixture.home.announce(gate).unwrap();
    assert_eq!(
        gate_button,
        Device::button(DeviceId::new("gate-button"), "Gate button", None)
    );
    assert_eq!(
        events_of(&fixture),
        [
            Event::Appeared {
                device: DeviceId::new("porch")
            },
            Event::Appeared {
                device: DeviceId::new("gate-button")
            }
        ]
    );
    assert_eq!(kept(&fixture, &everything(10)), []);
}

#[test]
fn a_known_light_takes_the_announced_state_and_keeps_its_name() {
    let fixture = fixture();
    let dimmed = on_at(Some(Brightness::new(40).unwrap()));

    let living_room = fixture
        .home
        .announce(announced_light("living-room", "Salon", dimmed))
        .unwrap();

    assert_eq!(living_room.name(), "Living room");
    assert_eq!(device_named(&fixture, "living-room"), living_room);
    let Kind::Controlled(state) = living_room.kind() else {
        panic!("Living room is still a light");
    };
    assert_eq!(state.value, dimmed);
    assert!(matches!(
        events_of(&fixture)[..],
        [Event::StateChanged { .. }]
    ));
    assert_eq!(
        kept(&fixture, &everything(10)),
        [entry("living-room", Change::Setting(dimmed), Cause::Device)]
    );
}

#[test]
fn a_known_device_announced_as_it_is_kept_changes_nothing() {
    let fixture = fixture();
    let hall_button = DeviceId::new("hall-button");
    let pressed = fixture
        .home
        .record_press(&hall_button, None, Press::Double)
        .unwrap();
    let before = events_of(&fixture).len();

    let off = Setting::Light(LightValue {
        on_off: OnOff::Off,
        brightness: None,
        white: None,
    });
    fixture
        .home
        .announce(announced_light("kitchen", "Kitchen", off))
        .unwrap();
    let button = Announcement {
        levels: BTreeMap::new(),
        id: hall_button,
        name: "Doorbell".into(),
        kind: Announced::Button(vec![]),
    };
    let announced = fixture.home.announce(button).unwrap();

    assert_eq!(announced, pressed);
    assert_eq!(device_named(&fixture, "hall-button"), pressed);
    assert_eq!(events_of(&fixture).len(), before);
}

#[test]
fn a_switch_is_announced_with_its_buttons_and_automations_name_one() {
    let fixture = fixture();
    let [on, off] = ["On", "Off"].map(|name| ButtonName::new(name).unwrap());
    let switch = DeviceId::new("hall-switch");
    let announce = |buttons: &[&ButtonName]| {
        let announcement = Announcement {
            levels: BTreeMap::new(),
            id: switch.clone(),
            name: "Hall switch".into(),
            kind: Announced::Button(buttons.iter().map(|&name| name.clone()).collect()),
        };
        fixture.home.announce(announcement).unwrap()
    };

    assert_eq!(announce(&[&on]).buttons(), std::slice::from_ref(&on));
    let appeared = events_of(&fixture);
    announce(&[&on]);
    assert_eq!(events_of(&fixture), appeared);
    let expected = Device::button(switch.clone(), "Hall switch", None)
        .with_buttons(vec![on.clone(), off.clone()]);
    assert_eq!(announce(&[&on, &off]), expected);
    assert_eq!(device_named(&fixture, "hall-switch"), expected);
    assert_eq!(events_of(&fixture), [appeared.clone(), appeared].concat());

    let add = |which: Option<ButtonName>| {
        let mut automation = when(
            "hall-switch",
            Press::Short,
            "kitchen",
            CommandRequest::TurnOn,
        );
        automation.triggers = vec![Trigger::Press {
            button: switch.clone(),
            which,
            press: Press::Short,
        }];
        let added = fixture.home.add_automation(automation);
        added.map(drop).map_err(|error| error.to_string())
    };
    assert_eq!(add(Some(off.clone())), Ok(()));
    assert_eq!(
        add(None),
        Err("Hall switch has several buttons: choose one".into())
    );
    assert_eq!(
        add(ButtonName::new("Left").ok()),
        Err("Hall switch has no button Left".into())
    );

    let pressed = fixture
        .home
        .record_press(&switch, Some(off.clone()), Press::Long)
        .unwrap();
    let last = Pressed {
        press: Press::Long,
        which: Some(off),
        at: FixedClock.now(),
    };
    assert_eq!(pressed.kind(), Kind::Button(Some(last)));
}

#[test]
fn a_device_announced_as_another_kind_is_replaced_and_keeps_its_name() {
    let fixture = fixture();

    let replaced = fixture
        .home
        .announce(announced_light("hall-button", "Hall lamp", on_at(None)))
        .unwrap();
    let kitchen = Announcement {
        levels: BTreeMap::new(),
        id: DeviceId::new("kitchen"),
        name: "Kitchen button".into(),
        kind: Announced::Button(vec![]),
    };
    let kitchen = fixture.home.announce(kitchen).unwrap();

    let state = State {
        value: on_at(None),
        reported_at: FixedClock.now(),
    };
    let hall_lamp = Device::controlled(DeviceId::new("hall-button"), "Hall button", state);
    assert_eq!(replaced, hall_lamp);
    assert_eq!(device_named(&fixture, "hall-button"), hall_lamp);
    assert_eq!(
        kitchen,
        Device::button(DeviceId::new("kitchen"), "Kitchen", None)
    );
    assert_eq!(
        events_of(&fixture),
        [
            Event::Appeared {
                device: DeviceId::new("hall-button")
            },
            Event::Appeared {
                device: DeviceId::new("kitchen")
            }
        ]
    );
}

#[test]
fn a_device_announced_with_a_name_out_of_range_is_refused() {
    let fixture = fixture();

    let refused = fixture
        .home
        .announce(announced_light("porch", "  ", on_at(None)));

    assert_eq!(refused, Err(Error::InvalidName(InvalidName)));
    assert_eq!(fixture.home.devices().unwrap().len(), 4);
    assert_eq!(events_of(&fixture), []);
}

fn front_door(reading: Option<Reading>) -> Announcement {
    Announcement {
        levels: BTreeMap::new(),
        id: DeviceId::new("front-door"),
        name: "Front door".into(),
        kind: Announced::Sensor {
            sense: Sense::Contact,
            reading,
        },
    }
}

fn last_reading(device: &Device) -> Option<Reading> {
    let Kind::Sensor { last, .. } = device.kind() else {
        panic!("{} is a sensor", device.name());
    };
    last.map(|sensed| sensed.reading)
}

#[test]
fn a_sensor_announced_without_a_reading_keeps_the_last_one_the_home_knows() {
    let fixture = fixture();
    let id = DeviceId::new("front-door");
    let appeared = fixture.home.announce(front_door(None)).unwrap();
    assert_eq!(last_reading(&appeared), None);
    fixture.home.record_reading(&id, Reading::Open).unwrap();

    let again = fixture.home.announce(front_door(None)).unwrap();

    assert_eq!(last_reading(&again), Some(Reading::Open));
    let closed = front_door(Some(Reading::Closed));
    let closed = fixture.home.announce(closed).unwrap();
    assert_eq!(last_reading(&closed), Some(Reading::Closed));
    let told: Vec<_> = kept(&fixture, &everything(10))
        .into_iter()
        .map(|entry| entry.change)
        .collect();
    assert_eq!(
        told,
        [
            Change::Reading(Reading::Closed),
            Change::Reading(Reading::Open)
        ]
    );
}

#[test]
fn a_sensor_can_be_announced_with_its_reading() {
    let fixture = fixture();

    let open = fixture.home.announce(front_door(Some(Reading::Open)));

    assert_eq!(last_reading(&open.unwrap()), Some(Reading::Open));
    let device = DeviceId::new("front-door");
    assert_eq!(events_of(&fixture), [Event::Appeared { device }]);
}

#[test]
fn a_device_announced_with_another_sense_is_a_new_sensor() {
    let fixture = fixture();
    let mut motion = front_door(Some(Reading::Motion));
    motion.kind = Announced::Sensor {
        sense: Sense::Motion,
        reading: Some(Reading::Motion),
    };
    fixture.home.announce(front_door(None)).unwrap();

    let device = fixture.home.announce(motion).unwrap();

    assert_eq!(last_reading(&device), Some(Reading::Motion));
}

#[test]
fn recording_a_reading_tells_whether_it_changed() {
    let fixture = fixture();
    let id = DeviceId::new("front-door");
    fixture.home.announce(front_door(None)).unwrap();

    let told = |reading| fixture.home.record_reading(&id, reading);

    assert_eq!(told(Reading::Open), Ok(true));
    assert_eq!(told(Reading::Open), Ok(false));
    assert_eq!(told(Reading::Closed), Ok(true));
    assert!(matches!(
        told(Reading::Motion),
        Err(Error::NotSupported { .. })
    ));
}

#[test]
fn an_automation_expects_only_what_its_sensor_reports() {
    let fixture = fixture();
    fixture.home.announce(front_door(None)).unwrap();
    let expecting = |reading| {
        let sensor = DeviceId::new("front-door");
        let trigger = Trigger::Sensor { sensor, reading };
        timed(trigger, "kitchen", CommandRequest::TurnOn)
    };

    let refused = fixture.home.add_automation(expecting(Reading::Motion));

    assert_eq!(
        refused.unwrap_err().to_string(),
        "Front door does not report this"
    );
    assert!(
        fixture
            .home
            .add_automation(expecting(Reading::Open))
            .is_ok()
    );
}

fn degrees(value: f64) -> Level {
    Level::new(Measure::Temperature, value).unwrap()
}

fn battery(value: f64) -> Level {
    Level::new(Measure::Battery, value).unwrap()
}

fn bedroom(levels: &[(Measure, Option<Level>)]) -> Announcement {
    Announcement {
        id: DeviceId::new("bedroom"),
        name: "Bedroom".into(),
        kind: Announced::Climate,
        levels: levels.iter().copied().collect(),
    }
}

#[test]
fn an_announced_device_keeps_the_levels_the_home_knows() {
    let fixture = fixture();
    let id = DeviceId::new("bedroom");
    let unknown = bedroom(&[(Measure::Temperature, None), (Measure::Battery, None)]);
    let appeared = Event::Appeared { device: id.clone() };
    fixture.home.announce(unknown.clone()).unwrap();
    assert_eq!(events_of(&fixture), std::slice::from_ref(&appeared));
    fixture
        .home
        .record_levels(&id, vec![degrees(21.5)])
        .unwrap();

    let again = fixture.home.announce(unknown).unwrap();

    assert_eq!(again.level(Measure::Temperature), Some(degrees(21.5)));
    assert_eq!(again.kind(), Kind::Climate);
    assert_eq!(events_of(&fixture).len(), 2);
    let known = bedroom(&[(Measure::Temperature, Some(degrees(19.0)))]);
    let known = fixture.home.announce(known).unwrap();
    assert_eq!(known.level(Measure::Temperature), Some(degrees(19.0)));
    assert!(!known.measures(Measure::Battery));
    let events = events_of(&fixture);
    assert_eq!(events[2], appeared);
    assert!(matches!(events[3], Event::Measured { .. }));
    assert_eq!(events.len(), 4);
}

#[test]
fn recording_levels_tells_which_ones_moved() {
    let fixture = fixture();
    let id = DeviceId::new("bedroom");
    let known = [(Measure::Temperature, None), (Measure::Battery, None)];
    fixture.home.announce(bedroom(&known)).unwrap();
    let told = |levels| fixture.home.record_levels(&id, levels);
    let moves = |levels| -> Vec<_> {
        let moves = told(levels).unwrap();
        assert!(moves.iter().all(|moved| moved.device == id));
        moves
            .iter()
            .map(|moved| (moved.from.last, moved.to.last))
            .collect()
    };

    assert_eq!(told(vec![degrees(20.0), battery(90.0)]), Ok(vec![]));
    let before = events_of(&fixture).len();
    assert_eq!(told(vec![degrees(20.0), battery(90.0)]), Ok(vec![]));
    assert_eq!(events_of(&fixture).len(), before);
    assert_eq!(
        moves(vec![degrees(20.5), battery(90.0)]),
        [(degrees(20.0), degrees(20.5))]
    );
    assert_eq!(
        moves(vec![degrees(22.0), battery(80.0)]),
        [
            (degrees(20.5), degrees(22.0)),
            (battery(90.0), battery(80.0))
        ]
    );
    let humidity = Level::new(Measure::Humidity, 50.0).unwrap();
    let refused = told(vec![humidity]);
    assert!(matches!(refused, Err(Error::NotSupported { .. })));
    let told: Vec<_> = kept(&fixture, &everything(10))
        .into_iter()
        .map(|entry| entry.change)
        .collect();
    assert_eq!(
        told,
        [battery(80.0), degrees(22.0), battery(90.0), degrees(20.0)].map(Change::Level)
    );
}

#[test]
fn an_automation_runs_when_a_level_crosses_its_threshold() {
    let fixture = fixture();
    let device = DeviceId::new("bedroom");
    let measured = [(Measure::Temperature, None)];
    fixture.home.announce(bedroom(&measured)).unwrap();
    let trigger = Trigger::Level {
        device: device.clone(),
        crossing: Crossing::Above,
        threshold: degrees(25.0),
    };
    let automation = timed(trigger, "kitchen", CommandRequest::TurnOn);
    fixture.home.add_automation(automation).unwrap();
    let moved = |from, to| Moved {
        device: device.clone(),
        from: Measured::first(degrees(from)),
        to: Measured::first(degrees(to)),
    };

    assert_eq!(
        run(fixture.home.run_crossed_automations(&moved(20.0, 25.0))),
        []
    );
    assert!(sent_by(&fixture).is_empty());
    assert_eq!(
        run(fixture.home.run_crossed_automations(&moved(25.0, 26.0))),
        []
    );
    let kitchen_on = (DeviceId::new("kitchen"), Command::TurnOn);
    assert_eq!(sent_by(&fixture), [kitchen_on]);
}

#[test]
fn an_automation_runs_once_a_reading_has_lasted() {
    let fixture = fixture();
    fixture
        .home
        .announce(front_door(Some(Reading::Open)))
        .unwrap();
    let door = DeviceId::new("front-door");
    let Kind::Sensor {
        last: Some(last), ..
    } = fixture.home.devices.find(&door).unwrap().unwrap().kind()
    else {
        panic!("the door is open");
    };
    let trigger = Trigger::Lasting {
        sensor: door,
        reading: Reading::Open,
        lasting: Lasting::new(5).unwrap(),
    };
    let automation = timed(trigger, "kitchen", CommandRequest::TurnOn);
    fixture.home.add_automation(automation).unwrap();
    let after = |minutes: u64| last.at + Duration::from_secs(minutes * 60);

    run(fixture.home.run_due_automations(after(3)));
    assert!(sent_by(&fixture).is_empty());
    for minutes in 4..9 {
        run(fixture.home.run_due_automations(after(minutes)));
    }

    let kitchen_on = (DeviceId::new("kitchen"), Command::TurnOn);
    assert_eq!(sent_by(&fixture), [kitchen_on]);
}

#[derive(Default)]
struct Phone {
    received: Mutex<Vec<(String, String)>>,
    off: bool,
}

struct SlowPhone;

impl Alerts for SlowPhone {
    fn send<'a>(&'a self, _: &'a str, _: &'a str) -> BoxFuture<'a, Result<(), AlertFailed>> {
        Box::pin(std::future::pending())
    }
}

impl Alerts for Phone {
    fn send<'a>(
        &'a self,
        title: &'a str,
        message: &'a str,
    ) -> BoxFuture<'a, Result<(), AlertFailed>> {
        let received = (title.to_owned(), message.to_owned());
        self.received.lock().unwrap().push(received);
        let sent = if self.off {
            Err(AlertFailed("the phone is off".into()))
        } else {
            Ok(())
        };
        Box::pin(std::future::ready(sent))
    }
}

fn fixture_with_phone(off: bool) -> (Fixture, Arc<Phone>) {
    let phone = Arc::new(Phone {
        off,
        ..Phone::default()
    });
    let mut fixture = fixture();
    fixture.home = fixture.home.with_alerts(Some(phone.clone()));
    (fixture, phone)
}

fn alerting(message: &str) -> Automation {
    let mut automation = timed(at(7, 0), "kitchen", CommandRequest::TurnOn);
    automation.action.alert = AlertText::new(message).ok();
    automation
}

#[test]
fn an_automation_sends_its_alert_under_its_name_after_its_command() {
    let (fixture, phone) = fixture_with_phone(false);
    let automation = alerting("Good morning");
    fixture.home.add_automation(automation.clone()).unwrap();

    assert_eq!(run(fixture.home.run_due_automations(utc(7, 0))), []);

    let received = (automation.name().to_owned(), "Good morning".to_owned());
    assert_eq!(*phone.received.lock().unwrap(), [received]);
    let kitchen_on = (DeviceId::new("kitchen"), Command::TurnOn);
    assert_eq!(sent_by(&fixture), [kitchen_on]);
}

#[test]
fn an_alert_that_is_slow_to_send_delays_no_light() {
    let mut fixture = fixture();
    fixture.home = fixture.home.with_alerts(Some(Arc::new(SlowPhone)));
    fixture.home.add_automation(alerting("Hello")).unwrap();
    let dim = CommandRequest::SetBrightness { percent: 40 };
    let next = timed(at(7, 0), "living-room", dim);
    fixture.home.add_automation(next).unwrap();

    let running = std::pin::pin!(fixture.home.run_due_automations(utc(7, 0)));
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    assert!(running.poll(&mut context).is_pending());

    assert_eq!(sent_by(&fixture).len(), 2);
}

#[test]
fn an_alert_that_is_not_sent_is_reported_and_the_light_still_turns_on() {
    let (fixture, _phone) = fixture_with_phone(true);
    fixture.home.add_automation(alerting("Hello")).unwrap();

    let failures = run(fixture.home.run_due_automations(utc(7, 0)));

    assert_eq!(failures, [Error::AlertFailed("the phone is off".into())]);
    assert_eq!(
        failures[0].to_string(),
        "The alert was not sent: the phone is off"
    );
    assert_eq!(sent_by(&fixture).len(), 1);
}

#[test]
fn a_home_without_alerts_refuses_them() {
    let fixture = fixture();
    assert!(!fixture.home.can_send_alerts());
    let refused = fixture.home.add_automation(alerting("Hello"));
    assert_eq!(refused, Err(Error::NoAlerts));
    assert_eq!(run(fixture.home.send_test_alert()), Err(Error::NoAlerts));
    assert_eq!(
        Error::NoAlerts.to_string(),
        "Set HOME_PLATFORM_ALERTS to send alerts"
    );

    let (fixture, phone) = fixture_with_phone(false);
    assert!(fixture.home.can_send_alerts());
    assert_eq!(run(fixture.home.send_test_alert()), Ok(()));
    let received = ("Home".into(), "Alerts from the home work".into());
    assert_eq!(*phone.received.lock().unwrap(), [received]);
}
