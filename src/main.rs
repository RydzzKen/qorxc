mod codegen;
mod diag;
mod lexer;
mod parser;

use std::path::PathBuf;
use std::process::{exit, Command};

const EXT: &str = "kr";
const USAGE: &str = "usage: korec [run] <file.kr> [-o name] [--emit-llvm]";

fn fail(msg: &str) -> ! {
    eprintln!("korec: {}", msg);
    exit(1)
}

fn target_triple() -> String {
    Command::new("clang")
        .arg("-dumpmachine")
        .output()
        .ok()
        .and_then(|o| {
            if o.status.success() {
                String::from_utf8(o.stdout).ok()
            } else {
                None
            }
        })
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| String::from("x86_64-pc-linux-gnu"))
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let run = args.first().map_or(false, |a| a == "run");
    if run {
        args.remove(0);
    }

    let mut input = None;
    let mut output = None;
    let mut emit = false;
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-o" => output = Some(PathBuf::from(it.next().unwrap_or_else(|| fail(USAGE)))),
            "--emit-llvm" => emit = true,
            _ if input.is_none() => input = Some(a),
            _ => fail(USAGE),
        }
    }
    let input = input.unwrap_or_else(|| fail(USAGE));
    let path = PathBuf::from(&input);
    if path.extension().and_then(|e| e.to_str()) != Some(EXT) {
        fail(USAGE);
    }
    let src = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| fail(&format!("cannot read {}: {}", input, e)));

    let triple = target_triple();
    let result = lexer::lex(&src).and_then(|(toks, warnings)| {
        for w in &warnings {
            w.print(&input, &src);
        }
        let prog = parser::parse(toks)?;
        codegen::generate(&prog, &triple)
    });
    let ir = match result {
        Ok(ir) => ir,
        Err(d) => {
            d.print(&input, &src);
            exit(1)
        }
    };

    let exe = output.unwrap_or_else(|| path.with_extension(""));
    let ll = exe.with_extension("ll");
    std::fs::write(&ll, ir).unwrap_or_else(|e| fail(&e.to_string()));
    if emit {
        return;
    }

    let status = Command::new("clang")
        .arg(&ll)
        .arg("-o")
        .arg(&exe)
        .status()
        .unwrap_or_else(|_| fail("clang not found"));
    if !status.success() {
        fail("clang failed");
    }

    if run {
        // Prefix "./" so a bare name is not looked up in PATH
        let exe = if exe.is_relative() { PathBuf::from(".").join(&exe) } else { exe };
        let status = Command::new(&exe)
            .status()
            .unwrap_or_else(|e| fail(&e.to_string()));
        exit(status.code().unwrap_or(1));
    }
}
