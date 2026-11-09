use reqwest::{Client, Url, header};
use std::time::Duration;

pub const USER_AGENT: &str = "klink/0.2 (+https://codeberg.org/luqenov/klink)";
const MAX_BODY: usize = 8 * 1024 * 1024;

#[derive(Clone)]
pub struct Fetcher {
    client: Client,
    retries: usize,
}

impl Fetcher {
    pub fn new(timeout: Duration, retries: usize) -> anyhow::Result<Self> {
        Ok(Self {
            client: Client::builder()
                .user_agent(USER_AGENT)
                .timeout(timeout)
                // All targets are fixed upstream hosts. Do not forward credentials via redirects.
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            retries,
        })
    }

    pub async fn text(&self, url: Url, token: Option<&str>) -> Option<String> {
        for attempt in 0..=self.retries {
            let mut request = self.client.get(url.clone());
            if let Some(token) = token {
                let mut value = header::HeaderValue::from_str(&format!("Bearer {token}")).ok()?;
                value.set_sensitive(true);
                request = request.header(header::AUTHORIZATION, value);
            }
            let retry = match request.send().await {
                Ok(mut response) if response.status().as_u16() == 200 => {
                    if response
                        .content_length()
                        .is_some_and(|len| len > MAX_BODY as u64)
                    {
                        tracing::warn!("Upstream response exceeded the body limit");
                        return None;
                    }
                    let mut body = Vec::new();
                    loop {
                        match response.chunk().await {
                            Ok(Some(chunk))
                                if body.len().saturating_add(chunk.len()) <= MAX_BODY =>
                            {
                                body.extend_from_slice(&chunk)
                            }
                            Ok(Some(_)) => return None,
                            Ok(None) => return String::from_utf8(body).ok(),
                            Err(_) => break,
                        }
                    }
                    true
                }
                Ok(response) => {
                    let status = response.status().as_u16();
                    if status == 404 {
                        return None;
                    }
                    if !matches!(status, 429 | 500 | 502 | 503 | 504) {
                        tracing::warn!(status, host = url.host_str(), "Upstream request failed");
                        return None;
                    }
                    true
                }
                Err(_) => true,
            };
            if !retry || attempt == self.retries {
                break;
            }
            tokio::time::sleep(Duration::from_secs_f64(
                0.5 * 2_f64.powi(attempt.min(6) as i32),
            ))
            .await;
        }
        tracing::warn!(host = url.host_str(), "Upstream retries exhausted");
        None
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    pub(crate) async fn server(
        responses: Vec<String>,
    ) -> (Url, tokio::task::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = Url::parse(&format!("http://{}/test", listener.local_addr().unwrap())).unwrap();
        let task = tokio::spawn(async move {
            let mut requests = Vec::new();
            for response in responses {
                let (mut socket, _) =
                    tokio::time::timeout(Duration::from_secs(3), listener.accept())
                        .await
                        .expect("Test server did not receive the expected request")
                        .unwrap();
                let mut data = Vec::new();
                loop {
                    let mut chunk = [0; 1024];
                    let size =
                        tokio::time::timeout(Duration::from_secs(3), socket.read(&mut chunk))
                            .await
                            .expect("Test server request was incomplete")
                            .unwrap();
                    if size == 0 {
                        break;
                    }
                    data.extend_from_slice(&chunk[..size]);
                    if let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&data[..end]).to_lowercase();
                        let length = headers
                            .lines()
                            .find_map(|line| line.strip_prefix("content-length: "))
                            .and_then(|s| s.parse::<usize>().ok())
                            .unwrap_or(0);
                        if data.len() >= end + 4 + length {
                            break;
                        }
                    }
                }
                requests.push(String::from_utf8(data).unwrap());
                socket.write_all(response.as_bytes()).await.unwrap();
            }
            requests
        });
        (url, task)
    }

    pub(crate) fn response(status: u16, body: &str) -> String {
        format!(
            "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    #[tokio::test]
    async fn retries_transient_failures_and_attaches_authentication() {
        let (url, server) = server(vec![response(503, ""), response(200, "á😀")]).await;
        let client = Fetcher::new(Duration::from_secs(2), 1).unwrap();
        assert_eq!(
            client.text(url, Some("test-token")).await.as_deref(),
            Some("á😀")
        );
        let requests = server.await.unwrap();
        assert_eq!(requests.len(), 2);
        assert!(
            requests[0]
                .to_lowercase()
                .contains("authorization: bearer test-token")
        );
        assert!(requests[0].to_lowercase().contains("user-agent: klink/0.2"));
    }

    #[tokio::test]
    async fn missing_files_redirects_and_oversized_bodies_stop() {
        for reply in [response(404, ""),
            "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/leak\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
            format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", MAX_BODY + 1)] {
            let (url, server) = server(vec![reply]).await;
            let client = Fetcher::new(Duration::from_secs(1), 2).unwrap();
            assert!(client.text(url, None).await.is_none());
            assert_eq!(server.await.unwrap().len(), 1);
        }
    }

    #[tokio::test]
    async fn timeout_is_bounded() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
        let server = tokio::spawn(async move {
            let (_socket, _) = listener.accept().await.unwrap();
            tokio::time::sleep(Duration::from_secs(5)).await;
        });
        let client = Fetcher::new(Duration::from_millis(30), 0).unwrap();
        assert!(client.text(url, None).await.is_none());
        server.abort();
    }
}
