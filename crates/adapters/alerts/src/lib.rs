use application::ports::{AlertFailed, Alerts, BoxFuture};
use serde_json::json;
use std::{fmt, time::Duration};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidAddress;

impl fmt::Display for InvalidAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("it must be a server and a topic, such as https://ntfy.sh/my-home")
    }
}

impl std::error::Error for InvalidAddress {}

pub struct Ntfy {
    agent: ureq::Agent,
    server: String,
    topic: String,
    token: Option<String>,
}

const LONGEST_TOPIC: usize = 64;

impl Ntfy {
    pub fn at(address: &str, token: Option<&str>) -> Result<Self, InvalidAddress> {
        let (server, topic) = address.rsplit_once('/').ok_or(InvalidAddress)?;
        let host = server
            .strip_prefix("https://")
            .or_else(|| server.strip_prefix("http://"));
        let allowed = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
        let named = (1..=LONGEST_TOPIC).contains(&topic.len()) && topic.chars().all(allowed);
        if !named || host.is_none_or(str::is_empty) {
            return Err(InvalidAddress);
        }
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(10)))
            .build();
        Ok(Self {
            agent: config.into(),
            server: server.to_owned(),
            topic: topic.to_owned(),
            token: token.filter(|token| !token.is_empty()).map(str::to_owned),
        })
    }
}

impl Alerts for Ntfy {
    fn send<'a>(
        &'a self,
        title: &'a str,
        message: &'a str,
    ) -> BoxFuture<'a, Result<(), AlertFailed>> {
        let body = json!({ "topic": self.topic, "title": title, "message": message });
        let mut request = self.agent.post(&self.server);
        if let Some(token) = &self.token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        Box::pin(async move {
            let sent = tokio::task::spawn_blocking(move || request.send(body.to_string()));
            match sent.await {
                Ok(Ok(_)) => Ok(()),
                Ok(Err(error)) => Err(AlertFailed(error.to_string())),
                Err(error) => Err(AlertFailed(error.to_string())),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, http::HeaderMap, http::StatusCode, routing::post};
    use serde_json::Value;
    use tokio::{net::TcpListener, sync::mpsc};

    type Received = mpsc::UnboundedReceiver<(Option<String>, Value)>;

    async fn server_answering(status: StatusCode) -> (String, Received) {
        let (received, receiver) = mpsc::unbounded_channel();
        let hear = move |headers: HeaderMap, body: String| async move {
            let token = headers.get("authorization");
            let token = token.map(|token| token.to_str().unwrap().to_owned());
            let body = serde_json::from_str(&body).unwrap();
            received.send((token, body)).unwrap();
            status
        };
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server = format!("http://{}", listener.local_addr().unwrap());
        let router = Router::new().route("/", post(hear));
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        (server, receiver)
    }

    #[tokio::test]
    async fn an_alert_is_published_to_its_topic_with_its_title() {
        let (server, mut received) = server_answering(StatusCode::OK).await;
        let published = json!({
            "topic": "my_home-1", "title": "Entrée", "message": "La porte est ouverte"
        });

        for (token, expected) in [
            (None, None),
            (Some(""), None),
            (Some("tk_1"), Some("Bearer tk_1")),
        ] {
            let address = format!("{server}/my_home-1");
            let ntfy = Ntfy::at(&address, token).unwrap();
            let sent = ntfy.send("Entrée", "La porte est ouverte").await;
            assert_eq!(sent, Ok(()));
            let expected = (expected.map(str::to_owned), published.clone());
            assert_eq!(received.recv().await, Some(expected));
        }
    }

    #[tokio::test]
    async fn an_alert_that_is_refused_or_reaches_nothing_fails() {
        let (server, _received) = server_answering(StatusCode::FORBIDDEN).await;
        let refused = Ntfy::at(&format!("{server}/home"), None).unwrap();
        let Err(AlertFailed(reason)) = refused.send("Home", "Hello").await else {
            panic!("a refused alert is not sent");
        };
        assert!(reason.contains("403"), "{reason}");

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let nowhere = format!("http://{}/home", listener.local_addr().unwrap());
        drop(listener);
        let lost = Ntfy::at(&nowhere, None).unwrap();
        assert!(lost.send("Home", "Hello").await.is_err());
    }

    #[test]
    fn an_address_is_a_server_and_a_topic() {
        for address in [
            "https://ntfy.sh/my-home",
            "http://ntfy/A_1",
            &format!("https://ntfy.sh/{}", "a".repeat(64)),
        ] {
            assert!(Ntfy::at(address, None).is_ok(), "{address}");
        }
        for address in [
            "",
            "my-home",
            "https://ntfy.sh",
            "https:///my-home",
            "https://ntfy.sh/",
            "https://ntfy.sh/my home",
            "ftp://ntfy.sh/my-home",
            &format!("https://ntfy.sh/{}", "a".repeat(65)),
        ] {
            assert_eq!(
                Ntfy::at(address, None).err(),
                Some(InvalidAddress),
                "{address}"
            );
        }
        assert_eq!(
            InvalidAddress.to_string(),
            "it must be a server and a topic, such as https://ntfy.sh/my-home"
        );
    }
}
