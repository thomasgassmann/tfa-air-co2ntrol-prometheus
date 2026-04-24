use std::fs::File;
use std::io::Read;
use std::sync::Arc;
use std::thread;

use prometheus::{Encoder, Gauge, Registry, TextEncoder};

fn checksum_ok(d: &[u8; 8]) -> bool {
    d[4] == 0x0d && (d[0].wrapping_add(d[1]).wrapping_add(d[2])) == d[3]
}

fn serve_metrics(registry: Arc<Registry>, port: u16) {
    let server = tiny_http::Server::http(format!("0.0.0.0:{port}")).expect("failed to start HTTP server");
    let encoder = TextEncoder::new();
    for request in server.incoming_requests() {
        let mut buffer = Vec::new();
        encoder.encode(&registry.gather(), &mut buffer).unwrap();
        let response = tiny_http::Response::from_data(buffer).with_header(
            tiny_http::Header::from_bytes("Content-Type", encoder.format_type()).unwrap(),
        );
        let _ = request.respond(response);
    }
}

fn main() {
    let path = std::env::args().nth(1).unwrap_or_else(|| {
        eprintln!("Usage: co2monitor <device>  (e.g. /dev/hidraw0)");
        std::process::exit(1);
    });

    let registry = Arc::new(Registry::new());
    let co2 = Gauge::new("co2_ppm", "CO2 concentration in ppm").unwrap();
    let temperature = Gauge::new("temperature_celsius", "Temperature in °C").unwrap();
    let humidity = Gauge::new("humidity_percent", "Relative humidity in %").unwrap();
    registry.register(Box::new(co2.clone())).unwrap();
    registry.register(Box::new(temperature.clone())).unwrap();
    registry.register(Box::new(humidity.clone())).unwrap();

    let registry_http = Arc::clone(&registry);
    thread::spawn(move || serve_metrics(registry_http, 9185));
    eprintln!("Metrics available at http://0.0.0.0:9185/metrics");

    let mut file = File::open(&path).unwrap_or_else(|e| {
        eprintln!("Cannot open {path}: {e}");
        std::process::exit(1);
    });

    let mut buf = [0u8; 8];

    // adapted from https://github.com/JsBergbau/TFACO2AirCO2ntrol_CO2Meter/blob/main/co2monitor.py
    loop {
        file.read_exact(&mut buf).expect("read error");

        if !checksum_ok(&buf) {
            eprintln!("Checksum error: {:02X?}", buf);
            continue;
        }

        let op = buf[0];
        let val = (buf[1] as u16) << 8 | buf[2] as u16;

        match op {
            0x50 => {
                co2.set(val as f64);
                println!("CO2: {:4}", val);
            }
            0x42 => {
                temperature.set(val as f64 / 16.0 - 273.15);
                println!("T: {:.2}", val as f64 / 16.0 - 273.15);
            }
            0x43 => {
                humidity.set(val as f64 / 100.0);
                println!("RH: {:.2}", val as f64 / 100.0);
            }
            _ => {}
        }
    }
}
