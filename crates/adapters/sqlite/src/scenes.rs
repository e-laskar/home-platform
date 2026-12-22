use crate::{
    automations::{CommandPlaces, command_columns, command_from},
    failed, lock,
};
use application::ports::{SceneRepository, StorageFailed};
use domain::{DeviceId, Scene, SceneId, SceneStep};
use rusqlite::{Connection, params, types::Type};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

pub struct SqliteScenes(Arc<Mutex<Connection>>);

impl SqliteScenes {
    pub(crate) fn sharing(connection: Arc<Mutex<Connection>>) -> Self {
        Self(connection)
    }
}

impl SceneRepository for SqliteScenes {
    fn all(&self) -> Result<Vec<(SceneId, Scene)>, StorageFailed> {
        load(&lock(&self.0)).map_err(failed)
    }

    fn add(&self, scene: Scene) -> Result<SceneId, StorageFailed> {
        let mut connection = lock(&self.0);
        let connection = connection.transaction().map_err(failed)?;
        connection
            .execute("INSERT INTO scenes (name) VALUES (?1)", [scene.name()])
            .map_err(failed)?;
        let id = connection.last_insert_rowid();
        save_steps(&connection, id, scene.steps()).map_err(failed)?;
        connection.commit().map_err(failed)?;
        Ok(SceneId::new(id as u64))
    }

    fn replace(&self, id: SceneId, scene: Scene) -> Result<bool, StorageFailed> {
        let mut connection = lock(&self.0);
        let connection = connection.transaction().map_err(failed)?;
        let id = id.value() as i64;
        let changed = connection
            .execute(
                "UPDATE scenes SET name = ?2 WHERE id = ?1",
                params![id, scene.name()],
            )
            .map_err(failed)?;
        if changed == 1 {
            save_steps(&connection, id, scene.steps()).map_err(failed)?;
        }
        connection.commit().map_err(failed)?;
        Ok(changed == 1)
    }

    fn remove(&self, id: SceneId) -> Result<bool, StorageFailed> {
        let mut connection = lock(&self.0);
        let connection = connection.transaction().map_err(failed)?;
        let id = id.value() as i64;
        let removed = connection
            .execute("DELETE FROM scenes WHERE id = ?1", [id])
            .map_err(failed)?;
        save_steps(&connection, id, &[]).map_err(failed)?;
        connection.commit().map_err(failed)?;
        Ok(removed == 1)
    }
}

fn load(connection: &Connection) -> rusqlite::Result<Vec<(SceneId, Scene)>> {
    let mut steps: HashMap<i64, Vec<SceneStep>> = HashMap::new();
    let mut statement = connection.prepare(
        "SELECT scene, device, command, percent, target, kelvin FROM scene_steps
         ORDER BY scene, position",
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let step = SceneStep {
            device: DeviceId::new(row.get::<_, String>(1)?),
            command: command_from(
                row,
                &CommandPlaces {
                    name: 2,
                    percent: 3,
                    target: 4,
                    kelvin: 5,
                },
            )?,
        };
        steps.entry(row.get(0)?).or_default().push(step);
    }
    let mut statement = connection.prepare("SELECT id, name FROM scenes ORDER BY id")?;
    let scenes = statement.query_map([], |row| {
        let id: i64 = row.get(0)?;
        let steps = steps.remove(&id).unwrap_or_default();
        let scene = Scene::new(&row.get::<_, String>(1)?, steps).map_err(|invalid| {
            rusqlite::Error::FromSqlConversionFailure(1, Type::Text, Box::new(invalid))
        })?;
        Ok((SceneId::new(id as u64), scene))
    })?;
    scenes.collect()
}

fn save_steps(connection: &Connection, scene: i64, steps: &[SceneStep]) -> rusqlite::Result<()> {
    connection.execute("DELETE FROM scene_steps WHERE scene = ?1", [scene])?;
    for (position, SceneStep { device, command }) in steps.iter().enumerate() {
        let command = command_columns(*command);
        connection.execute(
            "INSERT INTO scene_steps (scene, position, device, command, percent, target, kelvin)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                scene,
                position as i64,
                device.as_str(),
                command.name,
                command.percent,
                command.target,
                command.kelvin
            ],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SqliteDevices;
    use domain::CommandRequest;
    use tempfile::TempDir;

    fn scene(name: &str, steps: &[(&str, CommandRequest)]) -> Scene {
        let steps = steps.iter().map(|(device, command)| SceneStep {
            device: DeviceId::new(*device),
            command: *command,
        });
        Scene::new(name, steps.collect()).unwrap()
    }

    fn database(folder: &TempDir) -> SqliteDevices {
        SqliteDevices::open(&folder.path().join("home.db")).unwrap()
    }

    fn evening() -> Scene {
        scene(
            "Evening",
            &[
                ("living-room", CommandRequest::SetBrightness { percent: 40 }),
                ("heating", CommandRequest::SetTarget { tenths: 195 }),
                ("kitchen", CommandRequest::TurnOff),
                (
                    "desk-lamp",
                    CommandRequest::SetColorTemperature {
                        kelvin: 2700,
                        percent: Some(40),
                    },
                ),
                (
                    "bedside",
                    CommandRequest::SetColorTemperature {
                        kelvin: 2200,
                        percent: None,
                    },
                ),
            ],
        )
    }

    #[test]
    fn scenes_are_kept_with_their_steps_in_order() {
        let folder = TempDir::new().unwrap();
        let night = scene("Night", &[("kitchen", CommandRequest::TurnOff)]);
        let first = database(&folder).scenes().add(evening()).unwrap();
        let second = database(&folder).scenes().add(night.clone()).unwrap();

        let kept = database(&folder).scenes().all();

        assert_eq!(kept, Ok(vec![(first, evening()), (second, night)]));
    }

    #[test]
    fn a_scene_is_replaced_or_removed_only_if_it_exists() {
        let folder = TempDir::new().unwrap();
        let database = database(&folder);
        let scenes = database.scenes();
        let id = scenes.add(evening()).unwrap();
        let unknown = SceneId::new(99);
        let night = scene("Night", &[("kitchen", CommandRequest::TurnOn)]);
        let steps_kept = || -> i64 {
            let count = "SELECT count(*) FROM scene_steps";
            lock(&scenes.0)
                .query_row(count, [], |row| row.get(0))
                .unwrap()
        };

        assert_eq!(scenes.replace(unknown, night.clone()), Ok(false));
        assert_eq!(scenes.remove(unknown), Ok(false));
        assert_eq!(steps_kept(), 5);
        assert_eq!(scenes.all(), Ok(vec![(id, evening())]));

        assert_eq!(scenes.replace(id, night.clone()), Ok(true));
        assert_eq!(scenes.all(), Ok(vec![(id, night)]));
        assert_eq!(scenes.remove(id), Ok(true));
        assert_eq!(scenes.all(), Ok(vec![]));
        assert_eq!(steps_kept(), 0);
    }

    #[test]
    fn a_scene_this_version_does_not_understand_is_reported() {
        for damage in [
            "UPDATE scenes SET name = ''",
            "UPDATE scene_steps SET command = 'dance'",
        ] {
            let folder = TempDir::new().unwrap();
            let scenes = database(&folder).scenes();
            scenes.add(evening()).unwrap();
            lock(&scenes.0).execute_batch(damage).unwrap();
            assert!(scenes.all().is_err());
        }
    }
}
