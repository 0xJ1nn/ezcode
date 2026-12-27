//! The way from a fenced command to the network: a proxy on this computer that asks about each site.

use std::collections::BTreeMap;
use std::future::Future;
use std::io;
use std::net::{IpAddr, Ipv6Addr, SocketAddr};
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt, copy_bidirectional};
use tokio::net::{TcpListener, TcpStream, lookup_host};
use tokio::sync::OnceCell;
use tokio::task::JoinSet;

/// The longest head of a request that is read.
const MAX_HEAD: usize = 32 * 1024;
/// How long a site has to take a connection.
const CONNECT: Duration = Duration::from_secs(20);

/// Says whether a command may reach a site, such as `registry.npmjs.org`.
pub type AskSite = Arc<dyn Fn(String) -> Pin<Box<dyn Future<Output = bool> + Send>> + Send + Sync>;

/// A proxy for one command. It ends, with every connection through it, when it is dropped.
pub struct Proxy {
    port: u16,
    sites: Arc<Sites>,
    _running: JoinSet<()>,
}

/// Every site the command asked for, with the answer it got. Each is asked about once.
struct Sites {
    ask: AskSite,
    answers: Mutex<BTreeMap<String, Arc<OnceCell<bool>>>>,
}

impl Sites {
    async fn allows(&self, site: &str) -> bool {
        let cell = {
            let mut answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
            Arc::clone(answers.entry(site.to_owned()).or_default())
        };
        *cell.get_or_init(|| (self.ask)(site.to_owned())).await
    }
}

impl Proxy {
    /// Starts a proxy that asks `ask` about every site.
    pub async fn start(ask: AskSite) -> io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let port = listener.local_addr()?.port();
        let sites = Arc::new(Sites {
            ask,
            answers: Mutex::default(),
        });
        let mut running = JoinSet::new();
        running.spawn(serve(listener, Arc::clone(&sites)));
        Ok(Self {
            port,
            sites,
            _running: running,
        })
    }

    /// The port it listens on.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// The sites the command asked for and was not let through to.
    pub fn refused(&self) -> Vec<String> {
        let answers = self.sites.answers.lock().unwrap_or_else(PoisonError::into_inner);
        let refused = answers.iter().filter(|(_, answer)| answer.get() == Some(&false));
        refused.map(|(site, _)| site.clone()).collect()
    }
}

async fn serve(listener: TcpListener, sites: Arc<Sites>) {
    let mut open = JoinSet::new();
    loop {
        tokio::select! {
            accepted = listener.accept() => {
                if let Ok((stream, _)) = accepted {
                    let sites = Arc::clone(&sites);
                    open.spawn(async move {
                        // The command sees a closed connection; there is nobody else to tell.
                        let _ = connection(stream, &sites).await;
                    });
                }
            }
            Some(_) = open.join_next() => {}
        }
    }
}

/// What the first line of a request asks for.
struct Wanted {
    host: String,
    port: u16,
    /// What to send on, for a request that is not a tunnel.
    head: Option<Vec<u8>>,
}

async fn connection(mut client: TcpStream, sites: &Sites) -> io::Result<()> {
    let (head, rest) = read_head(&mut client).await?;
    let Some(wanted) = wanted(&head) else {
        return refuse(
            &mut client,
            "400 Bad Request",
            "this proxy takes CONNECT and http:// addresses only",
        )
        .await;
    };
    let site = if matches!(wanted.port, 80 | 443) {
        wanted.host.clone()
    } else {
        format!("{}:{}", wanted.host, wanted.port)
    };
    if !sites.allows(&site).await {
        return refuse(&mut client, "403 Forbidden", &format!("ez did not allow {site}")).await;
    }
    let Some(address) = resolve(&wanted.host, wanted.port).await else {
        return refuse(&mut client, "502 Bad Gateway", &format!("{site} was not found")).await;
    };
    let Ok(Ok(mut server)) = tokio::time::timeout(CONNECT, TcpStream::connect(address)).await else {
        return refuse(&mut client, "502 Bad Gateway", &format!("{site} does not answer")).await;
    };
    match wanted.head {
        None => client.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n").await?,
        Some(head) => server.write_all(&head).await?,
    }
    server.write_all(&rest).await?;
    copy_bidirectional(&mut client, &mut server).await?;
    Ok(())
}

