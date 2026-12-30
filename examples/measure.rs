use libc::{RUSAGE_INFO_V4, rusage_info_v4};
use mach2::mach_time::mach_timebase_info;
use std::{
    ffi::OsString,
    io::Error,
    mem::zeroed,
    process::{Child, Command, Stdio, exit},
    thread::sleep,
    time::Duration,
};

struct Args {
    seconds: usize,
    warmup: Duration,
    program: OsString,
    program_args: Vec<OsString>,
}

impl Args {
    fn parse() -> Self {
        let mut args = std::env::args_os().skip(1);
        let (Some(seconds), Some(program)) = (args.next(), args.next()) else {
            eprintln!("usage: measure seconds command...");
            exit(1);
        };
        let seconds = seconds
            .to_str()
            .and_then(|seconds| seconds.parse().ok())
            .filter(|seconds| *seconds > 0)
            .expect("seconds must be a positive number");
        let warmup = std::env::var("WARMUP").map_or(5, |warmup| {
            warmup.parse().expect("WARMUP must be a number of seconds")
        });

        Self {
            seconds,
            warmup: Duration::from_secs(warmup),
            program,
            program_args: args.collect(),
        }
    }
}

fn terminate(child: &mut Child) {
    unsafe { libc::kill(child.id().cast_signed(), libc::SIGTERM) };
    child.wait().expect("failed to wait for the process");
}

fn sample(child: &mut Child) -> rusage_info_v4 {
    let mut info: rusage_info_v4 = unsafe { zeroed() };
    let res = unsafe {
        libc::proc_pid_rusage(
            child.id().cast_signed(),
            RUSAGE_INFO_V4,
            (&raw mut info).cast(),
        )
    };
    if res != 0 {
        eprintln!("proc_pid_rusage: {}", Error::last_os_error());
        terminate(child);
        exit(1);
    }
    info
}

fn report(name: &str, mut values: Vec<f64>, scale: f64, precision: usize) {
    values.sort_by(f64::total_cmp);
    let count = values.len();
    let min = values[0] * scale;
    let median = f64::midpoint(values[(count - 1) / 2], values[count / 2]) * scale;
    let mean = values.iter().sum::<f64>() / count as f64 * scale;
    let max = values[count - 1] * scale;
    println!(
        "{name:<10} {min:>11.precision$} {median:>11.precision$} {mean:>11.precision$} {max:>11.precision$}"
    );
}

fn main() {
    let Args {
        seconds,
        warmup,
        program,
        program_args,
    } = Args::parse();

    let mut timebase = mach_timebase_info::default();
    unsafe { mach_timebase_info(&raw mut timebase) };
    let us_per_tick = f64::from(timebase.numer) / f64::from(timebase.denom) / 1e3;

    let mut child = Command::new(program)
        .args(program_args)
        .stdout(Stdio::null())
        .spawn()
        .expect("failed to spawn the process");

    sleep(warmup);
    let mut samples = vec![sample(&mut child)];
    for _ in 0..seconds {
        sleep(Duration::from_secs(1));
        samples.push(sample(&mut child));
    }

    if child
        .try_wait()
        .expect("failed to check the process")
        .is_some()
    {
        eprintln!("process exited during measurement");
        exit(1);
    }
    terminate(&mut child);

    let deltas = |total: fn(&rusage_info_v4) -> u64| -> Vec<f64> {
        samples
            .windows(2)
            .map(|pair| (total(&pair[1]) - total(&pair[0])) as f64)
            .collect()
    };
    let cpu = deltas(|info| info.ri_user_time + info.ri_system_time);

    println!(
        "{:<10} {:>11} {:>11} {:>11} {:>11}",
        "per second", "min", "median", "mean", "max"
    );
    report("cpu %", cpu.clone(), us_per_tick * 1e-4, 4);
    report("cpu us", cpu, us_per_tick, 1);
    report("instr", deltas(|info| info.ri_instructions), 1.0, 0);
    report(
        "wakeups",
        deltas(|info| info.ri_pkg_idle_wkups + info.ri_interrupt_wkups),
        1.0,
        0,
    );
}
