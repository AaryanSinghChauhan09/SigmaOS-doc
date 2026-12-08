#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! sigmaos-man — manual page index CLI.
//!
//! Usage:
//!   sigmaos-man whatis <name>      # one-line descriptions
//!   sigmaos-man search <keyword>   # search descriptions
//!   sigmaos-man count              # indexed page count
//!   sigmaos-man build              # rebuild+count (alias for count)

use doc as lib;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(String::as_str).unwrap_or("count");
    let idx = lib::build_index(&lib::man_dirs());
    match cmd {
        "whatis" => {
            if args.len() < 3 {
                return ExitCode::from(2);
            }
            match lib::lookup(&idx, &args[2]) {
                Some(pages) => {
                    for p in pages {
                        println!("{}", lib::whatis_line(p));
                    }
                    ExitCode::SUCCESS
                }
                None => {
                    eprintln!("{}: no manual entry", args[2]);
                    ExitCode::FAILURE
                }
            }
        }
        "search" | "apropos" => {
            if args.len() < 3 {
                return ExitCode::from(2);
            }
            let hits = lib::search(&idx, &args[2]);
            for p in hits.iter().take(30) {
                println!("{}", lib::whatis_line(p));
            }
            println!("# {} match(es)", hits.len());
            ExitCode::SUCCESS
        }
        "count" | "build" | "stats" => {
            let n = lib::count(&idx);
            println!("{n} man page(s) indexed");
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("usage: sigmaos-man <whatis|search|count>");
            ExitCode::from(2)
        }
    }
}
