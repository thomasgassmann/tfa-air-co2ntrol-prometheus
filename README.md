# TFA Airco2ntrol Mini Prometheus Exporter

I recently purchased [this device](https://www.galaxus.ch/de/s2/product/tfa-airco2ntrol-mini-thermometer-hygrometer-6999371) on Galaxus.

Run:

```bash
tfa-co2ntrol-prometheus [--listen ADDR] /dev/hidraw0
```

Metrics are served on `127.0.0.1:9185` unless `--listen` says otherwise; they
carry no authentication. The process exits when the meter stops answering
(for example when it is unplugged).

| metric                                       | meaning                                               |
| -------------------------------------------- | ----------------------------------------------------- |
| `airco2ntrol_co2_ppm`                        | CO2 concentration                                     |
| `airco2ntrol_temperature_celsius`            | temperature                                           |
| `airco2ntrol_humidity_percent`               | relative humidity                                     |
| `airco2ntrol_last_reading_timestamp_seconds` | Unix time of the last valid frame, 0 before the first |

The first three appear after the meter has sent a value for them.

Docker (the image listens on `0.0.0.0:9185`, so publish the port on loopback):

```bash
docker run --device /dev/hidraw0 -p 127.0.0.1:9185:9185 <image> /dev/hidraw0
```

Credits to [this project by JsBergbau](https://github.com/JsBergbau/TFACO2AirCO2ntrol_CO2Meter/blob/main/co2monitor.py) and [Henryk Plötz here](https://hackaday.io/project/5301-reverse-engineering-a-low-cost-usb-co-monitor/log/17909-all-your-base-are-belong-to-us).
