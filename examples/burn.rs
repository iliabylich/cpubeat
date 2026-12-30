use std::{hint::black_box, thread, time::Duration};

fn spin() {
    let mut n = 0_u64;
    loop {
        n = black_box(n.wrapping_add(1));
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let threads: usize = args
        .next()
        .map_or(8, |arg| arg.parse().expect("threads must be a number"));
    let seconds: u64 = args
        .next()
        .map_or(0, |arg| arg.parse().expect("seconds must be a number"));

    for _ in 0..threads {
        thread::spawn(spin);
    }

    if seconds > 0 {
        println!("burning {threads} threads for {seconds}s");
        thread::sleep(Duration::from_secs(seconds));
    } else {
        println!("burning {threads} threads, Ctrl-C to stop");
        loop {
            thread::park();
        }
    }
}
