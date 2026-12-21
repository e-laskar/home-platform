use crate::{conditions, failed, lock, press_from, press_name, unknown, unreadable};
use application::ports::{AutomationRepository, StorageFailed};
use domain::{
    Action, Automation, AutomationId, CommandRequest, DeviceId, InvalidOffset, InvalidTime,
    SunEvent, SunOffset, TimeOfDay, Trigger,
};
use rusqlite::{Connection, Row, params, types::Type};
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
        let mut statement = connection
            .prepare(
                "SELECT id, name, trigger, button, press, at_minute, sun_event, offset_minutes,
                        device, command, percent
                 FROM automations ORDER BY id",
            )
            .map_err(failed)?;
        let automations = statement.query_map([], automation_from).map_err(failed)?;
        automations
            .map(|row| {
                let (id, automation) = row.map_err(failed)?;
                let only_when = conditions.remove(&(id.value() as i64)).unwrap_or_default();
                Ok((id, automation.only_when(only_when)))
            })
            .collect()
    }

    fn add(&self, automation: Automation) -> Result<AutomationId, StorageFailed> {
        let mut connection = lock(&self.0);
        let connection = connection.transaction().map_err(failed)?;
        let (command, percent) = command_columns(automation.action.command);
        let trigger = TriggerColumns::of(&automation.trigger);
        connection
            .execute(
                "INSERT INTO automations (name, trigger, button, press, at_minute, sun_event,
                                          offset_minutes, device, command, percent)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    automation.name(),
                    trigger.kind,
                    trigger.button,
                    trigger.press,
                    trigger.at_minute,
                    trigger.sun_event,
                    trigger.offset_minutes,
                    automation.action.device.as_str(),
                    command,
                    percent
                ],
            )
            .map_err(failed)?;
        let id = connection.last_insert_rowid();
        conditions::save(&connection, id, &automation.conditions).map_err(failed)?;
        connection.commit().map_err(failed)?;
        Ok(AutomationId::new(id as u64))
    }

    fn replace(&self, id: AutomationId, automation: Automation) -> Result<bool, StorageFailed> {
        let (command, percent) = command_columns(automation.action.command);
        let trigger = TriggerColumns::of(&automation.trigger);
        let mut connection = lock(&self.0);
        let connection = connection.transaction().map_err(failed)?;
        let changed = connection
            .execute(
                "UPDATE automations
                 SET name = ?2, trigger = ?3, button = ?4, press = ?5, at_minute = ?6,
                     sun_event = ?7, offset_minutes = ?8, device = ?9, command = ?10,
                     percent = ?11
                 WHERE id = ?1",
                params![
                    id.value() as i64,
                    automation.name(),
                    trigger.kind,
                    trigger.button,
                    trigger.press,
                    trigger.at_minute,
                    trigger.sun_event,
                    trigger.offset_minutes,
                    automation.action.device.as_str(),
                    command,
                    percent
                ],
            )
            .map_err(failed)?;
        if changed == 1 {
            conditions::save(&connection, id.value() as i64, &automation.conditions)
                .map_err(failed)?;
        }
        connection.commit().map_err(failed)?;
        Ok(changed == 1)
    }

    fn remove(&self, id: AutomationId) -> Result<bool, StorageFailed> {
        let mut connection = lock(&self.0);
        let connection = connection.transaction().map_err(failed)?;
        let removed = connection
            .execute("DELETE FROM automations WHERE id = ?1", [id.value() as i64])
            .map_err(failed)?;
        conditions::save(&connection, id.value() as i64, &[]).map_err(failed)?;
        connection.commit().map_err(failed)?;
        Ok(removed == 1)
    }
}

#[derive(Default)]
struct TriggerColumns<'a> {
    kind: &'static str,
    button: Option<&'a str>,
    press: Option<&'static str>,
    at_minute: Option<u16>,
    sun_event: Option<&'static str>,
    offset_minutes: Option<i16>,
}

impl<'a> TriggerColumns<'a> {
    fn of(trigger: &'a Trigger) -> Self {
        match trigger {
            Trigger::Press { button, press } => Self {
                kind: "press",
                button: Some(button.as_str()),
                press: Some(press_name(*press)),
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

fn trigger_from(row: &Row) -> rusqlite::Result<Trigger> {
    match row.get::<_, String>(2)?.as_str() {
        "press" => Ok(Trigger::Press {
            button: DeviceId::new(row.get::<_, String>(3)?),
            press: press_from(4, &row.get::<_, String>(4)?)?,
        }),
        "time" => Ok(Trigger::At(time_from_minute(5, row.get(5)?)?)),
        "sun" => {
            let event = match row.get::<_, String>(6)?.as_str() {
                "sunrise" => SunEvent::Sunrise,
                "sunset" => SunEvent::Sunset,
                event => return Err(unknown(6, "sun event", event)),
            };
            let minutes: i64 = row.get(7)?;
            let offset = i16::try_from(minutes)
                .map_err(|_| InvalidOffset)
                .and_then(SunOffset::new)
                .map_err(|invalid| unreadable(7, invalid))?;
            Ok(Trigger::Sun { event, offset })
        }
        trigger => Err(unknown(2, "trigger", trigger)),
    }
}

fn command_columns(command: CommandRequest) -> (&'static str, Option<i64>) {
    match command {
        CommandRequest::TurnOn => ("turn_on", None),
        CommandRequest::TurnOff => ("turn_off", None),
        CommandRequest::SetBrightness { percent } => ("set_brightness", Some(percent)),
    }
}

fn automation_from(row: &Row) -> rusqlite::Result<(AutomationId, Automation)> {
    let id = AutomationId::new(row.get::<_, i64>(0)? as u64);
    let trigger = trigger_from(row)?;
    let command = match row.get::<_, String>(9)?.as_str() {
        "turn_on" => CommandRequest::TurnOn,
        "turn_off" => CommandRequest::TurnOff,
        "set_brightness" => CommandRequest::SetBrightness {
            percent: row.get(10)?,
        },
        command => return Err(unknown(9, "command", command)),
    };
    let action = Action {
        device: DeviceId::new(row.get::<_, String>(8)?),
        command,
    };
    let automation =
        Automation::new(&row.get::<_, String>(1)?, trigger, action).map_err(|invalid| {
            rusqlite::Error::FromSqlConversionFailure(1, Type::Text, Box::new(invalid))
        })?;
    Ok((id, automation))
}
