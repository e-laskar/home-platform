use crate::{
    conditions, failed, level_from, lock, measure_from, press_from, press_name,
    pressed_button_from, reading_from, reading_name, unknown, unreadable,
};
use application::ports::{AutomationRepository, StorageFailed};
use domain::{
    Action, AlertText, Automation, AutomationId, ButtonName, CommandRequest, Crossing, DeviceId,
    InvalidOffset, InvalidTime, Lasting, SceneId, SunEvent, SunOffset, TimeOfDay, Trigger,
};
use rusqlite::{Connection, Row, params, types::Type};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub struct SqliteAutomations(Arc<Mutex<Connection>>);

impl SqliteAutomations {
    pub(crate) fn sharing(connection: Arc<Mutex<Connection>>) -> Self {
        Self(connection)
    }
}

impl AutomationRepository for SqliteAutomations {
    fn all(&self) -> Result<Vec<(AutomationId, Automation)>, StorageFailed> {
        let connection = lock(&self.0);
        let mut conditions = conditions::load(&connection).map_err(failed)?;
        let mut triggers = load_triggers(&connection).map_err(failed)?;
        let mut lights = load_lights(&connection).map_err(failed)?;
        let mut statement = connection
            .prepare(
                "SELECT id, name, command, percent, alert, target, scene, kelvin FROM automations
                 ORDER BY id",
            )
            .map_err(failed)?;
        let rows = statement
            .query_map([], |row| {
                let id: i64 = row.get(0)?;
                let action = Action {
                    devices: lights.remove(&id).unwrap_or_default(),
                    command: command_from(
                        row,
                        &CommandPlaces {
                            name: 2,
                            percent: 3,
                            target: 5,
                            kelvin: 7,
                        },
                    )?,
                    alert: alert_from(row)?,
                    scene: row
                        .get::<_, Option<i64>>(6)?
                        .map(|id| SceneId::new(id as u64)),
                };
                let triggers = triggers.remove(&id).unwrap_or_default();
                let automation = Automation::new(&row.get::<_, String>(1)?, triggers, action)
                    .map_err(|invalid| {
                        rusqlite::Error::FromSqlConversionFailure(1, Type::Text, Box::new(invalid))
                    })?;
                let only_when = conditions.remove(&id).unwrap_or_default();
                Ok((
                    AutomationId::new(id as u64),
                    automation.only_when(only_when),
                ))
            })
            .map_err(failed)?;
        rows.map(|row| row.map_err(failed)).collect()
    }

    fn add(&self, automation: Automation) -> Result<AutomationId, StorageFailed> {
        let mut connection = lock(&self.0);
        let connection = connection.transaction().map_err(failed)?;
        let command = command_columns(automation.action.command);
        connection
            .execute(
                "INSERT INTO automations (name, command, percent, alert, target, scene, kelvin)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    automation.name(),
                    command.name,
                    command.percent,
                    alert_column(&automation),
                    command.target,
                    scene_column(&automation),
                    command.kelvin
                ],
            )
            .map_err(failed)?;
        let id = connection.last_insert_rowid();
        save_parts(&connection, id, &automation).map_err(failed)?;
        connection.commit().map_err(failed)?;
        Ok(AutomationId::new(id as u64))
    }

    fn replace(&self, id: AutomationId, automation: Automation) -> Result<bool, StorageFailed> {
        let command = command_columns(automation.action.command);
        let mut connection = lock(&self.0);
        let connection = connection.transaction().map_err(failed)?;
        let changed = connection
            .execute(
                "UPDATE automations SET name = ?2, command = ?3, percent = ?4, alert = ?5,
                                        target = ?6, scene = ?7, kelvin = ?8
                 WHERE id = ?1",
                params![
                    id.value() as i64,
                    automation.name(),
                    command.name,
                    command.percent,
                    alert_column(&automation),
                    command.target,
                    scene_column(&automation),
                    command.kelvin
                ],
            )
            .map_err(failed)?;
        if changed == 1 {
            save_parts(&connection, id.value() as i64, &automation).map_err(failed)?;
        }
        connection.commit().map_err(failed)?;
        Ok(changed == 1)
    }

    fn remove(&self, id: AutomationId) -> Result<bool, StorageFailed> {
        let mut connection = lock(&self.0);
        let connection = connection.transaction().map_err(failed)?;
        let id = id.value() as i64;
        let removed = connection
            .execute("DELETE FROM automations WHERE id = ?1", [id])
            .map_err(failed)?;
        forget_parts(&connection, id).map_err(failed)?;
        connection.commit().map_err(failed)?;
        Ok(removed == 1)
    }
}