/// Reads up to the empty line, and gives back what came after it apart.
async fn read_head(client: &mut TcpStream) -> io::Result<(Vec<u8>, Vec<u8>)> {
    let mut head = Vec::new();
    let mut buffer = [0_u8; 4096];
    loop {
        let read = client.read(&mut buffer).await?;
        if read == 0 || head.len() > MAX_HEAD {
            return Err(io::ErrorKind::InvalidData.into());
        }
        head.extend_from_slice(&buffer[..read]);
        if let Some(end) = head.windows(4).position(|part| part == b"\r\n\r\n") {
            let rest = head.split_off(end + 4);
            return Ok((head, rest));
        }
    }
}

fn wanted(head: &[u8]) -> Option<Wanted> {
    let head = std::str::from_utf8(head).ok()?;
    let (line, fields) = head.split_once("\r\n")?;
    let mut words = line.split(' ');
    let (method, target, version) = (words.next()?, words.next()?, words.next()?);
    if method == "CONNECT" {
        let (host, port) = split_place(target)?;
        return Some(Wanted {
            host,
            port: port?,
            head: None,
        });
    }
    let address = target.strip_prefix("http://")?;
    let end = address.find('/').unwrap_or(address.len());
    let (place, path) = address.split_at(end);
    let (host, port) = split_place(place)?;
    let port = port.unwrap_or(80);
    let path = if path.is_empty() { "/" } else { path };
    // One request per connection: the next one could be for another site.
    let kept = fields.split("\r\n").filter(|field| {
        let name = field.split(':').next().unwrap_or_default().to_ascii_lowercase();
        !matches!(
            name.as_str(),
            "" | "connection" | "proxy-connection" | "proxy-authorization" | "host"
        )
    });
    let kept: String = kept.map(|field| format!("{field}\r\n")).collect();
    Some(Wanted {
        host,
        port,
        head: Some(
            format!("{method} {path} {version}\r\nHost: {place}\r\nConnection: close\r\n{kept}\r\n").into_bytes(),
        ),
    })
}

/// A host and port as they are shown and compared. A bracketed IPv6 literal loses its brackets and
/// becomes its plain address, and IPv4-mapped IPv6 becomes IPv4. `None` for anything malformed.
fn split_place(place: &str) -> Option<(String, Option<u16>)> {
    if let Some(rest) = place.strip_prefix('[') {
        let (inside, after) = rest.split_once(']')?;
        let address = inside.parse::<Ipv6Addr>().ok()?;
        let host = match address.to_ipv4_mapped() {
            Some(address) => IpAddr::V4(address).to_string(),
            None => IpAddr::V6(address).to_string(),
        };
        let port = match after {
            "" => None,
            _ => Some(after.strip_prefix(':')?.parse::<u16>().ok().filter(|port| *port != 0)?),
        };
        return Some((host, port));
    }
    let (host, port) = match place.rsplit_once(':') {
        Some((host, port)) => {
            let port = port.parse::<u16>().ok().filter(|port| *port != 0)?;
            (host, Some(port))
        }
        None => (place, None),
    };
    Some((plain(host)?, port))
}

/// A name as it is shown and compared: small letters, no dot at the end. `None` for anything else.
fn plain(host: &str) -> Option<String> {
    let host = host.trim_end_matches('.');
    let fits = |ch: char| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_');
    (!host.is_empty() && host.chars().all(fits)).then(|| host.to_ascii_lowercase())
}

/// The address of a host. A name that leads to this computer or the local network does not count: whoever owns
/// the name could point it at a service in here. Such a place has to be asked for by its address.
async fn resolve(host: &str, port: u16) -> Option<SocketAddr> {
    if let Ok(address) = host.parse::<IpAddr>() {
        return Some(SocketAddr::new(address, port));
    }
    let mut found = lookup_host((host, port)).await.ok()?;
    found.find(|address| is_public_ip(address.ip()))
}

pub fn is_public_ip(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => {
            let [first, second, ..] = address.octets();
            let shared = first == 100 && (64..128).contains(&second);
            !(address.is_loopback()
                || address.is_private()
                || address.is_link_local()
                || address.is_unspecified()
                || address.is_multicast()
                || address.is_broadcast()
                || shared)
        }
        IpAddr::V6(address) => match address.to_ipv4_mapped() {
            Some(inner) => is_public_ip(IpAddr::V4(inner)),
            None => {
                let first = address.segments()[0];
                let local = (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80;
                !(address.is_loopback() || address.is_unspecified() || address.is_multicast() || local)
            }
        },
    }
}

async fn refuse(client: &mut TcpStream, status: &str, why: &str) -> io::Result<()> {
    let answer = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{why}\n",
        why.len() + 1
    );
    client.write_all(answer.as_bytes()).await?;
    client.shutdown().await
}

#[cfg(test)]
mod tests {
    use super::{is_public_ip, wanted};
    use std::net::IpAddr;

