//@ rules: shell-format
//@ file: src/run.rs
use std::process::Command;

fn injectable(name: &str, dir: &str) {
    let sh = Command::new("sh").arg("-c").arg(format!("rm -rf {name}")).status(); //~ shell-format
    let bash = Command::new("bash").args(["-c", &format!("ls {dir}")]).status(); //~ shell-format
    let cmd = Command::new("cmd").arg("/C").arg(format!("dir {dir}")).status(); //~ shell-format
    let power = Command::new("powershell").arg("-Command").arg(format!("rm {name}")).status(); //~ shell-format
    let mut apart = Command::new("zsh");
    apart.arg("-c");
    apart.arg(format!("echo {}", name)); //~ shell-format
}

fn clean(name: &str) {
    let direct = Command::new("rm").arg("-rf").arg(name).status();
    let fixed = Command::new("sh").arg("-c").arg("ls").status();
    let constant = Command::new("sh").arg("-c").arg(format!("ls {}", HOME)).status();
    let program = Command::new("git").arg("-C").arg(format!("{name}/repo")).status();
    let message = format!("could not run {name}");
}

fn script(name: &str) {
    let no_flag = Command::new("sh").arg("script.sh").arg(format!("{name}.txt")).status();
}
//@ file: src/clean.rs
fn safe(name: &str) {
    let direct = Command::new("ls").arg(name).status();
}
