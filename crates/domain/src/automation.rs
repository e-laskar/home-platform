use crate::{
    CommandRequest, Device, DeviceId, InvalidName, Kind, Press, Refusal, device::checked_name,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AutomationId(u64);

impl AutomationId {
    pub fn new(id: u64) -> Self {
        Self(id)
    }

    pub fn value(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trigger {
    pub button: DeviceId,
    pub press: Press,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    pub device: DeviceId,
    pub command: CommandRequest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Automation {
    name: String,
    pub trigger: Trigger,
    pub action: Action,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutomationRefusal {
    NotAButton,
    Command(Refusal),
}

impl Automation {
    pub fn new(name: &str, trigger: Trigger, action: Action) -> Result<Self, InvalidName> {
        let name = checked_name(name)?.to_owned();
        Ok(Self {
            name,
            trigger,
            action,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn is_triggered_by(&self, button: &DeviceId, press: Press) -> bool {
        self.trigger.button == *button && self.trigger.press == press
    }

    pub fn check(&self, button: &Device, light: &Device) -> Result<(), AutomationRefusal> {
        let Kind::Button(_) = button.kind() else {
            return Err(AutomationRefusal::NotAButton);
        };
        light
            .command_for(self.action.command)
            .map(|_| ())
            .map_err(AutomationRefusal::Command)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{InvalidBrightness, InvalidName, LightValue, OnOff, State};
    use std::time::SystemTime;

    fn hall_button() -> Device {
        Device::button(DeviceId::new("hall-button"), "Hall button", None)
    }

    fn light(id: &str, brightness: Option<i64>) -> Device {
        let value = LightValue {
            on_off: OnOff::Off,
            brightness: brightness.map(|percent| crate::Brightness::new(percent).unwrap()),
        };
        let reported_at = SystemTime::UNIX_EPOCH;
        Device::light(DeviceId::new(id), id, State { value, reported_at })
    }

    fn trigger(press: Press) -> Trigger {
        Trigger {
            button: DeviceId::new("hall-button"),
            press,
        }
    }

    fn turn_on_kitchen() -> Action {
        Action {
            device: DeviceId::new("kitchen"),
            command: CommandRequest::TurnOn,
        }
    }

    fn automation(press: Press, command: CommandRequest) -> Automation {
        let action = Action {
            command,
            ..turn_on_kitchen()
        };
        Automation::new("Hall light", trigger(press), action).unwrap()
    }

    #[test]
    fn its_name_has_between_1_and_40_characters_without_surrounding_spaces() {
        let named = |name: &str| Automation::new(name, trigger(Press::Short), turn_on_kitchen());

        assert_eq!(named("  Night light ").unwrap().name(), "Night light");
        let forty = "é".repeat(40);
        assert_eq!(named(&forty).unwrap().name(), forty);
        for refused in ["", "   ", &"é".repeat(41)] {
            assert_eq!(named(refused), Err(InvalidName));
        }
    }

    #[test]
    fn only_its_button_and_press_trigger_it() {
        let automation = automation(Press::Double, CommandRequest::TurnOn);
        let hall = DeviceId::new("hall-button");

        assert!(automation.is_triggered_by(&hall, Press::Double));
        assert!(!automation.is_triggered_by(&hall, Press::Short));
        assert!(!automation.is_triggered_by(&DeviceId::new("porch-button"), Press::Double));
    }

    #[test]
    fn it_needs_a_button_and_a_light_that_takes_the_command() {
        let turn_on = automation(Press::Short, CommandRequest::TurnOn);
        let dim = |percent| automation(Press::Short, CommandRequest::SetBrightness { percent });

        assert_eq!(
            turn_on.check(&hall_button(), &light("kitchen", None)),
            Ok(())
        );
        assert_eq!(
            dim(40).check(&hall_button(), &light("kitchen", Some(100))),
            Ok(())
        );
        assert_eq!(
            turn_on.check(&light("attic", None), &light("kitchen", None)),
            Err(AutomationRefusal::NotAButton)
        );
        assert_eq!(
            dim(40).check(&hall_button(), &light("kitchen", None)),
            Err(AutomationRefusal::Command(Refusal::NotSupported))
        );
        assert_eq!(
            dim(150).check(&hall_button(), &light("kitchen", Some(100))),
            Err(AutomationRefusal::Command(Refusal::InvalidBrightness(
                InvalidBrightness
            )))
        );
        assert_eq!(
            turn_on.check(&hall_button(), &hall_button()),
            Err(AutomationRefusal::Command(Refusal::NotSupported))
        );
    }
}
