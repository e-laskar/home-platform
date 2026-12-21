use crate::{failed, lock, press_from, press_name, unknown};
use application::ports::{AutomationRepository, StorageFailed};
use domain::{Action, Automation, AutomationId, CommandRequest, DeviceId, Trigger};
use rusqlite::{Connection, Row, params};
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
                "SELECT id, button, press, device, command, percent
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
                "INSERT INTO automations (button, press, device, command, percent)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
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
                 SET button = ?2, press = ?3, device = ?4, command = ?5, percent = ?6
                 WHERE id = ?1",
                params![
                    id.value() as i64,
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
        button: DeviceId::new(row.get::<_, String>(1)?),
        press: press_from(2, &row.get::<_, String>(2)?)?,
    };
    let command = match row.get::<_, String>(4)?.as_str() {
        "turn_on" => CommandRequest::TurnOn,
        "turn_off" => CommandRequest::TurnOff,
        "set_brightness" => CommandRequest::SetBrightness {
            percent: row.get(5)?,
        },
        command => return Err(unknown(4, "command", command)),
    };
    let action = Action {
        device: DeviceId::new(row.get::<_, String>(3)?),
        command,
    };
    Ok((id, Automation { trigger, action }))
}