    fn site(head: &str) -> Option<(String, u16)> {
        wanted(head.as_bytes()).map(|wanted| (wanted.host, wanted.port))
    }

    #[test]
    fn the_site_is_read_from_the_first_line_only() {
        let connect = "CONNECT Registry.npmjs.org.:443 HTTP/1.1\r\nHost: other.example\r\n\r\n";
        assert_eq!(site(connect), Some(("registry.npmjs.org".to_owned(), 443)));
        let plain = "GET http://example.com:8080/a?b HTTP/1.1\r\nHost: other.example\r\nAccept: */*\r\n\r\n";
        assert_eq!(site(plain), Some(("example.com".to_owned(), 8080)));
        let sent = wanted(plain.as_bytes())
            .and_then(|wanted| wanted.head)
            .unwrap_or_default();
        let sent = String::from_utf8_lossy(&sent).into_owned();
        assert!(
            sent.starts_with("GET /a?b HTTP/1.1\r\nHost: example.com:8080\r\nConnection: close\r\n"),
            "{sent}"
        );
        assert!(!sent.contains("other.example"));
        for odd in [
            "GET / HTTP/1.1\r\n\r\n",
            "CONNECT a b:443 HTTP/1.1\r\n\r\n",
            "CONNECT u@h/x:443 HTTP/1.1\r\n\r\n",
            "x",
        ] {
            assert_eq!(site(odd), None, "{odd}");
        }
    }

    #[test]
    fn spellings_of_a_host_are_read_the_same_way() {
        let cases = [
            ("GET http://[::1]/path HTTP/1.1\r\n\r\n", Some(("::1", 80))),
            (
                "GET http://[2001:db8::1]:8080/path HTTP/1.1\r\n\r\n",
                Some(("2001:db8::1", 8080)),
            ),
            ("CONNECT [2001:db8::1]:443 HTTP/1.1\r\n\r\n", Some(("2001:db8::1", 443))),
            ("CONNECT [2001:DB8::1]:443 HTTP/1.1\r\n\r\n", Some(("2001:db8::1", 443))),
            (
                "GET http://Registry.NPMJS.org.:8080/x HTTP/1.1\r\n\r\n",
                Some(("registry.npmjs.org", 8080)),
            ),
            (
                "GET http://[::ffff:127.0.0.1]/path HTTP/1.1\r\n\r\n",
                Some(("127.0.0.1", 80)),
            ),
            (
                "CONNECT [::ffff:10.0.0.1]:443 HTTP/1.1\r\n\r\n",
                Some(("10.0.0.1", 443)),
            ),
            ("GET http://user@example.com/path HTTP/1.1\r\n\r\n", None),
            ("GET http://user:pass@example.com:80/path HTTP/1.1\r\n\r\n", None),
            ("CONNECT user@example.com:443 HTTP/1.1\r\n\r\n", None),
            ("GET http://[fe80::1%25eth0]/path HTTP/1.1\r\n\r\n", None),
            ("CONNECT [fe80::1%eth0]:443 HTTP/1.1\r\n\r\n", None),
            ("GET http://[::1/path HTTP/1.1\r\n\r\n", None),
            ("GET http://::1]/path HTTP/1.1\r\n\r\n", None),
            ("GET http://[[::1]]/path HTTP/1.1\r\n\r\n", None),
            ("GET http://[::1]:/path HTTP/1.1\r\n\r\n", None),
            ("GET http://[::1]x/path HTTP/1.1\r\n\r\n", None),
            ("GET http://[::1]:0/path HTTP/1.1\r\n\r\n", None),
            ("GET http://2001:db8::1/path HTTP/1.1\r\n\r\n", None),
            ("CONNECT [2001:db8::1:443 HTTP/1.1\r\n\r\n", None),
            ("CONNECT 2001:db8::1:443 HTTP/1.1\r\n\r\n", None),
            ("CONNECT [2001:db8::1] HTTP/1.1\r\n\r\n", None),
            ("CONNECT example.com HTTP/1.1\r\n\r\n", None),
            ("CONNECT example.com:0 HTTP/1.1\r\n\r\n", None),
        ];
        for (head, expected) in cases {
            let expected = expected.map(|(host, port)| (host.to_owned(), port));
            assert_eq!(site(head), expected, "{head}");
        }
    }

    #[test]
    fn addresses_of_this_computer_and_its_network_are_not_public() {
        let public = |text: &str| text.parse::<IpAddr>().is_ok_and(is_public_ip);
        for local in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
        ] {
            assert!(!public(local), "{local}");
        }
        assert!(public("93.184.216.34") && public("2606:4700::1111"));
    }
}
