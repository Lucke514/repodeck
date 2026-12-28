//! La llave con que se firma cada versión de RepoDeck.
//!
//!     cargo run -p signing -- new-key <archivo>
//!     REPODECK_SIGNING_KEY=… cargo run -p signing -- sign <archivo.tar.gz>…
//!
//! Se corre desde la raíz del repo. `new-key` guarda la llave privada en el archivo y la pública en
//! `release-key.pub`. La privada no se sube al repo ni se comparte. `sign` lo usa la publicación en
//! GitHub Actions.

use std::error::Error;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use zipsign_api::SigningKey;
use zipsign_api::sign::copy_and_sign_tar;

const PUBLIC: &str = "release-key.pub";

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["new-key", path] => new_key(Path::new(path)),
        ["sign", ref files @ ..] if !files.is_empty() => {
            let key = std::env::var("REPODECK_SIGNING_KEY")
                .map_err(|_| "falta REPODECK_SIGNING_KEY, la llave que firma")?;
            let key = parse(&key).ok_or("REPODECK_SIGNING_KEY no es una llave válida")?;
            files
                .iter()
                .try_for_each(|file| sign(Path::new(file), &key))
        }
        _ => Err("uso: signing new-key <archivo> | signing sign <archivo.tar.gz>…".into()),
    }
}

fn new_key(path: &Path) -> Result<(), Box<dyn Error>> {
    let mut seed = [0; 32];
    File::open("/dev/urandom")?.read_exact(&mut seed)?;
    // Nunca pisa una llave que ya existe.
    let mut file = File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    writeln!(file, "{}", hex(&seed))?;
    let public = SigningKey::from_bytes(&seed).verifying_key();
    fs::write(PUBLIC, format!("{}\n", hex(public.as_bytes())))?;
    println!(
        "Llave privada en {}: respáldala y no la compartas.",
        path.display()
    );
    println!("Llave pública en {PUBLIC}: esta sí va en el repo.");
    Ok(())
}

fn sign(path: &Path, key: &SigningKey) -> Result<(), Box<dyn Error>> {
    let public = hex(key.verifying_key().as_bytes());
    if fs::read_to_string(PUBLIC)?.trim() != public {
        return Err(format!("la llave no es la pareja de {PUBLIC}").into());
    }
    let name = path.file_name().ok_or("falta el archivo")?;
    // La firma incluye el nombre, que lleva la versión: un archivo viejo no pasa por uno nuevo.
    let name = name.to_str().ok_or("el nombre no es válido")?.as_bytes();
    let signed = path.with_extension("signed");
    let keys = [key.clone()];
    copy_and_sign_tar(
        &mut File::open(path)?,
        &mut File::create(&signed)?,
        &keys,
        Some(name),
    )?;
    fs::rename(signed, path)?;
    println!("Firmado: {}", path.display());
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn parse(text: &str) -> Option<SigningKey> {
    let text = text.trim();
    let mut seed = [0; 32];
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    for (index, byte) in seed.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).ok()?;
    }
    Some(SigningKey::from_bytes(&seed))
}
