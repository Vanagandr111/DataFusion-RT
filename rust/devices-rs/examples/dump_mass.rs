use std::io::{self, BufRead, Write};

fn main() {
    let stdin = io::stdin();
    let mut out = io::stdout();
    for line in stdin.lock().lines() {
        let line = line.unwrap_or_default();
        let raw = line.replace("\\n", "\n").replace("\\t", "\t");
        match devices_rs::parse_mass_line(&raw) {
            Some(v) => writeln!(out, "{v}").unwrap(),
            None => writeln!(out, "None").unwrap(),
        }
    }
}
