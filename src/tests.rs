#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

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
            top_processes: vec![
                ProcessInfo {
                    pid: 1,
                    name: "dummy_proc".to_string(),
                    cpu_usage: cpu,
                    mem_usage: mem,
                },
            ],
        }
    }

    #[test]
    fn test_flight_recorder_ring_buffer() {
        let config = Config::default();
        let mut recorder = FlightRecorder::new(2, config); // Capacity of 2

        // Add first snapshot
        recorder.tick();
        assert_eq!(recorder.buffer.len(), 1);

        // Add second snapshot
        recorder.tick();
        assert_eq!(recorder.buffer.len(), 2);

        // Add third snapshot, should remove the oldest
        recorder.tick();
        assert_eq!(recorder.buffer.len(), 2);

        // Ensure the oldest one is removed (this test is simplistic,
        // a more robust test would check specific content)
        // For now, simply checking length and that new items are added.
    }

    #[test]
    fn test_anomaly_detection_cpu_threshold() {
        let mut config = Config::default();
        config.thresholds.cpu_percent = 70.0;
        let recorder = FlightRecorder::new(1, config);

        // No anomaly
        let snapshot_ok = create_dummy_system_state(60.0, 1_000_000_000);
        assert!(!recorder.detect_anomaly(&snapshot_ok));

        // Anomaly
        let snapshot_high_cpu = create_dummy_system_state(75.0, 1_000_000_000);
        assert!(recorder.detect_anomaly(&snapshot_high_cpu));
    }

    #[test]
    fn test_anomaly_detection_mem_threshold() {
        let mut config = Config::default();
        config.thresholds.mem_bytes = 5_000_000_000; // 5GB
        let recorder = FlightRecorder::new(1, config);

        // No anomaly
        let snapshot_ok = create_dummy_system_state(10.0, 4_000_000_000);
        assert!(!recorder.detect_anomaly(&snapshot_ok));

        // Anomaly
        let snapshot_high_mem = create_dummy_system_state(10.0, 6_000_000_000);
        assert!(recorder.detect_anomaly(&snapshot_high_mem));
    }

    #[test]
    fn test_config_default_values() {
        let config = Config::default();
        assert_eq!(config.buffer_seconds, 600);
        assert_eq!(config.rate_ms, 5000);
        assert_eq!(config.thresholds.cpu_percent, 80.0);
        assert_eq!(config.thresholds.mem_bytes, 8_000_000_000);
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

    // Note: Testing load_config with file system interactions is harder for unit tests
    // as it involves creating temporary files. This would be better suited for integration tests.
    // We'll rely on the toml::from_str test for now.
}