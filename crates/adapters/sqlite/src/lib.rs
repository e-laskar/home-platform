//! Keeps devices and automations in a SQLite file.

mod automations;

pub use automations::SqliteAutomations;

use application::ports::{DeviceRepository, StorageFailed};
use domain::{Brightness, Device, DeviceId, Kind, LightValue, OnOff, Press, Pressed, State};
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params, types::Type};
use std::{
    fmt,
    path::Path,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const SCHEMA_CHANGES: [&str; 3] = [
    "CREATE TABLE devices (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        is_on INTEGER NOT NULL,
        brightness INTEGER,
        reported_at_ms INTEGER NOT NULL
    ) STRICT",
    "CREATE TABLE devices_of_any_kind (
        id TEXT PRIMARY KEY,
        name TEXT NOT NULL,
        is_on INTEGER,
        brightness INTEGER,
        reported_at_ms INTEGER,
        kind TEXT NOT NULL,
        last_press TEXT
    ) STRICT;
    INSERT INTO devices_of_any_kind (id, name, is_on, brightness, reported_at_ms, kind)
        SELECT id, name, is_on, brightness, reported_at_ms, 'light' FROM devices;
    DROP TABLE devices;
    ALTER TABLE devices_of_any_kind RENAME TO devices;",
    "CREATE TABLE automations (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        button TEXT NOT NULL,
        press TEXT NOT NULL,
        device TEXT NOT NULL,
        command TEXT NOT NULL,
        percent INTEGER
    ) STRICT",
];

const COLUMNS: &str = "id, name, is_on, brightness, reported_at_ms, kind, last_press";

pub struct SqliteDevices(Arc<Mutex<Connection>>);

impl SqliteDevices {
    pub fn open(path: &Path) -> Result<Self, StorageFailed> {
        let mut connection = Connection::open(path).map_err(failed)?;
        connection
            .execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")
            .map_err(failed)?;
        apply_schema_changes(&mut connection)?;
        Ok(Self(Arc::new(Mutex::new(connection))))
    }

    pub fn automations(&self) -> SqliteAutomations {
        SqliteAutomations::sharing(self.0.clone())
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        lock(&self.0)
    }
}

fn lock(connection: &Mutex<Connection>) -> MutexGuard<'_, Connection> {
    connection.lock().unwrap_or_else(PoisonError::into_inner)
}

impl DeviceRepository for SqliteDevices {
    fn all(&self) -> Result<Vec<Device>, StorageFailed> {
        let connection = self.lock();
        let query = format!("SELECT {COLUMNS} FROM devices ORDER BY id");
        let mut statement = connection.prepare(&query).map_err(failed)?;
        let devices = statement.query_map([], device_from).map_err(failed)?;
        devices.collect::<Result<_, _>>().map_err(failed)
    }

    fn find(&self, id: &DeviceId) -> Result<Option<Device>, StorageFailed> {
        let query = format!("SELECT {COLUMNS} FROM devices WHERE id = ?1");
        let connection = self.lock();
        let device = connection.query_row(&query, [id.as_str()], device_from);
        device.optional().map_err(failed)
    }

    fn save(&self, device: Device) -> Result<(), StorageFailed> {
        let (is_on, brightness, reported_at, kind, last_press) = match device.kind() {
            Kind::Light(State { value, reported_at }) => (
                Some(value.on_off == OnOff::On),
                value.brightness.map(Brightness::percent),
                Some(reported_at),
                "light",
                None,
            ),
            Kind::Button(last_press) => (
                None,
                None,
                last_press.map(|pressed| pressed.at),
                "button",
                last_press.map(|pressed| press_name(pressed.press)),
            ),
        };
        let reported_at_ms = reported_at.map(millis_since_epoch).transpose()?;
        self.lock()
            .execute(
                "INSERT INTO devices (id, name, is_on, brightness, reported_at_ms, kind, last_press)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT (id) DO UPDATE SET
                     name = excluded.name,
                     is_on = excluded.is_on,
                     brightness = excluded.brightness,
                     reported_at_ms = excluded.reported_at_ms,
                     kind = excluded.kind,
                     last_press = excluded.last_press",
                params![
                    device.id().as_str(),
                    device.name(),
                    is_on,
                    brightness,
                    reported_at_ms,
                    kind,
                    last_press
                ],
            )
            .map_err(failed)?;
        Ok(())
    }
}

fn apply_schema_changes(connection: &mut Connection) -> Result<(), StorageFailed> {
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(failed)?;
    let applied: usize = transaction
        .pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))
        .map_err(failed)? as usize;
    if applied > SCHEMA_CHANGES.len() {
        return Err(StorageFailed(format!(
            "the database comes from a newer version (schema {applied}, this version knows up to {})",
            SCHEMA_CHANGES.len()
        )));
    }
    for (version, change) in (1u32..).zip(SCHEMA_CHANGES).skip(applied) {
        transaction.execute_batch(change).map_err(failed)?;
        transaction
            .pragma_update(None, "user_version", version)
            .map_err(failed)?;
    }
    transaction.commit().map_err(failed)
}

