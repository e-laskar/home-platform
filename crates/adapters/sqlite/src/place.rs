use crate::{failed, lock};
use application::{
    Place,
    ports::{PlaceRepository, StorageFailed},
};
use domain::Location;
use rusqlite::{Connection, OptionalExtension, params, types::Type};
use std::sync::{Arc, Mutex};

pub struct SqlitePlace(Arc<Mutex<Connection>>);

impl SqlitePlace {
    pub(crate) fn sharing(connection: Arc<Mutex<Connection>>) -> Self {
        Self(connection)
    }
}

impl PlaceRepository for SqlitePlace {
    fn get(&self) -> Result<Option<Place>, StorageFailed> {
        lock(&self.0)
            .query_row(
                "SELECT latitude, longitude, time_zone FROM place WHERE id = 1",
                [],
                |row| {
                    let location = Location::new(row.get(0)?, row.get(1)?).map_err(|invalid| {
                        rusqlite::Error::FromSqlConversionFailure(0, Type::Real, Box::new(invalid))
                    })?;
                    let time_zone = row.get(2)?;
                    Ok(Place {
                        location,
                        time_zone,
                    })
                },
            )
            .optional()
            .map_err(failed)
    }

    fn set(&self, place: Place) -> Result<(), StorageFailed> {
        lock(&self.0)
            .execute(
                "INSERT OR REPLACE INTO place (id, latitude, longitude, time_zone)
                 VALUES (1, ?1, ?2, ?3)",
                params![
                    place.location.latitude(),
                    place.location.longitude(),
                    place.time_zone
                ],
            )
            .map_err(failed)?;
        Ok(())
    }
}
