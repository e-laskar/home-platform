use crate::{automations::time_from_minute, unknown, unreadable};
use domain::{Condition, Days, DeviceId, OnOff, TimeWindow, Weekday};
use rusqlite::{Connection, Row, params};
use std::collections::HashMap;

pub(crate) fn save(
    connection: &Connection,
    automation: i64,
    conditions: &[Condition],
) -> rusqlite::Result<()> {
    connection.execute("DELETE FROM conditions WHERE automation = ?1", [automation])?;
    for (position, condition) in conditions.iter().enumerate() {
        let columns = Columns::of(condition);
        connection.execute(
            "INSERT INTO conditions
                 (automation, position, kind, from_minute, to_minute, device, is_on, days)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                automation,
                position as i64,
                columns.kind,
                columns.from_minute,
                columns.to_minute,
                columns.device,
                columns.is_on,
                columns.days
            ],
        )?;
    }
    Ok(())
}

pub(crate) fn load(connection: &Connection) -> rusqlite::Result<HashMap<i64, Vec<Condition>>> {
    let mut statement = connection.prepare(
        "SELECT automation, kind, from_minute, to_minute, device, is_on, days
         FROM conditions ORDER BY automation, position",
    )?;
    let mut conditions: HashMap<i64, Vec<Condition>> = HashMap::new();
    for row in statement.query_map([], |row| Ok((row.get(0)?, condition_from(row)?)))? {
        let (automation, condition) = row?;
        conditions.entry(automation).or_default().push(condition);
    }
    Ok(conditions)
}

#[derive(Default)]
struct Columns<'a> {
    kind: &'static str,
    from_minute: Option<u16>,
    to_minute: Option<u16>,
    device: Option<&'a str>,
    is_on: Option<bool>,
    days: Option<u8>,
}

impl<'a> Columns<'a> {
    fn of(condition: &'a Condition) -> Self {
        match condition {
            Condition::Between(window) => Self {
                kind: "between",
                from_minute: Some(window.from().minutes_since_midnight()),
                to_minute: Some(window.to().minutes_since_midnight()),
                ..Self::default()
            },
            Condition::Light { device, on_off } => Self {
                kind: "light",
                device: Some(device.as_str()),
                is_on: Some(*on_off == OnOff::On),
                ..Self::default()
            },
            Condition::Days(days) => Self {
                kind: "days",
                days: Some(
                    days.list()
                        .into_iter()
                        .fold(0, |bits, day| bits | 1 << day as u8),
                ),
                ..Self::default()
            },
        }
    }
}

fn condition_from(row: &Row) -> rusqlite::Result<Condition> {
    match row.get::<_, String>(1)?.as_str() {
        "between" => {
            let from = time_from_minute(2, row.get(2)?)?;
            let to = time_from_minute(3, row.get(3)?)?;
            let window = TimeWindow::new(from, to).map_err(|invalid| unreadable(3, invalid))?;
            Ok(Condition::Between(window))
        }
        "light" => Ok(Condition::Light {
            device: DeviceId::new(row.get::<_, String>(4)?),
            on_off: if row.get(5)? { OnOff::On } else { OnOff::Off },
        }),
        "days" => {
            let bits: i64 = row.get(6)?;
            let days: Vec<_> = Weekday::ALL
                .into_iter()
                .filter(|day| bits & 1 << *day as u8 != 0)
                .collect();
            let days = Days::new(&days).map_err(|invalid| unreadable(6, invalid))?;
            Ok(Condition::Days(days))
        }
        kind => Err(unknown(1, "condition", kind)),
    }
}
