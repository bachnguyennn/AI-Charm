use std::{
    env, fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

/// Written by `backend/dev_setup.py`, and never in Git.
const FOLDER: &str = "../backend/.local";
/// Another file in that folder, such as `cloud.env`, builds for another server.
const SETTINGS: &str = "BMO_SETTINGS";

fn main() {
    println!("cargo:rustc-link-arg=-Tlinkall.x");
    println!("cargo:rerun-if-env-changed={SETTINGS}");

    let backend = match env::var_os("CARGO_FEATURE_ECHO") {
        None => {
            // Never fall back to repeating: a recording must not pass for an answer.
            let file = env::var(SETTINGS).unwrap_or("device.env".to_owned());
            println!("cargo:rerun-if-changed={FOLDER}/{file}");
            let settings = fs::read_to_string(format!("{FOLDER}/{file}"))
                .expect("no backend: run backend/dev_setup.py, or build with --features echo");
            let get = |name: &str| {
                settings
                    .lines()
                    .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
                    .unwrap_or_else(|| panic!("{name} is missing in {file}"))
            };
            let ca = Path::new(FOLDER)
                .join(get("BMO_CA_FILE"))
                .canonicalize()
                .expect("the CA file is missing");
            println!("cargo:rerun-if-changed={}", ca.display());
            let port: u16 = get("BMO_SERVER_PORT").parse().expect("bad port");
            format!(
                "Some(Backend {{ name: c{:?}, port: {port}, secret: {:?}, ca: include_bytes!({ca:?}) }})",
                get("BMO_SERVER_NAME"),
                get("BMO_DEVICE_SECRET"),
            )
        }
        Some(_) => "None".to_owned(),
    };
    let target = Path::new(&env::var_os("OUT_DIR").unwrap()).join("backend.rs");
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    fs::write(
        target,
        format!(
            "pub const BACKEND: Option<Backend> = {backend};\nconst BUILT_AT: i64 = {};\n",
            now.as_secs()
        ),
    )
    .unwrap();
}
