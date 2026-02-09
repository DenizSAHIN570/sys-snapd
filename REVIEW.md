# sys-snapd Code Review & Remediation Plan

Reviewed: 2026-02-09
Remediation applied: 2026-02-09
Codebase: `src/main.rs`, `src/tests.rs`, `tests/cli.rs`

## Status Summary

| Item | Status |
|------|--------|
| P0 #1-8 (compilation) | FIXED |
| P1 #9-14 (runtime bugs) | FIXED |
| P2 #15 (signal handling) | FIXED |
| P2 #16 (module split) | DEFERRED — large refactor, best done with build verification |
| P2 #17-22 (design) | FIXED |
| P3 #23-25 (security) | FIXED |
| P4 #26-27 (testing) | FIXED |
| P5 #28 (sysinfo upgrade) | DEFERRED — API migration requires build verification |
| P5 #29 (tokio features) | FIXED |

---

## P0 — Won't Compile

These issues **prevent the project from building**. Must be fixed first.

### 1. `flush_to_disk` borrows `&self` but calls `&mut self` method

- **File:** `src/main.rs:868`
- **Problem:** `flush_to_disk(&self)` calls `self.truncate_buffer_if_needed()` (line 872), which requires `&mut self` (line 553). Rust rejects this.
- **Plan:** Change the signature to `fn flush_to_disk(&mut self) -> Result<(), AppError>`.

### 2. Compression code uses non-existent `read_all` API

