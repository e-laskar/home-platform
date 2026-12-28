use crate::settings::{Places, SettingColumns, setting_from};
use crate::{
    failed, level_from, lock, measure_from, millis_since_epoch, press_from, press_name,
    pressed_button_from, reading_from, reading_name, time_from, unknown,
};
use application::ports::{History, HistoryQuery, StorageFailed};
use domain::{AutomationId, ButtonName, Cause, Change, DeviceId, Entry, Level};
use rusqlite::{Connection, Row, params};
use std::{
    sync::{Arc, Mutex},
    time::SystemTime,
};

const PLACES: Places = Places {
    is_on: 4,
    brightness: 5,
    is_open: 13,
    position: 14,
    target: 15,
    kelvin: 16,
    warmest: 17,
    coolest: 18,
};

pub struct SqliteHistory(Arc<Mutex<Connection>>);

impl SqliteHistory {
    pub(crate) fn sharing(connection: Arc<Mutex<Connection>>) -> Self {
        Self(connection)
    }
}

impl History for SqliteHistory {
    fn record(&self, entry: Entry) -> Result<(), StorageFailed> {
        let at = millis_since_epoch(entry.at)?;
        let level = match entry.change {
            Change::Level(level) => Some(level),
            _ => None,
        };
        let pressed_button = match &entry.change {
            Change::Press(_, which) => which.as_ref().map(ButtonName::as_str),
            _ => None,
        };
        let of_kind = |kind| SettingColumns {
            kind,
            ..SettingColumns::default()
        };
        let (setting, press, reading) = match entry.change {
            Change::Setting(value) => (value.into(), None, None),
            Change::Press(press, _) => (of_kind("press"), Some(press_name(press)), None),
            Change::Reading(reading) => (of_kind("reading"), None, Some(reading_name(reading))),
            Change::Level(_) => (of_kind("level"), None, None),
        };
        let (cause, automation, automation_name) = match &entry.cause {
            Cause::Dashboard => ("dashboard", None, None),
            Cause::Device => ("device", None, None),
            Cause::Automation { id, name } => {
                ("automation", Some(id.value() as i64), Some(name.as_str()))
            }
        };
        lock(&self.0)
            .execute(
                "INSERT INTO history (device, at_ms, kind, is_on, brightness, press, cause,
                                      automation, automation_name, reading, measure, level,
                                      is_open, position, target, kelvin, warmest, coolest,
                                      pressed_button)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                         ?17, ?18, ?19)",
                params![
                    entry.device.as_str(),
                    at,
                    setting.kind,
                    setting.is_on,
                    setting.brightness,
                    press,
                    cause,
                    automation,
                    automation_name,
                    reading,
                    level.map(|level| level.measure().name()),
                    level.map(Level::tenths),
                    setting.is_open,
                    setting.position,
                    setting.target,
                    setting.kelvin,
                    setting.warmest,
                    setting.coolest,
                    pressed_button
                ],
            )
            .map_err(failed)?;
        Ok(())
    }

    fn latest(&self, query: &HistoryQuery) -> Result<Vec<(u64, Entry)>, StorageFailed> {
        let connection = lock(&self.0);
        let mut statement = connection
            .prepare(
                "SELECT id, device, at_ms, kind, is_on, brightness, press, cause, automation,
                        automation_name, reading, measure, level, is_open, position, target,
                        kelvin, warmest, coolest, pressed_button
                 FROM history
                 WHERE (?1 IS NULL OR device = ?1) AND (?2 IS NULL OR id < ?2)
                 ORDER BY id DESC
                 LIMIT ?3",
            )
            .map_err(failed)?;
        let device = query.device.as_ref().map(DeviceId::as_str);
        let before = query.before.map(|id| id as i64);
        let entries = statement
            .query_map(params![device, before, query.limit as i64], entry_from)
            .map_err(failed)?;
        entries.collect::<Result<_, _>>().map_err(failed)
    }

    fn forget_before(&self, at: SystemTime) -> Result<(), StorageFailed> {
        let at = millis_since_epoch(at)?;
        lock(&self.0)
            .execute("DELETE FROM history WHERE at_ms < ?1", [at])
            .map_err(failed)?;
        Ok(())
    }
}

