//! Die einzige Stelle, an der die App ins Netz geht.
//!
//! Erlaubt sind genau zwei Arten von Zielen:
//! - Ollama auf diesem Rechner (Loopback: `localhost`, `127.0.0.0/8`, `::1`), unverschlüsselt.
//! - GitHub für das Update: `api.github.com`, `github.com` und die beiden Download-Server, auf die GitHub
//!   Release-Dateien umleitet. Nur über HTTPS.
//!
//! Jede Umleitung wird einzeln gegen diese Liste geprüft. Ein Proxy aus der Umgebung wird nie benutzt. Jede
//! Verbindung landet im Protokoll, das die App im Fenster "Verbindungen" zeigt.

use std::io::Read;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

pub const GITHUB_HOSTS: &[&str] = &[
    "api.github.com",
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

#[derive(Clone, Debug)]
pub struct Connection {
    pub at: SystemTime,
    pub method: String,
    pub host: String,
    pub path: String,
    pub purpose: String,
    pub allowed: bool,
}

static LOG: Mutex<Vec<Connection>> = Mutex::new(Vec::new());

/// Alle Verbindungsversuche dieser Sitzung, auch abgelehnte.
pub fn connections() -> Vec<Connection> {
    LOG.lock().map(|l| l.clone()).unwrap_or_default()
}

fn remember(c: Connection) {
    if let Ok(mut l) = LOG.lock() {
        if l.len() > 5000 {
            l.drain(..1000);
        }
        l.push(c);
    }
}

#[derive(Debug)]
pub enum NetError {
    /// Ziel nicht auf der Liste: die Anfrage geht gar nicht erst raus.
    Blocked(String),
    /// Server antwortet mit einem Fehlercode.
    Status(u16, String),
    /// Keine Verbindung, Zeitüberschreitung, abgerissen.
    Io(String),
}

impl std::fmt::Display for NetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NetError::Blocked(h) => write!(
                f,
                "Verbindung zu {h} blockiert: nicht auf der Liste erlaubter Ziele"
            ),
            NetError::Status(c, b) => write!(f, "Fehler {c}: {b}"),
            NetError::Io(e) => f.write_str(e),
        }
    }
}

pub fn is_loopback(host: &str) -> bool {
    let h = host.trim_start_matches('[').trim_end_matches(']');
    h.eq_ignore_ascii_case("localhost") || h.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// Darf diese Adresse angesprochen werden?
pub fn allowed(url: &url::Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    match url.scheme() {
        "http" => is_loopback(host),
        "https" => is_loopback(host) || GITHUB_HOSTS.iter().any(|h| host.eq_ignore_ascii_case(h)),
        _ => false,
    }
}

/// Prüft die Ollama-Adresse: nur dieser Rechner.
pub fn check_ollama_url(raw: &str) -> Result<url::Url, String> {
    let url = url::Url::parse(raw)
        .map_err(|e| format!("OLLAMA_URL \"{raw}\" ist keine gültige Adresse ({e})."))?;
    let host = url.host_str().unwrap_or("").to_string();
    if !matches!(url.scheme(), "http" | "https") || !is_loopback(&host) {
        return Err(format!(
            "OLLAMA_URL zeigt auf \"{host}\". Der Humanizer spricht aus Datenschutzgründen nur mit einem Ollama auf \
             diesem Rechner (localhost). Lösch die Variable OLLAMA_URL oder setz sie auf http://localhost:11434."
        ));
    }
    Ok(url)
}

/// Warnung, wenn Ollama selbst für das Netz geöffnet ist (`OLLAMA_HOST=0.0.0.0`).
pub fn exposed_ollama_warning(value: Option<&str>) -> Option<String> {
    let v = value?.trim();
    if v.is_empty() {
        return None;
    }
    let without_scheme = v.split("://").last().unwrap_or(v);
    let host = if let Some(rest) = without_scheme.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else if without_scheme.matches(':').count() > 1 {
        without_scheme
    } else {
        without_scheme.split(':').next().unwrap_or("")
    };
    let host = host.split('/').next().unwrap_or("");
    if is_loopback(host) {
        return None;
    }
    Some(format!(
        "Achtung: OLLAMA_HOST steht auf \"{v}\". Damit ist dein Ollama aus dem Netzwerk erreichbar: Wer im selben Netz \
         ist (oder im Internet, wenn der Router den Port freigibt), kann deine Modelle benutzen und mitlesen, was du \
         umschreibst. Lösch die Umgebungsvariable OLLAMA_HOST oder setz sie auf 127.0.0.1 und starte Ollama neu."
    ))
}

pub struct Response {
    pub status: u16,
    pub inner: ureq::Response,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<String> {
        self.inner.header(name).map(|s| s.to_string())
    }
    pub fn into_reader(self) -> Box<dyn Read + Send + Sync + 'static> {
        self.inner.into_reader()
    }
    pub fn into_string(self) -> Result<String, NetError> {
        self.inner
            .into_string()
            .map_err(|e| NetError::Io(e.to_string()))
    }
}

