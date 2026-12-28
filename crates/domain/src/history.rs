use crate::{AutomationId, ButtonName, DeviceId, Event, Level, Press, Reading, Setting};
use std::{
    fmt,
    time::{Duration, SystemTime},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cause {
    Dashboard,
    Automation { id: AutomationId, name: String },
    Device,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Setting(Setting),
    Press(Press, Option<ButtonName>),
    Reading(Reading),
    Level(Level),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub device: DeviceId,
    pub at: SystemTime,
    pub change: Change,
    pub cause: Cause,
}

impl Entry {
    pub fn of(event: &Event, cause: Cause) -> Option<Self> {
        let (device, at, change) = match event {
            Event::StateChanged { device, state } => {
                (device, state.reported_at, Change::Setting(state.value))
            }
            Event::Pressed { device, pressed } => (
                device,
                pressed.at,
                Change::Press(pressed.press, pressed.which.clone()),
            ),
            Event::Sensed { device, sensed } => {
                (device, sensed.at, Change::Reading(sensed.reading))
            }
            Event::Measured {
                device,
                level,
                at,
                notable: true,
            } => (device, *at, Change::Level(*level)),
            _ => return None,
        };
        Some(Self {
            device: device.clone(),
            at,
            change,
            cause,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Retention(u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidRetention;

impl fmt::Display for InvalidRetention {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("History must be kept between 1 and 3650 days")
    }
}

impl std::error::Error for InvalidRetention {}

impl Retention {
    pub const DEFAULT: Self = Self(30);

    pub fn new(days: u16) -> Result<Self, InvalidRetention> {
        if (1..=3650).contains(&days) {
            Ok(Self(days))
        } else {
            Err(InvalidRetention)
        }
    }

    pub fn days(self) -> u16 {
        self.0
    }

    pub fn oldest_kept(self, now: SystemTime) -> SystemTime {
        let kept = Duration::from_secs(u64::from(self.0) * 24 * 60 * 60);
        now - kept
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Brightness, LightValue, Measure, OnOff, Pressed, Reading, SceneId, Sensed, State};

    const DAY: Duration = Duration::from_secs(24 * 60 * 60);

    fn at(seconds: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
    }

    #[test]
    fn only_a_notable_level_makes_an_entry() {
        let device = DeviceId::new("bedroom");
        let level = Level::new(Measure::Temperature, 21.5).unwrap();
        let entry = |notable| {
            let event = Event::Measured {
                device: device.clone(),
                level,
                at: at(100),
                notable,
            };
            Entry::of(&event, Cause::Device)
        };

        assert_eq!(entry(false), None);
        assert_eq!(
            entry(true),
            Some(Entry {
                device: device.clone(),
                at: at(100),
                change: Change::Level(level),
                cause: Cause::Device,
            })
        );
    }

    #[test]
    fn a_reading_makes_an_entry() {
        let device = DeviceId::new("front-door");
        let sensed = Sensed {
            reading: Reading::Open,
            at: at(100),
        };
        let event = Event::Sensed {
            device: device.clone(),
            sensed,
        };

        assert_eq!(
            Entry::of(&event, Cause::Device),
            Some(Entry {
                device,
                at: at(100),
                change: Change::Reading(Reading::Open),
                cause: Cause::Device,
            })
        );
    }

    #[test]
    fn a_light_that_changed_and_a_press_make_entries_with_their_cause() {
        let value = Setting::Light(LightValue {
            on_off: OnOff::On,
            brightness: Some(Brightness::new(40).unwrap()),
            white: None,
        });
        let kitchen = DeviceId::new("kitchen");
        let changed = Event::StateChanged {
            device: kitchen.clone(),
            state: State {
                value,
                reported_at: at(100),
            },
        };
        let by_automation = Cause::Automation {
            id: AutomationId::new(3),
            name: "Night light".to_owned(),
        };
        assert_eq!(
            Entry::of(&changed, by_automation.clone()),
            Some(Entry {
                device: kitchen,
                at: at(100),
                change: Change::Setting(value),
                cause: by_automation,
            })
        );

        let button = DeviceId::new("hall-button");
        let pressed = Event::Pressed {
            device: button.clone(),
            pressed: Pressed {
                press: Press::Long,
                which: ButtonName::new("On").ok(),
                at: at(200),
            },
        };
        assert_eq!(
            Entry::of(&pressed, Cause::Device),
            Some(Entry {
                device: button,
                at: at(200),
                change: Change::Press(Press::Long, ButtonName::new("On").ok()),
                cause: Cause::Device,
            })
        );
    }

    #[test]
    fn what_happens_to_names_automations_and_the_place_is_not_an_entry() {
        let others = [
            Event::Renamed {
                device: DeviceId::new("kitchen"),
                name: "Cooking".to_owned(),
            },
            Event::Moved {
                device: DeviceId::new("kitchen"),
                room: Some("Ground floor".to_owned()),
            },
            Event::AutomationSaved {
                id: AutomationId::new(1),
            },
            Event::AutomationRemoved {
                id: AutomationId::new(1),
            },
            Event::SceneSaved {
                id: SceneId::new(1),
            },
            Event::SceneRemoved {
                id: SceneId::new(1),
            },
            Event::PlaceChanged,
            Event::Appeared {
                device: DeviceId::new("porch"),
            },
        ];
        for event in others {
            assert_eq!(Entry::of(&event, Cause::Dashboard), None);
        }
    }

    #[test]
    fn history_is_kept_for_its_number_of_days() {
        let now = at(100 * DAY.as_secs());
        assert_eq!(Retention::DEFAULT.oldest_kept(now), now - 30 * DAY);
        assert_eq!(Retention::new(1).unwrap().oldest_kept(now), now - DAY);
        assert_eq!(Retention::DEFAULT.days(), 30);
        assert_eq!(Retention::new(7).unwrap().days(), 7);
        assert_eq!(
            Retention::new(3650).unwrap().oldest_kept(now),
            now - 3650 * DAY
        );
    }

    #[test]
    fn history_is_kept_between_1_and_3650_days() {
        assert_eq!(Retention::new(0), Err(InvalidRetention));
        assert_eq!(Retention::new(3651), Err(InvalidRetention));
        assert_eq!(
            InvalidRetention.to_string(),
            "History must be kept between 1 and 3650 days"
        );
    }
}