fn millis_since_epoch(time: SystemTime) -> Result<i64, StorageFailed> {
    let since_epoch = time
        .duration_since(UNIX_EPOCH)
        .map_err(|_| StorageFailed("the report time is before 1970: is the clock right?".into()))?;
    Ok(since_epoch.as_millis() as i64)
}

pub(crate) fn press_name(press: Press) -> &'static str {
    match press {
        Press::Short => "short",
        Press::Double => "double",
        Press::Long => "long",
    }
}

fn device_from(row: &Row) -> rusqlite::Result<Device> {
    let id = DeviceId::new(row.get::<_, String>(0)?);
    let name: String = row.get(1)?;
    match row.get::<_, String>(5)?.as_str() {
        "light" => Ok(Device::light(id, name, light_state_from(row)?)),
        "button" => Ok(Device::button(id, name, last_press_from(row)?)),
        kind => Err(unknown(5, "kind", kind)),
    }
}

fn light_state_from(row: &Row) -> rusqlite::Result<State> {
    let brightness = match row.get::<_, Option<i64>>(3)? {
        Some(percent) => Some(Brightness::new(percent).map_err(|error| unreadable(3, error))?),
        None => None,
    };
    let on_off = if row.get(2)? { OnOff::On } else { OnOff::Off };
    let value = LightValue { on_off, brightness };
    let reported_at = time_from(row.get(4)?)?;
    Ok(State { value, reported_at })
}

fn last_press_from(row: &Row) -> rusqlite::Result<Option<Pressed>> {
    let Some(press) = row.get::<_, Option<String>>(6)? else {
        return Ok(None);
    };
    let press = press_from(6, &press)?;
    let at = time_from(row.get(4)?)?;
    Ok(Some(Pressed { press, at }))
}

pub(crate) fn press_from(column: usize, name: &str) -> rusqlite::Result<Press> {
    match name {
        "short" => Ok(Press::Short),
        "double" => Ok(Press::Double),
        "long" => Ok(Press::Long),
        press => Err(unknown(column, "press", press)),
    }
}

fn time_from(millis_since_epoch: i64) -> rusqlite::Result<SystemTime> {
    let millis = u64::try_from(millis_since_epoch).map_err(|error| unreadable(4, error))?;
    Ok(UNIX_EPOCH + Duration::from_millis(millis))
}

fn unreadable(
    column: usize,
    error: impl std::error::Error + Send + Sync + 'static,
) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(column, Type::Integer, Box::new(error))
}

#[derive(Debug)]
struct Unknown {
    what: &'static str,
    value: String,
}

impl fmt::Display for Unknown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown {}: {}", self.what, self.value)
    }
}

impl std::error::Error for Unknown {}

pub(crate) fn unknown(column: usize, what: &'static str, value: &str) -> rusqlite::Error {
    let value = value.to_owned();
    let error = Box::new(Unknown { what, value });
    rusqlite::Error::FromSqlConversionFailure(column, Type::Text, error)
}