fn entry_from(row: &Row) -> rusqlite::Result<(u64, Entry)> {
    let id: i64 = row.get(0)?;
    let kind: String = row.get(3)?;
    let setting = setting_from(row, &kind, &PLACES)?.map(Change::Setting);
    let change = match (setting, kind.as_str()) {
        (Some(setting), _) => setting,
        (None, "press") => {
            let press = press_from(6, &row.get::<_, String>(6)?)?;
            Change::Press(press, pressed_button_from(row, 19)?)
        }
        (None, "reading") => Change::Reading(reading_from(10, &row.get::<_, String>(10)?)?),
        (None, "level") => {
            let measure = measure_from(11, &row.get::<_, String>(11)?)?;
            Change::Level(level_from(12, measure, row.get(12)?)?)
        }
        (None, kind) => return Err(unknown(3, "change", kind)),
    };
    let cause = match row.get::<_, String>(7)?.as_str() {
        "dashboard" => Cause::Dashboard,
        "device" => Cause::Device,
        "automation" => Cause::Automation {
            id: AutomationId::new(row.get::<_, i64>(8)? as u64),
            name: row.get(9)?,
        },
        cause => return Err(unknown(7, "cause", cause)),
    };
    let entry = Entry {
        device: DeviceId::new(row.get::<_, String>(1)?),
        at: time_from(2, row.get(2)?)?,
        change,
        cause,
    };
    Ok((id as u64, entry))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SqliteDevices;
    use domain::{
        AutomationId, Brightness, Cause, Change, CoverValue, DeviceId, Level, LightValue, Measure,
        OnOff, Position, Press, Reading, Setting, Target,
    };
    use std::time::{Duration, UNIX_EPOCH};
    use tempfile::TempDir;

    fn at(millis: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_millis(millis)
    }

    fn light(device: &str, millis: u64, on_off: OnOff, percent: Option<i64>) -> Entry {
        let brightness = percent.map(|percent| Brightness::new(percent).unwrap());
        Entry {
            device: DeviceId::new(device),
            at: at(millis),
            change: Change::Setting(Setting::Light(LightValue {
                on_off,
                brightness,
                white: None,
            })),
            cause: Cause::Dashboard,
        }
    }

    fn pressed(millis: u64, press: Press) -> Entry {
        Entry {
            device: DeviceId::new("hall-button"),
            at: at(millis),
            change: Change::Press(press, None),
            cause: Cause::Device,
        }
    }

    fn by_hall_light(entry: Entry) -> Entry {
        let cause = Cause::Automation {
            id: AutomationId::new(4),
            name: "Hall light".into(),
        };
        Entry { cause, ..entry }
    }

    fn everything(limit: usize) -> HistoryQuery {
        HistoryQuery {
            device: None,
            before: None,
            limit,
        }
    }

    fn of(device: &str, before: Option<u64>, limit: usize) -> HistoryQuery {
        HistoryQuery {
            device: Some(DeviceId::new(device)),
            before,
            limit,
        }
    }

    fn kept(history: &SqliteHistory, query: &HistoryQuery) -> Vec<Entry> {
        let latest = history.latest(query).unwrap();
        latest.into_iter().map(|(_, entry)| entry).collect()
    }

    #[test]
    fn entries_are_kept_newest_first_with_their_cause_after_reopening() {
        let folder = TempDir::new().unwrap();
        let path = folder.path().join("home.db");
        let entries = [
            light("living-room", 1_000, OnOff::On, Some(40)),
            light("kitchen", 2_000, OnOff::Off, None),
            pressed(3_000, Press::Short),
            pressed(4_000, Press::Double),
            by_hall_light(light("kitchen", 5_000, OnOff::On, None)),
            pressed(6_000, Press::Long),
            Entry {
                change: Change::Reading(Reading::NoMotion),
                ..pressed(7_000, Press::Long)
            },
            Entry {
                change: Change::Setting(Setting::Plug(OnOff::On)),
                ..pressed(7_500, Press::Long)
            },
            Entry {
                change: Change::Setting(Setting::Cover(CoverValue {
                    open: true,
                    position: Position::new(40).ok(),
                })),
                ..pressed(7_600, Press::Long)
            },
            Entry {
                change: Change::Setting(Setting::Thermostat(Target::from_tenths(195).unwrap())),
                ..pressed(7_700, Press::Long)
            },
            Entry {
                change: Change::Level(Level::new(Measure::Temperature, -3.5).unwrap()),
                ..pressed(8_000, Press::Long)
            },
            Entry {
                change: Change::Setting(Setting::Light(LightValue {
                    on_off: OnOff::On,
                    brightness: Brightness::new(40).ok(),
                    white: Some(domain::White {
                        tones: domain::WhiteTones::new(
                            domain::ColorTemperature::new(2200).unwrap(),
                            domain::ColorTemperature::new(6500).unwrap(),
                        )
                        .unwrap(),
                        temperature: domain::ColorTemperature::new(2700).unwrap(),
                    }),
                })),
                ..pressed(9_000, Press::Long)
            },
            Entry {
                change: Change::Press(Press::Long, ButtonName::new("Off").ok()),
                ..pressed(9_500, Press::Long)
            },
        ];
        let history = SqliteDevices::open(&path).unwrap().history();
        for entry in entries.clone() {
            history.record(entry).unwrap();
        }
        drop(history);

        let history = SqliteDevices::open(&path).unwrap().history();
        let latest = history.latest(&everything(20)).unwrap();
        let ids: Vec<_> = latest.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, [13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1]);
        let mut newest_first = entries.to_vec();
        newest_first.reverse();
        assert_eq!(kept(&history, &everything(20)), newest_first);
        assert_eq!(kept(&history, &everything(2)), newest_first[..2]);
    }

    #[test]
    fn the_history_of_one_device_is_read_page_by_page() {
        let folder = TempDir::new().unwrap();
        let history = SqliteDevices::open(&folder.path().join("home.db"))
            .unwrap()
            .history();
        let kitchen = |millis, on_off| light("kitchen", millis, on_off, None);
        for entry in [
            kitchen(1, OnOff::On),
            pressed(2, Press::Short),
            kitchen(3, OnOff::Off),
            kitchen(4, OnOff::On),
            pressed(5, Press::Long),
        ] {
            history.record(entry).unwrap();
        }

        let first_page = history.latest(&of("kitchen", None, 2)).unwrap();
        assert_eq!(
            first_page,
            [(4, kitchen(4, OnOff::On)), (3, kitchen(3, OnOff::Off))]
        );
        let next_page = history.latest(&of("kitchen", Some(3), 2)).unwrap();
        assert_eq!(next_page, [(1, kitchen(1, OnOff::On))]);
        let before_everything = history.latest(&of("kitchen", Some(1), 2)).unwrap();
        assert_eq!(before_everything, []);
        let older_presses = HistoryQuery {
            before: Some(5),
            ..everything(20)
        };
        assert_eq!(history.latest(&older_presses).unwrap().len(), 4);
    }

    #[test]
    fn entries_older_than_a_time_are_forgotten_and_ids_are_not_reused() {
        let folder = TempDir::new().unwrap();
        let history = SqliteDevices::open(&folder.path().join("home.db"))
            .unwrap()
            .history();
        for millis in [1_000, 2_000, 3_000] {
            history.record(pressed(millis, Press::Short)).unwrap();
        }

        history.forget_before(at(2_000)).unwrap();
        assert_eq!(
            kept(&history, &everything(20)),
            [pressed(3_000, Press::Short), pressed(2_000, Press::Short)]
        );

        history.forget_before(at(10_000)).unwrap();
        history.record(pressed(11_000, Press::Long)).unwrap();
        let latest = history.latest(&everything(20)).unwrap();
        assert_eq!(latest, [(4, pressed(11_000, Press::Long))]);
    }

    #[test]
    fn an_entry_before_1970_is_refused() {
        let folder = TempDir::new().unwrap();
        let history = SqliteDevices::open(&folder.path().join("home.db"))
            .unwrap()
            .history();
        let mut entry = pressed(0, Press::Short);
        entry.at = UNIX_EPOCH - Duration::from_secs(1);

        let refused = history.record(entry);

        let reason = "the report time is before 1970: is the clock right?";
        assert_eq!(refused, Err(StorageFailed(reason.into())));
        assert_eq!(kept(&history, &everything(20)), []);
    }

    #[test]
    fn an_entry_this_version_does_not_understand_is_reported() {
        let folder = TempDir::new().unwrap();
        let devices = SqliteDevices::open(&folder.path().join("home.db")).unwrap();
        let history = devices.history();
        history
            .record(by_hall_light(light("living-room", 1, OnOff::On, Some(40))))
            .unwrap();
        history.record(pressed(2, Press::Short)).unwrap();
        let corrupt = |change: &str| devices.lock().execute(change, []).unwrap();
        let reason = || {
            let Err(StorageFailed(reason)) = history.latest(&everything(20)) else {
                panic!("a corrupt entry cannot be read");
            };
            reason
        };

        corrupt("UPDATE history SET press = 'triple' WHERE kind = 'press'");
        let expected = "Conversion error from type Text at index: 6, unknown press: triple";
        assert_eq!(reason(), expected);

        corrupt("UPDATE history SET kind = 'smoke' WHERE kind = 'press'");
        let expected = "Conversion error from type Text at index: 3, unknown change: smoke";
        assert_eq!(reason(), expected);

        corrupt("DELETE FROM history WHERE kind = 'smoke'");
        corrupt("UPDATE history SET brightness = 0");
        let expected = "Conversion error from type Integer at index: 5, \
                        Brightness must be between 1% and 100%";
        assert_eq!(reason(), expected);

        corrupt("UPDATE history SET brightness = 40, at_ms = -1");
        let expected = "Conversion error from type Integer at index: 2, \
                        number too small to fit in target type";
        assert_eq!(reason(), expected);

        corrupt("UPDATE history SET at_ms = 1, cause = 'ghost'");
        let expected = "Conversion error from type Text at index: 7, unknown cause: ghost";
        assert_eq!(reason(), expected);
    }
}
