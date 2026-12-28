//! Keeps devices and automations in a SQLite file.

mod automations;
mod conditions;
mod history;
mod keys;
mod place;
mod scenes;
mod settings;

pub use automations::SqliteAutomations;
pub use history::SqliteHistory;
pub use keys::SqliteKeys;
pub use place::SqlitePlace;
pub use scenes::SqliteScenes;

use application::ports::{DeviceRepository, StorageFailed};
use domain::{
    ButtonName, Device, DeviceId, Kind, Level, Levels, Measure, Measured, Press, Pressed, Reading,
    Sense, Sensed, State,
};
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params, types::Type};
use settings::{Places, SettingColumns, setting_from};
use std::{
    collections::HashMap,
    fmt,
    path::Path,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// The version of the schema this version of the home makes and reads.
pub const SCHEMA_VERSION: u32 = SCHEMA_CHANGES.len() as u32;

const SCHEMA_CHANGES: [&str; 18] = [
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
    "CREATE TABLE automations_of_any_trigger (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        trigger TEXT NOT NULL,
        button TEXT,
        press TEXT,
        at_minute INTEGER,
        sun_event TEXT,
        offset_minutes INTEGER,
        device TEXT NOT NULL,
        command TEXT NOT NULL,
        percent INTEGER
    ) STRICT;
    INSERT INTO automations_of_any_trigger
        (id, name, trigger, button, press, device, command, percent)
        SELECT id, name, 'press', button, press, device, command, percent FROM automations;
    DROP TABLE automations;
    ALTER TABLE automations_of_any_trigger RENAME TO automations;
    CREATE TABLE place (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        latitude REAL NOT NULL,
        longitude REAL NOT NULL,
        time_zone TEXT NOT NULL
    ) STRICT;",
    "CREATE TABLE conditions (
        automation INTEGER NOT NULL,
        position INTEGER NOT NULL,
        kind TEXT NOT NULL,
        from_minute INTEGER,
        to_minute INTEGER,
        device TEXT,
        is_on INTEGER,
        days INTEGER,
        PRIMARY KEY (automation, position)
    ) STRICT",
    "CREATE TABLE history (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        device TEXT NOT NULL,
        at_ms INTEGER NOT NULL,
        kind TEXT NOT NULL,
        is_on INTEGER,
        brightness INTEGER,
        press TEXT,
        cause TEXT NOT NULL,
        automation INTEGER,
        automation_name TEXT
    ) STRICT;
    CREATE INDEX history_of_a_device ON history (device, id);
    CREATE INDEX history_by_age ON history (at_ms);",
    "CREATE TABLE password (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        hash TEXT NOT NULL
    ) STRICT;
    CREATE TABLE sessions (
        digest TEXT PRIMARY KEY,
        started_at_ms INTEGER NOT NULL
    ) STRICT;",
    "CREATE TABLE automation_triggers (
        automation INTEGER NOT NULL,
        position INTEGER NOT NULL,
        kind TEXT NOT NULL,
        button TEXT,
        press TEXT,
        at_minute INTEGER,
        sun_event TEXT,
        offset_minutes INTEGER,
        PRIMARY KEY (automation, position)
    ) STRICT;
    INSERT INTO automation_triggers
        (automation, position, kind, button, press, at_minute, sun_event, offset_minutes)
        SELECT id, 0, trigger, button, press, at_minute, sun_event, offset_minutes
        FROM automations;
    CREATE TABLE automation_lights (
        automation INTEGER NOT NULL,
        position INTEGER NOT NULL,
        device TEXT NOT NULL,
        PRIMARY KEY (automation, position)
    ) STRICT;
    INSERT INTO automation_lights (automation, position, device)
        SELECT id, 0, device FROM automations;
    CREATE TABLE automations_with_parts (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        command TEXT NOT NULL,
        percent INTEGER
    ) STRICT;
    INSERT INTO automations_with_parts (id, name, command, percent)
        SELECT id, name, command, percent FROM automations;
    DROP TABLE automations;
    ALTER TABLE automations_with_parts RENAME TO automations;",
    "ALTER TABLE devices ADD COLUMN reading TEXT;
    ALTER TABLE automation_triggers ADD COLUMN sensor TEXT;
    ALTER TABLE automation_triggers ADD COLUMN reading TEXT;
    ALTER TABLE history ADD COLUMN reading TEXT;",
    "CREATE TABLE levels (
        device TEXT NOT NULL,
        measure TEXT NOT NULL,
        value INTEGER,
        noted INTEGER,
        PRIMARY KEY (device, measure)
    ) STRICT;
    ALTER TABLE automation_triggers ADD COLUMN measure TEXT;
    ALTER TABLE automation_triggers ADD COLUMN crossing TEXT;
    ALTER TABLE automation_triggers ADD COLUMN threshold INTEGER;
    ALTER TABLE history ADD COLUMN measure TEXT;
    ALTER TABLE history ADD COLUMN level INTEGER;",
    "ALTER TABLE levels ADD COLUMN recent_high INTEGER;
    ALTER TABLE levels ADD COLUMN recent_low INTEGER;
    UPDATE levels SET recent_high = value, recent_low = value;
    ALTER TABLE conditions ADD COLUMN reading TEXT;
    ALTER TABLE conditions ADD COLUMN measure TEXT;
    ALTER TABLE conditions ADD COLUMN side TEXT;
    ALTER TABLE conditions ADD COLUMN threshold INTEGER;",
    "ALTER TABLE automation_triggers ADD COLUMN minutes INTEGER",
    "ALTER TABLE automations ADD COLUMN alert TEXT",
    "ALTER TABLE devices ADD COLUMN is_open INTEGER;
    ALTER TABLE devices ADD COLUMN position INTEGER;
    ALTER TABLE devices ADD COLUMN target INTEGER;
    ALTER TABLE history ADD COLUMN is_open INTEGER;
    ALTER TABLE history ADD COLUMN position INTEGER;
    ALTER TABLE history ADD COLUMN target INTEGER;
    ALTER TABLE automations ADD COLUMN target INTEGER;",
    "ALTER TABLE devices ADD COLUMN room TEXT",
    "CREATE TABLE scenes (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL
    ) STRICT;
    CREATE TABLE scene_steps (
        scene INTEGER NOT NULL,
        position INTEGER NOT NULL,
        device TEXT NOT NULL,
        command TEXT NOT NULL,
        percent INTEGER,
        target INTEGER,
        PRIMARY KEY (scene, position)
    ) STRICT;
    ALTER TABLE automations ADD COLUMN scene INTEGER;",
    "ALTER TABLE devices ADD COLUMN kelvin INTEGER;
    ALTER TABLE devices ADD COLUMN warmest INTEGER;
    ALTER TABLE devices ADD COLUMN coolest INTEGER;
    ALTER TABLE history ADD COLUMN kelvin INTEGER;
    ALTER TABLE history ADD COLUMN warmest INTEGER;
    ALTER TABLE history ADD COLUMN coolest INTEGER;
    ALTER TABLE automations ADD COLUMN kelvin INTEGER;
    ALTER TABLE scene_steps ADD COLUMN kelvin INTEGER;",
    "CREATE TABLE buttons (
        device TEXT NOT NULL,
        position INTEGER NOT NULL,
        name TEXT NOT NULL,
        PRIMARY KEY (device, position)
    ) STRICT;
    ALTER TABLE devices ADD COLUMN pressed_button TEXT;
    ALTER TABLE automation_triggers ADD COLUMN pressed_button TEXT;
    ALTER TABLE history ADD COLUMN pressed_button TEXT;",
];

