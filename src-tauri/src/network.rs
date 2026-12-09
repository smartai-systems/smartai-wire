use crate::{content, Reply};
use reqwest::{
    dns::{Addrs, Name, Resolve, Resolving},
    redirect::Policy,
    Client, RequestBuilder,
};
use std::{
    io,
    net::{IpAddr, ToSocketAddrs},
    sync::Arc,
    time::Duration,
};
use url::{Host, Url};

fn public_ip(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v) => {
            let [a, b, c, _] = v.octets();
            !v.is_private()
                && !v.is_loopback()
                && !v.is_link_local()
                && !v.is_documentation()
                && a != 0
                && a < 224
                && !(a == 100 && (64..128).contains(&b))
                && !(a == 198 && matches!(b, 18 | 19))
                && !(a == 192 && ((b == 0 && c == 0) || (b == 88 && c == 99)))
        }
        IpAddr::V6(v) => {
            let [a, b, ..] = v.segments();
            (0x2000..0x4000).contains(&a)
                && a != 0x2002
                && !(a == 0x2001 && (b < 0x0200 || b == 0x0db8))
                && !(a == 0x3fff && b < 0x1000)
        }
    }
}

fn lan_host(host: Host<&str>) -> bool {
    match host {
        Host::Domain(h) => {
            let h = h.trim_end_matches('.');
            !h.contains('.') || h.ends_with(".local") || h.ends_with(".localhost")
        }
        Host::Ipv4(v) => v.is_loopback() || v.is_private(),
        Host::Ipv6(v) => v.is_loopback() || v.is_unique_local(),
    }
}

fn public_host(host: Host<&str>) -> bool {
    match host {
        Host::Domain(_) => !lan_host(host),
        Host::Ipv4(v) => public_ip(v.into()),
        Host::Ipv6(v) => public_ip(v.into()),
    }
}

pub fn advertised_address(page: &Url, target: &Url) -> bool {
    page.origin() == target.origin() || target.host().is_some_and(public_host)
}

struct PublicDns;
impl Resolve for PublicDns {
    fn resolve(&self, name: Name) -> Resolving {
        let name = name.as_str().to_owned();
        Box::pin(async move {
            // Return the checked addresses to the connector itself, avoiding a second lookup.
            let addresses = tauri::async_runtime::spawn_blocking(move || {
                (name.as_str(), 0)
                    .to_socket_addrs()
                    .map(|all| all.filter(|a| public_ip(a.ip())).collect::<Vec<_>>())
            })
            .await??;
            if addresses.is_empty() {
                return Err(io::Error::other("No public publisher address").into());
            }
            Ok(Box::new(addresses.into_iter()) as Addrs)
        })
    }
}

pub struct FeedHttp {
    public: Client,
    lan: Client,
}

impl FeedHttp {
    pub fn media(&self, url: &Url) -> Reply<RequestBuilder> {
        if !url.host().is_some_and(public_host) {
            return Err("Media requires a public publisher address.".into());
        }
        Ok(self.public.get(url.clone()))
    }
    pub fn new() -> reqwest::Result<Self> {
        let client = |lan| {
            let mut builder = Client::builder()
                .user_agent("SmartAI-Wire/0.1 (+https://smartai.systems)")
                .connect_timeout(Duration::from_secs(8))
                .timeout(Duration::from_secs(22))
                .referer(false)
                .no_proxy()
                .redirect(Policy::custom(move |attempt| {
                    let next = attempt.url();
                    let hops = attempt.previous();
                    let allowed = if lan {
                        hops.first().is_some_and(|u| u.origin() == next.origin())
                    } else {
                        next.host().is_some_and(public_host)
                    };
                    if hops.len() > 8
                        || !allowed
                        || content::web_url(next.as_str(), None).is_none()
                        || hops
                            .last()
                            .is_some_and(|u| u.scheme() == "https" && next.scheme() != "https")
                    {
                        attempt.error("Unsafe publisher redirect")
                    } else {
                        attempt.follow()
                    }
                }));
            if !lan {
                builder = builder.dns_resolver(Arc::new(PublicDns));
            }
            builder.build()
        };
        Ok(Self {
            public: client(false)?,
            lan: client(true)?,
        })
    }
    pub fn get(&self, url: &Url) -> Reply<RequestBuilder> {
        let host = url.host().ok_or("Missing publisher host.")?;
        let client = if lan_host(host.clone()) {
            &self.lan
        } else if public_host(host) {
            &self.public
        } else {
            return Err("This address is reserved and cannot be used for feeds.".into());
        };
        Ok(client.get(url.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn public_connections_exclude_local_and_reserved_networks() {
        for addr in [
            "127.0.0.1",
            "10.0.0.1",
            "169.254.1.1",
            "100.64.0.1",
            "::1",
            "fc00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
            "2002::1",
        ] {
            assert!(!public_ip(addr.parse().unwrap()));
        }
        for addr in ["8.8.8.8", "2606:4700:4700::1111"] {
            assert!(public_ip(addr.parse().unwrap()));
        }
        assert!(lan_host(Host::Domain("localhost")));
        assert!(!lan_host(Host::Domain("publisher.example")));
    }
}
