use crate::{failed, lock, press_from, press_name, unknown};
use application::ports::{AutomationRepository, StorageFailed};
use domain::{Action, Automation, AutomationId, CommandRequest, DeviceId, Trigger};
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
        let mut statement = connection
            .prepare(
                "SELECT id, name, button, press, device, command, percent
                 FROM automations ORDER BY id",
            )
            .map_err(failed)?;
        let automations = statement.query_map([], automation_from).map_err(failed)?;
        automations.collect::<Result<_, _>>().map_err(failed)
    }

    fn add(&self, automation: Automation) -> Result<AutomationId, StorageFailed> {
        let connection = lock(&self.0);
        let (command, percent) = command_columns(automation.action.command);
        connection
            .execute(
                "INSERT INTO automations (name, button, press, device, command, percent)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    automation.name(),
                    automation.trigger.button.as_str(),
                    press_name(automation.trigger.press),
                    automation.action.device.as_str(),
                    command,
                    percent
                ],
            )
            .map_err(failed)?;
        Ok(AutomationId::new(connection.last_insert_rowid() as u64))
    }

    fn replace(&self, id: AutomationId, automation: Automation) -> Result<bool, StorageFailed> {
        let (command, percent) = command_columns(automation.action.command);
        let changed = lock(&self.0)
            .execute(
                "UPDATE automations
                 SET name = ?2, button = ?3, press = ?4, device = ?5, command = ?6, percent = ?7
                 WHERE id = ?1",
                params![
                    id.value() as i64,
                    automation.name(),
                    automation.trigger.button.as_str(),
                    press_name(automation.trigger.press),
                    automation.action.device.as_str(),
                    command,
                    percent
                ],
            )
            .map_err(failed)?;
        Ok(changed == 1)
    }

    fn remove(&self, id: AutomationId) -> Result<bool, StorageFailed> {
        let removed = lock(&self.0)
            .execute("DELETE FROM automations WHERE id = ?1", [id.value() as i64])
            .map_err(failed)?;
        Ok(removed == 1)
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
    let trigger = Trigger {
        button: DeviceId::new(row.get::<_, String>(2)?),
        press: press_from(3, &row.get::<_, String>(3)?)?,
    };
    let command = match row.get::<_, String>(5)?.as_str() {
        "turn_on" => CommandRequest::TurnOn,
        "turn_off" => CommandRequest::TurnOff,
        "set_brightness" => CommandRequest::SetBrightness {
            percent: row.get(6)?,
        },
        command => return Err(unknown(5, "command", command)),
    };
    let action = Action {
        device: DeviceId::new(row.get::<_, String>(4)?),
        command,
    };
    let automation =
        Automation::new(&row.get::<_, String>(1)?, trigger, action).map_err(|invalid| {
            rusqlite::Error::FromSqlConversionFailure(1, Type::Text, Box::new(invalid))
        })?;
    Ok((id, automation))
}
