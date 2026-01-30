# `sys-snapd` Implementation Plan

This document outlines the development plan for `sys-snapd`, breaking the work into logical phases. The "Replay" functionality is considered out of scope for this initial plan.

**Status:**
- ✅ Phase 1-6: Completed
- ✅ Phase 7: Three-Tier Capture Modes: Completed (January 2026)

---

## Phase 1: Core Data Structures and Data Collection

The goal of this phase is to create the foundational structs and implement the logic for capturing a single system snapshot.

*   **1.1. Refine Data Structs:**
    *   Review the `SystemState` and related structs in `src/main.rs`.
    *   Ensure all fields are compatible with the data provided by the `sysinfo` crate.

*   **1.2. Implement `capture_snapshot`:**
    *   In `src/main.rs`, complete the `capture_snapshot` function.
    *   Use the `sysinfo` crate to populate all fields of the `SystemState` struct:
        *   `timestamp`: Use `SystemTime::now()` to get a Unix timestamp.
        *   `load_avg`: Use `System::load_average()`.
        *   `memory`: Populate `MemoryStats` with `System::total_memory()`, `System::free_memory()`, etc.
        *   `io_stats`: This is not directly available in `sysinfo`. Start with placeholder values (e.g., 0) and create an issue to track this for future implementation (e.g., by parsing `/proc/diskstats` on Linux).
        *   `top_processes`: Get a list of processes, sort them by CPU or memory usage, and take the top 5.

*   **1.3. Basic Main Function:**
    *   Update `main()` to call `capture_snapshot`, and then serialize the resulting `SystemState` struct to JSON, printing it to the console. This will validate that the data collection is working correctly.

---

## Phase 2: "Health Check" (Oneshot) Mode

This phase focuses on building out the single-run functionality, which is triggered by the `systemd` timer.

*   **2.1. Add CLI Argument Parsing:**
    *   Add `clap` as a dependency in `Cargo.toml`.
    *   Define a CLI structure that supports two subcommands: `snapshot` and `daemon`.
    *   For the `snapshot` subcommand, add an optional `--output` argument to specify a file path.

*   **2.2. Implement Snapshot Logic:**
    *   In `main()`, use the parsed CLI arguments to determine the execution mode.
    *   If the mode is `snapshot`:
        *   Call `capture_snapshot`.
        *   Serialize the result to a JSON string.
        *   If the `--output` argument is provided, append the JSON string to the specified file.
        *   If `--output` is not provided, print the JSON string to standard output.

---

## Phase 3: "Flight Recorder" (Daemon) Mode

This is the core "black box" feature of `sys-snapd`.

*   **3.1. Implement the `FlightRecorder` Ring Buffer:**
    *   Complete the `FlightRecorder::tick()` method. It should:
        *   Call `capture_snapshot`.
        *   Add the new snapshot to the `VecDeque`.
        *   If the buffer is at capacity, remove the oldest snapshot.

*   **3.2. Implement Anomaly Detection:**
    *   Create a new `detect_anomaly` method within `FlightRecorder`.
    *   This method should take a `SystemState` snapshot as input and check its values against configurable thresholds (e.g., `cpu_percent`, `mem_percent`).
    *   For now, these thresholds can be hard-coded constants.

*   **3.3. Implement Buffer Flushing:**
    *   Create a `flush_to_disk` method within `FlightRecorder`.
    *   This method should serialize the entire `VecDeque` of `SystemState` structs into a single JSON array.
    *   It should write this JSON array to a uniquely named file (e.g., `crash_dump_[timestamp].json`).

*   **3.4. Implement the Daemon Loop:**
    *   Add the logic for the `daemon` subcommand. It should:
        *   Initialize a `FlightRecorder` instance.
        *   Enter a loop that runs indefinitely.
        *   Inside the loop, call `FlightRecorder::tick()`.
        *   After the `tick`, call `detect_anomaly`. If it returns `true`, call `flush_to_disk`.
        *   Use `tokio::time::sleep` to pause for the configured `rate_ms` between ticks.

---

## Phase 4: Configuration and Error Handling

This phase makes the application more robust and configurable.

*   **4.1. Implement Configuration Loading:**
    *   Add `toml` and `serde` as dependencies for parsing the configuration file.
    *   Create structs that mirror the structure of `etcsys-snapd.toml`.
    *   Write a function to load and parse `/etc/sys-snapd.toml` (or a local file for development).