const COLUMNS: &str = "id, name, is_on, brightness, reported_at_ms, kind, last_press, reading,
                       is_open, position, target, room, kelvin, warmest, coolest,
                       pressed_button";
const PLACES: Places = Places {
    is_on: 2,
    brightness: 3,
    is_open: 8,
    position: 9,
    target: 10,
    kelvin: 12,
    warmest: 13,
    coolest: 14,
};

#[derive(Clone)]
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

    /// Copies the database into a new file, consistently even while the home runs,
    /// and returns the version of its schema.
    pub fn snapshot_into(&self, file: &Path) -> Result<u32, StorageFailed> {
        let connection = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let file = file
            .to_str()
            .ok_or_else(|| StorageFailed("the snapshot path is not UTF-8".into()))?;
        connection
            .execute("VACUUM INTO ?1", [file])
            .map_err(failed)?;
        connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(failed)
    }

    pub fn automations(&self) -> SqliteAutomations {
        SqliteAutomations::sharing(self.0.clone())
    }

    pub fn scenes(&self) -> SqliteScenes {
        SqliteScenes::sharing(self.0.clone())
    }

    pub fn place(&self) -> SqlitePlace {
        SqlitePlace::sharing(self.0.clone())
    }

    pub fn keys(&self) -> SqliteKeys {
        SqliteKeys::sharing(self.0.clone())
    }

    pub fn history(&self) -> SqliteHistory {
        SqliteHistory::sharing(self.0.clone())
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
        let mut levels = levels_of(&connection, None).map_err(failed)?;
        let mut buttons = buttons_of(&connection, None).map_err(failed)?;
        let devices = statement.query_map([], device_from).map_err(failed)?;
        devices
            .map(|device| {
                let device = device?;
                let levels = levels.remove(device.id()).unwrap_or_default();
                let buttons = buttons.remove(device.id()).unwrap_or_default();
                Ok(device.with_levels(levels).with_buttons(buttons))
            })
            .collect::<Result<_, _>>()
            .map_err(failed)
    }

    fn find(&self, id: &DeviceId) -> Result<Option<Device>, StorageFailed> {
        let query = format!("SELECT {COLUMNS} FROM devices WHERE id = ?1");
        let connection = self.lock();
        let device = connection.query_row(&query, [id.as_str()], device_from);
        let Some(device) = device.optional().map_err(failed)? else {
            return Ok(None);
        };
        let mut levels = levels_of(&connection, Some(id)).map_err(failed)?;
        let mut buttons = buttons_of(&connection, Some(id)).map_err(failed)?;
        Ok(Some(
            device
                .with_levels(levels.remove(id).unwrap_or_default())
                .with_buttons(buttons.remove(id).unwrap_or_default()),
        ))
    }

    fn save(&self, device: Device) -> Result<(), StorageFailed> {
        let of_kind = |kind| SettingColumns {
            kind,
            ..SettingColumns::default()
        };
        let kind = device.kind();
        let pressed_button = match &kind {
            Kind::Button(Some(pressed)) => pressed.which.as_ref().map(ButtonName::as_str),
            _ => None,
        };
        let (setting, reported_at, last_press, reading) = match &kind {
            Kind::Controlled(State { value, reported_at }) => {
                ((*value).into(), Some(*reported_at), None, None)
            }
            Kind::Button(last_press) => (
                of_kind("button"),
                last_press.as_ref().map(|pressed| pressed.at),
                last_press.as_ref().map(|pressed| press_name(pressed.press)),
                None,
            ),
            Kind::Sensor { sense, last } => (
                of_kind(match sense {
                    Sense::Contact => "contact",
                    Sense::Motion => "motion",
                }),
                last.map(|sensed| sensed.at),
                None,
                last.map(|sensed| reading_name(sensed.reading)),
            ),
            Kind::Climate => (of_kind("climate"), None, None, None),
        };
        let reported_at_ms = reported_at.map(millis_since_epoch).transpose()?;
        let mut connection = self.lock();
        let transaction = connection.transaction().map_err(failed)?;
        transaction
            .execute(
                "INSERT INTO devices (id, name, is_on, brightness, reported_at_ms, kind, last_press,
                                      reading, is_open, position, target, room, kelvin,
                                      warmest, coolest, pressed_button)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
                 ON CONFLICT (id) DO UPDATE SET
                     name = excluded.name,
                     is_on = excluded.is_on,
                     brightness = excluded.brightness,
                     reported_at_ms = excluded.reported_at_ms,
                     kind = excluded.kind,
                     last_press = excluded.last_press,
                     reading = excluded.reading,
                     is_open = excluded.is_open,
                     position = excluded.position,
                     target = excluded.target,
                     room = excluded.room,
                     kelvin = excluded.kelvin,
                     warmest = excluded.warmest,
                     coolest = excluded.coolest,
                     pressed_button = excluded.pressed_button",
                params![
                    device.id().as_str(),
                    device.name(),
                    setting.is_on,
                    setting.brightness,
                    reported_at_ms,
                    setting.kind,
                    last_press,
                    reading,
                    setting.is_open,
                    setting.position,
                    setting.target,
                    device.room(),
                    setting.kelvin,
                    setting.warmest,
                    setting.coolest,
                    pressed_button
                ],
            )
            .map_err(failed)?;
        save_levels(&transaction, &device).map_err(failed)?;
        save_buttons(&transaction, &device).map_err(failed)?;
        transaction.commit().map_err(failed)
    }
}

fn save_levels(connection: &Connection, device: &Device) -> rusqlite::Result<()> {
    let id = device.id().as_str();
    connection.execute("DELETE FROM levels WHERE device = ?1", [id])?;
    for (measure, measured) in device.levels() {
        connection.execute(
            "INSERT INTO levels (device, measure, value, noted, recent_high, recent_low)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                id,
                measure.name(),
                measured.map(|measured| measured.last.tenths()),
                measured.map(|measured| measured.noted.tenths()),
                measured.map(|measured| measured.recent_high.tenths()),
                measured.map(|measured| measured.recent_low.tenths())
            ],
        )?;
    }
    Ok(())
}