fn agent(timeout: Duration) -> ureq::Agent {
    // Kein Proxy aus der Umgebung, keine automatischen Umleitungen: jeder Sprung wird hier selbst geprüft.
    let builder = ureq::AgentBuilder::new();
    #[cfg(windows)]
    let builder = match native_tls::TlsConnector::new() {
        Ok(tls) => builder.tls_connector(std::sync::Arc::new(tls)),
        Err(_) => builder,
    };
    builder
        .redirects(0)
        .timeout_connect(Duration::from_secs(10).min(timeout))
        .timeout_read(timeout)
        .user_agent(concat!("Humanizer/", env!("CARGO_PKG_VERSION")))
        .build()
}

/// Eine Anfrage, Umleitungen eingeschlossen. `body` wird als JSON geschickt.
pub fn request(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&serde_json::Value>,
    timeout: Duration,
    purpose: &str,
) -> Result<Response, NetError> {
    let mut current =
        url::Url::parse(url).map_err(|e| NetError::Io(format!("Ungültige Adresse {url}: {e}")))?;
    let agent = agent(timeout);
    let mut method = method.to_string();
    let mut body = body.cloned();
    for _ in 0..8 {
        let ok = allowed(&current);
        remember(Connection {
            at: SystemTime::now(),
            method: method.clone(),
            host: current.host_str().unwrap_or("").to_string(),
            path: current.path().to_string(),
            purpose: purpose.to_string(),
            allowed: ok,
        });
        if !ok {
            return Err(NetError::Blocked(
                current.host_str().unwrap_or("?").to_string(),
            ));
        }
        let mut req = agent.request(&method, current.as_str());
        for (k, v) in headers {
            req = req.set(k, v);
        }
        let result = match &body {
            Some(b) => req.send_json(b.clone()),
            None => req.call(),
        };
        let resp = match result {
            Ok(r) => r,
            Err(ureq::Error::Status(code, r)) => {
                let text = r.into_string().unwrap_or_default();
                return Err(NetError::Status(code, text));
            }
            Err(e) => return Err(NetError::Io(e.to_string())),
        };
        let status = resp.status();
        if (300..400).contains(&status) {
            let Some(loc) = resp.header("location") else {
                return Err(NetError::Io(format!("Umleitung ohne Ziel ({status})")));
            };
            current = current
                .join(loc)
                .map_err(|e| NetError::Io(format!("Ungültige Umleitung: {e}")))?;
            if status == 303 || ((status == 301 || status == 302) && method == "POST") {
                method = "GET".into();
                body = None;
            }
            continue;
        }
        return Ok(Response {
            status,
            inner: resp,
        });
    }
    Err(NetError::Io("Zu viele Umleitungen".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nur_erlaubte_ziele() {
        let ok = |u: &str| allowed(&url::Url::parse(u).unwrap());
        assert!(ok("http://localhost:11434/api/tags"));
        assert!(ok("http://127.0.0.1:11434/api/tags"));
        assert!(ok("http://[::1]:11434/"));
        assert!(ok("https://api.github.com/repos/x/y/releases/latest"));
        assert!(ok("https://release-assets.githubusercontent.com/abc"));
        assert!(!ok("http://github.com/"), "GitHub nur über HTTPS");
        assert!(!ok("https://example.com/"));
        assert!(!ok("https://github.com.evil.ru/"));
        assert!(!ok("http://192.168.1.20:11434/"));
        assert!(!ok("http://10.0.0.1/"));
        assert!(!ok("ftp://localhost/"));
    }

    #[test]
    fn fremdes_ziel_geht_nicht_raus() {
        let r = request(
            "GET",
            "https://example.com/",
            &[],
            None,
            Duration::from_secs(1),
            "Test",
        );
        assert!(matches!(r, Err(NetError::Blocked(h)) if h == "example.com"));
        assert!(connections()
            .iter()
            .any(|c| c.host == "example.com" && !c.allowed));
    }

    #[test]
    fn ollama_nur_lokal() {
        assert!(check_ollama_url("http://localhost:11434").is_ok());
        assert!(check_ollama_url("http://127.0.0.1:11500").is_ok());
        assert!(check_ollama_url("http://192.168.0.5:11434").is_err());
        assert!(check_ollama_url("http://ollama.example.ru:11434").is_err());
    }

    #[test]
    fn offenes_ollama_wird_erkannt() {
        assert!(exposed_ollama_warning(Some("0.0.0.0")).is_some());
        assert!(exposed_ollama_warning(Some("0.0.0.0:11434")).is_some());
        assert!(exposed_ollama_warning(Some("http://0.0.0.0:11434")).is_some());
        assert!(exposed_ollama_warning(Some("[::]:11434")).is_some());
        assert!(exposed_ollama_warning(Some("192.168.1.5")).is_some());
        assert!(exposed_ollama_warning(Some("127.0.0.1:11434")).is_none());
        assert!(exposed_ollama_warning(Some("localhost")).is_none());
        assert!(exposed_ollama_warning(None).is_none());
        assert!(exposed_ollama_warning(Some("")).is_none());
    }
}
