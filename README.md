# `sys-snapd` - High-Resolution System Snapshot Tool

`sys-snapd` is a high-performance system observability tool built in Rust. It captures high-resolution snapshots of your system's state, providing crucial data for debugging performance issues and analyzing crashes.

## Description

This tool addresses a critical gap between traditional monitoring solutions (like `top` or Prometheus), which typically operate at a granularity of seconds, and low-level kernel debugging. `sys-snapd` can record system state at a millisecond frequency, allowing you to see the micro-spikes and rapid changes that are invisible to other tools.

`sys-snapd` operates in two modes:

1.  **Flight Recorder (Daemon Mode):** Runs continuously, capturing system snapshots at a high frequency (e.g., every 50ms). It maintains a in-memory ring buffer of the most recent snapshots. If the system exceeds a configured threshold (like CPU or memory usage), it flushes this buffer to disk, creating a "black box" recording of the events leading up to the incident.
2.  **Health Check (Timer Mode):** Runs periodically (e.g., every 15 minutes) to take a single, detailed snapshot of the system. This is useful for long-term monitoring, capacity planning, and detecting slow resource leaks.

## Getting Started

### Prerequisites

-   Rust and Cargo
-   `systemd` (for running as a service)

### Building

To build the project, run the following command:

```bash
cargo build --release
```

For optimal performance, it is recommended to build with Link Time Optimization (LTO) and target the native CPU:

```bash
RUSTFLAGS='-C target-cpu=native' cargo build --release
```

After a successful build, the binary will be located at `target/release/sys-snapd`.

### Installation

Copy the binary to a location in your `PATH`:

```bash
sudo cp target/release/sys-snapd /usr/local/bin/
```

## Usage

`sys-snapd` is designed to be run as a `systemd` service. The configuration files for the two operating modes are provided in the `etc/systemd/system` directory.

### Flight Recorder (Daemon)

To enable the flight recorder, copy the service file and start the service:

```bash
sudo cp etc/systemd/system/sys-snapd-daemon.service /etc/systemd/system/
sudo systemctl enable --now sys-snapd-daemon.service
```

This will start `sys-snapd` in daemon mode, capturing snapshots every 50ms and keeping a 60-second buffer.

### Health Check (Timer)

To enable the periodic health checks, copy the service and timer files and start the timer:

```bash
sudo cp etc/systemd/system/sys-snapd-oneshot.service /etc/systemd/system/
sudo cp etc/systemd/system/sys-snapd-oneshot.timer /etc/systemd/system/
sudo systemctl enable --now sys-snapd-oneshot.timer
```

This will trigger a snapshot every 15 minutes, with the first one taken 5 minutes after boot. The snapshots will be appended to `/var/log/sys-snapd/daily.log`.

## Configuration

`sys-snapd` can be configured via a TOML file located at `/etc/sys-snapd.toml`. A sample configuration file is provided at `etc/sys-snapd.toml`.

```toml
# /etc/sys-snapd.toml

[recorder]
# The interval at which to capture snapshots, in milliseconds.
rate_ms = 50
# The duration of the in-memory buffer, in seconds.
buffer_seconds = 60

[triggers]
# The CPU usage percentage that will trigger a flush of the buffer.
cpu_percent = 95.0
# The memory usage percentage that will trigger a flush of the buffer.
mem_percent = 98.0
```

## Contributing

Contributions are welcome! Please feel free to open an issue or submit a pull request.

## License

This project is licensed under the terms of the MIT license.
