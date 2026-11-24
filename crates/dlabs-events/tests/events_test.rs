#![allow(clippy::unwrap_used)]

use dlabs_events::{EventBus, PluginChanged, WindowLayoutUpdated};
use serde_json::json;
use tokio::time::{timeout, Duration};

#[tokio::test]
async fn test_typed_subscription_and_publishing() {
    let bus = EventBus::default();
    let mut rx = bus.subscribe::<WindowLayoutUpdated>().await;

    let payload = json!({"windows": [{"id": "app-1", "x": 100, "y": 200}]});
    let event = WindowLayoutUpdated {
        payload: payload.clone(),
    };

    let delivered = bus.publish(event).await;
    assert_eq!(delivered, 1);

    let received = timeout(Duration::from_millis(500), rx.recv())
        .await
        .unwrap()
        .unwrap();

    assert_eq!(received.payload, payload);
}

#[tokio::test]
async fn test_multiple_subscribers_and_isolation() {
    let bus = EventBus::default();
    let mut rx1 = bus.subscribe::<PluginChanged>().await;
    let mut rx2 = bus.subscribe::<PluginChanged>().await;
    let mut rx_other = bus.subscribe::<WindowLayoutUpdated>().await;

    let event = PluginChanged {
        plugin_id: "com.dlabs.editor".to_string(),
        action: "enabled".to_string(),
    };

    let delivered = bus.publish(event.clone()).await;
    assert_eq!(delivered, 2);

    let msg1 = rx1.recv().await.unwrap();
    let msg2 = rx2.recv().await.unwrap();

    assert_eq!(msg1, event);
    assert_eq!(msg2, event);

    // Other typed subscriber should not receive it
    let other_received = timeout(Duration::from_millis(100), rx_other.recv()).await;
    assert!(other_received.is_err());
}

#[tokio::test]
async fn test_raw_observer_receives_all_events() {
    let bus = EventBus::default();
    let mut raw_rx = bus.subscribe_raw();

    let event = PluginChanged {
        plugin_id: "com.dlabs.chat".to_string(),
        action: "installed".to_string(),
    };

    bus.publish(event).await;

    let raw = timeout(Duration::from_millis(500), raw_rx.recv())
        .await
        .unwrap()
        .unwrap();

    assert_eq!(raw.name, "PluginChanged");
    assert_eq!(raw.payload["plugin_id"], "com.dlabs.chat");
    assert_eq!(raw.payload["action"], "installed");
    assert!(raw.timestamp_ms > 0);
}

#[tokio::test]
async fn test_publish_raw_directly() {
    let bus = EventBus::default();
    let mut raw_rx = bus.subscribe_raw();

    bus.publish_raw("custom.event", json!({"score": 99}));

    let raw = timeout(Duration::from_millis(500), raw_rx.recv())
        .await
        .unwrap()
        .unwrap();

    assert_eq!(raw.name, "custom.event");
    assert_eq!(raw.payload["score"], 99);
}
