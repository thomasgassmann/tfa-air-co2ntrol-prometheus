# TFA Airco2ntrol Mini Prometheus Exporter

I recently purchased [this device](https://www.galaxus.ch/de/s2/product/tfa-airco2ntrol-mini-thermometer-hygrometer-6999371) on Galaxus.

Build and run:

```bash
docker run --device /dev/hidraw0 -p 9185:9185 <image> /dev/hidraw0
```

Credits to [this project by JsBergbau](https://github.com/JsBergbau/TFACO2AirCO2ntrol_CO2Meter/blob/main/co2monitor.py) and [Henryk Plötz here](https://hackaday.io/project/5301-reverse-engineering-a-low-cost-usb-co-monitor/log/17909-all-your-base-are-belong-to-us).