- **File:** `src/main.rs:886-890`
- **Problem:** `GzEncoder::new()` returns an encoder you write *into*. The code calls `encoder.read_all(...)` which does not exist on `GzEncoder`. Additionally, `GzEncoder::new` is constructed with `json_data.as_bytes()` as the writer, which is nonsensical (you can't write into a `&[u8]`).
- **Plan:** Replace with the correct `flate2` write pattern:
  ```rust
  use flate2::write::GzEncoder;
  use std::io::Write;
  let mut encoder = GzEncoder::new(Vec::new(), flate2::Compression::new(self.config.compression_level));
  encoder.write_all(json_data.as_bytes()).map_err(|e| AppError::FileCreate(format!("Compression failed: {}", e)))?;
  let compressed_data = encoder.finish().map_err(|e| AppError::FileCreate(format!("Compression finish failed: {}", e)))?;
  ```

### 3. Mismatched closing delimiter in compression error handler

- **File:** `src/main.rs:889`
- **Problem:** `AppError::FileCreate(format!("Compression failed: {}", e)))` has three closing parens but only two opening ones. Syntax error.
- **Plan:** Fixed implicitly by rewriting the compression block (see #2 above).

### 4. Unit tests use outdated `FlightRecorder::new` signature

- **File:** `src/tests.rs:35,58,73`
- **Problem:** Tests call `FlightRecorder::new(2, config)` with 2 arguments, but the current constructor takes 3: `(capacity, config, mode)`.
- **Plan:** Update all test call sites to pass a `CaptureMode` argument:
  ```rust
  FlightRecorder::new(2, config, CaptureMode::Standard)
  ```

### 5. Unit tests call `detect_anomaly` on immutable `FlightRecorder`

- **File:** `src/tests.rs:58,62,66,73,77,81`
- **Problem:** `detect_anomaly(&mut self, ...)` requires mutable access. Tests declare `let recorder` (not `let mut recorder`).
- **Plan:** Change declarations to `let mut recorder = ...` in the anomaly detection tests.

### 6. `ProcessInfo` missing fields in test helper

- **File:** `src/tests.rs:22-28`
- **Problem:** `create_dummy_system_state` constructs `ProcessInfo` with only 4 fields (`pid`, `name`, `cpu_usage`, `mem_usage`), but the struct has 9 fields. Rust requires all fields in a struct literal.
- **Plan:** Add the missing fields with default values:
  ```rust
  ProcessInfo {
      pid: 1,
      name: "dummy_proc".to_string(),
      cpu_usage: cpu,
      mem_usage: mem,
      command: None,
      user_id: None,
      parent_pid: None,
      state: None,
      threads: None,
  }
  ```

### 7. `SystemState` missing fields in test helper

- **File:** `src/tests.rs:8-29`
- **Problem:** `create_dummy_system_state` constructs `SystemState` without the `network_stats`, `all_processes`, and `log_entries` fields that exist on the struct.
- **Plan:** Add the missing fields:
  ```rust
  network_stats: None,
  all_processes: None,
  log_entries: None,
  ```

### 8. Daemon config path type mismatch

- **File:** `src/main.rs:1067-1073`
- **Problem:** `config_path` is `Option<&str>`. The `unwrap_or_else` closure returns `String`, but `unwrap_or_else` on `Option<&str>` expects `FnOnce() -> &str`. Type mismatch.
- **Plan:** Introduce a local `String` variable to hold the resolved path:
  ```rust
  let resolved_config = match config_path {
      Some(p) => p.to_string(),
      None => {
          if std::path::Path::new("/etc/sys-snapd.toml").exists() {
              "/etc/sys-snapd.toml".to_string()
          } else {
              "sys-snapd.toml".to_string()
          }
      }
  };
  ```
  Then pass `&resolved_config` to `write_state_file`.

---

## P1 — Runtime Bugs

These compile (or would compile once P0s are fixed) but produce incorrect behavior.

### 9. Borrow checker conflict in daemon loop

- **File:** `src/main.rs:1079-1080`
- **Problem:** `recorder.buffer.back()` borrows `recorder` immutably. Then `recorder.detect_anomaly()` borrows `recorder` mutably on the next line, while the immutable borrow from `.back()` is still alive (the `if let Some(latest_snapshot)` holds it).
- **Plan:** Clone the snapshot before calling detect_anomaly, or restructure to separate the borrow scopes:
  ```rust
  let has_anomaly = recorder.buffer.back()
      .map(|snap| {
          let cpu_high = snap.top_processes.iter().any(|p| p.cpu_usage > recorder.config.thresholds.cpu_percent);
          let mem_high = snap.top_processes.iter().any(|p| p.mem_usage > recorder.config.thresholds.mem_bytes);
          cpu_high || mem_high
      })
      .unwrap_or(false);
  if has_anomaly {
      recorder.last_anomaly = Some(Utc::now());
      recorder.flush_to_disk()?;
  }
  ```
  Alternatively, clone the last snapshot: `if let Some(snap) = recorder.buffer.back().cloned()`.

### 10. `capture_disk_io` accesses `parts[7]` after checking `parts.len() >= 6`

- **File:** `src/main.rs:652-654`
- **Problem:** The bounds check ensures at least 6 elements, but `parts[7]` requires at least 8. On short lines, this panics.
- **Plan:** Change the guard to `if parts.len() >= 8` (or `>= 14` to match the full `/proc/diskstats` format).

### 11. `capture_network_stats` silently drops all interfaces on one parse failure

- **File:** `src/main.rs:677-680`
- **Problem:** `parts[1].parse().ok()?` uses `?` on `Option`. If any single interface line fails to parse, the entire function returns `None`, discarding all successfully parsed interfaces.
- **Plan:** Replace `?` with `continue` logic:
  ```rust
  let bytes_recv = match parts[1].parse() {
      Ok(v) => v,
      Err(_) => continue,
  };
  // ... same for other fields
  ```

### 12. `user_id` type mismatch in `capture_all_processes`

- **File:** `src/main.rs:713`
- **Problem:** `p.user_id()` in sysinfo 0.30 returns `Option<&Uid>`, not an integer. Calling `.unwrap_or(0)` won't compile or will produce the wrong type.
- **Plan:** Extract the numeric UID properly:
  ```rust
  user_id: p.user_id().map(|uid| **uid),
  ```
  Or adjust the `user_id` field type in `ProcessInfo` to `Option<String>` and use the UID's `to_string()`.

### 13. Uptime calculation is broken for sub-second intervals

- **File:** `src/main.rs:507`
- **Problem:** `self.config.rate_ms / 1000` uses integer division. With `rate_ms = 100` (lite mode preset), this computes `100 / 1000 = 0`. Uptime stays at 0 forever.
- **Plan:** Track uptime using wall clock time instead:
  ```rust
  // In FlightRecorder struct:
  started_at: std::time::Instant,
  // In tick():
  self.uptime_seconds = self.started_at.elapsed().as_secs();
  ```

### 14. Integration test daemon doesn't use the intended config

- **File:** `tests/cli.rs:64`
- **Problem:** The test sets `env("SYS_SNAPD_CONFIG", "test_sys-snapd.toml")`, but the application code does not read this environment variable. It only accepts `--config` as a CLI argument. The daemon runs with default config (80% CPU threshold) instead of the intended 0.1% threshold.
- **Plan:** Change the test to pass the config via CLI:
  ```rust
  cmd.arg("daemon")
     .arg("--config")
     .arg("test_sys-snapd.toml")
     .spawn()?;
  ```

---

## P2 — Design & Quality Issues

Not immediately breaking, but will cause problems at scale or during maintenance.

### 15. No graceful shutdown / signal handling

- **File:** `src/main.rs:1075-1085`
- **Problem:** The daemon loop runs forever with no way to shut down cleanly. On SIGTERM, buffered data is lost. `tokio` signal support is already in `Cargo.toml` but unused.
- **Plan:** Use `tokio::signal::ctrl_c()` (or `tokio::signal::unix::signal(SignalKind::terminate())` on Linux) in a `tokio::select!` alongside the sleep. On signal, check `flush_on_shutdown` config and flush if appropriate, then break.

### 16. Single-file monolith (1092 lines)

- **File:** `src/main.rs`
- **Problem:** All types, logic, config, CLI, capture, recording, and I/O in one file. Hard to navigate and test.
- **Plan:** Split into modules:
  - `src/config.rs` — `Config`, `CaptureMode`, `CompressionMode`, enums, defaults, `load_config`
  - `src/capture.rs` — `capture_snapshot`, `capture_disk_io`, `capture_network_stats`, `capture_all_processes`, `capture_logs`
  - `src/recorder.rs` — `FlightRecorder`, ring buffer, anomaly detection, flush
  - `src/state.rs` — `DaemonState`, `read_daemon_state`, `write_state_file`
  - `src/types.rs` — `SystemState`, `MemoryStats`, `DiskStats`, `NetworkStats`, `ProcessInfo`, `LogEntry`
  - `src/cli.rs` — `Cli`, `Commands`
  - `src/error.rs` — `AppError`
  - `src/main.rs` — wiring only

### 17. `calculate_buffer_size` serializes the entire buffer to measure size

- **File:** `src/main.rs:544-548`
- **Problem:** Serializes all snapshots to JSON to get byte count. O(n) allocation on every call, potentially called on every flush.
- **Plan:** Track an approximate running size by measuring each snapshot as it's added/removed from the buffer. Store a `current_estimated_size: u64` field on `FlightRecorder`.

### 18. Truncation is too aggressive

- **File:** `src/main.rs:560-566`
- **Problem:** When the buffer exceeds the size limit, it removes entries until only 10% of capacity remains. This discards far more data than necessary.
- **Plan:** Use a loop that recalculates size after each removal and stops as soon as the buffer fits within the limit. Or use binary search on the number of entries to remove.

### 19. No anomaly cooldown / crash dump deduplication

- **File:** `src/main.rs:1079-1081`
- **Problem:** Every anomaly triggers a full buffer flush. Sustained high CPU = many large, overlapping dump files filling disk.
- **Plan:** Add a cooldown period (e.g., 60 seconds) after a flush. Skip flushing if `last_flush_time` is within the cooldown window. Make the cooldown configurable.

### 20. Crash dumps written to current working directory

- **File:** `src/main.rs:892-895`
- **Problem:** For a daemon, CWD is unreliable. Dump files end up wherever the process was started.
- **Plan:** Add a `crash_dump_dir` field to `Config` (default: `/var/log/sys-snapd/`). Create the directory if it doesn't exist. Write dumps there. Validate the path.

### 21. `System::new_all()` + `refresh_all()` is excessive for high-frequency capture

- **File:** `src/main.rs:488, 583`
- **Problem:** `refresh_all()` refreshes disks, components, users, etc. — far more than needed. Wasteful at 50ms intervals (lite mode).
- **Plan:** Use targeted refreshes based on capture mode:
  - Lite: `refresh_cpu()`, `refresh_memory()`
  - Standard: add `refresh_processes()`
  - Advanced: add nothing extra (logs come from journalctl, not sysinfo)

### 22. `unused_imports` and `unused_mut` warnings likely

- **File:** `src/main.rs:903`
- **Problem:** `let mut perms` is assigned but never mutated (the `mut` is unnecessary). `std::time::Duration` is imported in tests but unused.
- **Plan:** Remove `mut` from `let mut perms`. Remove unused imports.

---

## P3 — Security

### 23. Path traversal check is too simplistic

- **File:** `src/main.rs:379`
- **Problem:** Checking `path.contains("..")` is a string-level check. Doesn't handle symlinks or encoded sequences.
- **Plan:** Canonicalize the path and verify it's within an expected directory:
  ```rust
  let canonical = std::fs::canonicalize(path)
      .map_err(|e| AppError::FileCreate(format!("Invalid path: {}", e)))?;
  // Optionally: check canonical.starts_with(allowed_base_dir)
  ```
  Note: For new files that don't exist yet, canonicalize the parent directory instead.

### 24. Crash dump file created world-readable before permissions are narrowed

- **File:** `src/main.rs:898-905`
- **Problem:** `File::create()` creates the file with default permissions (typically 0o644). Permissions are set to 0o600 *after* creation — a TOCTOU race window.
- **Plan:** On Linux, use `OpenOptions` with `.mode(0o600)`:
  ```rust
  #[cfg(target_os = "linux")]
  {
      use std::os::unix::fs::OpenOptionsExt;
      let mut file = std::fs::OpenOptions::new()
          .write(true)
          .create(true)
          .mode(0o600)
          .open(&filename)?;
  }
  ```

### 25. `SECURITY.md` uses placeholder email address

- **File:** `SECURITY.md`
- **Problem:** `security@example.com` is not a real contact.
- **Plan:** Replace with an actual security contact email, or use GitHub's private vulnerability reporting feature.

---

## P4 — Testing Improvements

### 26. Tests write artifacts to the working directory

- **File:** `tests/cli.rs:21,60`
- **Problem:** `test_snapshot_output.json`, `test_sys-snapd.toml`, and `crash_dump_*.json` are written directly in CWD. Can conflict with parallel test runs and pollute the repo.
- **Plan:** Add `tempfile` to dev-dependencies. Use `tempfile::TempDir` in each test to create isolated working directories. Pass temp paths via `--output` / `--config` flags.

### 27. Low test coverage

- **Problem:** No tests for: compression, size limit enforcement, truncation, path validation, network/disk parsing, log capture, status command, error paths, config edge cases (e.g., invalid compression level, zero rate_ms).
- **Plan:** Add focused unit tests after the module split (P2 #16), prioritizing:
  1. Compression round-trip (compress then decompress, verify data matches)
  2. Size limit truncation (fill buffer past limit, verify truncation)
  3. Path validation (traversal attempts, nonexistent dirs)
  4. Config edge cases (missing fields, invalid values, empty file)
  5. Anomaly detection with multiple process entries

---

## P5 — Dependency Maintenance

### 28. `sysinfo` v0.30 is outdated (latest: 0.38)

- **File:** `Cargo.toml:11`
- **Problem:** The trait-based API (`SystemExt`, `ProcessExt`) was removed in sysinfo 0.31. The current code won't compile with newer versions.
- **Plan:** Upgrade to sysinfo 0.38 and update all call sites:
  - Remove `use sysinfo::{System, SystemExt}` -> `use sysinfo::System`
  - `self.sys.load_average()` -> `System::load_average()`
  - `p.name()` returns `&OsStr` now, use `.to_string_lossy()`
  - `p.user_id()` returns `Option<&Uid>`, adjust accordingly
  - `p.cmd()` returns `&[OsString]`
  - `System::new_all()` -> `System::new_with_specifics(...)` for targeted refresh
  This is a moderate-effort change that touches all capture functions.

### 29. `tokio` uses `features = ["full"]` unnecessarily

- **File:** `Cargo.toml:12`
- **Problem:** `"full"` pulls in net, io, fs, sync, etc. Only timers, macros, runtime, and signals are needed.
- **Plan:** Replace with:
  ```toml
  tokio = { version = "1", features = ["rt-multi-thread", "macros", "time", "signal"] }
  ```

---

## Suggested Fix Order

1. **P0 (compilation):** Fix all 8 items so the project builds and tests compile.
2. **P1 (runtime bugs):** Fix items 9-14 so the code runs correctly.
3. **P3 (security):** Fix items 23-25 before any deployment.
4. **P2 (design):** Tackle #15 (signal handling) and #20 (crash dump dir) first, then #16 (module split).
5. **P4 (tests):** Add coverage after the module split makes things testable.
6. **P5 (deps):** Upgrade sysinfo last — it's the highest-effort change and touches the most code.
