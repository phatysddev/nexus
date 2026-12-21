use std::net::ToSocketAddrs;
use url::{Host, Url};

pub(crate) fn permitted(raw: &str, restricted: bool, lan: bool) -> bool {
    let Ok(url) = Url::parse(raw) else {
        return false;
    };
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || raw.contains(['\\', '\n', '\r', '\t'])
        || !raw.split_once("://").is_some_and(|(_, s)| {
            s.split(['/', '?', '#'])
                .next()
                .is_some_and(|a| !a.is_empty() && !a.contains('@'))
        })
    {
        return false;
    }
    if !restricted {
        return true;
    }
    match url.host() {
        Some(Host::Ipv4(ip)) => ip.is_loopback() || lan && ip.is_private(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        Some(Host::Domain("localhost")) => {
            ("localhost", 80).to_socket_addrs().is_ok_and(|mut ips| {
                ips.next().is_some_and(|a| a.ip().is_loopback())
                    && ips.all(|a| a.ip().is_loopback())
            })
        }
        _ => false,
    }
}

pub(crate) fn client() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .no_proxy()
        .resolve("localhost", std::net::SocketAddr::from(([127, 0, 0, 1], 0)))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            attempt.error("Redirects disabled for protected endpoints")
        }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boundaries() {
        for url in ["http://127.4.3.2", "https://[::1]", "http://localhost"] {
            assert!(permitted(url, true, false))
        }
        for url in [
            "http://example.org",
            "http://user@localhost",
            "http://localhost@example.org",
            "ftp://localhost",
            "http://@localhost",
            "http://8.8.8.8",
        ] {
            assert!(!permitted(url, true, true))
        }
        assert!(!permitted("http://10.0.0.1", true, false));
        assert!(permitted("http://10.0.0.1", true, true));
    }
    #[tokio::test]
    async fn rejects_redirect_before_following() {
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .respond_with(
                wiremock::ResponseTemplate::new(302)
                    .insert_header("Location", "https://example.org"),
            )
            .mount(&server)
            .await;
        assert!(
            client()
                .build()
                .unwrap()
                .get(server.uri())
                .send()
                .await
                .unwrap_err()
                .is_redirect()
        );
    }
}
