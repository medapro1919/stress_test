
use std::fs::{self, File};
use std::io::Write;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use std::thread;
use std::time::{Duration, Instant};

// ======================================
// CONFIGURATION
// ======================================

const MEMORY_LIMIT_MB: usize = 32000;
const DISK_LIMIT_MB: u64 = 1000000;
const FILE_SIZE_MB: usize = 1000000;
const RUN_SECONDS: u64 = 30000000;

// ======================================
// CPU WORKLOAD
// ======================================

fn cpu_workload(
    running: Arc<AtomicBool>,
    operations: Arc<AtomicU64>,
) {
    let cores = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2);

    let mut workers = Vec::new();

    for _ in 0..cores {
        let running = Arc::clone(&running);
        let operations = Arc::clone(&operations);

        workers.push(thread::spawn(move || {
            let mut value = 0.5_f64;

            while running.load(Ordering::Relaxed) {
                for _ in 0..10_000 {
                    value = (value.sin() + value.cos()).abs() + 0.1;
                }

                operations.fetch_add(
                    10_000,
                    Ordering::Relaxed,
                );

                if value > 1000.0 {
                    value = 0.5;
                }
            }
        }));
    }

    for worker in workers {
        let _ = worker.join();
    }
}

// ======================================
// RAM WORKLOAD
// ======================================

fn memory_workload(running: Arc<AtomicBool>) {
    let mut memory = vec![
        0_u64;
        (MEMORY_LIMIT_MB * 1024 * 1024) / 8
    ];

    while running.load(Ordering::Relaxed) {
        for chunk in memory.chunks_mut(4096) {
            for value in chunk {
                *value = value.wrapping_add(1);
            }
        }
    }

    drop(memory);
}

// ======================================
// DISK WORKLOAD
// ======================================

fn disk_workload(
    running: Arc<AtomicBool>,
    total_written: Arc<AtomicU64>,
) {
    let directory = std::env::temp_dir()
        .join(format!(
            "rust_hardware_test_{}",
            std::process::id()
        ));

    if let Err(error) = fs::create_dir_all(&directory) {
        eprintln!("Directory error: {error}");
        return;
    }

    let mut file_number = 0_u64;

    let chunk = vec![b'0'; 1024 * 1024];

    let disk_limit = DISK_LIMIT_MB * 1024 * 1024;

    while running.load(Ordering::Relaxed) {
        if total_written.load(Ordering::Relaxed) >= disk_limit {
            break;
        }

        let path = directory.join(
            format!("file_{file_number}.txt")
        );

        let mut file = match File::create(&path) {
            Ok(file) => file,
            Err(error) => {
                eprintln!("File creation error: {error}");
                break;
            }
        };

        for _ in 0..FILE_SIZE_MB {
            if !running.load(Ordering::Relaxed) {
                break;
            }

            let current = total_written.load(Ordering::Relaxed);

            if current + chunk.len() as u64 > disk_limit {
                break;
            }

            if let Err(error) = file.write_all(&chunk) {
                eprintln!("Write error: {error}");
                return;
            }

            total_written.fetch_add(
                chunk.len() as u64,
                Ordering::Relaxed,
            );
        }

        if let Err(error) = file.sync_all() {
            eprintln!("Sync error: {error}");
            break;
        }

        file_number += 1;
    }

    println!("Disk workload finished.");
}

// ======================================
// MAIN
// ======================================

fn main() {
    println!("======================================");
    println!("       RUST HARDWARE STRESS TEST");
    println!("======================================");

    println!("CPU: All available logical cores");
    println!("RAM: {} MB", MEMORY_LIMIT_MB);
    println!("DISK: {} MB", DISK_LIMIT_MB);
    println!("FILE SIZE: {} MB", FILE_SIZE_MB);
    println!("DURATION: {} seconds", RUN_SECONDS);

    println!("======================================");
    println!("Starting workloads...\n");

    let running = Arc::new(AtomicBool::new(true));

    let operations = Arc::new(AtomicU64::new(0));
    let total_written = Arc::new(AtomicU64::new(0));

    let start = Instant::now();

    // CPU THREAD
    let cpu_running = Arc::clone(&running);
    let cpu_operations = Arc::clone(&operations);

    let cpu = thread::spawn(move || {
        cpu_workload(cpu_running, cpu_operations);
    });

    // RAM THREAD
    let memory_running = Arc::clone(&running);

    let memory = thread::spawn(move || {
        memory_workload(memory_running);
    });

    // DISK THREAD
    let disk_running = Arc::clone(&running);
    let disk_written = Arc::clone(&total_written);

    let disk = thread::spawn(move || {
        disk_workload(disk_running, disk_written);
    });

    println!("All workloads running!");

    // AUTOMATIC STOP
    thread::sleep(Duration::from_secs(RUN_SECONDS));

    running.store(false, Ordering::Relaxed);

    println!("\nStopping workloads...");

    let _ = cpu.join();
    let _ = memory.join();
    let _ = disk.join();

    let elapsed = start.elapsed().as_secs_f64();

    let written = total_written.load(Ordering::Relaxed);
    let ops = operations.load(Ordering::Relaxed);

    // CLEAN UP TEMPORARY TEST FILES
    let directory = std::env::temp_dir()
        .join(format!(
            "rust_hardware_test_{}",
            std::process::id()
        ));

    if let Err(error) = fs::remove_dir_all(&directory) {
        eprintln!("Cleanup error: {error}");
    }

    // RESULTS
    println!("\n======================================");
    println!("             RESULTS");
    println!("======================================");

    println!("Runtime: {:.2} seconds", elapsed);

    println!("CPU operations: {}", ops);

    println!(
        "Disk written: {:.2} MB",
        written as f64 / 1024.0 / 1024.0
    );

    println!(
        "Average disk throughput: {:.2} MB/s",
        written as f64 / 1024.0 / 1024.0 / elapsed
    );

    println!("RAM allocated: {} MB", MEMORY_LIMIT_MB);

    println!("======================================");
    println!("Stress test completed.");
}
