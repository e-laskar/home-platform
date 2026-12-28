//! REST and WebSocket API, plus the static files of the dashboard.

mod access;
mod alerts;
mod automations;
mod backups;
mod devices;
mod dto;
mod history;
mod host;
mod live;
mod place;
mod rooms;
mod scenes;
#[cfg(test)]
mod testing;
mod weather;

pub use access::{Gate, require_session};
pub use host::{OwnNames, refuse_other_websites};
pub use live::LiveFeed;

use application::Home;
use axum::{
    Router,
    routing::{get, post, put},
};
use std::{path::Path, sync::Arc};
use tower_http::services::ServeDir;

#[derive(Clone)]
struct Api {
    home: Arc<Home>,
    feed: LiveFeed,
}

pub fn router(home: Arc<Home>, feed: LiveFeed, gate: Gate, dashboard: &Path) -> Router {
    let protected = Router::new()
        .route("/api/devices", get(devices::list_devices))
        .route("/api/devices/{id}/commands", post(devices::send_command))
        .route("/api/devices/{id}/name", put(devices::rename_device))
        .route("/api/devices/{id}/room", put(devices::move_device))
        .route(
            "/api/automations",
            get(automations::list_automations).post(automations::add_automation),
        )
        .route(
            "/api/automations/{id}",
            put(automations::change_automation).delete(automations::remove_automation),
        )
        .route(
            "/api/scenes",
            get(scenes::list_scenes).post(scenes::add_scene),
        )
        .route(
            "/api/scenes/{id}",
            put(scenes::change_scene).delete(scenes::remove_scene),
        )
        .route("/api/scenes/{id}/apply", post(scenes::apply_scene))
        .route("/api/rooms/lights", post(rooms::switch_lights))
        .route("/api/alerts/test", post(alerts::send_test_alert))
        .route("/api/backups/download", get(backups::download_backup))
        .route("/api/place", get(place::show_place).put(place::set_place))
        .route("/api/weather", get(weather::show_weather))
        .route("/api/history", get(history::list_history))
        .route("/api/live", get(live::live))
        .with_state(Api { home, feed })
        .merge(access::protected(gate.clone()))
        .route_layer(axum::middleware::from_fn_with_state(
            gate.clone(),
            require_session,
        ));
    protected
        .merge(access::router(gate))
        .fallback_service(ServeDir::new(dashboard))
}
