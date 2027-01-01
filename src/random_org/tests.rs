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

#[tokio::test]
async fn body_limits_hold_with_and_without_content_length() {
    let (endpoint, _, task) = server(vec![(200, "abcd"), (200, "abcde")]).await;
    let client = RandomOrgClient::with_endpoint(&endpoint);
    assert_eq!(client.get_text("/quota/", &[], 4).await.unwrap(), "abcd");
    assert!(client
        .get_text("/quota/", &[], 4)
        .await
        .unwrap_err()
        .to_string()
        .contains("size limit"));
    task.abort();
    // Transfer-Encoding chunked exposes no Content-Length. Enforce the cumulative cap.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        for second in ["2\r\ncd\r\n", "3\r\ncde\r\n"] {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = [0; 512];
            let mut bytes = Vec::new();
            while !bytes.ends_with(b"\r\n\r\n") {
                let n = socket.read(&mut buf).await.unwrap();
                if n == 0 {
                    break;
                }
                bytes.extend_from_slice(&buf[..n]);
            }
            let message=format!("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n2\r\nab\r\n{second}0\r\n\r\n");
            socket.write_all(message.as_bytes()).await.unwrap();
        }
    });
    let client = RandomOrgClient::with_endpoint(&endpoint);
    assert_eq!(client.get_text("/quota/", &[], 4).await.unwrap(), "abcd");
    assert!(client
        .get_text("/quota/", &[], 4)
        .await
        .unwrap_err()
        .to_string()
        .contains("size limit"));
    task.await.unwrap();
}
#[tokio::test]
async fn inclusive_integer_api_dimensions_and_zero_quota() {
    let many: &'static str = Box::leak("1\n".repeat(10_000).into_boxed_str());
    let (endpoint, history, task) = server(vec![(200, "0\n"), (200, many)]).await;
    let client = RandomOrgClient::with_endpoint(&endpoint);
    assert!(client.fetch_real(10_001, 6).await.is_err());
    assert!(client.fetch_real(1, 1_000_000_001).await.is_err());
    assert!(history.lock().unwrap().is_empty());
    assert_eq!(
        client.fetch_real(10_000, 1_000_000_000).await.unwrap(),
        vec![1; 10_000]
    );
    assert_eq!(history.lock().unwrap().len(), 2);
    task.abort();
}
#[test]
fn exact_quota_time_and_estimation_boundaries() {
    let now = Instant::now();
    let older = now - QUOTA_INTERVAL;
    let quota = Quota {
        remaining: Some(6),
        checked_at: Some(now),
        blocked_until: Some(now),
    };
    assert!(!quota.blocked(now));
    assert!(quota.blocked(now - Duration::from_millis(1)));
    assert!(!quota.blocked(now + Duration::from_millis(1)));
    assert!(!quota.needs_check(now, 6));
    assert!(quota.needs_check(now, 7));
    assert!(!quota.needs_check(now, 5));
    let old = Quota {
        remaining: Some(6),
        checked_at: Some(older),
        blocked_until: None,
    };
    assert!(old.needs_check(now, 3));
    assert!(!old.needs_check(now - Duration::from_millis(1), 3));
    assert!(Quota::default().needs_check(now, 0));
    for (count, sides, expected) in [
        (1, 1, 0),
        (2, 6, 6),
        (3, 4, 6),
        (3, 8, 9),
        (10_000, 1_000_000_000, 300_000),
    ] {
        assert_eq!(estimated_bits(count, sides), expected);
    }
    for (count, expected) in [(1, 28), (2, 40), (3, 52), (10_000, 120_016)] {
        assert_eq!(response_limit(count), expected);
    }
}
#[tokio::test]
async fn quota_exactly_equal_to_estimated_cost_is_reused_and_then_refreshed() {
    let (endpoint, history, task) = server(vec![
        (200, "12\n"),
        (200, "1\n2\n"),
        (200, "3\n4\n"),
        (200, "0\n"),
        (200, "5\n6\n"),
    ])
    .await;
    let client = RandomOrgClient::with_endpoint(&endpoint);
    for expected in [vec![1, 2], vec![3, 4], vec![5, 6]] {
        assert_eq!(client.fetch_real(2, 6).await.unwrap(), expected);
    }
    let calls = history.lock().unwrap();
    assert_eq!(calls.len(), 5);
    assert!(calls[0].contains("quota"));
    assert!(calls[3].contains("quota"));
    drop(calls);
    task.abort();
}