fn forget_parts(connection: &Connection, automation: i64) -> rusqlite::Result<()> {
    connection.execute(
        "DELETE FROM automation_triggers WHERE automation = ?1",
        [automation],
    )?;
    connection.execute(
        "DELETE FROM automation_lights WHERE automation = ?1",
        [automation],
    )?;
    conditions::save(connection, automation, &[])
}

fn save_parts(
    connection: &Connection,
    automation: i64,
    saved: &Automation,
) -> rusqlite::Result<()> {
    forget_parts(connection, automation)?;
    for (position, trigger) in saved.triggers.iter().enumerate() {
        let columns = TriggerColumns::of(trigger);
        connection.execute(
            "INSERT INTO automation_triggers (automation, position, kind, button, press,
                                              at_minute, sun_event, offset_minutes,
                                              sensor, reading, measure, crossing, threshold,
                                              minutes, pressed_button)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                automation,
                position as i64,
                columns.kind,
                columns.button,
                columns.press,
                columns.at_minute,
                columns.sun_event,
                columns.offset_minutes,
                columns.sensor,
                columns.reading,
                columns.measure,
                columns.crossing,
                columns.threshold,
                columns.minutes,
                columns.pressed_button
            ],
        )?;
    }
    for (position, light) in saved.action.devices.iter().enumerate() {
        connection.execute(
            "INSERT INTO automation_lights (automation, position, device) VALUES (?1, ?2, ?3)",
            params![automation, position as i64, light.as_str()],
        )?;
    }
    conditions::save(connection, automation, &saved.conditions)
}

fn load_triggers(connection: &Connection) -> rusqlite::Result<HashMap<i64, Vec<Trigger>>> {
    let mut statement = connection.prepare(
        "SELECT automation, kind, button, press, at_minute, sun_event, offset_minutes,
                sensor, reading, measure, crossing, threshold, minutes, pressed_button
         FROM automation_triggers ORDER BY automation, position",
    )?;
    let mut triggers: HashMap<i64, Vec<Trigger>> = HashMap::new();
    for row in statement.query_map([], |row| Ok((row.get(0)?, trigger_from(row)?)))? {
        let (automation, trigger) = row?;
        triggers.entry(automation).or_default().push(trigger);
    }
    Ok(triggers)
}

fn load_lights(connection: &Connection) -> rusqlite::Result<HashMap<i64, Vec<DeviceId>>> {
    let mut statement = connection.prepare(
        "SELECT automation, device FROM automation_lights ORDER BY automation, position",
    )?;
    let mut lights: HashMap<i64, Vec<DeviceId>> = HashMap::new();
    for row in statement.query_map([], |row| {
        Ok((row.get(0)?, DeviceId::new(row.get::<_, String>(1)?)))
    })? {
        let (automation, light) = row?;
        lights.entry(automation).or_default().push(light);
    }
    Ok(lights)
}

#[derive(Default)]
struct TriggerColumns<'a> {
    kind: &'static str,
    button: Option<&'a str>,
    press: Option<&'static str>,
    at_minute: Option<u16>,
    sun_event: Option<&'static str>,
    offset_minutes: Option<i16>,
    sensor: Option<&'a str>,
    reading: Option<&'static str>,
    measure: Option<&'static str>,
    crossing: Option<&'static str>,
    threshold: Option<i16>,
    minutes: Option<u16>,
    pressed_button: Option<&'a str>,
}

