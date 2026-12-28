use crate::{CommandRequest, Device, DeviceId, InvalidName, Refusal, checked_name};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SceneId(u64);

impl SceneId {
    pub fn new(id: u64) -> Self {
        Self(id)
    }

    pub fn value(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneStep {
    pub device: DeviceId,
    pub command: CommandRequest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scene {
    name: String,
    steps: Vec<SceneStep>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SceneRefusal {
    NoDevice,
    Unknown(DeviceId),
    Twice(DeviceId),
    Command(DeviceId, Refusal),
}

impl Scene {
    pub fn new(name: &str, steps: Vec<SceneStep>) -> Result<Self, InvalidName> {
        let name = checked_name(name)?.to_owned();
        Ok(Self { name, steps })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn steps(&self) -> &[SceneStep] {
        &self.steps
    }

    pub fn check(&self, devices: &[Device]) -> Result<(), SceneRefusal> {
        if self.steps.is_empty() {
            return Err(SceneRefusal::NoDevice);
        }
        for (position, SceneStep { device, command }) in self.steps.iter().enumerate() {
            if self.steps[..position]
                .iter()
                .any(|step| step.device == *device)
            {
                return Err(SceneRefusal::Twice(device.clone()));
            }
            let known = devices
                .iter()
                .find(|known| known.id() == device)
                .ok_or_else(|| SceneRefusal::Unknown(device.clone()))?;
            // A scene always sets the same thing.
            if command.is_a_step() {
                return Err(SceneRefusal::Command(device.clone(), Refusal::NotSupported));
            }
            known
                .command_for(*command)
                .map_err(|refusal| SceneRefusal::Command(device.clone(), refusal))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LightValue, OnOff, Setting, State};
    use std::time::SystemTime;

    fn step(device: &str, command: CommandRequest) -> SceneStep {
        let device = DeviceId::new(device);
        SceneStep { device, command }
    }

    fn lights() -> Vec<Device> {
        let light = |id| {
            let value = Setting::Light(LightValue {
                on_off: OnOff::Off,
                brightness: None,
                white: None,
            });
            let reported_at = SystemTime::UNIX_EPOCH;
            Device::controlled(DeviceId::new(id), id, State { value, reported_at })
        };
        vec![light("kitchen"), light("porch")]
    }

    #[test]
    fn a_scene_is_named_like_a_device() {
        let steps = vec![step("kitchen", CommandRequest::TurnOn)];
        let evening = Scene::new(" Evening ", steps.clone()).unwrap();
        assert_eq!(evening.name(), "Evening");
        assert_eq!(evening.steps(), steps);
        assert_eq!(Scene::new(" ", steps), Err(InvalidName));
        assert_eq!(SceneId::new(3).value(), 3);
    }

    #[test]
    fn a_scene_sets_each_of_its_devices_once_to_something_it_can_do() {
        let on = CommandRequest::TurnOn;
        let off = CommandRequest::TurnOff;
        let kitchen = DeviceId::new("kitchen");
        let not_supported = SceneRefusal::Command(kitchen.clone(), Refusal::NotSupported);
        for (steps, expected) in [
            (vec![step("kitchen", on), step("porch", off)], Ok(())),
            (vec![], Err(SceneRefusal::NoDevice)),
            (
                vec![step("kitchen", on), step("porch", on), step("kitchen", off)],
                Err(SceneRefusal::Twice(kitchen)),
            ),
            (
                vec![step("attic", on)],
                Err(SceneRefusal::Unknown(DeviceId::new("attic"))),
            ),
            (
                vec![step("kitchen", CommandRequest::Open)],
                Err(not_supported),
            ),
        ] {
            let scene = Scene::new("Evening", steps).unwrap();
            assert_eq!(scene.check(&lights()), expected);
        }
    }

    #[test]
    fn a_scene_does_not_brighten_or_dim_by_steps() {
        let value = Setting::Light(LightValue {
            on_off: OnOff::On,
            brightness: crate::Brightness::new(40).ok(),
            white: None,
        });
        let reported_at = SystemTime::UNIX_EPOCH;
        let porch = DeviceId::new("porch");
        let light = Device::controlled(porch.clone(), "Porch", State { value, reported_at });
        for command in [
            CommandRequest::Brighten { percent: 20 },
            CommandRequest::Dim { percent: 20 },
        ] {
            let scene = Scene::new("Evening", vec![step("porch", command)]).unwrap();
            assert_eq!(
                scene.check(std::slice::from_ref(&light)),
                Err(SceneRefusal::Command(porch.clone(), Refusal::NotSupported))
            );
        }
    }
}
