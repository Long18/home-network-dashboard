use home_network_dashboard_lib::discover::{run, write_report};
use std::env;
use std::fs;
use std::path::PathBuf;

#[tokio::main]
async fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let env_text = fs::read_to_string(root.join(".env")).unwrap_or_default();
    let (username, password) = credentials(&env_text);
    if username.is_empty() || password.is_empty() {
        eprintln!("missing account or password in .env");
        std::process::exit(2);
    }
    let url = env::var("ROUTER_URL").unwrap_or_else(|_| "https://192.168.1.1".into());
    match run(&url, &username, &password).await {
        Ok(report) => {
            let dir = root.join("target/discover");
            if let Err(err) = write_report(&report, &dir) {
                eprintln!("{}", err.code);
                std::process::exit(1);
            }
            println!(
                "wrote {} pages for {}",
                report.pages.len(),
                report.model.unwrap_or_else(|| "unknown".into())
            );
        }
        Err(err) => {
            eprintln!("{}: {}", err.code, err.message);
            std::process::exit(1);
        }
    }
}

fn credentials(text: &str) -> (String, String) {
    let mut username = String::new();
    let mut password = String::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = if let Some((k, v)) = line.split_once('=') {
            (k, v)
        } else if let Some((k, v)) = line.split_once(':') {
            (k, v)
        } else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim().to_string();
        if key == "account" || key == "username" || key == "user" {
            username = value;
        } else if key.contains("password") {
            password = value;
        }
    }
    (username, password)
}
