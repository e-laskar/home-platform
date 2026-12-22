use std::env;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let broker =
        env::var("HOME_PLATFORM_MQTT").unwrap_or_else(|_| "mqtt://localhost:1883".to_owned());
    let base_topic =
        env::var("HOME_PLATFORM_ZIGBEE2MQTT_TOPIC").unwrap_or_else(|_| "zigbee2mqtt".to_owned());
    zigbee_integration::run(&broker, &base_topic).await;
}