*   **4.2. Integrate Configuration:**
    *   Pass the loaded configuration into the `FlightRecorder` and other parts of the application.
    *   Use the configured values for `rate_ms`, `buffer_seconds`, and the trigger thresholds instead of hard-coded constants.

*   **4.3. Implement Robust Error Handling:**
    *   Create a custom error type for the application using a library like `thiserror`.
    *   Change the return type of `main` and other functions to `Result<(), AppError>`.
    *   Replace all instances of `.unwrap()` and `.expect()` with proper error handling (e.g., using the `?` operator).

---

## Phase 5: Testing and Validation

This phase ensures the application is reliable.

*   **5.1. Unit Tests:**
    *   Create unit tests for the `FlightRecorder`'s logic (e.g., test that the ring buffer correctly adds and removes items, test the anomaly detection logic).
    *   Create unit tests for the configuration parsing.

*   **5.2. Integration Tests:**
    *   Create integration tests for the CLI. Use a library like `assert_cmd` to:
        *   Run the `snapshot` command and check its output.
        *   Run the `daemon` command with a short duration and a low threshold to test that a dump file is created.

---

## Phase 6: Final Touches

This phase prepares the project for distribution.

*   **6.1. Add `.gitignore`:**
    *   Create a `.gitignore` file to exclude the `target` directory, editor files, and other non-project files. A standard Rust `.gitignore` template should be used.

*   **6.2. Inline Documentation:**
    *   Add doc comments (`///`) to all public functions, structs, and methods to explain what they do.

*   **6.3. Review and Refine Documentation:**
    *   Update `README.md` to reflect the final implementation and usage instructions.
    *   Ensure all documentation is clear and accurate.

---

## Phase 7: Three-Tier Capture Modes ✅

This phase adds configurable capture modes (lite, standard, advanced) to allow users to balance between performance and data granularity. **Completed January 2026.**

### 7.1. Data Structure Enhancements
-   Added `NetworkStats` and `InterfaceStats` for network interface statistics
-   Added `LogEntry` struct for system log entries
-   Extended `ProcessInfo` with optional fields: `command`, `user_id`, `parent_pid`, `state`, `threads`
-   Updated `SystemState` with optional fields: `network_stats`, `all_processes`, `log_entries`

### 7.2. Configuration Updates
-   Added `CaptureMode` enum (Lite, Standard, Advanced)
-   Added `LogSettings` struct with `seconds_to_capture` configuration
-   Updated `Config` struct to include mode and log settings
-   Default mode: `Standard`, Default log seconds: 30

### 7.3. CLI Updates
-   Added `--lite`, `--standard`, `--advanced` flags to both `snapshot` and `daemon` subcommands
-   Implemented `resolve_mode()` function for CLI override of config file settings

### 7.4. Data Collection Implementation
-   Implemented `capture_disk_io()` - parses `/proc/diskstats` on Linux for read/write operations
-   Implemented `capture_network_stats()` - parses `/proc/net/dev` on Linux for network interface statistics
-   Implemented `capture_all_processes()` - captures all running processes with detailed information
-   Implemented `capture_logs()` - uses `journalctl` to capture system logs (Linux only)
-   Updated `capture_snapshot()` to be mode-aware and capture appropriate data based on mode

### 7.5. Error Handling
-   Added `Journalctl` and `NetworkStats` error variants to `AppError`
-   Implemented graceful degradation: if features fail on unsupported platforms, returns empty/None values

### 7.6. Testing
-   Updated unit tests to include mode parameter
-   Added test for mode resolution logic
-   Updated integration tests for new CLI flags and config format

### 7.7. Documentation Updates
-   Updated `README.md` with detailed documentation of three capture modes
-   Updated `etc/sys-snapd.toml` configuration file with mode and log settings
-   Updated systemd service files to use new CLI format

### Mode Feature Summary

| Mode | CPU/Mem | Load | Disk I/O | Network | Top Processes | All Processes | System Logs |
|------|----------|------|----------|---------|---------------|---------------|-------------|
| Lite | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ |
| Standard | ✅ | ✅ | ✅ | ✅ | ❌ | ✅ | ❌ |
| Advanced | ✅ | ✅ | ✅ | ✅ | ❌ | ✅ | ✅ |

### Usage Examples

```bash
# Capture a lite snapshot (basic metrics only)
sys-snapd snapshot --lite

# Capture a standard snapshot (basic + all processes)
sys-snapd snapshot --standard

# Capture an advanced snapshot (standard + system logs, Linux only)
sys-snapd snapshot --advanced

# Run daemon in lite mode (minimal overhead)
sys-snapd daemon --lite
```
