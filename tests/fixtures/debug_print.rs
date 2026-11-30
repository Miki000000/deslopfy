//@ rules: debug-print-leftover
//@ file: src/main.rs
fn main() {
    println!("{config:?}"); //~ debug-print-leftover: looks like debugging
    println!("here"); //~ debug-print-leftover
    eprintln!("Here!"); //~ debug-print-leftover
    println!("got here"); //~ debug-print-leftover
    println!("DEBUG: value is {}", value); //~ debug-print-leftover
    println!("debug: {}", value); //~ debug-print-leftover
    eprintln!("[DEBUG] loaded"); //~ debug-print-leftover
    println!("XXX: remove me"); //~ debug-print-leftover
    println!("{:?}", value); //~ debug-print-leftover
    println!("{:#?}", value); //~ debug-print-leftover
    println!("{x:#?}"); //~ debug-print-leftover
    println!("DEBUG x = {:?}", x); //~ debug-print-leftover
    println!("debug value {}", x); //~ debug-print-leftover
    let y = dbg!(x); //~ debug-print-leftover
}

//@ file: src/branches.rs
fn branches(args: Args, config: Config) {
    if args.print_config {
        println!("{:#?}", config);
    }
    if let Err(e) = run() {
        eprintln!("{e:?}");
        exit(1);
    }
    match mode {
        Mode::Dump => println!("{config:?}"),
        Mode::Quiet => {}
    }
    let Some(v) = value else {
        eprintln!("{:?}", config);
        return;
    };
    if verbose {
        println!("here"); //~ debug-print-leftover
        println!("DEBUG: {}", v); //~ debug-print-leftover
    }
}

//@ file: src/clean.rs
fn shown() {
    print!(">>> ");
    println!("Here are your results");
    println!("config: {config:?}");
    println!("{}", value);
    println!("here you go: {}", name);
    println!("debugger attached");
    println!("{:?} and more", value);
    println!("Debugging is on");
}

#[test]
fn in_a_test() {
    dbg!(1);
    println!("here");
    println!("{value:?}");
}

//@ file: examples/demo.rs
fn main() {
    println!("here");
    println!("{value:?}");
}

//@ file: benches/speed.rs
fn bench() {
    println!("{value:?}");
}

//@ file: src/dump.rs
fn debug_elements() {
    dbg!(1);
    std::dbg!(2);
    println!("DEBUG: value is {}", value);
}

fn render() {
    dbg!(1); //~ debug-print-leftover
    println!("DEBUG: value is {}", value); //~ debug-print-leftover
}
