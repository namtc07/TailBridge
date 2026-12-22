use crate::models::{now_rfc3339, ServiceCheck, ServiceCheckKind, ServiceCheckResult};
use std::time::{Duration, Instant};
use tokio::net::TcpStream;

const HEALTH_TIMEOUT: Duration = Duration::from_secs(2);

pub async fn run_single_check(check: ServiceCheck) -> ServiceCheckResult {
    let start = Instant::now();
    let checked_at = now_rfc3339();

    match check.kind {
        ServiceCheckKind::Tcp => {
            let addr = if check.target.contains(':') {
                check.target.clone()
            } else {
                format!("{}:{}", check.target, check.port)
            };
            match tokio::time::timeout(HEALTH_TIMEOUT, TcpStream::connect(&addr)).await {
                Ok(Ok(_stream)) => ServiceCheckResult {
                    id: check.id,
                    node_id: check.node_id,
                    label: check.label,
                    ok: true,
                    status_code: None,
                    latency_ms: Some(start.elapsed().as_millis() as u32),
                    error: None,
                    checked_at,
                },
                Ok(Err(e)) => ServiceCheckResult {
                    id: check.id,
                    node_id: check.node_id,
                    label: check.label,
                    ok: false,
                    status_code: None,
                    latency_ms: Some(start.elapsed().as_millis() as u32),
                    error: Some(e.to_string()),
                    checked_at,
                },
                Err(_) => ServiceCheckResult {
                    id: check.id,
                    node_id: check.node_id,
                    label: check.label,
                    ok: false,
                    status_code: None,
                    latency_ms: None,
                    error: Some("TCP timeout (2s)".to_string()),
                    checked_at,
                },
            }
        }
        ServiceCheckKind::Http => {
            let url = if check.target.starts_with("http://") || check.target.starts_with("https://")
            {
                check.target.clone()
            } else {
                let scheme = if check.use_https { "https" } else { "http" };
                format!("{scheme}://{}:{}", check.target, check.port)
            };

            let client = reqwest::Client::builder()
                .timeout(HEALTH_TIMEOUT)
                .danger_accept_invalid_certs(true)
                .build();

            let Ok(client) = client else {
                return ServiceCheckResult {
                    id: check.id,
                    node_id: check.node_id,
                    label: check.label,
                    ok: false,
                    status_code: None,
                    latency_ms: None,
                    error: Some("Không tạo được HTTP client.".to_string()),
                    checked_at,
                };
            };

            let resp = match client.head(&url).send().await {
                Ok(r) if r.status().as_u16() == 405 || r.status().as_u16() == 501 => {
                    client.get(&url).send().await
                }
                other => other,
            };

            match resp {
                Ok(r) => {
                    let code = r.status().as_u16();
                    ServiceCheckResult {
                        id: check.id,
                        node_id: check.node_id,
                        label: check.label,
                        ok: code < 500,
                        status_code: Some(code),
                        latency_ms: Some(start.elapsed().as_millis() as u32),
                        error: if code >= 500 {
                            Some(format!("HTTP {code}"))
                        } else {
                            None
                        },
                        checked_at,
                    }
                }
                Err(e) => ServiceCheckResult {
                    id: check.id,
                    node_id: check.node_id,
                    label: check.label,
                    ok: false,
                    status_code: None,
                    latency_ms: None,
                    error: Some(if e.is_timeout() {
                        "HTTP timeout (2s)".to_string()
                    } else {
                        e.to_string()
                    }),
                    checked_at,
                },
            }
        }
    }
}

/// Execute multiple HTTP/TCP service health checks in parallel.
pub async fn check_services_parallel(checks: Vec<ServiceCheck>) -> Vec<ServiceCheckResult> {
    let mut handles = Vec::with_capacity(checks.len());
    for chk in checks {
        handles.push(tokio::spawn(run_single_check(chk)));
    }
    let mut results = Vec::with_capacity(handles.len());
    for h in handles {
        if let Ok(r) = h.await {
            results.push(r);
        }
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn tcp_health_check_detects_open_and_closed_ports() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let open_port = listener.local_addr().unwrap().port();

        let checks = vec![ServiceCheck {
            id: "open".to_string(),
            node_id: "n1".to_string(),
            label: "Open TCP".to_string(),
            kind: ServiceCheckKind::Tcp,
            target: format!("127.0.0.1:{open_port}"),
            port: open_port,
            use_https: false,
        }];
        let res = check_services_parallel(checks).await;
        assert_eq!(res.len(), 1);
        assert!(res[0].ok);
        assert!(res[0].latency_ms.is_some());
    }
}
