//! Kleiner HTTP-Server für die Attrappe und die Tests: HTTP/1.0, eine Anfrage je Verbindung, ein Thread je Verbindung.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;

pub struct Anfrage {
    pub methode: String,
    pub pfad: String,
    pub koerper: Vec<u8>,
}

fn lesen(stream: &TcpStream) -> io::Result<Anfrage> {
    let mut r = BufReader::new(stream);
    let mut zeile = String::new();
    r.read_line(&mut zeile)?;
    let mut teile = zeile.split_whitespace();
    let (Some(methode), Some(pfad)) = (teile.next(), teile.next()) else {
        return Err(io::ErrorKind::InvalidData.into());
    };
    let (methode, pfad) = (methode.to_string(), pfad.to_string());
    let mut laenge = 0;
    loop {
        let mut kopf = String::new();
        if r.read_line(&mut kopf)? == 0 || kopf.trim().is_empty() {
            break;
        }
        if let Some((name, wert)) = kopf.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                laenge = wert.trim().parse().unwrap_or(0);
            }
        }
    }
    let mut koerper = Vec::new();
    r.take(laenge).read_to_end(&mut koerper)?;
    Ok(Anfrage {
        methode,
        pfad,
        koerper,
    })
}

/// Kopfzeilen; ohne Länge endet der Strom mit der Verbindung.
pub fn kopf(s: &mut TcpStream, code: u16, typ: &str, laenge: Option<usize>) -> io::Result<()> {
    let grund = match code {
        200 => "OK",
        404 => "Not Found",
        _ => "Error",
    };
    let laenge = laenge.map_or(String::new(), |n| format!("Content-Length: {n}\r\n"));
    write!(
        s,
        "HTTP/1.0 {code} {grund}\r\nContent-Type: {typ}\r\n{laenge}\r\n"
    )
}

pub fn antwort(s: &mut TcpStream, code: u16, typ: &str, koerper: &[u8]) -> io::Result<()> {
    kopf(s, code, typ, Some(koerper.len()))?;
    s.write_all(koerper)
}

/// Bedient Verbindungen, bis das Programm endet. Ein Fehler betrifft nur seine Verbindung.
pub fn bedienen<F>(lauscher: TcpListener, f: F)
where
    F: Fn(&Anfrage, &mut TcpStream) -> io::Result<()> + Send + Sync + 'static,
{
    let f = Arc::new(f);
    for stream in lauscher.incoming() {
        let Ok(mut stream) = stream else { continue };
        let f = f.clone();
        std::thread::spawn(move || {
            if let Ok(a) = lesen(&stream) {
                let _ = f(&a, &mut stream);
            }
        });
    }
}

/// Server auf einem freien Port in einem eigenen Thread; liefert `http://127.0.0.1:PORT`.
pub fn nebenher<F>(f: F) -> io::Result<String>
where
    F: Fn(&Anfrage, &mut TcpStream) -> io::Result<()> + Send + Sync + 'static,
{
    let lauscher = TcpListener::bind(("127.0.0.1", 0))?;
    let url = format!("http://{}", lauscher.local_addr()?);
    std::thread::spawn(move || bedienen(lauscher, f));
    Ok(url)
}