impl<'a> TriggerColumns<'a> {
    fn of(trigger: &'a Trigger) -> Self {
        match trigger {
            Trigger::Press {
                button,
                which,
                press,
            } => Self {
                kind: "press",
                button: Some(button.as_str()),
                pressed_button: which.as_ref().map(ButtonName::as_str),
                press: Some(press_name(*press)),
                ..Self::default()
            },
            Trigger::Sensor { sensor, reading } => Self {
                kind: "sensor",
                sensor: Some(sensor.as_str()),
                reading: Some(reading_name(*reading)),
                ..Self::default()
            },
            Trigger::Lasting {
                sensor,
                reading,
                lasting,
            } => Self {
                kind: "lasting",
                sensor: Some(sensor.as_str()),
                reading: Some(reading_name(*reading)),
                minutes: Some(lasting.minutes()),
                ..Self::default()
            },
            Trigger::Level {
                device,
                crossing,
                threshold,
            } => Self {
                kind: "level",
                sensor: Some(device.as_str()),
                measure: Some(threshold.measure().name()),
                crossing: Some(crossing_name(*crossing)),
                threshold: Some(threshold.tenths()),
                ..Self::default()
            },
            Trigger::At(time) => Self {
                kind: "time",
                at_minute: Some(time.minutes_since_midnight()),
                ..Self::default()
            },
            Trigger::Sun { event, offset } => Self {
                kind: "sun",
                sun_event: Some(match event {
                    SunEvent::Sunrise => "sunrise",
                    SunEvent::Sunset => "sunset",
                }),
                offset_minutes: Some(offset.minutes()),
                ..Self::default()
            },
        }
    }
}

pub(crate) fn time_from_minute(column: usize, minute: i64) -> rusqlite::Result<TimeOfDay> {
    let hour = u8::try_from(minute / 60).map_err(|_| unreadable(column, InvalidTime))?;
    TimeOfDay::new(hour, (minute % 60) as u8).map_err(|invalid| unreadable(column, invalid))
}

pub(crate) fn crossing_name(crossing: Crossing) -> &'static str {
    match crossing {
        Crossing::Above => "above",
        Crossing::Below => "below",
    }
}

pub(crate) fn crossing_from(column: usize, name: &str) -> rusqlite::Result<Crossing> {
    match name {
        "above" => Ok(Crossing::Above),
        "below" => Ok(Crossing::Below),
        crossing => Err(unknown(column, "crossing", crossing)),
    }
}

fn trigger_from(row: &Row) -> rusqlite::Result<Trigger> {
    match row.get::<_, String>(1)?.as_str() {
        "press" => Ok(Trigger::Press {
            button: DeviceId::new(row.get::<_, String>(2)?),
            which: pressed_button_from(row, 13)?,
            press: press_from(3, &row.get::<_, String>(3)?)?,
        }),
        "sensor" => Ok(Trigger::Sensor {
            sensor: DeviceId::new(row.get::<_, String>(7)?),
            reading: reading_from(8, &row.get::<_, String>(8)?)?,
        }),
        "lasting" => Ok(Trigger::Lasting {
            sensor: DeviceId::new(row.get::<_, String>(7)?),
            reading: reading_from(8, &row.get::<_, String>(8)?)?,
            lasting: Lasting::new(row.get(12)?).map_err(|invalid| unreadable(12, invalid))?,
        }),
        "level" => {
            let measure = measure_from(9, &row.get::<_, String>(9)?)?;
            Ok(Trigger::Level {
                device: DeviceId::new(row.get::<_, String>(7)?),
                crossing: crossing_from(10, &row.get::<_, String>(10)?)?,
                threshold: level_from(11, measure, row.get(11)?)?,
            })
        }
        "time" => Ok(Trigger::At(time_from_minute(4, row.get(4)?)?)),
        "sun" => {
            let event = match row.get::<_, String>(5)?.as_str() {
                "sunrise" => SunEvent::Sunrise,
                "sunset" => SunEvent::Sunset,
                event => return Err(unknown(5, "sun event", event)),
            };
            let minutes: i64 = row.get(6)?;
            let offset = i16::try_from(minutes)
                .map_err(|_| InvalidOffset)
                .and_then(SunOffset::new)
                .map_err(|invalid| unreadable(6, invalid))?;
            Ok(Trigger::Sun { event, offset })
        }
        trigger => Err(unknown(1, "trigger", trigger)),
    }
}

