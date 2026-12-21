use crate::{
    Api,
    devices::{failure, status_of},
    dto::PlaceDto,
};
use application::{Error, Place};
use axum::{
    Json,
    extract::{State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
};

pub(crate) async fn show_place(State(api): State<Api>) -> Response {
    match api.home.place() {
        Ok(place) => Json(place.map(PlaceDto::from)).into_response(),
        Err(error) => refused(&error),
    }
}

pub(crate) async fn set_place(
    State(api): State<Api>,
    place: Result<Json<PlaceDto>, JsonRejection>,
) -> Response {
    let place = match place {
        Ok(Json(place)) => place,
        Err(rejection) => return failure(rejection.status(), "This place is not understood"),
    };
    let place = match Place::try_from(place) {
        Ok(place) => place,
        Err(invalid) => return failure(StatusCode::UNPROCESSABLE_ENTITY, &invalid.to_string()),
    };
    match api.home.set_place(place) {
        Ok(place) => Json(PlaceDto::from(place)).into_response(),
        Err(error) => refused(&error),
    }
}

fn refused(error: &Error) -> Response {
    failure(status_of(error), &error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::api_whose_storage_fails_with;
    use axum::body::to_bytes;
    use domain::Location;
    use serde_json::{Value, json};

    async fn status_and_body(response: Response) -> (StatusCode, Value) {
        let status = response.status();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap())
    }

    fn paris_json() -> Value {
        json!({ "latitude": 48.8566, "longitude": 2.3522, "timeZone": "Europe/Paris" })
    }

    fn read(place: Value) -> Result<Json<PlaceDto>, JsonRejection> {
        Ok(Json(serde_json::from_value(place).unwrap()))
    }

    #[test]
    fn a_place_is_read_from_and_shown_as_json() {
        let paris = Place {
            location: Location::new(48.8566, 2.3522).unwrap(),
            time_zone: "Europe/Paris".into(),
        };
        let read: PlaceDto = serde_json::from_value(paris_json()).unwrap();
        assert_eq!(Place::try_from(read), Ok(paris.clone()));
        let shown = serde_json::to_value(PlaceDto::from(paris)).unwrap();
        assert_eq!(shown, paris_json());
    }

    #[tokio::test]
    async fn a_storage_failure_is_a_server_error_with_its_reason() {
        let api = || State(api_whose_storage_fails_with("disk is full"));
        let expected = (
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({ "message": "Storage failed: disk is full" }),
        );

        assert_eq!(status_and_body(show_place(api()).await).await, expected);
        let set = set_place(api(), read(paris_json())).await;
        assert_eq!(status_and_body(set).await, expected);
    }

    #[tokio::test]
    async fn a_place_off_the_earth_or_in_an_unknown_time_zone_is_refused() {
        let api = || State(api_whose_storage_fails_with("disk is full"));
        let mut off_the_earth = paris_json();
        off_the_earth["latitude"] = json!(91);
        let mut atlantis = paris_json();
        atlantis["timeZone"] = json!("Europe/Atlantis");

        let refused = [
            (
                read(off_the_earth),
                "A latitude must be between -90 and 90, and a longitude between -180 and 180",
            ),
            (read(atlantis), "Unknown time zone Europe/Atlantis"),
        ];
        for (place, message) in refused {
            let expected = (
                StatusCode::UNPROCESSABLE_ENTITY,
                json!({ "message": message }),
            );
            assert_eq!(
                status_and_body(set_place(api(), place).await).await,
                expected
            );
        }
    }
}
