//! Lists the instances of a service type on the local network:
//! `cargo run --example scan -- _http._tcp [seconds]`.

use std::time::Duration;

fn main() {
    let mut args = std::env::args().skip(1);
    let service_type = args.next().unwrap_or_else(|| "_http._tcp".to_owned());
    let seconds = args.next().and_then(|text| text.parse().ok()).unwrap_or(3);
    match nsh_mdns::browse(&service_type, Duration::from_secs(seconds)) {
        Ok(found) => {
            for service in found {
                println!(
                    "{}\t{}:{}\t{}\t{:?}",
                    service.name,
                    service.host,
                    service.port,
                    service.addresses.join(", "),
                    service.txt
                );
            }
        }
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}
