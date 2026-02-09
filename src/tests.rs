#[cfg(test)]
mod tests {
    use super::*;

    // Helper function to create a dummy SystemState for testing
    fn create_dummy_system_state(cpu: f32, mem: u64) -> SystemState {
        SystemState {
            timestamp: Utc::now(),
            load_avg: (0.0, 0.0, 0.0),
            memory: MemoryStats {
                total: 0,
                free: 0,
                used: 0,
                swap: 0,
            },
            io_stats: DiskStats {
                read_ops: 0,
                write_ops: 0,
            },
            top_processes: vec![ProcessInfo {
                pid: 1,
                name: "dummy_proc".to_string(),
                cpu_usage: cpu,
                mem_usage: mem,
                command: None,
                user_id: None,
                parent_pid: None,
                state: None,
                threads: None,
            }],
            network_stats: None,
            all_processes: None,
            log_entries: None,
        }
    }

    fn create_config_with_small_limit() -> Config {
        let mut config = Config::default();
        config.max_crash_dump_size = 500; // very small limit
        config.log_daemon_state = false;
        config
    }

    // --- Ring buffer tests ---

    #[test]
    fn test_flight_recorder_ring_buffer() {
        let config = Config::default();
        let mut recorder = FlightRecorder::new(2, config, CaptureMode::Standard);

        recorder.tick();
        assert_eq!(recorder.buffer.len(), 1);

        recorder.tick();
        assert_eq!(recorder.buffer.len(), 2);

        // Third snapshot evicts the oldest
        recorder.tick();
        assert_eq!(recorder.buffer.len(), 2);
    }

    #[test]
    fn test_ring_buffer_preserves_newest() {
        let config = Config::default();
        let mut recorder = FlightRecorder::new(2, config, CaptureMode::Standard);

        recorder.tick();
        recorder.tick();
        recorder.tick();

        // The buffer should have the two most recent snapshots
        assert_eq!(recorder.buffer.len(), 2);
        // Verify tick_count tracks all ticks, not just buffered ones
        assert_eq!(recorder.tick_count, 3);
    }

    // --- Anomaly detection tests ---

    #[test]
    fn test_anomaly_detection_cpu_threshold() {
        let mut config = Config::default();
        config.thresholds.cpu_percent = 70.0;
        let mut recorder = FlightRecorder::new(1, config, CaptureMode::Standard);

        let snapshot_ok = create_dummy_system_state(60.0, 1_000_000_000);
        assert!(!recorder.detect_anomaly(&snapshot_ok));

        let snapshot_high_cpu = create_dummy_system_state(75.0, 1_000_000_000);
        assert!(recorder.detect_anomaly(&snapshot_high_cpu));
    }

    #[test]
    fn test_anomaly_detection_mem_threshold() {
        let mut config = Config::default();
        config.thresholds.mem_bytes = 5_000_000_000;
        let mut recorder = FlightRecorder::new(1, config, CaptureMode::Standard);

        let snapshot_ok = create_dummy_system_state(10.0, 4_000_000_000);
        assert!(!recorder.detect_anomaly(&snapshot_ok));

        let snapshot_high_mem = create_dummy_system_state(10.0, 6_000_000_000);
        assert!(recorder.detect_anomaly(&snapshot_high_mem));
    }

    #[test]
    fn test_anomaly_detection_sets_last_anomaly() {
        let mut config = Config::default();
        config.thresholds.cpu_percent = 50.0;
        let mut recorder = FlightRecorder::new(1, config, CaptureMode::Standard);

        assert!(recorder.last_anomaly.is_none());

        let snapshot = create_dummy_system_state(60.0, 0);
        recorder.detect_anomaly(&snapshot);

        assert!(recorder.last_anomaly.is_some());
    }

