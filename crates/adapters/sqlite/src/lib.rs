//! Keeps devices in a SQLite file.

use application::ports::{DeviceRepository, StorageFailed};
use domain::{Brightness, Device, DeviceId, LightValue, OnOff, State};
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params, types::Type};
use std::{
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, UNIX_EPOCH},
};

const SCHEMA_CHANGES: [&str; 1] = ["CREATE TABLE devices (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    is_on INTEGER NOT NULL,
    brightness INTEGER,
    reported_at_ms INTEGER NOT NULL
) STRICT"];

const COLUMNS: &str = "id, name, is_on, brightness, reported_at_ms";

pub struct SqliteDevices(Mutex<Connection>);

impl SqliteDevices {
    pub fn open(path: &Path) -> Result<Self, StorageFailed> {
        let mut connection = Connection::open(path).map_err(failed)?;
        connection
            .execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")
            .map_err(failed)?;
        apply_schema_changes(&mut connection)?;
        Ok(Self(Mutex::new(connection)))
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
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
        let State { value, reported_at } = device.state();
        let since_epoch = reported_at.duration_since(UNIX_EPOCH).map_err(|_| {
            StorageFailed("the report time is before 1970: is the clock right?".into())
        })?;
        let reported_at_ms = since_epoch.as_millis() as i64;
        let brightness = value.brightness.map(Brightness::percent);
        self.lock()
            .execute(
                "INSERT INTO devices (id, name, is_on, brightness, reported_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (id) DO UPDATE SET
                     name = excluded.name,
                     is_on = excluded.is_on,
                     brightness = excluded.brightness,
                     reported_at_ms = excluded.reported_at_ms",
                params![
                    device.id().as_str(),
                    device.name(),
                    value.on_off == OnOff::On,
                    brightness,
                    reported_at_ms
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

fn device_from(row: &Row) -> rusqlite::Result<Device> {
    let brightness = match row.get::<_, Option<i64>>(3)? {
        Some(percent) => Some(Brightness::new(percent).map_err(|error| unreadable(3, error))?),
        None => None,
    };
    let on_off = if row.get(2)? { OnOff::On } else { OnOff::Off };
    let value = LightValue { on_off, brightness };
    let reported_at_ms =
        u64::try_from(row.get::<_, i64>(4)?).map_err(|error| unreadable(4, error))?;
    let reported_at = UNIX_EPOCH + Duration::from_millis(reported_at_ms);
    let id = DeviceId::new(row.get::<_, String>(0)?);
    let name: String = row.get(1)?;
    Ok(Device::new(id, name, State { value, reported_at }))
}

fn unreadable(
    column: usize,
    error: impl std::error::Error + Send + Sync + 'static,
) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(column, Type::Integer, Box::new(error))
}

fn failed(error: rusqlite::Error) -> StorageFailed {
    StorageFailed(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::{Brightness, LightValue, OnOff, State};
    use std::time::{Duration, SystemTime};
    use tempfile::TempDir;

    fn light(id: &str, on_off: OnOff, brightness: Option<i64>) -> Device {
        let value = LightValue {
            on_off,
            brightness: brightness.map(|percent| Brightness::new(percent).unwrap()),
        };
        let reported_at = SystemTime::UNIX_EPOCH + Duration::from_millis(1_797_548_000_123);
        Device::new(DeviceId::new(id), id, State { value, reported_at })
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
        let kitchen = Device::new(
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
        newer.pragma_update(None, "user_version", 2).unwrap();
        drop(newer);

        let Err(StorageFailed(reason)) = SqliteDevices::open(&path) else {
            panic!("a schema this version does not know cannot be used");
        };

        let expected =
            "the database comes from a newer version (schema 2, this version knows up to 1)";
        assert_eq!(reason, expected);
    }
}