fn save_buttons(connection: &Connection, device: &Device) -> rusqlite::Result<()> {
    let id = device.id().as_str();
    connection.execute("DELETE FROM buttons WHERE device = ?1", [id])?;
    for (position, name) in device.buttons().iter().enumerate() {
        connection.execute(
            "INSERT INTO buttons (device, position, name) VALUES (?1, ?2, ?3)",
            params![id, position as i64, name.as_str()],
        )?;
    }
    Ok(())
}

fn buttons_of(
    connection: &Connection,
    device: Option<&DeviceId>,
) -> rusqlite::Result<HashMap<DeviceId, Vec<ButtonName>>> {
    let mut statement = connection.prepare(
        "SELECT device, name FROM buttons WHERE ?1 IS NULL OR device = ?1
         ORDER BY device, position",
    )?;
    let mut rows = statement.query([device.map(DeviceId::as_str)])?;
    let mut buttons: HashMap<DeviceId, Vec<ButtonName>> = HashMap::new();
    while let Some(row) = rows.next()? {
        let device = DeviceId::new(row.get::<_, String>(0)?);
        let name = button_name_from(1, &row.get::<_, String>(1)?)?;
        buttons.entry(device).or_default().push(name);
    }
    Ok(buttons)
}

/// The button a press was on, on a switch that has several.
pub(crate) fn pressed_button_from(
    row: &Row,
    column: usize,
) -> rusqlite::Result<Option<ButtonName>> {
    let name = row.get::<_, Option<String>>(column)?;
    name.map(|name| button_name_from(column, &name)).transpose()
}

fn button_name_from(column: usize, name: &str) -> rusqlite::Result<ButtonName> {
    ButtonName::new(name).map_err(|invalid| {
        rusqlite::Error::FromSqlConversionFailure(column, Type::Text, Box::new(invalid))
    })
}

fn levels_of(
    connection: &Connection,
    device: Option<&DeviceId>,
) -> rusqlite::Result<HashMap<DeviceId, Levels>> {
    let mut statement = connection.prepare(
        "SELECT device, measure, value, noted, recent_high, recent_low FROM levels
         WHERE ?1 IS NULL OR device = ?1",
    )?;
    let mut rows = statement.query([device.map(DeviceId::as_str)])?;
    let mut levels: HashMap<DeviceId, Levels> = HashMap::new();
    while let Some(row) = rows.next()? {
        let measure = measure_from(1, &row.get::<_, String>(1)?)?;
        let measured = match row.get::<_, Option<i64>>(2)? {
            Some(last) => Some(Measured {
                last: level_from(2, measure, last)?,
                noted: level_from(3, measure, row.get(3)?)?,
                recent_high: level_from(4, measure, row.get(4)?)?,
                recent_low: level_from(5, measure, row.get(5)?)?,
            }),
            None => None,
        };
        let device = DeviceId::new(row.get::<_, String>(0)?);
        levels.entry(device).or_default().insert(measure, measured);
    }
    Ok(levels)
}

pub(crate) fn measure_from(column: usize, name: &str) -> rusqlite::Result<Measure> {
    Measure::named(name).ok_or_else(|| unknown(column, "measure", name))
}

pub(crate) fn level_from(column: usize, measure: Measure, tenths: i64) -> rusqlite::Result<Level> {
    Level::from_tenths(measure, tenths).map_err(|invalid| unreadable(column, invalid))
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

pub(crate) fn millis_since_epoch(time: SystemTime) -> Result<i64, StorageFailed> {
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
    Ok(roomless_device_from(row)?.in_room(row.get(11)?))
}

fn roomless_device_from(row: &Row) -> rusqlite::Result<Device> {
    let id = DeviceId::new(row.get::<_, String>(0)?);
    let name: String = row.get(1)?;
    let kind: String = row.get(5)?;
    if let Some(value) = setting_from(row, &kind, &PLACES)? {
        let reported_at = time_from(4, row.get(4)?)?;
        return Ok(Device::controlled(id, name, State { value, reported_at }));
    }
    match kind.as_str() {
        "contact" => Ok(Device::sensor(id, name, Sense::Contact, sensed_from(row)?)),
        "motion" => Ok(Device::sensor(id, name, Sense::Motion, sensed_from(row)?)),
        "climate" => Ok(Device::climate(id, name)),
        "button" => Ok(Device::button(id, name, last_press_from(row)?)),
        kind => Err(unknown(5, "kind", kind)),
    }
}

fn last_press_from(row: &Row) -> rusqlite::Result<Option<Pressed>> {
    let Some(press) = row.get::<_, Option<String>>(6)? else {
        return Ok(None);
    };
    let press = press_from(6, &press)?;
    let at = time_from(4, row.get(4)?)?;
    let which = pressed_button_from(row, 15)?;
    Ok(Some(Pressed { press, which, at }))
}

pub(crate) fn press_from(column: usize, name: &str) -> rusqlite::Result<Press> {
    match name {
        "short" => Ok(Press::Short),
        "double" => Ok(Press::Double),
        "long" => Ok(Press::Long),
        press => Err(unknown(column, "press", press)),
    }
}

fn sensed_from(row: &Row) -> rusqlite::Result<Option<Sensed>> {
    let Some(reading) = row.get::<_, Option<String>>(7)? else {
        return Ok(None);
    };
    let reading = reading_from(7, &reading)?;
    let at = time_from(4, row.get(4)?)?;
    Ok(Some(Sensed { reading, at }))
}

pub(crate) fn reading_name(reading: Reading) -> &'static str {
    match reading {
        Reading::Open => "open",
        Reading::Closed => "closed",
        Reading::Motion => "motion",
        Reading::NoMotion => "no_motion",
    }
}

pub(crate) fn reading_from(column: usize, name: &str) -> rusqlite::Result<Reading> {
    match name {
        "open" => Ok(Reading::Open),
        "closed" => Ok(Reading::Closed),
        "motion" => Ok(Reading::Motion),
        "no_motion" => Ok(Reading::NoMotion),
        reading => Err(unknown(column, "reading", reading)),
    }
}

pub(crate) fn time_from(column: usize, millis_since_epoch: i64) -> rusqlite::Result<SystemTime> {
    let millis = u64::try_from(millis_since_epoch).map_err(|error| unreadable(column, error))?;
    Ok(UNIX_EPOCH + Duration::from_millis(millis))
}

