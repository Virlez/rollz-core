use super::*;
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
async fn server(
    responses: Vec<(u16, &'static str)>,
) -> (String, Arc<Mutex<Vec<String>>>, tokio::task::JoinHandle<()>) {
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = server.local_addr().unwrap();
    let calls = Arc::new(Mutex::new(Vec::new()));
    let history = calls.clone();
    let task = tokio::spawn(async move {
        let mut queue = VecDeque::from(responses);
        loop {
            let (mut stream, _) = server.accept().await.unwrap();
            let mut bytes = Vec::new();
            let mut buf = [0; 512];
            while !bytes.ends_with(b"\r\n\r\n") {
                let n = stream.read(&mut buf).await.unwrap();
                if n == 0 {
                    break;
                }
                bytes.extend_from_slice(&buf[..n]);
            }
            let text = String::from_utf8_lossy(&bytes);
            history
                .lock()
                .unwrap()
                .push(text.lines().next().unwrap().to_string());
            let (code, body) = queue.pop_front().unwrap_or((500, "unexpected request"));
            let response=format!("HTTP/1.1 {code} {}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",if code==200{"OK"}else{"Unavailable"},body.len(),body);
            stream.write_all(response.as_bytes()).await.unwrap();
        }
    });
    (format!("http://{addr}"), calls, task)
}
#[tokio::test]
async fn actual_http_client_uses_quota_then_true_random_and_reports_source() {
    let (endpoint, history, task) =
        server(vec![(200, "1000\n"), (200, "4\n6\n"), (200, "2\n")]).await;
    let client = RandomOrgClient::with_endpoint(&endpoint);
    let result = client
        .roll(
            "2d6+1d8",
            RollMode::default(),
            &RollLimits::default(),
            RandomPolicy::TrueRandomOnly,
        )
        .await
        .unwrap();
    assert_eq!(result.executions[0].result.total, 12);
    assert_eq!(
        result.executions[0].result.random_source,
        Some(RandomSource::Randomorg)
    );
    let calls = history.lock().unwrap();
    assert_eq!(calls.len(), 3);
    assert!(calls[0].contains("/quota/?format=plain"));
    assert!(calls[1].contains("/integers/?num=2&min=1&max=6&col=1&base=10&format=plain&rnd=new"));
    assert!(calls[2].contains("num=1&min=1&max=8"));
    drop(calls);
    task.abort();
}
#[tokio::test]
async fn malformed_and_http_failure_never_claim_true_random() {
    for (status, body) in [
        (200, "7\n"),
        (200, "1.5\n"),
        (200, "2\n3\n"),
        (503, "Error: exhausted\n"),
    ] {
        let (endpoint, history, task) = server(vec![(200, "1000\n"), (status, body)]).await;
        let client = RandomOrgClient::with_endpoint(&endpoint);
        assert!(client
            .draw(1, 6, RandomPolicy::TrueRandomOnly)
            .await
            .is_err());
        let fallback = client
            .draw(1, 6, RandomPolicy::PreferRandomOrg)
            .await
            .unwrap();
        assert_eq!(fallback.source, RandomSource::Crypto);
        assert!((1..=6).contains(&fallback.numbers[0]));
        assert_eq!(
            history.lock().unwrap().len(),
            2,
            "must back off from failing provider"
        );
        task.abort();
    }
}
#[tokio::test]
async fn negative_quota_blocks_random_requests_and_strict_mode() {
    let (endpoint, history, task) = server(vec![(200, "-1\n")]).await;
    let client = RandomOrgClient::with_endpoint(&endpoint);
    assert!(client
        .draw(1, 6, RandomPolicy::TrueRandomOnly)
        .await
        .is_err());
    let batch = client
        .draw(1, 6, RandomPolicy::PreferRandomOrg)
        .await
        .unwrap();
    assert_eq!(batch.source, RandomSource::Crypto);
    assert_eq!(history.lock().unwrap().len(), 1);
    task.abort();
}
#[tokio::test]
async fn invalid_input_fails_before_network() {
    let (endpoint, history, task) = server(vec![]).await;
    let client = RandomOrgClient::with_endpoint(&endpoint);
    assert!(client
        .roll(
            "101d6",
            RollMode::default(),
            &RollLimits::default(),
            RandomPolicy::PreferRandomOrg
        )
        .await
        .is_err());
    assert!(client
        .draw(0, 6, RandomPolicy::PreferRandomOrg)
        .await
        .is_err());
    assert!(history.lock().unwrap().is_empty());
    task.abort();
}
#[test]
fn operator_contact_is_required() {
    assert!(RandomOrgClient::new("").is_err());
    assert!(RandomOrgClient::new("operator@example.invalid").is_ok());
}
#[tokio::test]
async fn concurrent_draws_share_one_quota_check() {
    let (endpoint, history, task) = server(vec![(200, "1000\n"), (200, "2\n"), (200, "3\n")]).await;
    let client = RandomOrgClient::with_endpoint(&endpoint);
    let (a, b) = tokio::join!(
        client.draw(1, 6, RandomPolicy::TrueRandomOnly),
        client.draw(1, 6, RandomPolicy::TrueRandomOnly)
    );
    assert!(a.is_ok() && b.is_ok());
    let h = history.lock().unwrap();
    assert_eq!(h.iter().filter(|s| s.contains("/quota/")).count(), 1);
    assert_eq!(h.len(), 3);
    drop(h);
    task.abort();
}
