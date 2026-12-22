use axum::{
    extract::{Request, State},
    http::{StatusCode, header, uri::Authority},
    middleware::Next,
    response::{IntoResponse, Response},
};
use std::{net::IpAddr, sync::Arc};

#[derive(Clone, Default)]
pub struct OwnNames(Arc<[String]>);

impl OwnNames {
    pub fn new(names: Vec<String>) -> Self {
        Self(names.into())
    }
}

pub async fn refuse_other_websites(
    State(OwnNames(names)): State<OwnNames>,
    request: Request,
    next: Next,
) -> Response {
    let host = request.headers().get(header::HOST);
    let host = host.and_then(|host| host.to_str().ok());
    if host.is_some_and(|host| is_own(host, &names)) {
        next.run(request).await
    } else {
        StatusCode::FORBIDDEN.into_response()
    }
}

fn is_own(host: &str, names: &[String]) -> bool {
    is_own_address(host)
        || host.parse::<Authority>().is_ok_and(|authority| {
            let name = authority.host();
            names.iter().any(|own| own.eq_ignore_ascii_case(name))
        })
}

fn is_own_address(host: &str) -> bool {
    let Ok(authority) = host.parse::<Authority>() else {
        return false;
    };
    let name = authority.host().to_ascii_lowercase();
    let ip = name.trim_start_matches('[').trim_end_matches(']');
    ip.parse::<IpAddr>().is_ok() || name == "localhost" || name.ends_with(".localhost")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ip_addresses_and_localhost_are_our_own_addresses() {
        for host in [
            "127.0.0.1:8080",
            "127.0.0.1",
            "192.168.1.20:8080",
            "[::1]:8080",
            "[fe80::1]",
            "localhost:8080",
            "LOCALHOST",
            "home.localhost:8080",
        ] {
            assert!(is_own_address(host), "{host} should be accepted");
        }
    }

    #[test]
    fn the_names_it_is_given_are_its_own_too_whatever_their_case_and_port() {
        let names = ["raspberrypi.local".to_owned(), "home.lan".to_owned()];
        for host in [
            "raspberrypi.local:8080",
            "RaspberryPi.Local",
            "home.lan",
            "127.0.0.1:8080",
        ] {
            assert!(is_own(host, &names), "{host} should be accepted");
        }
        for host in [
            "evil.example",
            "raspberrypi.local.evil.example",
            "pi.home.lan",
            "local",
        ] {
            assert!(!is_own(host, &names), "{host} should be refused");
        }
    }

    #[test]
    fn any_other_name_may_belong_to_another_website() {
        for host in [
            "evil.example:8080",
            "evil.example",
            "localhost.evil.example:8080",
            "127.0.0.1.evil.example",
            "notlocalhost:8080",
            "",
        ] {
            assert!(!is_own_address(host), "{host} should be refused");
        }
    }
}
