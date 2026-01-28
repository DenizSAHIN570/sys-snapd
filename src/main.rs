use serde::{Serialize, Deserialize};
use std::collections::VecDeque;

#[derive(Serialize, Deserialize, Debug)]
struct MemoryStats {
    total: u64,
    free: u64,
    swap: u64,
}

#[derive(Serialize, Deserialize, Debug)]
struct DiskStats {
    read_ops: u64,
    write_ops: u64,
}

#[derive(Serialize, Deserialize, Debug)]
struct ProcessInfo {
    pid: u32,
    name: String,
    cpu_usage: f32,
    mem_usage: u64,
}

#[derive(Serialize, Deserialize, Debug)]
struct SystemState {
    timestamp: u128,
    load_avg: (f64, f64, f64),
    memory: MemoryStats,
    io_stats: DiskStats,
    top_processes: Vec<ProcessInfo>,
}

struct FlightRecorder {
    buffer: VecDeque<SystemState>,
    capacity: usize,
}

impl FlightRecorder {
    fn new(capacity: usize) -> Self {
        FlightRecorder {
            buffer: VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    fn tick(&mut self) {
        let snap = self.capture_snapshot();
        if self.buffer.len() == self.capacity {
            self.buffer.pop_front();
        }
        self.buffer.push_back(snap);
        
        // The anomaly detection and flushing to disk is not yet implemented
        // if self.detect_anomaly(&snap) {
        //     self.flush_to_disk();
        // }
    }

    fn capture_snapshot(&self) -> SystemState {
        // This is a placeholder. We will implement this later.
        SystemState {
            timestamp: 0,
            load_avg: (0.0, 0.0, 0.0),
            memory: MemoryStats {
                total: 0,
                free: 0,
                swap: 0,
            },
            io_stats: DiskStats {
                read_ops: 0,
                write_ops: 0,
            },
            top_processes: vec![],
        }
    }
}


fn main() {
    let state = SystemState {
        timestamp: 123456789,
        load_avg: (0.1, 0.2, 0.3),
        memory: MemoryStats {
            total: 100,
            free: 50,
            swap: 10,
        },
        io_stats: DiskStats {
            read_ops: 1000,
            write_ops: 500,
        },
        top_processes: vec![
            ProcessInfo {
                pid: 1,
                name: "process1".to_string(),
                cpu_usage: 10.0,
                mem_usage: 100,
            },
            ProcessInfo {
                pid: 2,
                name: "process2".to_string(),
                cpu_usage: 5.0,
                mem_usage: 50,
            },
        ],
    };

    let json = serde_json::to_string_pretty(&state).unwrap();
    println!("{}", json);
}
