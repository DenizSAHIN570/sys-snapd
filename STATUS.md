# sys-snapd — Project Status

**Last updated**: 2026-02-09

---

## What This Is

A high-resolution system snapshot tool in Rust for flight-recorder-style black-box logging of performance incidents. Captures system state at millisecond frequency, buffers it in a ring buffer, and flushes to disk when anomalies (high CPU/memory) are detected.

## Current State

**Completion**: ~85%
**Build status**: Compiles on Linux. Windows build fails due to spaces in worktree path confusing `link.exe`.

### What Works

- **Three operating modes**: `snapshot` (one-shot), `daemon` (continuous), `status` (query running daemon)
- **Three capture modes**: lite (CPU/mem/disk/net), standard (+all processes), advanced (+journalctl logs)
- **Ring buffer**: Configurable capacity based on `buffer_seconds` / `rate_ms`
- **Anomaly detection**: Threshold-based on per-process CPU % and memory bytes
- **Crash dumps**: Automatic flush on anomaly, gzip compression (always/never/auto), configurable output directory
- **Size management**: Incremental buffer size tracking, gradual truncation when over limit
- **Flush cooldown**: Prevents duplicate dumps from sustained anomalies (configurable, default 60s)
- **Graceful shutdown**: Ctrl-C handler via `tokio::select!`, respects `flush_on_shutdown` config
- **Daemon state**: Writes JSON state to `/var/run/sys-snapd.state` for status queries
- **Configuration**: TOML with layered fallback (CLI `--config` > `/etc/sys-snapd.toml` > local > defaults)
- **Security**: Path traversal prevention (canonicalization), crash dump files created with 0o600 permissions (no TOCTOU race)
- **Systemd integration**: Service files for daemon and timer-based one-shot modes

### What Doesn't Work / Is Missing

1. **Module split** — All code is in `src/main.rs` (~1200 lines). Should be split into `config.rs`, `capture.rs`, `recorder.rs`, `state.rs`, `types.rs`, `cli.rs`, `error.rs`.
2. **sysinfo 0.30 is outdated** — Pinned at 0.30 which uses the removed trait-based API (`SystemExt`). Latest is 0.38 with a different API surface. Upgrade touches all capture functions.
3. **PID file management** — No `/var/run/sys-snapd.pid` written on startup.
4. **SIGHUP config reload** — Not implemented.
5. **`SizeLimitAction::Stop`** — Config option exists but the "stop daemon on size limit" path isn't fully wired.
6. **Background daemonization** — Relies on systemd; no built-in `daemonize` support.
7. **Metrics export** — No Prometheus/StatsD endpoint.
8. **Process tree relationships** — `parent_pid` is captured but no tree reconstruction.

## Architecture

```
src/
  main.rs    — Everything: types, config, CLI, capture, recorder, state, main
  tests.rs   — Unit tests (~20 tests)
tests/
  cli.rs     — Integration tests (3 tests using assert_cmd + tempfile)
etc/
  sys-snapd.toml            — Default config (all options documented)
  sys-snapd.lite.toml       — High-frequency minimal preset
  sys-snapd.standard.toml   — Production preset
  sys-snapd.advanced.toml   — Full debugging preset
  systemd/system/           — Service and timer unit files
```

## Key Types

| Type | Purpose |
|------|---------|
| `SystemState` | Complete system snapshot (timestamp, load, memory, disk, processes, network, logs) |
| `FlightRecorder` | Ring buffer manager with tick/detect/flush cycle |
| `Config` | All TOML configuration fields with serde defaults |
| `DaemonState` | Serialized daemon status for the `status` command |
| `AppError` | thiserror-based error enum |
| `CaptureMode` | Lite / Standard / Advanced |

## Configuration Reference

```toml
mode = "standard"                    # lite, standard, advanced
buffer_seconds = 600                 # Ring buffer duration
rate_ms = 5000                       # Capture interval (ms)

[thresholds]
cpu_percent = 80.0                   # Per-process CPU anomaly threshold
mem_bytes = 8000000000               # Per-process memory anomaly threshold

[logs]
seconds_to_capture = 30              # journalctl window (advanced mode)

max_crash_dump_size = 104857600      # 100MB
size_limit_action = "truncate"       # truncate, stop, compress
compression = "auto"                 # always, never, auto
compression_level = 6                # gzip 1-9
flush_on_shutdown = "always"         # always, if_anomalous, never
flush_cooldown_seconds = 60          # Min seconds between flushes
crash_dump_dir = "."                 # Output directory for crash dumps
log_daemon_state = true              # Periodic buffer stats to stdout
log_level = "info"                   # error, warn, info, debug
```

## Dependencies

| Crate | Version | Purpose |
|-------|---------|---------|
| sysinfo | 0.30.0 | System/process metrics (pinned, upgrade pending) |
| tokio | 1 | Async runtime (rt-multi-thread, macros, time, signal) |
| clap | 4.5 | CLI parsing with derive |
| serde + serde_json | 1.0 | Serialization |
| chrono | 0.4 | Timestamps |
| toml | 0.8 | Config parsing |
| thiserror | 1.0 | Error types |
| flate2 | 1.0 | Gzip compression |
| **dev:** assert_cmd | 2.0 | CLI integration tests |
| **dev:** predicates | 2.1 | Test assertions |
| **dev:** tempfile | 3 | Test isolation |

## Platform Support

| Feature | Linux | macOS/Windows |
|---------|-------|---------------|
| CPU, memory, load average | Full | Full (via sysinfo) |
| Disk I/O (`/proc/diskstats`) | Full | Returns zeros |
| Network stats (`/proc/net/dev`) | Full | Returns None |
| System logs (journalctl) | Full | Returns empty |
| State file (`/var/run/`) | Full | Prints to stdout |
| File permissions (0o600) | Full | Default perms |

## Remaining Work (Priority Order)

1. **Verify on Linux** — Build and run the full test suite
2. **Module split** — Structural refactor for maintainability
3. **sysinfo upgrade** — 0.30 -> 0.38, API migration across capture functions
4. **PID file** — Write/cleanup on daemon start/stop
5. **Optional**: metrics export, config reload, process trees
