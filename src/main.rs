use std::fs::File;
use std::io::Read;
use std::os::unix::io::AsRawFd;
use std::sync::Arc;
use std::thread;

use prometheus::{Encoder, Gauge, Registry, TextEncoder};

const KEY: [u8; 8] = [0xc4, 0xc6, 0xc0, 0x92, 0x40, 0x23, 0xdc, 0x96];

nix::ioctl_readwrite_buf!(hidiocsfeature_9, b'H', 0x06, u8);

fn checksum_ok(d: &[u8; 8]) -> bool {
    d[4] == 0x0d && (d[0].wrapping_add(d[1]).wrapping_add(d[2])) == d[3]
}

fn decrypt(data: &[u8; 8]) -> [u8; 8] {
    let cstate = [0x48u8, 0x74, 0x65, 0x6D, 0x70, 0x39, 0x39, 0x65];
    let shuffle = [2usize, 4, 0, 7, 1, 6, 5, 3];

    let mut phase1 = [0u8; 8];
    for (i, &o) in shuffle.iter().enumerate() {
        phase1[o] = data[i];
    }

    let mut phase2 = [0u8; 8];
    for i in 0..8 {
        phase2[i] = phase1[i] ^ KEY[i];
    }

    let mut phase3 = [0u8; 8];
    for i in 0..8 {
        phase3[i] = (phase2[i] >> 3) | (phase2[(i + 7) % 8] << 5);
    }

    let mut ctmp = [0u8; 8];
    for i in 0..8 {
        ctmp[i] = (cstate[i] >> 4) | (cstate[i] << 4);
    }

    let mut out = [0u8; 8];
    for i in 0..8 {
        out[i] = (0x100u16 + phase3[i] as u16 - ctmp[i] as u16) as u8;
    }
    out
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

    let mut set_report = [0u8; 9];
    set_report[1..].copy_from_slice(&KEY);
    unsafe { hidiocsfeature_9(file.as_raw_fd(), &mut set_report) }
        .expect("failed to send HID feature report");

    let mut buf = [0u8; 8];

    // adapted from https://github.com/JsBergbau/TFACO2AirCO2ntrol_CO2Meter/blob/main/co2monitor.py
    loop {
        file.read_exact(&mut buf).expect("read error");

        let decrypted = if checksum_ok(&buf) { buf } else { decrypt(&buf) };

        if !checksum_ok(&decrypted) {
            eprintln!("Checksum error: {:02X?}", buf);
            continue;
        }

        let op = decrypted[0];
        let val = (decrypted[1] as u16) << 8 | decrypted[2] as u16;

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