pub(crate) fn failed(error: rusqlite::Error) -> StorageFailed {
    StorageFailed(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use application::ports::AutomationRepository;
    use domain::{
        Action, Automation, AutomationId, Brightness, CommandRequest, LightValue, OnOff, Press,
        Pressed, State, Trigger,
    };
    use std::time::{Duration, SystemTime};
    use tempfile::TempDir;

    fn light(id: &str, on_off: OnOff, brightness: Option<i64>) -> Device {
        let value = LightValue {
            on_off,
            brightness: brightness.map(|percent| Brightness::new(percent).unwrap()),
        };
        let reported_at = SystemTime::UNIX_EPOCH + Duration::from_millis(1_797_548_000_123);
        Device::light(DeviceId::new(id), id, State { value, reported_at })
    }

    fn database(folder: &TempDir) -> SqliteDevices {
        SqliteDevices::open(&folder.path().join("home.db")).unwrap()
    }

    #[test]
    fn saving_replaces_the_device_and_listing_is_ordered() {
        let folder = TempDir::new().unwrap();
        let devices = database(&folder);
        devices.save(light("kitchen", OnOff::Off, None)).unwrap();
        devices.save(light("attic", OnOff::Off, None)).unwrap();
        devices.save(light("kitchen", OnOff::On, None)).unwrap();

        let expected = vec![
            light("attic", OnOff::Off, None),
            light("kitchen", OnOff::On, None),
        ];
        assert_eq!(devices.all(), Ok(expected));
        let kitchen = DeviceId::new("kitchen");
        assert_eq!(
            devices.find(&kitchen),
            Ok(Some(light("kitchen", OnOff::On, None)))
        );
        assert_eq!(devices.find(&DeviceId::new("cellar")), Ok(None));
    }

    #[test]
    fn devices_and_their_state_are_still_there_after_reopening() {
        let folder = TempDir::new().unwrap();
        let living_room = light("living-room", OnOff::On, Some(40));
        database(&folder).save(living_room.clone()).unwrap();

        let reopened = database(&folder);

        assert_eq!(reopened.all(), Ok(vec![living_room]));
    }

    #[test]
    fn a_file_that_cannot_be_opened_is_reported() {
        let folder = TempDir::new().unwrap();
        let unreachable = folder.path().join("missing-folder").join("home.db");

        let Err(StorageFailed(reason)) = SqliteDevices::open(&unreachable) else {
            panic!("a file in a missing folder cannot be opened");
        };

        let expected = format!("unable to open database file: {}", unreachable.display());
        assert_eq!(reason, expected);
    }

    #[test]
    fn a_stored_value_the_domain_refuses_is_reported() {
        let folder = TempDir::new().unwrap();
        let devices = database(&folder);
        devices
            .save(light("living-room", OnOff::On, Some(40)))
            .unwrap();
        let living_room = DeviceId::new("living-room");
        let corrupt = |change: &str| devices.lock().execute(change, []).unwrap();

        corrupt("UPDATE devices SET brightness = 150");
        let Err(StorageFailed(reason)) = devices.find(&living_room) else {
            panic!("a brightness of 150% cannot be read");
        };
        let expected = "Conversion error from type Integer at index: 3, \
                        Brightness must be between 1% and 100%";
        assert_eq!(reason, expected);

        corrupt("UPDATE devices SET brightness = 40, reported_at_ms = -1");
        let Err(StorageFailed(reason)) = devices.all() else {
            panic!("a time before 1970 cannot be read");
        };
        assert!(reason.starts_with("Conversion error from type Integer at index: 4"));
    }

    #[test]
    fn a_report_time_before_1970_is_refused_instead_of_stored_as_1970() {
        let folder = TempDir::new().unwrap();
        let devices = database(&folder);
        let value = LightValue {
            on_off: OnOff::On,
            brightness: None,
        };
        let reported_at = SystemTime::UNIX_EPOCH - Duration::from_secs(1);
        let kitchen = Device::light(
            DeviceId::new("kitchen"),
            "Kitchen",
            State { value, reported_at },
        );

        let refused = StorageFailed("the report time is before 1970: is the clock right?".into());
        assert_eq!(devices.save(kitchen), Err(refused));
        assert_eq!(devices.all(), Ok(vec![]));
    }

    #[test]
    fn a_database_from_a_newer_version_is_refused() {
        let folder = TempDir::new().unwrap();
        let path = folder.path().join("home.db");
        drop(database(&folder));
        let newer = Connection::open(&path).unwrap();
        newer.pragma_update(None, "user_version", 4).unwrap();
        drop(newer);

        let Err(StorageFailed(reason)) = SqliteDevices::open(&path) else {
            panic!("a schema this version does not know cannot be used");
        };

        let expected =
            "the database comes from a newer version (schema 4, this version knows up to 3)";
        assert_eq!(reason, expected);
    }

    fn button(id: &str, last_press: Option<Press>) -> Device {
        let at = SystemTime::UNIX_EPOCH + Duration::from_millis(1_797_548_000_456);
        let last_press = last_press.map(|press| Pressed { press, at });
        Device::button(DeviceId::new(id), id, last_press)
    }

    #[test]
    fn buttons_are_kept_with_their_last_press() {
        let folder = TempDir::new().unwrap();
        let devices = database(&folder);
        let buttons = [
            button("double", Some(Press::Double)),
            button("long", Some(Press::Long)),
            button("never-pressed", None),
            button("short", Some(Press::Short)),
        ];
        for button in buttons.clone() {
            devices.save(button).unwrap();
        }

        assert_eq!(database(&folder).all(), Ok(buttons.to_vec()));
    }

    #[test]
    fn the_lights_of_the_first_version_are_kept() {
        let folder = TempDir::new().unwrap();
        let path = folder.path().join("home.db");
        let first_version = Connection::open(&path).unwrap();
        first_version.execute_batch(SCHEMA_CHANGES[0]).unwrap();
        first_version
            .execute(
                "INSERT INTO devices (id, name, is_on, brightness, reported_at_ms)
                 VALUES ('living-room', 'living-room', 1, 40, 1797548000123)",
                [],
            )
            .unwrap();
        first_version
            .pragma_update(None, "user_version", 1)
            .unwrap();
        drop(first_version);

        let devices = SqliteDevices::open(&path).unwrap();

        let living_room = light("living-room", OnOff::On, Some(40));
        assert_eq!(devices.all(), Ok(vec![living_room]));
    }

    #[test]
    fn a_kind_or_press_this_version_does_not_know_is_reported() {
        let folder = TempDir::new().unwrap();
        let devices = database(&folder);
        devices.save(button("hall", Some(Press::Short))).unwrap();
        let hall = DeviceId::new("hall");
        let corrupt = |change: &str| devices.lock().execute(change, []).unwrap();

        corrupt("UPDATE devices SET last_press = 'triple'");
        let Err(StorageFailed(reason)) = devices.find(&hall) else {
            panic!("a triple press cannot be read");
        };
        let expected = "Conversion error from type Text at index: 6, unknown press: triple";
        assert_eq!(reason, expected);

        corrupt("UPDATE devices SET last_press = 'short', kind = 'speaker'");
        let Err(StorageFailed(reason)) = devices.all() else {
            panic!("a speaker cannot be read");
        };
        let expected = "Conversion error from type Text at index: 5, unknown kind: speaker";
        assert_eq!(reason, expected);
    }

    fn automation(press: Press, light: &str, command: CommandRequest) -> Automation {
        let trigger = Trigger {
            button: DeviceId::new("hall-button"),
            press,
        };
        let action = Action {
            device: DeviceId::new(light),
            command,
        };
        Automation::new(&format!("{light} on a {press:?} press"), trigger, action).unwrap()
    }

    fn three_automations() -> [Automation; 3] {
        [
            automation(Press::Short, "kitchen", CommandRequest::TurnOn),
            automation(Press::Double, "kitchen", CommandRequest::TurnOff),
            automation(
                Press::Long,
                "living-room",
                CommandRequest::SetBrightness { percent: 40 },
            ),
        ]
    }

    #[test]
    fn automations_are_kept_in_the_order_they_were_added() {
        let folder = TempDir::new().unwrap();
        let automations = database(&folder).automations();
        let added: Vec<_> = three_automations()
            .into_iter()
            .map(|automation| (automations.add(automation.clone()).unwrap(), automation))
            .collect();

        let ids: Vec<_> = added.iter().map(|(id, _)| id.value()).collect();
        assert_eq!(ids, [1, 2, 3]);
        assert_eq!(database(&folder).automations().all(), Ok(added));
    }

    #[test]
    fn an_automation_is_replaced_or_removed_only_if_it_exists() {
        let folder = TempDir::new().unwrap();
        let automations = database(&folder).automations();
        let [first, second, third] = three_automations();
        let id = automations.add(first).unwrap();
        let other = automations.add(second.clone()).unwrap();
        let unknown = AutomationId::new(9);

        assert_eq!(automations.replace(id, third.clone()), Ok(true));
        assert_eq!(automations.replace(unknown, third.clone()), Ok(false));
        assert_eq!(automations.remove(other), Ok(true));
        assert_eq!(automations.remove(other), Ok(false));

        assert_eq!(automations.all(), Ok(vec![(id, third)]));
    }

    #[test]
    fn an_automation_this_version_does_not_understand_is_reported() {
        let folder = TempDir::new().unwrap();
        let devices = database(&folder);
        let automations = devices.automations();
        automations.add(three_automations()[2].clone()).unwrap();
        let corrupt = |change: &str| devices.lock().execute(change, []).unwrap();

        corrupt("UPDATE automations SET command = 'blink'");
        let Err(StorageFailed(reason)) = automations.all() else {
            panic!("a blink command cannot be read");
        };
        assert_eq!(
            reason,
            "Conversion error from type Text at index: 5, unknown command: blink"
        );

        corrupt("UPDATE automations SET command = 'set_brightness', press = 'triple'");
        let Err(StorageFailed(reason)) = automations.all() else {
            panic!("a triple press cannot be read");
        };
        assert_eq!(
            reason,
            "Conversion error from type Text at index: 3, unknown press: triple"
        );

        corrupt("UPDATE automations SET press = 'long', percent = NULL");
        let Err(StorageFailed(reason)) = automations.all() else {
            panic!("a brightness without a percentage cannot be read");
        };
        assert!(reason.starts_with("Invalid column type Null at index: 6"));

        corrupt("UPDATE automations SET percent = 40, name = '  '");
        let Err(StorageFailed(reason)) = automations.all() else {
            panic!("a blank name cannot be read");
        };
        assert_eq!(
            reason,
            "Conversion error from type Text at index: 1, \
             A name must have between 1 and 40 characters"
        );
    }
}
