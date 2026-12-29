mod codegen;
mod diag;
mod lexer;
mod parser;

use std::path::PathBuf;
use std::process::{exit, Command};

const EXT: &str = "qrx";
const VERSION: &str = env!("CARGO_PKG_VERSION");

fn help_text(color: bool) -> String {
    let (cyan, green, yellow, reset, bold) = if color {
        ("\x1b[1;36m", "\x1b[32m", "\x1b[33m", "\x1b[0m", "\x1b[1m")
    } else {
        ("", "", "", "", "")
    };
    format!(
        "{bold}Qorx compiler{reset} ({cyan}qorxc{reset})\n\n{bold}Usage:{reset}\n  {cyan}qorxc{reset} {cyan}run{reset} {yellow}<file.qrx>{reset} [options]   Compile and run\n  {cyan}qorxc{reset} {yellow}<file.qrx>{reset} [options]       Compile\n\n{bold}Options:{reset}\n  {green}-o{reset} {yellow}<name>{reset}          Output file name\n  {green}-s{reset}, {green}--strip{reset}        Strip symbols from output binary\n  {green}--emit-llvm{reset}        Emit LLVM IR only (.ll)\n  {green}--freestanding{reset}     Compile freestanding object (no OS runtime)\n  {green}--target{reset} {yellow}<triple>{reset}  Set target triple\n  {green}-h{reset}, {green}--help{reset}         Show this help\n  {green}-V{reset}, {green}--version{reset}      Show version"
    )
}

fn color_stderr() -> bool {
    std::env::var_os("NO_COLOR").is_none() && std::io::IsTerminal::is_terminal(&std::io::stderr())
}

fn color_stdout() -> bool {
    std::env::var_os("NO_COLOR").is_none() && std::io::IsTerminal::is_terminal(&std::io::stdout())
}

fn err_prefix() -> String {
    if color_stderr() {
        "\x1b[1;31merror\x1b[0m".to_string()
    } else {
        "error".to_string()
    }
}

fn fail(msg: &str) -> ! {
    eprintln!("{}: {}", err_prefix(), msg);
    exit(1)
}