pub(crate) fn unreadable(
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
    use application::{Place, ports::PlaceRepository};
    use domain::{
        Action, AlertText, Automation, AutomationId, Brightness, CommandRequest, Condition,
        CoverValue, Crossing, Days, Lasting, Level, LightValue, Location, Measure, Measured, OnOff,
        Position, Press, Pressed, Reading, SceneId, Sense, Sensed, Setting, State, SunEvent,
        SunOffset, Target, TimeOfDay, TimeWindow, Trigger, Weekday,
    };
    use std::time::{Duration, SystemTime};
    use tempfile::TempDir;

    fn light(id: &str, on_off: OnOff, brightness: Option<i64>) -> Device {
        let value = Setting::Light(LightValue {
            on_off,
            brightness: brightness.map(|percent| Brightness::new(percent).unwrap()),
            white: None,
        });
        let reported_at = SystemTime::UNIX_EPOCH + Duration::from_millis(1_797_548_000_123);
        Device::controlled(DeviceId::new(id), id, State { value, reported_at })
    }

    fn controlled(id: &str, value: Setting) -> Device {
        let reported_at = SystemTime::UNIX_EPOCH + Duration::from_millis(1_797_548_000_123);
        Device::controlled(DeviceId::new(id), id, State { value, reported_at })
    }

    fn cover(open: bool, position: Option<i64>) -> Setting {
        let position = position.map(|percent| Position::new(percent).unwrap());
        Setting::Cover(CoverValue { open, position })
    }

    #[test]
    fn a_snapshot_is_a_database_of_its_own_with_the_same_devices_and_schema() {
        let folder = TempDir::new().unwrap();
        let devices = database(&folder);
        let kitchen = light("kitchen", OnOff::On, None);
        devices.save(kitchen.clone()).unwrap();
        let copy = folder.path().join("copy.db");

        let schema = devices.snapshot_into(&copy).unwrap();

        assert_eq!(schema as usize, SCHEMA_CHANGES.len());
        devices.save(light("cellar", OnOff::Off, None)).unwrap();
        assert_eq!(SqliteDevices::open(&copy).unwrap().all(), Ok(vec![kitchen]));
        assert!(
            devices.snapshot_into(&copy).is_err(),
            "an existing file is not overwritten"
        );
    }

    #[test]
    fn devices_are_kept_in_their_room_until_taken_out() {
        let folder = TempDir::new().unwrap();
        let devices = database(&folder);
        let light = light("kitchen", OnOff::On, None);
        for room in [None, Some("Upstairs"), Some("Ground floor"), None] {
            let light = light.clone().in_room(room.map(str::to_owned));
            devices.save(light.clone()).unwrap();
            assert_eq!(devices.all(), Ok(vec![light.clone()]));
            assert_eq!(devices.find(light.id()).unwrap(), Some(light));
        }
    }

    fn white_light(percent: Option<i64>, kelvin: i64, tones: (i64, i64)) -> Setting {
        let temperature = |kelvin| domain::ColorTemperature::new(kelvin).unwrap();
        let tones = domain::WhiteTones::new(temperature(tones.0), temperature(tones.1)).unwrap();
        Setting::Light(LightValue {
            on_off: OnOff::On,
            brightness: percent.map(|percent| Brightness::new(percent).unwrap()),
            white: Some(domain::White {
                tones,
                temperature: temperature(kelvin),
            }),
        })
    }

    #[test]
    fn lights_with_white_tones_are_kept_with_their_white() {
        let folder = TempDir::new().unwrap();
        let devices = database(&folder);
        for value in [
            white_light(Some(40), 2700, (2200, 6500)),
            white_light(None, 4000, (2700, 4000)),
        ] {
            let device = controlled("lamp", value);
            devices.save(device.clone()).unwrap();
            assert_eq!(database(&folder).all(), Ok(vec![device]));
        }

        for (change, index) in [
            ("kelvin = 999", 12),
            ("warmest = 99999", 13),
            ("coolest = 0", 14),
            ("warmest = 5000, coolest = 3000", 13),
        ] {
            devices
                .save(controlled(
                    "lamp",
                    white_light(Some(40), 2700, (2200, 6500)),
                ))
                .unwrap();
            let corrupt = format!("UPDATE devices SET {change}");
            devices.lock().execute(&corrupt, []).unwrap();
            let Err(StorageFailed(reason)) = devices.all() else {
                panic!("a light with {change} cannot be read");
            };
            assert!(reason.contains(&format!("index: {index}")), "{reason}");
        }
    }

    #[test]
    fn plugs_covers_and_thermostats_are_kept() {
        let folder = TempDir::new().unwrap();
        let devices = database(&folder);
        let target = Setting::Thermostat(Target::from_tenths(195).unwrap());
        for value in [
            Setting::Plug(OnOff::On),
            Setting::Plug(OnOff::Off),
            cover(true, Some(40)),
            cover(false, Some(0)),
            cover(true, None),
            target,
        ] {
            let device = controlled("device", value);
            devices.save(device.clone()).unwrap();
            assert_eq!(database(&folder).all(), Ok(vec![device]));
        }

        for (value, column, corrupt, index) in [
            (cover(true, Some(40)), "position", 101, 9),
            (target, "target", 49, 10),
        ] {
            devices.save(controlled("device", value)).unwrap();
            let change = format!("UPDATE devices SET {column} = {corrupt}");
            devices.lock().execute(&change, []).unwrap();
            let Err(StorageFailed(reason)) = devices.all() else {
                panic!("a {column} of {corrupt} cannot be read");
            };
            assert!(reason.contains(&format!("index: {index}")), "{reason}");
        }
    }

    #[test]
    fn automations_keep_the_command_they_send() {
        let folder = TempDir::new().unwrap();
        let automations = database(&folder).automations();
        let mut expected = Vec::new();
        for command in [
            CommandRequest::TurnOff,
            CommandRequest::Open,
            CommandRequest::Close,
            CommandRequest::Stop,
            CommandRequest::Brighten { percent: 20 },
            CommandRequest::Dim { percent: 20 },
            CommandRequest::SetPosition { percent: 40 },
            CommandRequest::SetTarget { tenths: 195 },
            CommandRequest::SetColorTemperature {
                kelvin: 2700,
                percent: None,
            },
            CommandRequest::SetColorTemperature {
                kelvin: 2200,
                percent: Some(40),
            },
        ] {
            let mut automation = after_sunset();
            automation.action.command = command;
            let id = automations.add(automation.clone()).unwrap();
            assert_eq!(automations.replace(id, automation.clone()), Ok(true));
            expected.push((id, automation));
        }
        assert_eq!(database(&folder).automations().all(), Ok(expected));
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
        let value = Setting::Light(LightValue {
            on_off: OnOff::On,
            brightness: None,
            white: None,
        });
        let reported_at = SystemTime::UNIX_EPOCH - Duration::from_secs(1);
        let kitchen = Device::controlled(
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
        newer.pragma_update(None, "user_version", 19).unwrap();
        drop(newer);

        let Err(StorageFailed(reason)) = SqliteDevices::open(&path) else {
            panic!("a schema this version does not know cannot be used");
        };

        let expected =
            "the database comes from a newer version (schema 19, this version knows up to 18)";
        assert_eq!(reason, expected);
    }

    fn button(id: &str, last_press: Option<Press>) -> Device {
        let at = SystemTime::UNIX_EPOCH + Duration::from_millis(1_797_548_000_456);
        let last_press = last_press.map(|press| Pressed {
            press,
            which: None,
            at,
        });
        Device::button(DeviceId::new(id), id, last_press)
    }

    #[test]
    fn sensors_are_kept_with_their_last_reading() {
        let folder = TempDir::new().unwrap();
        let devices = database(&folder);
        let at = SystemTime::UNIX_EPOCH + Duration::from_millis(1_797_548_000_456);
        let sensor = |id: &str, sense, reading: Option<Reading>| {
            let last = reading.map(|reading| Sensed { reading, at });
            Device::sensor(DeviceId::new(id), id, sense, last)
        };
        let sensors = [
            sensor("a", Sense::Contact, Some(Reading::Open)),
            sensor("b", Sense::Contact, Some(Reading::Closed)),
            sensor("c", Sense::Contact, None),
            sensor("d", Sense::Motion, Some(Reading::Motion)),
            sensor("e", Sense::Motion, Some(Reading::NoMotion)),
        ];
        for sensor in sensors.clone() {
            devices.save(sensor).unwrap();
        }

        assert_eq!(database(&folder).all(), Ok(sensors.to_vec()));

        devices
            .lock()
            .execute("UPDATE devices SET reading = 'ajar'", [])
            .unwrap();
        let Err(StorageFailed(reason)) = devices.all() else {
            panic!("a door ajar cannot be read");
        };
        let expected = "Conversion error from type Text at index: 7, unknown reading: ajar";
        assert_eq!(reason, expected);
    }

    #[test]
    fn devices_are_kept_with_their_levels() {
        let folder = TempDir::new().unwrap();
        let devices = database(&folder);
        let level = |measure, value| Level::new(measure, value).unwrap();
        let measured = |last, noted| {
            Some(Measured {
                last,
                noted,
                recent_high: level(Measure::Temperature, -3.0),
                recent_low: level(Measure::Temperature, -4.5),
            })
        };
        let bedroom = Device::climate(DeviceId::new("bedroom"), "Bedroom").with_levels(
            [
                (
                    Measure::Temperature,
                    measured(
                        level(Measure::Temperature, -3.5),
                        level(Measure::Temperature, -4.0),
                    ),
                ),
                (Measure::Humidity, None),
            ]
            .into(),
        );
        let battery = level(Measure::Battery, 12.5);
        let remote = button("remote", Some(Press::Short))
            .with_levels([(Measure::Battery, Some(Measured::first(battery)))].into());
        devices.save(bedroom.clone()).unwrap();
        devices.save(remote.clone()).unwrap();

        let reopened = database(&folder);
        assert_eq!(reopened.all(), Ok(vec![bedroom.clone(), remote.clone()]));
        assert_eq!(reopened.find(bedroom.id()), Ok(Some(bedroom)));
        assert_eq!(reopened.find(remote.id()), Ok(Some(remote)));
        let without = Device::climate(DeviceId::new("bedroom"), "Bedroom");
        devices.save(without.clone()).unwrap();
        assert_eq!(devices.find(without.id()), Ok(Some(without)));
    }

    #[test]
    fn a_level_this_version_does_not_understand_is_reported() {
        let folder = TempDir::new().unwrap();
        let devices = database(&folder);
        let battery = Level::new(Measure::Battery, 90.0).unwrap();
        let levels = [(Measure::Battery, Some(Measured::first(battery)))];
        let remote = button("remote", None).with_levels(levels.into());
        devices.save(remote.clone()).unwrap();
        let corrupt = |change: &str| devices.lock().execute(change, []).unwrap();
        let reason = || {
            let Err(StorageFailed(reason)) = devices.find(remote.id()) else {
                panic!("a corrupt level cannot be read");
            };
            reason
        };

        corrupt("UPDATE levels SET noted = -1");
        let expected = "Conversion error from type Integer at index: 3, \
                        A battery level must be between 0% and 100%";
        assert_eq!(reason(), expected);
        corrupt("UPDATE levels SET noted = 900, measure = 'pressure'");
        let expected = "Conversion error from type Text at index: 1, unknown measure: pressure";
        assert_eq!(reason(), expected);
    }

    #[test]
    fn the_levels_of_the_tenth_version_start_from_their_last_value() {
        let folder = TempDir::new().unwrap();
        let devices = database(&folder);
        let battery = Level::new(Measure::Battery, 90.0).unwrap();
        let known = [(Measure::Battery, Some(Measured::first(battery)))];
        let remote = button("remote", None).with_levels(known.into());
        devices.save(remote.clone()).unwrap();
        devices
            .lock()
            .execute_batch(
                "DROP TABLE buttons;
                 ALTER TABLE devices DROP COLUMN pressed_button;
                 ALTER TABLE automation_triggers DROP COLUMN pressed_button;
                 ALTER TABLE history DROP COLUMN pressed_button;
                 ALTER TABLE devices DROP COLUMN kelvin;
                 ALTER TABLE devices DROP COLUMN warmest;
                 ALTER TABLE devices DROP COLUMN coolest;
                 ALTER TABLE history DROP COLUMN kelvin;
                 ALTER TABLE history DROP COLUMN warmest;
                 ALTER TABLE history DROP COLUMN coolest;
                 ALTER TABLE automations DROP COLUMN kelvin;
                 ALTER TABLE levels DROP COLUMN recent_high;
                 ALTER TABLE levels DROP COLUMN recent_low;
                 ALTER TABLE conditions DROP COLUMN reading;
                 ALTER TABLE conditions DROP COLUMN measure;
                 ALTER TABLE conditions DROP COLUMN side;
                 ALTER TABLE conditions DROP COLUMN threshold;
                 ALTER TABLE automation_triggers DROP COLUMN minutes;
                 ALTER TABLE automations DROP COLUMN alert;
                 ALTER TABLE automations DROP COLUMN target;
                 ALTER TABLE devices DROP COLUMN is_open;
                 ALTER TABLE devices DROP COLUMN position;
                 ALTER TABLE devices DROP COLUMN target;
                 ALTER TABLE devices DROP COLUMN room;
                 ALTER TABLE automations DROP COLUMN scene;
                 DROP TABLE scenes;
                 DROP TABLE scene_steps;
                 ALTER TABLE history DROP COLUMN is_open;
                 ALTER TABLE history DROP COLUMN position;
                 ALTER TABLE history DROP COLUMN target;
                 PRAGMA user_version = 10;",
            )
            .unwrap();
        drop(devices);

        assert_eq!(database(&folder).all(), Ok(vec![remote]));
    }

    #[test]
    fn automations_keep_the_scene_they_apply() {
        let folder = TempDir::new().unwrap();
        let automations = database(&folder).automations();
        let mut automation = at_half_past_seven();
        automation.action.scene = Some(SceneId::new(4));
        let id = automations.add(automation.clone()).unwrap();
        assert_eq!(automations.all(), Ok(vec![(id, automation.clone())]));
        for scene in [Some(SceneId::new(5)), None] {
            automation.action.scene = scene;
            assert_eq!(automations.replace(id, automation.clone()), Ok(true));
            assert_eq!(automations.all(), Ok(vec![(id, automation.clone())]));
        }
    }

    #[test]
    fn alerts_are_kept_with_their_automation() {
        let folder = TempDir::new().unwrap();
        let automations = database(&folder).automations();
        let mut automation = after_sunset();
        automation.action.alert = AlertText::new("The sun has set").ok();
        let id = automations.add(automation.clone()).unwrap();
        let kept = || database(&folder).automations().all();
        assert_eq!(kept(), Ok(vec![(id, automation.clone())]));

        automations.replace(id, after_sunset()).unwrap();
        assert_eq!(kept(), Ok(vec![(id, after_sunset())]));
        automations.replace(id, automation.clone()).unwrap();
        assert_eq!(kept(), Ok(vec![(id, automation)]));

        let devices = database(&folder);
        let blank = "UPDATE automations SET alert = ' '";
        devices.lock().execute(blank, []).unwrap();
        let Err(StorageFailed(reason)) = automations.all() else {
            panic!("a blank alert cannot be read");
        };
        assert!(reason.contains("index: 4"), "{reason}");
    }

    #[test]
    fn automations_triggered_by_a_duration_are_kept() {
        let folder = TempDir::new().unwrap();
        let devices = database(&folder);
        let automations = devices.automations();
        let trigger = Trigger::Lasting {
            sensor: DeviceId::new("front-door"),
            reading: Reading::Open,
            lasting: Lasting::new(10).unwrap(),
        };
        let automation = on_all(vec![trigger], &["kitchen"], CommandRequest::TurnOn);

        let id = automations.add(automation.clone()).unwrap();

        let kept = database(&folder).automations().all();
        assert_eq!(kept, Ok(vec![(id, automation)]));
        devices
            .lock()
            .execute("UPDATE automation_triggers SET minutes = 0", [])
            .unwrap();
        let Err(StorageFailed(reason)) = automations.all() else {
            panic!("a corrupt duration cannot be read");
        };
        let expected = "Conversion error from type Integer at index: 12, \
                        A duration must be between 1 and 1440 minutes";
        assert_eq!(reason, expected);
    }

    #[test]
    fn automations_triggered_by_a_level_are_kept() {
        let folder = TempDir::new().unwrap();
        let devices = database(&folder);
        let automations = devices.automations();
        let expecting = |crossing, measure, value| Trigger::Level {
            device: DeviceId::new("bedroom"),
            crossing,
            threshold: Level::new(measure, value).unwrap(),
        };
        let automation = on_all(
            vec![
                expecting(Crossing::Above, Measure::Temperature, 25.5),
                expecting(Crossing::Below, Measure::Battery, 15.0),
            ],
            &["kitchen"],
            CommandRequest::TurnOn,
        );

        let id = automations.add(automation.clone()).unwrap();

        let kept = database(&folder).automations().all();
        assert_eq!(kept, Ok(vec![(id, automation)]));
        devices
            .lock()
            .execute("UPDATE automation_triggers SET crossing = 'around'", [])
            .unwrap();
        let Err(StorageFailed(reason)) = automations.all() else {
            panic!("a corrupt crossing cannot be read");
        };
        let expected = "Conversion error from type Text at index: 10, unknown crossing: around";
        assert_eq!(reason, expected);
    }

    #[test]
    fn automations_triggered_by_a_sensor_are_kept() {
        let folder = TempDir::new().unwrap();
        let automations = database(&folder).automations();
        let expecting = |sensor: &str, reading| Trigger::Sensor {
            sensor: DeviceId::new(sensor),
            reading,
        };
        let automation = on_all(
            vec![
                expecting("front-door", Reading::Open),
                expecting("hallway", Reading::NoMotion),
            ],
            &["kitchen"],
            CommandRequest::TurnOn,
        );

        let id = automations.add(automation.clone()).unwrap();

        let kept = database(&folder).automations().all();
        assert_eq!(kept, Ok(vec![(id, automation)]));
    }

    fn named(name: &str) -> ButtonName {
        ButtonName::new(name).unwrap()
    }

    fn switch(pressed: Option<&str>) -> Device {
        let last_press = pressed.map(|which| Pressed {
            press: Press::Long,
            which: Some(named(which)),
            at: UNIX_EPOCH + Duration::from_secs(1),
        });
        Device::button(DeviceId::new("switch"), "Switch", last_press)
            .with_buttons(["On", "Up", "Down", "Off"].map(named).to_vec())
    }

    #[test]
    fn the_buttons_of_a_switch_are_kept_in_order_and_replaced() {
        let folder = TempDir::new().unwrap();
        let devices = database(&folder);
        let id = DeviceId::new("switch");
        devices.save(switch(None)).unwrap();
        devices.save(button("hall", None)).unwrap();
        assert_eq!(devices.find(&id), Ok(Some(switch(None))));

        let changed = switch(Some("On")).with_buttons(vec![named("On")]);
        devices.save(changed.clone()).unwrap();
        assert_eq!(database(&folder).find(&id), Ok(Some(changed)));

        let blank = "UPDATE buttons SET name = ' '";
        devices.lock().execute(blank, []).unwrap();
        let Err(StorageFailed(reason)) = devices.find(&id) else {
            panic!("a button without a name cannot be read");
        };
        let expected = "Conversion error from type Text at index: 1, \
                        A name must have between 1 and 40 characters";
        assert_eq!(reason, expected);
    }

    #[test]
    fn an_automation_keeps_the_button_that_starts_it() {
        let folder = TempDir::new().unwrap();
        let press = |which| Trigger::Press {
            button: DeviceId::new("switch"),
            which,
            press: Press::Short,
        };
        let triggers = vec![press(Some(named("Off"))), press(None)];
        let automation = on_all(triggers, &["kitchen"], CommandRequest::TurnOff);
        let id = database(&folder)
            .automations()
            .add(automation.clone())
            .unwrap();

        let kept = database(&folder).automations().all();
        assert_eq!(kept, Ok(vec![(id, automation)]));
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
            switch(Some("Off")),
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
        let trigger = Trigger::Press {
            which: None,
            button: DeviceId::new("hall-button"),
            press,
        };
        timed(trigger, light, command)
    }

    fn timed(trigger: Trigger, light: &str, command: CommandRequest) -> Automation {
        on_all(vec![trigger], &[light], command)
    }

    fn on_all(triggers: Vec<Trigger>, lights: &[&str], command: CommandRequest) -> Automation {
        let action = Action {
            devices: lights.iter().map(|light| DeviceId::new(*light)).collect(),
            command,
            alert: None,
            scene: None,
        };
        let name = format!("Automation of {}", lights.join("+"));
        Automation::new(&name, triggers, action).unwrap()
    }

    fn evening() -> Automation {
        let press = Trigger::Press {
            which: None,
            button: DeviceId::new("hall-button"),
            press: Press::Double,
        };
        let sunset = Trigger::Sun {
            event: SunEvent::Sunset,
            offset: SunOffset::new(-15).unwrap(),
        };
        let seven = Trigger::At(TimeOfDay::new(19, 0).unwrap());
        on_all(
            vec![press, sunset, seven],
            &["living-room", "kitchen", "porch"],
            CommandRequest::SetBrightness { percent: 60 },
        )
    }

    #[test]
    fn every_trigger_and_light_of_an_automation_is_kept_in_order() {
        let folder = TempDir::new().unwrap();
        let automations = database(&folder).automations();
        let id = automations.add(evening()).unwrap();
        let other = automations.add(at_half_past_seven()).unwrap();

        let expected = vec![(id, evening()), (other, at_half_past_seven())];
        assert_eq!(database(&folder).automations().all(), Ok(expected));
        automations.replace(id, before_sunrise()).unwrap();
        automations.replace(other, evening()).unwrap();
        let expected = vec![(id, before_sunrise()), (other, evening())];
        assert_eq!(database(&folder).automations().all(), Ok(expected));
    }

    #[test]
    fn a_removed_automation_leaves_no_trigger_or_light_behind() {
        let folder = TempDir::new().unwrap();
        let devices = database(&folder);
        let automations = devices.automations();
        let id = automations.add(evening()).unwrap();
        automations.remove(id).unwrap();

        let leftovers: i64 = devices
            .lock()
            .query_row(
                "SELECT (SELECT count(*) FROM automation_triggers)
                      + (SELECT count(*) FROM automation_lights)",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(leftovers, 0);
        let next = automations.add(at_half_past_seven()).unwrap();
        assert_eq!(automations.all(), Ok(vec![(next, at_half_past_seven())]));
    }

    #[test]
    fn the_automations_of_the_seventh_version_keep_their_trigger_and_light() {
        let folder = TempDir::new().unwrap();
        let path = folder.path().join("home.db");
        let seventh_version = Connection::open(&path).unwrap();
        for change in &SCHEMA_CHANGES[..7] {
            seventh_version.execute_batch(change).unwrap();
        }
        seventh_version
            .execute_batch(
                "INSERT INTO automations (name, trigger, sun_event, offset_minutes, device,
                                          command, percent)
                 VALUES ('Automation of living-room', 'sun', 'sunrise', -30, 'living-room',
                         'set_brightness', 40);
                 INSERT INTO automations (name, trigger, button, press, device, command)
                 VALUES ('Automation of kitchen', 'press', 'hall-button', 'short', 'kitchen',
                         'turn_on');
                 INSERT INTO conditions (automation, position, kind, days)
                 VALUES (2, 0, 'days', 3);
                 PRAGMA user_version = 7;",
            )
            .unwrap();
        drop(seventh_version);

        let automations = SqliteDevices::open(&path).unwrap().automations();

        let pressed = automation(Press::Short, "kitchen", CommandRequest::TurnOn).only_when(vec![
            Condition::Days(Days::new(&[Weekday::Monday, Weekday::Tuesday]).unwrap()),
        ]);
        let expected = vec![
            (AutomationId::new(1), before_sunrise()),
            (AutomationId::new(2), pressed),
        ];
        assert_eq!(automations.all(), Ok(expected));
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

    fn at_half_past_seven() -> Automation {
        let half_past_seven = TimeOfDay::new(7, 30).unwrap();
        timed(
            Trigger::At(half_past_seven),
            "kitchen",
            CommandRequest::TurnOn,
        )
    }

    fn before_sunrise() -> Automation {
        let trigger = Trigger::Sun {
            event: SunEvent::Sunrise,
            offset: SunOffset::new(-30).unwrap(),
        };
        timed(
            trigger,
            "living-room",
            CommandRequest::SetBrightness { percent: 40 },
        )
    }

    fn after_sunset() -> Automation {
        let trigger = Trigger::Sun {
            event: SunEvent::Sunset,
            offset: SunOffset::new(15).unwrap(),
        };
        timed(trigger, "kitchen", CommandRequest::TurnOff)
    }

    #[test]
    fn automations_triggered_by_a_time_or_the_sun_are_kept() {
        let folder = TempDir::new().unwrap();
        let automations = database(&folder).automations();
        let id = automations.add(at_half_past_seven()).unwrap();
        let other = automations.add(before_sunrise()).unwrap();
        automations.replace(id, after_sunset()).unwrap();

        let expected = vec![(id, after_sunset()), (other, before_sunrise())];
        assert_eq!(database(&folder).automations().all(), Ok(expected));
        automations.replace(other, at_half_past_seven()).unwrap();
        let expected = vec![(id, after_sunset()), (other, at_half_past_seven())];
        assert_eq!(database(&folder).automations().all(), Ok(expected));
    }

    fn with_conditions() -> Automation {
        let night = TimeWindow::new(
            TimeOfDay::new(22, 0).unwrap(),
            TimeOfDay::new(6, 0).unwrap(),
        );
        let weekend = Days::new(&[Weekday::Saturday, Weekday::Sunday]).unwrap();
        let monday = Days::new(&[Weekday::Monday]).unwrap();
        at_half_past_seven().only_when(vec![
            Condition::Between(night.unwrap()),
            Condition::Light {
                device: DeviceId::new("living-room"),
                on_off: OnOff::On,
            },
            Condition::Light {
                device: DeviceId::new("kitchen"),
                on_off: OnOff::Off,
            },
            Condition::Days(weekend),
            Condition::Days(monday),
            Condition::Sensor {
                sensor: DeviceId::new("front-door"),
                reading: Reading::Closed,
            },
            Condition::Level {
                device: DeviceId::new("bedroom"),
                side: Crossing::Above,
                threshold: Level::new(Measure::Temperature, -2.5).unwrap(),
            },
            Condition::Level {
                device: DeviceId::new("bedroom"),
                side: Crossing::Below,
                threshold: Level::new(Measure::Humidity, 60.0).unwrap(),
            },
        ])
    }

    #[test]
    fn conditions_are_kept_in_order_with_their_automation() {
        let folder = TempDir::new().unwrap();
        let automations = database(&folder).automations();
        let id = automations.add(with_conditions()).unwrap();
        let other = automations.add(after_sunset()).unwrap();

        let expected = vec![(id, with_conditions()), (other, after_sunset())];
        assert_eq!(database(&folder).automations().all(), Ok(expected));

        automations.replace(id, before_sunrise()).unwrap();
        automations.replace(other, with_conditions()).unwrap();
        let expected = vec![(id, before_sunrise()), (other, with_conditions())];
        assert_eq!(database(&folder).automations().all(), Ok(expected));
    }

    #[test]
    fn the_conditions_of_a_removed_automation_go_with_it() {
        let folder = TempDir::new().unwrap();
        let automations = database(&folder).automations();
        let id = automations.add(with_conditions()).unwrap();
        automations.remove(id).unwrap();

        let reused = automations.add(at_half_past_seven()).unwrap();

        assert_eq!(reused, id);
        assert_eq!(automations.all(), Ok(vec![(id, at_half_past_seven())]));
    }

    #[test]
    fn a_condition_this_version_does_not_understand_is_reported() {
        let folder = TempDir::new().unwrap();
        let devices = database(&folder);
        let automations = devices.automations();
        automations.add(with_conditions()).unwrap();
        let corrupt = |change: &str| devices.lock().execute(change, []).unwrap();
        let reason = || {
            let Err(StorageFailed(reason)) = automations.all() else {
                panic!("a corrupt condition cannot be read");
            };
            reason
        };

        corrupt("UPDATE conditions SET days = 0 WHERE kind = 'days'");
        let expected = "Conversion error from type Integer at index: 6, Choose at least one day";
        assert_eq!(reason(), expected);

        corrupt("UPDATE conditions SET days = 1 WHERE kind = 'days'");
        corrupt("UPDATE conditions SET to_minute = from_minute WHERE kind = 'between'");
        let expected = "Conversion error from type Integer at index: 3, \
                        A time window must end at another time than it starts";
        assert_eq!(reason(), expected);

        corrupt("UPDATE conditions SET from_minute = 1440 WHERE kind = 'between'");
        let expected = "Conversion error from type Integer at index: 2, \
                        A time must be between 00:00 and 23:59";
        assert_eq!(reason(), expected);

        corrupt("UPDATE conditions SET kind = 'moon' WHERE kind = 'between'");
        let expected = "Conversion error from type Text at index: 1, unknown condition: moon";
        assert_eq!(reason(), expected);
    }

    #[test]
    fn a_trigger_this_version_does_not_understand_is_reported() {
        let folder = TempDir::new().unwrap();
        let devices = database(&folder);
        let automations = devices.automations();
        automations.add(after_sunset()).unwrap();
        let corrupt = |change: &str| devices.lock().execute(change, []).unwrap();
        let reason = || {
            let Err(StorageFailed(reason)) = automations.all() else {
                panic!("a corrupt trigger cannot be read");
            };
            reason
        };

        corrupt("UPDATE automation_triggers SET sun_event = 'noon'");
        let expected = "Conversion error from type Text at index: 5, unknown sun event: noon";
        assert_eq!(reason(), expected);

        corrupt("UPDATE automation_triggers SET sun_event = 'sunset', offset_minutes = 721");
        let expected = "Conversion error from type Integer at index: 6, \
                        An offset must be between -720 and 720 minutes";
        assert_eq!(reason(), expected);

        corrupt("UPDATE automation_triggers SET kind = 'time', at_minute = 1440");
        let expected = "Conversion error from type Integer at index: 4, \
                        A time must be between 00:00 and 23:59";
        assert_eq!(reason(), expected);

        corrupt("UPDATE automation_triggers SET kind = 'press', button = 'b', press = 'triple'");
        let expected = "Conversion error from type Text at index: 3, unknown press: triple";
        assert_eq!(reason(), expected);

        corrupt("UPDATE automation_triggers SET kind = 'moon'");
        let expected = "Conversion error from type Text at index: 1, unknown trigger: moon";
        assert_eq!(reason(), expected);
    }

    #[test]
    fn the_automations_of_the_third_version_are_kept() {
        let folder = TempDir::new().unwrap();
        let path = folder.path().join("home.db");
        let third_version = Connection::open(&path).unwrap();
        for change in &SCHEMA_CHANGES[..3] {
            third_version.execute_batch(change).unwrap();
        }
        third_version
            .execute(
                "INSERT INTO automations (name, button, press, device, command, percent)
                 VALUES ('kitchen on a short press', 'hall-button', 'short', 'kitchen',
                         'turn_on', NULL)",
                [],
            )
            .unwrap();
        third_version
            .pragma_update(None, "user_version", 3)
            .unwrap();
        drop(third_version);

        let automations = SqliteDevices::open(&path).unwrap().automations();

        let mut kept = automation(Press::Short, "kitchen", CommandRequest::TurnOn);
        kept = Automation::new("kitchen on a short press", kept.triggers, kept.action).unwrap();
        assert_eq!(automations.all(), Ok(vec![(AutomationId::new(1), kept)]));
    }

    fn paris() -> Place {
        Place {
            location: Location::new(48.8566, 2.3522).unwrap(),
            time_zone: "Europe/Paris".into(),
        }
    }

    #[test]
    fn the_place_of_the_home_is_kept_and_replaced() {
        let folder = TempDir::new().unwrap();
        let place = database(&folder).place();
        assert_eq!(place.get(), Ok(None));

        place.set(paris()).unwrap();
        assert_eq!(database(&folder).place().get(), Ok(Some(paris())));
        let sydney = Place {
            location: Location::new(-33.8688, 151.2093).unwrap(),
            time_zone: "Australia/Sydney".into(),
        };
        place.set(sydney.clone()).unwrap();
        assert_eq!(database(&folder).place().get(), Ok(Some(sydney)));
    }

    #[test]
    fn a_place_off_the_earth_is_reported() {
        let folder = TempDir::new().unwrap();
        let devices = database(&folder);
        devices.place().set(paris()).unwrap();
        devices
            .lock()
            .execute("UPDATE place SET latitude = 91", [])
            .unwrap();

        let Err(StorageFailed(reason)) = devices.place().get() else {
            panic!("a latitude of 91 cannot be read");
        };
        assert_eq!(
            reason,
            "Conversion error from type Real at index: 0, \
             A latitude must be between -90 and 90, and a longitude between -180 and 180"
        );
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
            "Conversion error from type Text at index: 2, unknown command: blink"
        );

        corrupt("UPDATE automations SET command = 'set_brightness', percent = NULL");
        let Err(StorageFailed(reason)) = automations.all() else {
            panic!("a brightness without a percentage cannot be read");
        };
        assert!(reason.starts_with("Invalid column type Null at index: 3"));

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
