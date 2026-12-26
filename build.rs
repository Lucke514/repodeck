fn main() {
    // Los textos se incluyen al compilar, y cargo no se entera solo de que cambió un JSON.
    println!("cargo::rerun-if-changed=locales");
}
