//! Un GitHub de mentira con una versión publicada, para probar las actualizaciones sin red.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use repodeck::services::update::PLATFORM;
use zipsign_api::SigningKey;
use zipsign_api::sign::copy_and_sign_tar;

/// Qué tiene de especial lo que responde.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trick {
    None,
    /// El archivo, sin su firma.
    Unsigned,
    OtherKey,
    Altered,
    /// Firmado como otra versión, que es lo que haría pasar uno viejo por nuevo.
    OtherVersion,
    /// La conexión se corta a la mitad de la descarga.
    Cut,
    /// El programa de adentro no parte.
    Broken,
    RateLimited,
    NothingPublished,
}

pub struct GitHub {
    pub url: String,
    pub requests: Arc<Mutex<Vec<String>>>,
}

pub fn signing_key() -> SigningKey {
    SigningKey::from_bytes(&[7; 32])
}

/// Un programa que solo sabe decir su versión.
pub fn program(path: &Path, version: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, format!("#!/bin/sh\necho 'RepoDeck {version}'\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn archive(dir: &Path, version: &str, trick: Trick) -> Vec<u8> {
    let folder = format!("repodeck-{version}-{}", PLATFORM.unwrap());
    let tree = dir.join("arbol");
    let inside = if trick == Trick::Broken {
        "nada"
    } else {
        version
    };
    program(&tree.join(&folder).join("repodeck"), inside);
    program(&tree.join("RepoDeck.app/Contents/MacOS/repodeck"), inside);
    let plain = dir.join("plano.tar.gz");
    let status = Command::new("tar")
        .args(["-czf".as_ref(), plain.as_os_str(), "-C".as_ref()])
        .arg(&tree)
        .args([folder.as_str(), "RepoDeck.app"])
        .status();
    assert!(status.unwrap().success());
    if trick == Trick::Unsigned {
        return fs::read(plain).unwrap();
    }
    let key = match trick {
        Trick::OtherKey => SigningKey::from_bytes(&[8; 32]),
        _ => signing_key(),
    };
    let signed_as = match trick {
        Trick::OtherVersion => format!("repodeck-0.0.1-{}.tar.gz", PLATFORM.unwrap()),
        _ => format!("{folder}.tar.gz"),
    };
    let signed = dir.join("firmado.tar.gz");
    copy_and_sign_tar(
        &mut fs::File::open(plain).unwrap(),
        &mut fs::File::create(&signed).unwrap(),
        &[key],
        Some(signed_as.as_bytes()),
    )
    .unwrap();
    let mut bytes = fs::read(signed).unwrap();
    if trick == Trick::Altered {
        let middle = bytes.len() / 2;
        bytes[middle] ^= 0xff;
    }
    bytes
}

impl GitHub {
    pub fn start(version: &str, trick: Trick) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let file = archive(dir.path(), version, trick);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let (seen, base, version) = (requests.clone(), url.clone(), version.to_owned());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                answer(stream, &base, &version, &file, trick, &seen);
            }
        });
        Self { url, requests }
    }

    pub fn downloads(&self) -> usize {
        let requests = self.requests.lock().unwrap();
        requests.iter().filter(|r| r.contains("/archivo")).count()
    }
}

fn answer(
    mut stream: TcpStream,
    base: &str,
    version: &str,
    file: &[u8],
    trick: Trick,
    seen: &Mutex<Vec<String>>,
) {
    let mut request = String::new();
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    while reader.read_line(&mut request).unwrap_or(0) > 2 {}
    let download = request.contains("/archivo");
    seen.lock().unwrap().push(request);

    let name = format!("repodeck-{version}-{}.tar.gz", PLATFORM.unwrap());
    let release = serde_json::json!({
        "tag_name": format!("v{version}"),
        "name": version,
        "created_at": "2026-12-26T00:00:00Z",
        "html_url": format!("{base}/v{version}"),
        "body": "",
        "assets": [
            { "name": format!("repodeck-{version}-otro.tar.gz"), "url": format!("{base}/otro") },
            { "name": name, "url": format!("{base}/archivo") },
        ],
    });
    let (status, extra, body) = match trick {
        Trick::RateLimited => ("403 Forbidden", "x-ratelimit-remaining: 0\r\n", vec![]),
        Trick::NothingPublished => ("404 Not Found", "", vec![]),
        _ if download => ("200 OK", "", file.to_vec()),
        _ => ("200 OK", "", release.to_string().into_bytes()),
    };
    let head = format!(
        "HTTP/1.1 {status}\r\n{extra}content-length: {}\r\nconnection: close\r\n\r\n",
        body.len()
    );
    let sent = if download && trick == Trick::Cut {
        body.len() / 2
    } else {
        body.len()
    };
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&body[..sent]);
}

/// El programa instalado en una carpeta temporal, en la versión 0.1.0.
pub fn installed(dir: &Path) -> PathBuf {
    let path = dir.join("bin/repodeck");
    program(&path, "0.1.0");
    path
}