fn fail_with_help(msg: &str) -> ! {
    eprintln!("{}: {}", err_prefix(), msg);
    eprintln!("Run 'qorxc --help' for usage.");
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
    if args.is_empty() {
        eprintln!("{}", help_text(color_stderr()));
        exit(1);
    }

    let run = args.first().map_or(false, |a| a == "run");
    if run {
        args.remove(0);
    }

    let mut input = None;
    let mut output = None;
    let mut emit = false;
    let mut freestanding = false;
    let mut strip = false;
    let mut target = None;
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => {
                println!("{}", help_text(color_stdout()));
                return;
            }
            "-V" | "--version" => {
                println!("qorxc {}", VERSION);
                return;
            }
            "-o" => output = Some(PathBuf::from(it.next().unwrap_or_else(|| fail_with_help("missing value for -o")))),
            "--target" => target = Some(it.next().unwrap_or_else(|| fail_with_help("missing value for --target"))),
            "--emit-llvm" => emit = true,
            "--freestanding" => freestanding = true,
            "-s" | "--strip" | "--stripped" => strip = true,
            _ if a.starts_with('-') => fail_with_help(&format!("unknown option: {}", a)),
            _ if input.is_none() => input = Some(a),
            _ => fail_with_help(&format!("unexpected argument: {}", a)),
        }
    }
    let input = input.unwrap_or_else(|| fail_with_help("missing input file"));
    let path = PathBuf::from(&input);
    if path.extension().and_then(|e| e.to_str()) != Some(EXT) {
        fail(&format!("expected a .{} source file, got: {}", EXT, input));
    }
    let src = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| fail(&format!("cannot read '{}': {}", input, e)));
    let triple = target.unwrap_or_else(|| if freestanding { "i386-unknown-none".to_string() } else { target_triple() });
    let (toks, warnings) = match lexer::lex(&src) {
        Ok(v) => v,
        Err(d) => { d.print(&input, &src); exit(1) }
    };
    for w in &warnings { w.print(&input, &src); }
    let mut prog = match parser::parse(toks) {
        Ok(v) => v,
        Err(d) => { d.print(&input, &src); exit(1) }
    };

    // Basic module loader: resolve local file imports and aliases
    let base = path.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
    let mut seen = std::collections::HashSet::new();
    if let Ok(c) = std::fs::canonicalize(&path) { seen.insert(c); }

    #[derive(Clone)]
    struct ModItem { use_decl: parser::UseDecl, base: PathBuf }
    let mut queue: Vec<ModItem> = prog.uses.iter().cloned().map(|u| ModItem{use_decl:u, base:base.clone()}).collect();
    let mut i = 0;
    fn resolve_module(u: &str, base: &PathBuf) -> Option<PathBuf> {
        let is_file = u.ends_with(".qrx") || u.ends_with(".kr") || u.starts_with("./") || u.starts_with("../");
        if is_file {
            let p = base.join(u);
            if p.exists() { return Some(p); }
            return Some(p);
        }
        // <name> style module: try std/<name>.qrx, std/<name>/mod.qrx
        let mut candidates: Vec<PathBuf> = vec![
            base.join("std").join(format!("{}.qrx", u)),
            base.join("std").join(u).join("mod.qrx"),
            base.join("../std").join(format!("{}.qrx", u)),
            base.join("../std").join(u).join("mod.qrx"),
        ];
        if let Ok(cwd) = std::env::current_dir() {
            candidates.push(cwd.join("std").join(format!("{}.qrx", u)));
            candidates.push(cwd.join("std").join(u).join("mod.qrx"));
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                candidates.push(dir.join("std").join(format!("{}.qrx", u)));
                candidates.push(dir.join("../std").join(format!("{}.qrx", u)));
                candidates.push(dir.join("../../std").join(format!("{}.qrx", u)));
            }
        }
        candidates.push(PathBuf::from("/usr/share/qorx/std").join(format!("{}.qrx", u)));
        candidates.push(PathBuf::from("/usr/share/qorx/std").join(u).join("mod.qrx"));
        for c in candidates { if c.exists() { return Some(c); } }
        None
    }

    while i < queue.len() {
        let item = queue[i].clone();
        i += 1;
        let u = item.use_decl.path.clone();
        let import_path = match resolve_module(&u, &item.base) {
            Some(p) => p,
            None => continue, // builtin/unknown module name (kept as no-op for now)
        };
        let canon = std::fs::canonicalize(&import_path).unwrap_or(import_path.clone());
        if !seen.insert(canon.clone()) { continue; }
        let sub_src = std::fs::read_to_string(&import_path)
            .unwrap_or_else(|e| fail(&format!("cannot read module '{}': {}", u, e)));
        let (sub_toks, sub_warnings) = match lexer::lex(&sub_src) {
            Ok(v) => v,
            Err(d) => { d.print(&import_path.display().to_string(), &sub_src); exit(1) }
        };
        for w in &sub_warnings { w.print(&import_path.display().to_string(), &sub_src); }
        let sub_prog = match parser::parse(sub_toks) {
            Ok(v) => v,
            Err(d) => { d.print(&import_path.display().to_string(), &sub_src); exit(1) }
        };
        let sub_base = import_path.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
        for nu in &sub_prog.uses { queue.push(ModItem{use_decl:nu.clone(), base:sub_base.clone()}); }

        // Namespace/alias handling
        let alias = item.use_decl.alias.clone();
        let items = item.use_decl.items.clone();
        let mut extra_funcs: Vec<parser::Func> = Vec::new();
        let mut extra_structs: Vec<parser::StructDef> = Vec::new();
        let mut extra_externs: Vec<parser::ExternFunc> = Vec::new();

        let mut funcs: Vec<parser::Func> = Vec::new();
        let mut structs: Vec<parser::StructDef> = Vec::new();
        let mut externs: Vec<parser::ExternFunc> = Vec::new();

        if !items.is_empty() {
            // selective import: only listed symbols (+ optional local alias)
            for (name, local_alias) in &items {
                if let Some(f) = sub_prog.funcs.iter().find(|f| &f.name == name) {
                    let mut nf = f.clone();
                    if let Some(a) = local_alias { nf.name = a.clone(); } else { nf.name = name.clone(); }
                    funcs.push(nf);
                } else if let Some(st) = sub_prog.structs.iter().find(|s| &s.name == name) {
                    let mut ns = st.clone();
                    if let Some(a) = local_alias { ns.name = a.clone(); } else { ns.name = name.clone(); }
                    structs.push(ns);
                } else if let Some(e) = sub_prog.externs.iter().find(|e| &e.name == name) {
                    let mut ne = e.clone();
                    if let Some(a) = local_alias { ne.name = a.clone(); } else { ne.name = name.clone(); }
                    externs.push(ne);
                }
            }
        } else {
            // import all symbols
            funcs = sub_prog.funcs.clone();
            structs = sub_prog.structs.clone();
            externs = sub_prog.externs.clone();
        }

        // If aliased: also expose as alias.name
        if let Some(a) = &alias {
            for f in &sub_prog.funcs {
                let mut nf = f.clone();
                nf.name = format!("{}.{}", a, f.name);
                extra_funcs.push(nf);
            }
            for st in &sub_prog.structs {
                let mut ns = st.clone();
                ns.name = format!("{}.{}", a, st.name);
                extra_structs.push(ns);
            }
            for e in &sub_prog.externs {
                let mut ne = e.clone();
                ne.name = format!("{}.{}", a, e.name);
                extra_externs.push(ne);
            }
        }

        funcs.extend(extra_funcs);
        structs.extend(extra_structs);
        externs.extend(extra_externs);

        // merge imported declarations first
        let mut all_funcs = funcs; all_funcs.extend(prog.funcs); prog.funcs = all_funcs;
        let mut all_structs = structs; all_structs.extend(prog.structs); prog.structs = all_structs;
        let mut all_externs = externs; all_externs.extend(prog.externs); prog.externs = all_externs;
        prog.uses.extend(sub_prog.uses.clone());
    }

    let ir = match codegen::generate(&prog, &triple, freestanding) {
        Ok(ir) => ir,
        Err(d) => { d.print(&input, &src); exit(1) }
    };

    let out = output.unwrap_or_else(|| {
        if freestanding { path.with_extension("o") } else { path.with_extension("") }
    });
    let ll = out.with_extension("ll");
    std::fs::write(&ll, ir).unwrap_or_else(|e| fail(&e.to_string()));
    if emit {
        return;
    }

    let mut cmd = Command::new("clang");
    cmd.arg(&ll).arg("-o").arg(&out);
    if freestanding {
        cmd.arg("-c").arg("-ffreestanding").arg("-nostdlib");
        cmd.arg("-target").arg(&triple);
    }
    if strip && !freestanding {
        cmd.arg("-s");
    }
    let status = cmd.status().unwrap_or_else(|_| fail("clang not found (required to build)"));
    if !status.success() {
        fail("clang failed");
    }

    if run {
        if freestanding {
            fail("cannot run freestanding output");
        }
        // Prefix "./" so a bare name is not looked up in PATH
        let exe = if out.is_relative() { PathBuf::from(".").join(&out) } else { out };
        let status = Command::new(&exe)
            .status()
            .unwrap_or_else(|e| fail(&e.to_string()));
        exit(status.code().unwrap_or(1));
    }
}
