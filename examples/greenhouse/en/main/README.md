# Greenhouse controller

A sample project for Vibec. It reads temperature and humidity probes, works out how far to open the fans, blinds, pump and lamps, and writes that to the relay cabinet. Probes and relays are simulated, so it builds and runs without any hardware.

```
cmake -B build
cmake --build build
```

There are three threads:

- Main: works out the outputs once a second and writes them to the relays.
- Sensors: keeps reading the probes into a shared table.
- Photos: analyses leaf photos. It is slow, so it runs on its own.
