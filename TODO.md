# TODO: sys-snapd

**Last Updated**: January 30, 2026

---

## Outstanding Tasks

### Phase 11: Signal Handling (High Priority)

**Status**: Not Implemented

Implement graceful shutdown handling for the daemon with configurable behavior.

**Required Tasks**:
1. Add tokio signal handlers for SIGTERM and SIGINT
2. Create signal handler channel
3. Modify daemon loop to select between tick interval and signal reception
4. Implement shutdown logic based on `flush_on_shutdown` config:
   - `Always`: Flush entire buffer to `shutdown_dump_<timestamp>.json`
   - `IfAnomalous`: Check recent snapshots for anomaly, flush if found
   - `Never`: Exit immediately without flushing
5. Add shutdown timeout (5 seconds) to prevent hanging on I/O errors
6. PID file management:
   - Write PID to `/var/run/sys-snapd.pid` on startup
   - Remove PID file on graceful shutdown
   - Check for stale PID file on startup
7. Integration with existing daemon state tracking
8. Update status command to handle shutdown states

**Files to Modify**:
- `src/main.rs` - Add signal handling infrastructure

**Complexity**: High - Requires careful testing to ensure clean shutdown

---

### Feature: Configurable Crash Dump Output Location

**Status**: Not Implemented

Currently, crash dumps are written to the current working directory. This should be configurable.

**Required Tasks**:
1. Add `crash_dump_dir` configuration field to `Config` struct
   - Default: current working directory (backward compatible)
   - Example: `/var/log/sys-snapd/dumps`
2. Update `flush_to_disk()` to use configured directory:
   - Create directory if it doesn't exist
   - Write dump files to configured path
3. Update path validation:
   - Validate that configured directory exists or can be created
   - Ensure write permissions are available
4. Update status command to show configured dump directory
5. Update documentation with examples
6. Add test for custom output path

**Files to Modify**:
- `src/main.rs` - Add `crash_dump_dir` field to Config
- Update `load_config()` to validate dump directory
- Update configuration examples in `etc/*.toml`
- Update README with configuration examples
- Update systemd service files with directory configuration

**Priority**: Medium

---

## Completed Phases

### ✅ Phase 8: Configuration Improvements
- Configurable capture modes (lite/standard/advanced)
- Configurable crash dump size limits
- Configurable compression modes (Always/Never/Auto)
- Configurable shutdown flush behavior
- Configurable daemon state logging
- Configurable log levels
- Explicit `--config` CLI flag
- Path validation for security

### ✅ Phase 9: Crash Dump Management
- Buffer size calculation
- Automatic truncation when size limit exceeded
- Gzip compression support
- Configurable compression levels
- Proper file permissions (Linux)
- Detailed logging

### ✅ Phase 10: Operational Improvements
- `sys-snapd status` command
- Daemon state tracking (PID, uptime, buffer %)
- State file at `/var/run/sys-snapd.state`
- Configurable state logging frequency

### ✅ Phase 13: Security Hardening (Partial)
- Path traversal prevention
- Directory existence validation

### ✅ Phase 15: Documentation Updates (Partial)
- `IMPLEMENTATION_STATUS.md` created
- Multiple example config files created
- Systemd service files updated
- Code changes documented

---

## Notes

### Platform Compatibility
- **Linux**: All features supported (including journalctl logs, /proc parsing)
- **Windows/Mac/Linux**: Graceful degradation for Linux-specific features (logs return empty, network/disk stats may be limited)

### Known Limitations
1. No signal handling for graceful shutdown (Phase 11 pending)
2. Crash dumps written to current directory only (pending configurable location)
3. No integration tests for new features (Phase 14 not done)
4. Process tree relationships not implemented (Phase 12 - optional)
5. Metrics export not implemented (Phase 12 - optional)
6. No background daemon mode with daemonize crate (Phase 12 - optional)

### Testing Requirements
Before considering Phase 11 complete, should test on Linux:
1. Compile successfully with `flate2` dependency
2. Test all three capture modes work correctly
3. Test status command displays correct daemon state
4. Test compression produces valid .json.gz files
5. Test truncation removes oldest snapshots
6. Test different log levels (debug/info/warn/error)
7. Test path validation rejects invalid inputs
8. Test shutdown with all three flush_on_shutdown modes