    #[test]
    fn test_anomaly_detection_multiple_processes() {
        let mut config = Config::default();
        config.thresholds.cpu_percent = 90.0;
        config.thresholds.mem_bytes = 10_000_000_000;
        let mut recorder = FlightRecorder::new(1, config, CaptureMode::Standard);

        // No anomaly when all processes are under thresholds
        let mut snapshot = create_dummy_system_state(10.0, 100);
        snapshot.top_processes.push(ProcessInfo {
            pid: 2,
            name: "second_proc".to_string(),
            cpu_usage: 50.0,
            mem_usage: 200,
            command: None,
            user_id: None,
            parent_pid: None,
            state: None,
            threads: None,
        });
        assert!(!recorder.detect_anomaly(&snapshot));

        // Anomaly when one process exceeds CPU
        snapshot.top_processes[1].cpu_usage = 95.0;
        assert!(recorder.detect_anomaly(&snapshot));
    }

    // --- Config tests ---

    #[test]
    fn test_config_default_values() {
        let config = Config::default();
        assert_eq!(config.buffer_seconds, 600);
        assert_eq!(config.rate_ms, 5000);
        assert_eq!(config.thresholds.cpu_percent, 80.0);
        assert_eq!(config.thresholds.mem_bytes, 8_000_000_000);
        assert_eq!(config.max_crash_dump_size, 100 * 1024 * 1024);
        assert_eq!(config.compression, CompressionMode::Auto);
        assert_eq!(config.compression_level, 6);
        assert_eq!(config.flush_on_shutdown, FlushOnShutdown::Always);
        assert_eq!(config.size_limit_action, SizeLimitAction::Truncate);
        assert_eq!(config.flush_cooldown_seconds, 60);
        assert_eq!(config.crash_dump_dir, ".");
        assert!(config.log_daemon_state);
        assert_eq!(config.log_level, LogLevel::Info);
    }

    #[test]
    fn test_config_loading_from_string() {
        let toml_str = r#"
            buffer_seconds = 120
            rate_ms = 1000
            [thresholds]
            cpu_percent = 90.0
            mem_bytes = 10000000000
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        assert_eq!(config.buffer_seconds, 120);
        assert_eq!(config.rate_ms, 1000);
        assert_eq!(config.thresholds.cpu_percent, 90.0);
        assert_eq!(config.thresholds.mem_bytes, 10_000_000_000);
    }

    #[test]
    fn test_config_with_optional_fields() {
        let toml_str = r#"
            buffer_seconds = 300
            rate_ms = 2000
            mode = "lite"
            compression = "always"
            compression_level = 9
            flush_on_shutdown = "never"
            flush_cooldown_seconds = 120
            crash_dump_dir = "/tmp/dumps"
            [thresholds]
            cpu_percent = 95.0
            mem_bytes = 16000000000
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        assert_eq!(config.mode, CaptureMode::Lite);
        assert_eq!(config.compression, CompressionMode::Always);
        assert_eq!(config.compression_level, 9);
        assert_eq!(config.flush_on_shutdown, FlushOnShutdown::Never);
        assert_eq!(config.flush_cooldown_seconds, 120);
        assert_eq!(config.crash_dump_dir, "/tmp/dumps");
    }

    #[test]
    fn test_config_defaults_for_missing_optional_fields() {
        // Only required field is thresholds
        let toml_str = r#"
            [thresholds]
            cpu_percent = 50.0
            mem_bytes = 1000000
        "#;
        let config: Config = toml::from_str(toml_str).unwrap();
        assert_eq!(config.buffer_seconds, 600);
        assert_eq!(config.rate_ms, 5000);
        assert_eq!(config.mode, CaptureMode::Standard);
        assert_eq!(config.compression, CompressionMode::Auto);
    }

    // --- Path validation tests ---

    #[test]
    fn test_validate_path_rejects_traversal() {
        let result = validate_path("../../etc/passwd");
        assert!(result.is_err());
        let err_msg = format!("{}", result.unwrap_err());
        assert!(err_msg.contains("Path traversal"));
    }

    #[test]
    fn test_validate_path_rejects_embedded_traversal() {
        let result = validate_path("foo/../../../etc/shadow");
        assert!(result.is_err());
    }

    #[test]
    fn test_validate_path_accepts_simple_filename() {
        // A bare filename in the current directory should pass
        let result = validate_path("output.json");
        assert!(result.is_ok());
    }

