use super::*;
use domain::{Command, CommandRequest, OnOff};

fn step(device: &str, command: CommandRequest) -> SceneStep {
    let device = DeviceId::new(device);
    SceneStep { device, command }
}

fn scene(steps: Vec<SceneStep>) -> Scene {
    Scene::new("Evening", steps).unwrap()
}

fn evening() -> Scene {
    scene(vec![
        step("attic", CommandRequest::TurnOn),
        step("kitchen", CommandRequest::TurnOn),
    ])
}

fn applying(id: SceneId) -> Automation {
    let mut automation = when(
        "hall-button",
        Press::Short,
        "kitchen",
        CommandRequest::TurnOn,
    );
    automation.action.devices.clear();
    automation.action.scene = Some(id);
    automation
}

#[test]
fn scenes_are_stored_and_published() {
    let fixture = fixture();
    let home = &fixture.home;

    let (id, added) = home.add_scene(evening()).unwrap();
    assert_eq!(added, evening());
    assert_eq!(home.scenes(), Ok(vec![(id, evening())]));

    let night = scene(vec![step("kitchen", CommandRequest::TurnOff)]);
    assert_eq!(
        home.change_scene(id, night.clone()),
        Ok((id, night.clone()))
    );
    assert_eq!(home.scenes(), Ok(vec![(id, night)]));

    assert_eq!(home.remove_scene(id), Ok(()));
    assert_eq!(home.scenes(), Ok(vec![]));
    let saved = Event::SceneSaved { id };
    let removed = Event::SceneRemoved { id };
    assert_eq!(events_of(&fixture), [saved.clone(), saved, removed]);
}

#[test]
fn an_unknown_scene_is_neither_changed_removed_nor_applied() {
    let fixture = fixture();
    let unknown = SceneId::new(9);
    let refused = Error::UnknownScene(unknown);
    assert_eq!(refused.to_string(), "Unknown scene 9");

    let home = &fixture.home;
    assert_eq!(home.change_scene(unknown, evening()), Err(refused.clone()));
    assert_eq!(home.remove_scene(unknown), Err(refused.clone()));
    let applied = run(home.apply_scene(unknown, &Cause::Dashboard));
    assert_eq!(applied, vec![refused.clone()]);
    assert_eq!(home.add_automation(applying(unknown)), Err(refused));
    assert!(events_of(&fixture).is_empty());
}

#[test]
fn a_scene_that_cannot_work_is_refused_with_its_reason() {
    let fixture = fixture();
    let (id, _) = fixture.home.add_scene(evening()).unwrap();
    let on = CommandRequest::TurnOn;
    for (steps, reason) in [
        (vec![], "A scene needs a device"),
        (vec![step("cellar", on)], "Unknown device cellar"),
        (
            vec![step("kitchen", on), step("kitchen", on)],
            "Kitchen is in this scene twice",
        ),
        (
            vec![step("hall-button", on)],
            "Hall button does not support this command",
        ),
        (
            vec![step(
                "living-room",
                CommandRequest::SetBrightness { percent: 0 },
            )],
            "Brightness must be between 1% and 100%",
        ),
    ] {
        let added = fixture.home.add_scene(scene(steps.clone()));
        assert_eq!(added.unwrap_err().to_string(), reason);
        let changed = fixture.home.change_scene(id, scene(steps));
        assert_eq!(changed.unwrap_err().to_string(), reason);
    }
    assert_eq!(fixture.home.scenes(), Ok(vec![(id, evening())]));
}

#[test]
fn applying_a_scene_goes_on_past_a_device_that_does_not_respond() {
    let fixture = fixture();
    let (id, _) = fixture.home.add_scene(evening()).unwrap();

    let failures = run(fixture.home.apply_scene(id, &Cause::Dashboard));

    let silent = Error::DidNotRespond {
        name: "Attic".into(),
    };
    assert_eq!(failures, [silent]);
    let sent = ["attic", "kitchen"].map(|id| (DeviceId::new(id), Command::TurnOn));
    assert_eq!(sent_by(&fixture), sent);
    let kitchen = fixture.home.find(&DeviceId::new("kitchen")).unwrap();
    assert_eq!(kitchen.on_off(), Some(OnOff::On));
}

#[test]
fn an_automation_applies_its_scene_and_is_the_cause_of_what_it_changes() {
    let fixture = fixture();
    let (scene, _) = fixture.home.add_scene(evening()).unwrap();
    let (id, automation) = fixture.home.add_automation(applying(scene)).unwrap();

    let failures = run(fixture
        .home
        .run_automations(&hall_button_gets(Press::Short)));

    assert_eq!(failures.len(), 1);
    assert_eq!(sent_by(&fixture).len(), 2);
    let cause = Cause::Automation {
        id,
        name: automation.name().to_owned(),
    };
    let everything = HistoryQuery {
        device: None,
        before: None,
        limit: 10,
    };
    let kept = fixture.history.latest(&everything).unwrap();
    let causes: Vec<_> = kept.into_iter().map(|(_, entry)| entry.cause).collect();
    assert_eq!(causes, [cause]);
}

#[test]
fn a_scene_an_automation_applies_is_not_removed() {
    let fixture = fixture();
    let (used, _) = fixture.home.add_scene(evening()).unwrap();
    let (unused, _) = fixture.home.add_scene(evening()).unwrap();
    let (automation, _) = fixture.home.add_automation(applying(used)).unwrap();

    let refused = fixture.home.remove_scene(used).unwrap_err();
    assert_eq!(
        refused.to_string(),
        "The automation Hall light uses this scene"
    );
    assert_eq!(fixture.home.scenes().unwrap().len(), 2);
    assert_eq!(fixture.home.remove_scene(unused), Ok(()));

    fixture.home.remove_automation(automation).unwrap();
    assert_eq!(fixture.home.remove_scene(used), Ok(()));
}