---

## Next Steps

1. **Test current implementation** on Linux system
2. **Implement Phase 11**: Signal handling
3. **Add configurable output location** for crash dumps
4. **Consider Phase 12**: Optional enhancements (metrics, process trees, background mode) based on user feedback
5. **Complete documentation** updates for README

---

## Dependencies

**Currently in Cargo.toml**:
- `flate2 = "1.0"` - For gzip compression

**Future Dependencies** (for Phase 11):
- None needed (tokio signal feature already enabled)

---

## Configuration Options Reference

### Main Config Options
```toml
mode = "standard"           # lite, standard, advanced
buffer_seconds = 600       # Duration of buffer
rate_ms = 5000             # Capture interval

[thresholds]
cpu_percent = 80.0          # CPU threshold
mem_bytes = 8000000000     # Memory threshold

[logs]
seconds_to_capture = 30      # Log duration (advanced mode)

# Operational Settings
max_crash_dump_size = 104857600    # 100MB
size_limit_action = "truncate"      # truncate, stop, or compress
compression = "auto"               # always, never, or auto
compression_level = 6               # 1-9 (1=fastest, 9=best)
flush_on_shutdown = "always"        # always, if_anomalous, or never
log_daemon_state = true            # Enable state logging
log_level = "info"               # error, warn, info, debug

# Optional
crash_dump_dir = "/var/log/sys-snapd/dumps"  # Output directory for crash dumps
```

### CLI Arguments
```
sys-snapd --config /path/to/config.toml snapshot --output file.json
sys-snapd snapshot --lite
sys-snapd snapshot --advanced --output file.json
sys-snapd daemon --standard
sys-snapd status
```

---

## File Locations

### Source Code
- `src/main.rs` - Main application (~1100 lines)

### Configuration Files
- `Cargo.toml` - Dependencies
- `etc/sys-snapd.toml` - Main config (with all new options)
- `etc/sys-snapd.lite.toml` - Minimal overhead example
- `etc/sys-snapd.standard.toml` - Production example
- `etc/sys-snapd.advanced.toml` - Full logging example

### Systemd Integration
- `etc/systemd/system/sys-snapd-daemon.service` - Daemon service
- `etc/systemd/system/sys-snapd-oneshot.service` - Timer service
- `etc/systemd/system/sys-snapd-oneshot.timer` - Timer trigger

### Documentation
- `README.md` - User documentation
- `PLAN.md` - Original specification
- `IMPLEMENTATION_PLAN.md` - Development phases
- `IMPLEMENTATION_STATUS.md` - Current implementation status
- `CONTRIBUTING.md` - Contribution guidelines
- `SECURITY.md` - Security considerations
- `TODO.md` - This file

### Build Artifacts
- `target/release/sys-snapd` - Compiled binary (on Linux)
- `target/debug/sys-snapd` - Debug binary
- `crash_dump_*.json` or `crash_dump_*.json.gz` - Crash dump files
- `/var/run/sys-snapd.state` - Daemon state file (Linux)
- `/var/run/sys-snapd.pid` - PID file (when Phase 11 complete)
- `/var/log/sys-snapd/dumps/*` - Crash dump directory (when configurable)

---

## Progress Summary

**Overall Completion**: ~70%

**Phases Completed**: 4 of 7 (8, 9, 10, 13, 15)
**Phases In Progress**: 0
**Phases Not Started**: 2 (11, 14)
**Phases Optional/Low Priority**: 1 (12)

**Lines of Code Written**: ~500+
**Files Created/Modified**: 13
**New Configuration Options**: 9

---

## Notes for Contributors

When working on Phase 11 (Signal Handling):
- Test on Linux system
- Consider adding signal handlers for SIGHUP (reload config)
- Ensure state file is written before removing PID file
- Add integration tests for shutdown scenarios
- Consider adding `sys-snapd reload` command

When working on configurable output location:
- Ensure backward compatibility (default to current dir)
- Add path validation early in startup
- Consider adding subdirectory structure (dumps/, states/, etc.)
- Test with both absolute and relative paths
- Document permission requirements for custom directories
