use super::*;

fn with_rooms() -> Fixture {
    let fixture = fixture();
    for (device, room) in [
        ("attic", "Upstairs"),
        ("hall-button", "Downstairs"),
        ("kitchen", "Downstairs"),
        ("living-room", "Downstairs"),
    ] {
        let id = DeviceId::new(device);
        fixture.home.move_to_room(&id, Some(room)).unwrap();
    }
    fixture
}

#[test]
fn the_lights_of_a_room_are_turned_on_and_off_and_no_other() {
    let fixture = with_rooms();
    let lit = || {
        let devices = fixture.home.devices().unwrap().into_iter();
        let on = devices.filter(|device| device.on_off() == Some(OnOff::On));
        on.map(|device| device.name().to_owned())
            .collect::<Vec<_>>()
    };

    let failures = run(fixture
        .home
        .light_room("Downstairs", OnOff::On, &Cause::Dashboard));
    assert_eq!(failures, []);
    assert_eq!(lit(), ["Kitchen", "Living room"]);

    let failures = run(fixture
        .home
        .light_room("Downstairs", OnOff::Off, &Cause::Dashboard));
    assert_eq!(failures, []);
    assert!(lit().is_empty());
}

#[test]
fn a_light_that_does_not_respond_does_not_keep_the_others_off() {
    let fixture = with_rooms();
    let kitchen = DeviceId::new("kitchen");
    fixture
        .home
        .move_to_room(&kitchen, Some("Upstairs"))
        .unwrap();

    let failures = run(fixture
        .home
        .light_room("Upstairs", OnOff::On, &Cause::Dashboard));

    let silent = Error::DidNotRespond {
        name: "Attic".into(),
    };
    assert_eq!(failures, [silent]);
    let sent = ["attic", "kitchen"].map(|id| (DeviceId::new(id), Command::TurnOn));
    assert_eq!(sent_by(&fixture), sent);
    let kitchen = fixture.home.find(&kitchen).unwrap();
    assert_eq!(kitchen.on_off(), Some(OnOff::On));
}

#[test]
fn a_room_without_lights_is_told() {
    let fixture = with_rooms();
    let failures = run(fixture
        .home
        .light_room("Cellar", OnOff::On, &Cause::Dashboard));
    assert_eq!(failures[0].to_string(), "There is no light in Cellar");
    assert_eq!(failures.len(), 1);
}
