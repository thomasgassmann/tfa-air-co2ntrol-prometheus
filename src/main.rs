use std::fs::File;
use std::io::Read;
use std::os::unix::io::AsRawFd;
use std::process::exit;
use std::sync::Arc;
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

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

const DEFAULT_LISTEN: &str = "127.0.0.1:9185";

fn usage() -> ! {
    eprintln!("Usage: tfa-co2ntrol-prometheus [--listen ADDR] DEVICE");
    eprintln!("  DEVICE    hidraw node of the meter, e.g. /dev/hidraw0");
    eprintln!("  --listen  metrics address, default {DEFAULT_LISTEN}");
    exit(2);
}

fn parse_args() -> (String, String) {
    let mut listen = DEFAULT_LISTEN.to_string();
    let mut device = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--listen" => listen = args.next().unwrap_or_else(|| usage()),
            _ if device.is_none() && !arg.starts_with("--") => device = Some(arg),
            _ => usage(),
        }
    }
    (listen, device.unwrap_or_else(|| usage()))
}

struct Reading {
    gauge: Gauge,
    registry: Arc<Registry>,
    registered: bool,
}

impl Reading {
    fn new(registry: &Arc<Registry>, name: &str, help: &str) -> Self {
        Reading {
            gauge: Gauge::new(name, help).unwrap(),
            registry: Arc::clone(registry),
            registered: false,
        }
    }

    fn set(&mut self, value: f64) {
        if !self.registered {
            self.registry.register(Box::new(self.gauge.clone())).unwrap();
            self.registered = true;
        }
        self.gauge.set(value);
    }
}

fn serve_metrics(registry: Arc<Registry>, listen: String) {
    let server = tiny_http::Server::http(&listen).unwrap_or_else(|e| {
        eprintln!("Cannot listen on {listen}: {e}");
        exit(1);
    });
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
    let (listen, path) = parse_args();

    let registry = Arc::new(Registry::new());
    let mut co2 = Reading::new(&registry, "airco2ntrol_co2_ppm", "CO2 concentration in ppm");
    let mut temperature =
        Reading::new(&registry, "airco2ntrol_temperature_celsius", "Temperature in °C");
    let mut humidity =
        Reading::new(&registry, "airco2ntrol_humidity_percent", "Relative humidity in %");
    let last_reading = Gauge::new(
        "airco2ntrol_last_reading_timestamp_seconds",
        "Unix time of the last valid frame from the meter, 0 before the first",
    )
    .unwrap();
    registry.register(Box::new(last_reading.clone())).unwrap();

    let registry_http = Arc::clone(&registry);
    let listen_http = listen.clone();
    thread::spawn(move || serve_metrics(registry_http, listen_http));
    eprintln!("Metrics available at http://{listen}/metrics");

    let mut file = File::open(&path).unwrap_or_else(|e| {
        eprintln!("Cannot open {path}: {e}");
        exit(1);
    });

    let mut set_report = [0u8; 9];
    set_report[1..].copy_from_slice(&KEY);
    if let Err(e) = unsafe { hidiocsfeature_9(file.as_raw_fd(), &mut set_report) } {
        eprintln!("Cannot send the HID feature report: {e}");
        exit(1);
    }

    let mut buf = [0u8; 8];

    // adapted from https://github.com/JsBergbau/TFACO2AirCO2ntrol_CO2Meter/blob/main/co2monitor.py
    loop {
        if let Err(e) = file.read_exact(&mut buf) {
            eprintln!("Read error: {e}");
            exit(1);
        }

        let decrypted = if checksum_ok(&buf) { buf } else { decrypt(&buf) };

        if !checksum_ok(&decrypted) {
            eprintln!("Checksum error: {:02X?}", buf);
            continue;
        }

        let op = decrypted[0];
        let val = (decrypted[1] as u16) << 8 | decrypted[2] as u16;

        match op {
            0x50 => co2.set(val as f64),
            0x42 => temperature.set(val as f64 / 16.0 - 273.15),
            0x43 => humidity.set(val as f64 / 100.0),
            _ => continue,
        }

        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        last_reading.set(now.as_secs_f64());
    }
}