    // --- Truncation tests ---

    #[test]
    fn test_truncation_removes_entries_when_over_limit() {
        let config = create_config_with_small_limit();
        let mut recorder = FlightRecorder::new(100, config, CaptureMode::Lite);

        // Manually push snapshots to exceed the size limit
        for _ in 0..20 {
            let snap = create_dummy_system_state(10.0, 100);
            let snap_size = serde_json::to_string(&snap)
                .map(|s| s.as_bytes().len() as u64)
                .unwrap_or(0);
            recorder.estimated_buffer_size += snap_size;
            recorder.buffer.push_back(snap);
        }

        let original_len = recorder.buffer.len();
        let removed = recorder.truncate_buffer_if_needed();

        assert!(removed > 0);
        assert!(recorder.buffer.len() < original_len);
    }

    #[test]
    fn test_truncation_noop_when_under_limit() {
        let mut config = Config::default();
        config.max_crash_dump_size = 100 * 1024 * 1024; // 100MB
        config.log_daemon_state = false;
        let mut recorder = FlightRecorder::new(10, config, CaptureMode::Lite);

        // One small snapshot
        let snap = create_dummy_system_state(10.0, 100);
        let snap_size = serde_json::to_string(&snap)
            .map(|s| s.as_bytes().len() as u64)
            .unwrap_or(0);
        recorder.estimated_buffer_size = snap_size;
        recorder.buffer.push_back(snap);

        let removed = recorder.truncate_buffer_if_needed();
        assert_eq!(removed, 0);
        assert_eq!(recorder.buffer.len(), 1);
    }

    // --- Flush cooldown tests ---

    #[test]
    fn test_flush_cooldown_not_on_cooldown_initially() {
        let config = Config::default();
        let recorder = FlightRecorder::new(10, config, CaptureMode::Standard);
        assert!(!recorder.is_flush_on_cooldown());
    }

    #[test]
    fn test_flush_cooldown_active_after_flush() {
        let mut config = Config::default();
        config.flush_cooldown_seconds = 3600; // 1 hour
        let mut recorder = FlightRecorder::new(10, config, CaptureMode::Standard);

        recorder.last_flush = Some(std::time::Instant::now());
        assert!(recorder.is_flush_on_cooldown());
    }

    // --- Resolve mode tests ---

    #[test]
    fn test_resolve_mode_cli_overrides_config() {
        assert_eq!(
            resolve_mode(&CaptureMode::Standard, true, false, false),
            CaptureMode::Lite
        );
        assert_eq!(
            resolve_mode(&CaptureMode::Lite, false, false, true),
            CaptureMode::Advanced
        );
        assert_eq!(
            resolve_mode(&CaptureMode::Advanced, false, true, false),
            CaptureMode::Standard
        );
    }

    #[test]
    fn test_resolve_mode_falls_back_to_config() {
        assert_eq!(
            resolve_mode(&CaptureMode::Lite, false, false, false),
            CaptureMode::Lite
        );
        assert_eq!(
            resolve_mode(&CaptureMode::Advanced, false, false, false),
            CaptureMode::Advanced
        );
    }

    // --- Uptime tests ---

    #[test]
    fn test_uptime_uses_wall_clock() {
        let config = Config::default();
        let recorder = FlightRecorder::new(10, config, CaptureMode::Standard);

        // The started_at instant should have been set
        assert!(recorder.started_at.elapsed().as_millis() < 100);
        assert_eq!(recorder.uptime_seconds, 0);
    }

    // --- Buffer size estimation tests ---

    #[test]
    fn test_estimated_buffer_size_tracks_additions() {
        let mut config = Config::default();
        config.log_daemon_state = false;
        let mut recorder = FlightRecorder::new(100, config, CaptureMode::Standard);

        assert_eq!(recorder.estimated_buffer_size, 0);

        recorder.tick();
        assert!(recorder.estimated_buffer_size > 0);

        let size_after_one = recorder.estimated_buffer_size;
        recorder.tick();
        assert!(recorder.estimated_buffer_size > size_after_one);
    }
}
