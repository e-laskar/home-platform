use crate::{
    Api,
    devices::{failure, status_of},
};
use axum::{
    extract::State,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};

/// A backup of the home as it is now, as a file to save.
pub(crate) async fn download_backup(State(api): State<Api>) -> Response {
    let home = api.home.clone();
    let archived = tokio::task::spawn_blocking(move || home.archive_now()).await;
    match archived {
        Ok(Ok((file, archive))) => (
            [
                (header::CONTENT_TYPE, "application/gzip".to_owned()),
                (
                    header::CONTENT_DISPOSITION,
                    format!("attachment; filename=\"{file}\""),
                ),
                (header::CACHE_CONTROL, "no-store".to_owned()),
            ],
            archive,
        )
            .into_response(),
        Ok(Err(error)) => failure(status_of(&error), &error.to_string()),
        Err(_) => failure(
            StatusCode::INTERNAL_SERVER_ERROR,
            "The backup stopped unexpectedly",
        ),
    }
}