fn scene_column(automation: &Automation) -> Option<i64> {
    automation.action.scene.map(|scene| scene.value() as i64)
}

fn alert_column(automation: &Automation) -> Option<&str> {
    automation.action.alert.as_ref().map(AlertText::as_str)
}

fn alert_from(row: &Row) -> rusqlite::Result<Option<AlertText>> {
    let Some(alert) = row.get::<_, Option<String>>(4)? else {
        return Ok(None);
    };
    AlertText::new(&alert).map(Some).map_err(|invalid| {
        rusqlite::Error::FromSqlConversionFailure(4, Type::Text, Box::new(invalid))
    })
}

/// The columns of a command: its name, a percentage, a target in tenths of a degree, kelvins.
pub(crate) struct CommandColumns {
    pub(crate) name: &'static str,
    pub(crate) percent: Option<i64>,
    pub(crate) target: Option<i64>,
    pub(crate) kelvin: Option<i64>,
}

pub(crate) fn command_columns(command: CommandRequest) -> CommandColumns {
    let named = |name| CommandColumns {
        name,
        percent: None,
        target: None,
        kelvin: None,
    };
    match command {
        CommandRequest::TurnOn => named("turn_on"),
        CommandRequest::TurnOff => named("turn_off"),
        CommandRequest::SetBrightness { percent } => CommandColumns {
            percent: Some(percent),
            ..named("set_brightness")
        },
        CommandRequest::Brighten { percent } => CommandColumns {
            percent: Some(percent),
            ..named("brighten")
        },
        CommandRequest::Dim { percent } => CommandColumns {
            percent: Some(percent),
            ..named("dim")
        },
        CommandRequest::Open => named("open"),
        CommandRequest::Close => named("close"),
        CommandRequest::Stop => named("stop"),
        CommandRequest::SetPosition { percent } => CommandColumns {
            percent: Some(percent),
            ..named("set_position")
        },
        CommandRequest::SetTarget { tenths } => CommandColumns {
            target: Some(tenths),
            ..named("set_target")
        },
        CommandRequest::SetColorTemperature { kelvin, percent } => CommandColumns {
            percent,
            kelvin: Some(kelvin),
            ..named("set_color_temperature")
        },
    }
}

/// Where the columns of a command are in a row.
pub(crate) struct CommandPlaces {
    pub(crate) name: usize,
    pub(crate) percent: usize,
    pub(crate) target: usize,
    pub(crate) kelvin: usize,
}

pub(crate) fn command_from(row: &Row, places: &CommandPlaces) -> rusqlite::Result<CommandRequest> {
    let CommandPlaces {
        name: command,
        percent,
        target,
        kelvin,
    } = *places;
    match row.get::<_, String>(command)?.as_str() {
        "turn_on" => Ok(CommandRequest::TurnOn),
        "turn_off" => Ok(CommandRequest::TurnOff),
        "set_brightness" => Ok(CommandRequest::SetBrightness {
            percent: row.get(percent)?,
        }),
        "brighten" => Ok(CommandRequest::Brighten {
            percent: row.get(percent)?,
        }),
        "dim" => Ok(CommandRequest::Dim {
            percent: row.get(percent)?,
        }),
        "open" => Ok(CommandRequest::Open),
        "close" => Ok(CommandRequest::Close),
        "stop" => Ok(CommandRequest::Stop),
        "set_position" => Ok(CommandRequest::SetPosition {
            percent: row.get(percent)?,
        }),
        "set_target" => Ok(CommandRequest::SetTarget {
            tenths: row.get(target)?,
        }),
        "set_color_temperature" => Ok(CommandRequest::SetColorTemperature {
            kelvin: row.get(kelvin)?,
            percent: row.get(percent)?,
        }),
        name => Err(unknown(command, "command", name)),
    }
}
