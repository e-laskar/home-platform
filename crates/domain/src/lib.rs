//! Business rules. No I/O and no dependency on other project crates.

mod access;
mod automation;
mod backup;
mod button;
mod command;
mod condition;
mod device;
mod event;
mod history;
mod level;
mod light;
mod scene;
mod sensor;
mod setting;
mod sun;
mod time;
mod weather;

pub use access::{InvalidPassword, Password, SESSION_LIFETIME, session_is_open};
pub use automation::{
    Action, AlertText, Automation, AutomationId, AutomationRefusal, InvalidAlert, Trigger,
};
pub use backup::{BackupName, KEPT_BACKUPS, backups_to_forget, is_backup_time};
pub use button::{ButtonName, Press, Pressed};
pub use command::{Command, CommandRequest, Refusal};
pub use condition::{Condition, Days, InvalidWindow, NoDays, TimeWindow};
pub use device::{Device, DeviceId, InvalidName, Kind, Levels, State, checked_name};
pub use event::Event;
pub use history::{Cause, Change, Entry, InvalidRetention, Retention};
pub use level::{Crossing, InvalidLevel, Level, Measure, Measured, Moved};
pub use light::{
    Brightness, ColorTemperature, InvalidBrightness, InvalidColorTemperature, InvalidWhiteTones,
    LightValue, OnOff, White, WhiteTones,
};
pub use scene::{Scene, SceneId, SceneRefusal, SceneStep};
pub use sensor::{InvalidLasting, Lasting, Reading, Sense, Sensed};
pub use setting::{
    CoverValue, InvalidPosition, InvalidTarget, Position, Setting, Target, tenths_of,
};
pub use sun::{
    InvalidLocation, InvalidOffset, Location, SunEvent, SunOffset, sun_time_in_utc_minutes,
};
pub use time::{Date, InvalidDate, InvalidTime, LocalMoment, TimeOfDay, Weekday};
pub use weather::{Conditions, DayForecast, HourForecast, Sky, Weather};
