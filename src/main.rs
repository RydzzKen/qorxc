mod codegen;
mod diag;
mod lexer;
mod obf;
mod parser;
mod pkg;

use std::path::PathBuf;
use std::process::{exit, Command};
use std::rc::Rc;

const EXT: &str = "qrx";
const VERSION: &str = env!("CARGO_PKG_VERSION");

mod std_bundle {
    include!(concat!(env!("OUT_DIR"), "/std_bundle.rs"));
}

fn help_text(color: bool) -> String {
    let (cyan, green, yellow, reset, bold) = if color {
        ("\x1b[1;36m", "\x1b[32m", "\x1b[33m", "\x1b[0m", "\x1b[1m")
    } else {
        ("", "", "", "", "")
    };
    format!(
        "{bold}Qorx compiler{reset} ({cyan}qorxc{reset})\n\n{bold}Usage:{reset}\n  {cyan}qorxc{reset} {cyan}run{reset} {yellow}<file.qrx>{reset} [options]   Compile and run a file\n  {cyan}qorxc{reset} {yellow}<file.qrx>{reset} [options]       Compile a file\n  {cyan}qorxc{reset} {cyan}run{reset} [options]              Build and run the current package\n  {cyan}qorxc{reset} {cyan}build{reset} [options]            Build the current package\n  {cyan}qorxc{reset} {cyan}new{reset} {yellow}<dir>{reset}                  Create a new package\n  {cyan}qorxc{reset} {cyan}init{reset} [dir]                 Initialize a package\n  {cyan}qorxc{reset} {cyan}std{reset} <command>              Manage the standard library\n  {cyan}qorxc{reset} {cyan}upgrade{reset} [options]         Upgrade qorxc from GitHub releases\n\n{bold}Options:{reset}\n  {green}-o{reset} {yellow}<name>{reset}          Output file name\n  {green}-s{reset}, {green}--strip{reset}        Strip symbols and remove build-id\n  {green}--release{reset}          Optimize output (-O2)\n  {green}--emit-llvm{reset}        Emit LLVM IR only (.ll)\n  {green}--obf-paths{reset}        Hash source/std paths to random 8-char IDs\n  {green}--obf-strings{reset}      Encrypt string literals (XOR, stack decrypt/wipe)\n  {green}--obfuscate{reset}        Enable available obfuscation and imply --strip\n  {green}--freestanding{reset}     Compile freestanding object (no OS runtime)\n  {green}--target{reset} {yellow}<triple>{reset}  Set target triple\n  {green}-h{reset}, {green}--help{reset}         Show this help\n  {green}-V{reset}, {green}--version{reset}      Show version"
    )
}

fn std_help_text(color: bool) -> String {
    let (cyan, green, yellow, reset, bold) = if color {
        ("\x1b[1;36m", "\x1b[32m", "\x1b[33m", "\x1b[0m", "\x1b[1m")
    } else {
        ("", "", "", "", "")
    };
    format!(
        "{bold}qorxc std{reset} — standard library tooling\n\n{bold}Commands:{reset}\n  {cyan}qorxc std list{reset}                       List bundled std modules\n  {cyan}qorxc std install{reset} [options]          Install bundled std modules to disk\n  {cyan}qorxc std which{reset} {yellow}<module>{reset}             Show where a module resolves from\n  {cyan}qorxc std paths{reset}                      Show searched std directories\n\n{bold}Install options:{reset}\n  {green}--user{reset}             Install to user data dir (~/.local/share/qorx/std)\n  {green}--system{reset}           Install to /usr/share/qorx/std\n  {green}--prefix{reset} {yellow}<dir>{reset}     Install to <dir>/share/qorx/std\n\nIf no option is given, install tries the system dir and falls back to the user dir.\nModules are also bundled into the compiler, so #using <name> works without installing.\nSet QORX_STD_PATH (path list) to override filesystem std search."
    )
}

fn color_stderr() -> bool {
    diag::colors_enabled_stderr()
}

fn color_stdout() -> bool {
    diag::colors_enabled_stdout()
}

fn err_prefix() -> String {
    if color_stderr() {
        "\x1b[1;91mError:\x1b[0m".to_string()
    } else {
        "Error:".to_string()
    }
}

fn fail(msg: &str) -> ! {
    eprintln!("{} {}", err_prefix(), msg);
    exit(1)
}

fn fail_with_hint(msg: &str, hint: Option<&str>) -> ! {
    eprintln!("{} {}", err_prefix(), msg);
    if let Some(h) = hint {
        if color_stderr() {
            eprintln!("  \x1b[1;36m= help:\x1b[0m {}", h);
        } else {
            eprintln!("  = help: {}", h);
        }
    }
    exit(1)
}

fn fail_with_help(msg: &str) -> ! {
    eprintln!("{} {}", err_prefix(), msg);
    eprintln!("Run 'qorxc --help' for usage.");
    exit(1)
}

fn default_host_triple() -> String {
    if cfg!(all(target_arch = "aarch64", target_os = "android")) {
        "aarch64-unknown-linux-android24".to_string()
    } else if cfg!(all(target_arch = "aarch64", target_os = "linux")) {
        "aarch64-unknown-linux-gnu".to_string()
    } else if cfg!(all(target_arch = "x86_64", target_os = "linux")) {
        "x86_64-unknown-linux-gnu".to_string()
    } else if cfg!(all(target_arch = "x86_64", target_os = "windows")) {
        "x86_64-pc-windows-gnu".to_string()
    } else if cfg!(all(target_arch = "i686", target_os = "linux")) {
        "i686-unknown-linux-gnu".to_string()
    } else {
        "x86_64-unknown-linux-gnu".to_string()
    }
}

fn target_triple() -> String {
    if let Some(clang) = find_tool("clang") {
        if let Ok(o) = Command::new(&clang).arg("-dumpmachine").output() {
            if o.status.success() {
                let s = String::from_utf8(o.stdout).unwrap_or_default().trim().to_string();
                if !s.is_empty() { return s; }
            }
        }
    }
    default_host_triple()
}

fn bundled_modules() -> Vec<(&'static str, &'static str, &'static str)> {
    let mut v: Vec<(&'static str, &'static str, &'static str)> = std_bundle::STD_FILES
        .iter()
        .map(|(rel, src)| {
            let rel: &'static str = rel;
            let src: &'static str = src;
            let key = if let Some(k) = rel.strip_suffix("/mod.qrx") {
                k
            } else if let Some(k) = rel.strip_suffix(".qrx") {
                k
            } else {
                rel
            };
            (key, rel, src)
        })
        .collect();
    v.sort_by_key(|(key, _, _)| *key);
    v
}

fn embedded_source(name: &str) -> Option<(&'static str, &'static str, &'static str)> {
    for (key, rel, src) in bundled_modules() {
        if key == name {
            return Some((key, rel, src));
        }
    }
    None
}

fn is_builtin_module(name: &str) -> bool {
    matches!(
        name,
        "io" | "core" | "core/cpu" | "core/atomic" | "core/volatile" | "core/mem"
    )
}

fn user_std_dir() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("qorx").join("std");
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        if !home.is_empty() {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("qorx")
                .join("std");
        }
    }
    PathBuf::from(".local").join("share").join("qorx").join("std")
}

fn system_std_dir() -> PathBuf {
    PathBuf::from("/usr/share/qorx/std")
}

fn push_unique_path(v: &mut Vec<PathBuf>, p: PathBuf) {
    if !v.contains(&p) {
        v.push(p);
    }
}

fn std_search_dirs(base: &PathBuf) -> Vec<PathBuf> {
    // Explicit override replaces the default filesystem search path.
    if let Some(envv) = std::env::var_os("QORX_STD_PATH") {
        let mut dirs = Vec::new();
        for p in std::env::split_paths(&envv) {
            if !p.as_os_str().is_empty() {
                push_unique_path(&mut dirs, p);
            }
        }
        return dirs;
    }

    let mut dirs = Vec::new();
    push_unique_path(&mut dirs, base.join("std"));
    if let Ok(cwd) = std::env::current_dir() {
        push_unique_path(&mut dirs, cwd.join("std"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Ok(exe) = std::fs::canonicalize(&exe) {
            if let Some(dir) = exe.parent() {
                push_unique_path(&mut dirs, dir.join("std"));
                push_unique_path(&mut dirs, dir.join("../std"));
                push_unique_path(&mut dirs, dir.join("../../std"));
                push_unique_path(&mut dirs, dir.join("../share/qorx/std"));
                push_unique_path(&mut dirs, dir.join("../lib/qorx/std"));
            }
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        if !xdg.is_empty() {
            push_unique_path(&mut dirs, PathBuf::from(xdg).join("qorx").join("std"));
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        if !home.is_empty() {
            push_unique_path(
                &mut dirs,
                PathBuf::from(home)
                    .join(".local")
                    .join("share")
                    .join("qorx")
                    .join("std"),
            );
        }
    }
    push_unique_path(&mut dirs, PathBuf::from("/usr/local/share/qorx/std"));
    push_unique_path(&mut dirs, PathBuf::from("/usr/share/qorx/std"));
    dirs
}

fn available_std_list() -> String {
    bundled_modules()
        .iter()
        .map(|(key, _, _)| *key)
        .collect::<Vec<_>>()
        .join(", ")
}

struct ModuleError {
    msg: String,
    help: String,
}

struct ResolvedModule {
    display: String,
    key: String,
    src: String,
    base: PathBuf,
}

fn resolve_package_module(u: &str, base: &PathBuf, obf: &obf::PathObf) -> Option<Result<ResolvedModule, ModuleError>> {
    let roots = pkg::package_roots_from_env();
    for (name, src_dir) in roots {
        let rel: Option<String> = if u == name {
            Some(String::new())
        } else if let Some(rest) = u.strip_prefix(&format!("{}/", name)) {
            Some(rest.to_string())
        } else {
            None
        };
        let Some(rel) = rel else { continue };
        let mut candidates: Vec<PathBuf> = Vec::new();
        if rel.is_empty() {
            candidates.push(src_dir.join("mod.qrx"));
            candidates.push(src_dir.join(format!("{}.qrx", name)));
        } else {
            candidates.push(src_dir.join(format!("{}.qrx", rel)));
            candidates.push(src_dir.join(&rel).join("mod.qrx"));
        }
        for c in &candidates {
            if c.exists() {
                let src = std::fs::read_to_string(c).map_err(|e| ModuleError {
                    msg: format!("cannot read module `{}`", obf.disp(&c.display().to_string())),
                    help: format!("{} (the file must be readable UTF-8 source text)", e),
                });
                return Some(src.map(|src| {
                    let canon = std::fs::canonicalize(c).unwrap_or_else(|_| c.clone());
                    ResolvedModule {
                        display: c.display().to_string(),
                        key: canon.display().to_string(),
                        src,
                        base: c.parent().map(|x| x.to_path_buf()).unwrap_or_else(|| base.clone()),
                    }
                }));
            }
        }
        let searched = candidates.iter().map(|p| obf.disp(&p.display().to_string())).collect::<Vec<_>>().join(", ");
        return Some(Err(ModuleError {
            msg: format!("cannot find module `{}` in package `{}`", u, name),
            help: format!(
                "searched: {}. Dependency package `{}` is at `{}`. Put the module in its `src/` directory.",
                searched,
                name,
                obf.disp(&src_dir.display().to_string())
            ),
        }));
    }
    None
}

fn normalize_target(t: &str) -> String {
    match t {
        "windows" | "win64" | "windows-x64" => "x86_64-pc-windows-gnu".to_string(),
        "windows-msvc" => "x86_64-pc-windows-msvc".to_string(),
        "windows-x86" => "i686-pc-windows-gnu".to_string(),
        "windows-arm64" | "windows-aarch64" => "aarch64-pc-windows-gnu".to_string(),
        "linux" => "x86_64-unknown-linux-gnu".to_string(),
        other => other.to_string(),
    }
}

fn resolve_module(u: &str, base: &PathBuf, obf: &obf::PathObf) -> Result<Option<ResolvedModule>, ModuleError> {
    let normalized = u.replace("//", "/");
    let u = normalized.as_str();
    let is_file = u.ends_with(".qrx")
        || u.ends_with(".kr")
        || u.starts_with("./")
        || u.starts_with("../");
    if is_file {
        let p = base.join(u);
        if !p.exists() {
            return Err(ModuleError {
                msg: format!("cannot find module `{}`", u),
                help: format!(
                    "looked for `{}` relative to `{}`. Check the path is correct and the file exists.",
                    obf.disp(&p.display().to_string()),
                    obf.disp(&base.display().to_string())
                ),
            });
        }
        let src = std::fs::read_to_string(&p).map_err(|e| ModuleError {
            msg: format!("cannot read module `{}`", obf.disp(&p.display().to_string())),
            help: format!("{} (the file must be readable UTF-8 source text)", e),
        })?;
        let canon = std::fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
        return Ok(Some(ResolvedModule {
            display: p.display().to_string(),
            key: canon.display().to_string(),
            src,
            base: p.parent().map(|x| x.to_path_buf()).unwrap_or_else(|| base.clone()),
        }));
    }

    if let Some(res) = resolve_package_module(u, base, obf) {
        return res.map(Some);
    }

    let dirs = std_search_dirs(base);
    let mut searched: Vec<String> = Vec::new();
    for dir in &dirs {
        let c1 = dir.join(format!("{}.qrx", u));
        if c1.exists() {
            let src = std::fs::read_to_string(&c1).map_err(|e| ModuleError {
                msg: format!("cannot read module `{}`", obf.disp(&c1.display().to_string())),
                help: format!("{} (the file must be readable UTF-8 source text)", e),
            })?;
            let canon = std::fs::canonicalize(&c1).unwrap_or_else(|_| c1.clone());
            return Ok(Some(ResolvedModule {
                display: c1.display().to_string(),
                key: canon.display().to_string(),
                src,
                base: c1.parent().map(|x| x.to_path_buf()).unwrap_or_else(|| dir.clone()),
            }));
        }
        searched.push(obf.disp(&c1.display().to_string()));

        let c2 = dir.join(u).join("mod.qrx");
        if c2.exists() {
            let src = std::fs::read_to_string(&c2).map_err(|e| ModuleError {
                msg: format!("cannot read module `{}`", obf.disp(&c2.display().to_string())),
                help: format!("{} (the file must be readable UTF-8 source text)", e),
            })?;
            let canon = std::fs::canonicalize(&c2).unwrap_or_else(|_| c2.clone());
            return Ok(Some(ResolvedModule {
                display: c2.display().to_string(),
                key: canon.display().to_string(),
                src,
                base: c2.parent().map(|x| x.to_path_buf()).unwrap_or_else(|| dir.clone()),
            }));
        }
        searched.push(obf.disp(&c2.display().to_string()));
    }

    if let Some((_, rel, src)) = embedded_source(u) {
        return Ok(Some(ResolvedModule {
            display: format!("<std>/{}", rel),
            key: format!("embedded:{}", rel),
            src: src.to_string(),
            base: base.clone(),
        }));
    }

    if is_builtin_module(u) {
        return Ok(None);
    }

    let searched_desc = if searched.is_empty() {
        "no filesystem directories (QORX_STD_PATH is set to an empty path); bundled std was checked".to_string()
    } else {
        searched.join(", ")
    };
    Err(ModuleError {
        msg: format!("module `{}` not found", u),
        help: format!(
            "searched: {}. Bundled modules: {}. Run `qorxc std list`, install with `qorxc std install`, or set QORX_STD_PATH to custom std directory.",
            searched_desc,
            available_std_list()
        ),
    })
}

fn install_bundled_to(dir: &PathBuf) -> Result<usize, String> {
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("cannot create `{}`: {}", dir.display(), e))?;
    let mut count = 0usize;
    for (_, rel, src) in bundled_modules() {
        let dest = dir.join(rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create `{}`: {}", parent.display(), e))?;
        }
        std::fs::write(&dest, src)
            .map_err(|e| format!("cannot write `{}`: {}", dest.display(), e))?;
        count += 1;
    }
    Ok(count)
}

fn cmd_std_install(args: &[String]) {
    let mut user = false;
    let mut system = false;
    let mut prefix: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!("{}", std_help_text(color_stdout()));
                return;
            }
            "--user" => user = true,
            "--system" => system = true,
            "--prefix" => {
                i += 1;
                if i >= args.len() {
                    fail_with_hint(
                        "missing value for `--prefix`",
                        Some("usage: qorxc std install [--user|--system|--prefix <dir>]"),
                    );
                }
                prefix = Some(PathBuf::from(&args[i]));
            }
            other => fail_with_hint(
                &format!("unknown option for `std install`: {}", other),
                Some("usage: qorxc std install [--user|--system|--prefix <dir>]"),
            ),
        }
        i += 1;
    }

    if (user as u8) + (system as u8) + (prefix.is_some() as u8) > 1 {
        fail_with_hint(
            "choose only one of `--user`, `--system`, or `--prefix <dir>`",
            Some("usage: qorxc std install [--user|--system|--prefix <dir>]"),
        );
    }

    if let Some(p) = prefix {
        let dir = p.join("share").join("qorx").join("std");
        match install_bundled_to(&dir) {
            Ok(n) => println!("installed {} std modules to {}", n, dir.display()),
            Err(e) => fail_with_hint(
                &format!("std install failed: {}", e),
                Some("choose a writable directory with `--prefix <dir>` or use `--user`"),
            ),
        }
        return;
    }

    if user {
        let dir = user_std_dir();
        match install_bundled_to(&dir) {
            Ok(n) => println!("installed {} std modules to {}", n, dir.display()),
            Err(e) => fail_with_hint(
                &format!("std install failed: {}", e),
                Some("set HOME/XDG_DATA_HOME to a writable location or use `--prefix <dir>`"),
            ),
        }
        return;
    }

    if system {
        let dir = system_std_dir();
        match install_bundled_to(&dir) {
            Ok(n) => println!("installed {} std modules to {}", n, dir.display()),
            Err(e) => fail_with_hint(
                &format!("system std install failed: {}", e),
                Some("run with sufficient permissions, or use `--user` / `--prefix <dir>`"),
            ),
        }
        return;
    }

    // Default: try system location, fall back to the user data directory.
    let sys = system_std_dir();
    match install_bundled_to(&sys) {
        Ok(n) => println!("installed {} std modules to {}", n, sys.display()),
        Err(sys_err) => {
            let dir = user_std_dir();
            match install_bundled_to(&dir) {
                Ok(n) => {
                    eprintln!(
                        "note: system std install skipped ({}); installed {} std modules to {}",
                        sys_err,
                        n,
                        dir.display()
                    );
                }
                Err(user_err) => fail_with_hint(
                    &format!(
                        "std install failed (system: {}; user: {})",
                        sys_err, user_err
                    ),
                    Some("choose a writable directory with `--prefix <dir>` or set QORX_STD_PATH"),
                ),
            }
        }
    }
}

fn cmd_std(args: &[String]) {
    if args.is_empty() {
        eprintln!("{}", std_help_text(color_stderr()));
        exit(1);
    }
    match args[0].as_str() {
        "-h" | "--help" => println!("{}", std_help_text(color_stdout())),
        "list" => {
            println!("Bundled standard modules:");
            for (key, _, _) in bundled_modules() {
                println!("  {}", key);
            }
        }
        "install" => cmd_std_install(&args[1..]),
        "which" => {
            let raw = match args.get(1) {
                Some(s) => s.trim().trim_start_matches('<').trim_end_matches('>'),
                None => fail_with_hint(
                    "missing module name",
                    Some("usage: qorxc std which <module>"),
                ),
            };
            if args.len() > 2 {
                fail_with_hint(
                    &format!("unexpected argument: {}", args[2]),
                    Some("usage: qorxc std which <module>"),
                );
            }
            let base = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            match resolve_module(raw, &base, &obf::PathObf::new(false)) {
                Ok(Some(m)) => println!("{}", m.display),
                Ok(None) => println!("builtin"),
                Err(e) => fail_with_hint(&e.msg, Some(&e.help)),
            }
        }
        "paths" => {
            let base = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            if std::env::var_os("QORX_STD_PATH").is_some() {
                println!("QORX_STD_PATH override is active:");
            }
            let dirs = std_search_dirs(&base);
            if dirs.is_empty() {
                println!("  (no filesystem directories; bundled std still available)");
            }
            for dir in dirs {
                let status = if dir.is_dir() { "exists" } else { "missing" };
                println!("  {} [{}]", dir.display(), status);
            }
        }
        other => fail_with_hint(
            &format!("unknown std subcommand `{}`", other),
            Some("usage: qorxc std <list|install|which|paths>"),
        ),
    }
}

fn command_works(cmd: &str) -> bool {
    Command::new(cmd)
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok()
        || Command::new(cmd)
            .arg("-v")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok()
}

fn find_tool(name: &str) -> Option<String> {
    if let Ok(dir) = std::env::var("QORX_LLVM_TOOLS") {
        let dir = dir.trim();
        if !dir.is_empty() {
            let p = std::path::PathBuf::from(dir).join(name);
            if p.is_file() {
                let s = p.to_string_lossy().to_string();
                if command_works(&s) {
                    return Some(s);
                }
            }
        }
    }
    if command_works(name) {
        return Some(name.to_string());
    }
    None
}

fn find_cmd(candidates: &[&str]) -> Option<String> {
    for c in candidates {
        if let Some(p) = find_tool(c) {
            return Some(p);
        }
    }
    None
}

fn first_existing(paths: &[String]) -> Option<String> {
    for p in paths {
        if std::path::Path::new(p).exists() { return Some(p.clone()); }
    }
    None
}

fn link_with_clang(obj: &std::path::Path, out: &std::path::Path, triple: &str, strip: bool, clang: &str) {
    let mut cmd = Command::new(clang);
    cmd.arg(obj).arg("-o").arg(out).arg("-target").arg(triple);
    if strip { cmd.arg("-Wl,--strip-all").arg("-Wl,--build-id=none"); }
    if triple.contains("windows-gnu") {
        let mingw_arch = if triple.starts_with("x86_64") { "x86_64-w64-mingw32" }
            else if triple.starts_with("i686") { "i686-w64-mingw32" }
            else if triple.starts_with("aarch64") { "aarch64-w64-mingw32" }
            else { "" };
        if !mingw_arch.is_empty() {
            let sysroot = std::path::PathBuf::from(format!("/usr/{}", mingw_arch));
            if sysroot.exists() { cmd.arg(format!("--sysroot={}", sysroot.display())); }
            let gcc = format!("{}-gcc", mingw_arch);
            if let Ok(outp) = Command::new(&gcc).arg("-print-libgcc-file-name").output() {
                if outp.status.success() {
                    let p = String::from_utf8_lossy(&outp.stdout).trim().to_string();
                    if !p.is_empty() {
                        let libdir = std::path::Path::new(&p).parent().map(|d| d.to_path_buf());
                        if let Some(dir) = libdir { if dir.exists() { cmd.arg("-L").arg(dir); } }
                    }
                }
            }
        }
    }
    let status = cmd.status().unwrap_or_else(|_| fail_with_hint(
        "failed to run clang for linking",
        Some("check that `clang` is executable, or set QORX_LLVM_TOOLS to the LLVM bin directory"),
    ));
    if !status.success() {
        fail_with_hint(
            "clang failed while linking",
            Some("inspect the linker diagnostics above, or use --emit-llvm to inspect the generated IR"),
        );
    }
}

fn link_object(obj: &std::path::Path, out: &std::path::Path, triple: &str, strip: bool) {
    let linker = find_cmd(&["ld.lld", "ld"]);
    let linker = match linker {
        Some(l) => l,
        None => {
            if let Some(clang) = find_tool("clang") {
                link_with_clang(obj, out, triple, strip, &clang);
                return;
            }
            fail_with_hint(
                "no linker found (required to link)",
                Some("install LLVM lld (`ld.lld`) or a system linker, set QORX_LLVM_TOOLS to the LLVM bin directory, or use --emit-llvm/--freestanding"),
            );
        }
    };

    let mut cmd = Command::new(&linker);
    let mut is_android = triple.contains("android");
    let mut is_windows = triple.contains("windows");
    let mut is_linux = triple.contains("linux") || is_android;

    if is_windows && triple.contains("gnu") {
        let mingw_arch = if triple.starts_with("x86_64") { "x86_64-w64-mingw32" }
            else if triple.starts_with("i686") { "i686-w64-mingw32" }
            else if triple.starts_with("aarch64") { "aarch64-w64-mingw32" }
            else { "" };
        let emu = if triple.starts_with("x86_64") { "i386pep" }
            else if triple.starts_with("i686") { "i386pe" }
            else { "" };
        if !emu.is_empty() {
            cmd.arg("-m").arg(emu);
        }
        let sysroot = format!("/usr/{}", mingw_arch);
        let crt2 = first_existing(&[
            format!("{}/lib/crt2.o", sysroot),
            format!("/usr/{}/sys-root/mingw/lib/crt2.o", mingw_arch),
        ]);
        let crtbegin = find_mingw_gcc_crt(mingw_arch, "crtbegin.o");
        let crtend = find_mingw_gcc_crt(mingw_arch, "crtend.o");
        if let Some(p) = crt2 { cmd.arg(p); }
        if let Some(p) = crtbegin { cmd.arg(p); }
        cmd.arg(obj);
        // common mingw lib paths
        let mut lib_candidates = vec![
            format!("{}/lib", sysroot),
            format!("/usr/{}/lib", mingw_arch),
        ];
        if let Some(gccdir) = find_mingw_gcc_dir(mingw_arch) {
            lib_candidates.push(gccdir);
        }
        for p in &lib_candidates {
            if std::path::Path::new(p).exists() { cmd.arg("-L").arg(p); }
        }
        cmd.args(["-lmingw32", "-lgcc", "-lgcc_eh", "-lmoldname", "-lmingwex", "-lmsvcrt", "-lkernel32", "-lpthread", "-ladvapi32", "-lshell32", "-luser32"]);
        if let Some(p) = crtend { cmd.arg(p); }
        cmd.arg("-o").arg(out);
    } else if is_linux {
        let termux_lib = "/data/data/com.termux/files/usr/lib";
        let termux = std::path::Path::new(&format!("{}/crtbegin_dynamic.o", termux_lib)).exists();
        let arch = if triple.starts_with("aarch64") { "aarch64" }
            else if triple.starts_with("x86_64") { "x86_64" }
            else if triple.starts_with("i686") || triple.starts_with("i386") { "i386" }
            else if triple.starts_with("arm") { "arm" }
            else { "x86_64" };

        let dynamic_linker = if is_android || termux {
            if arch == "aarch64" || arch == "x86_64" { "/system/bin/linker64".to_string() }
            else { "/system/bin/linker".to_string() }
        } else {
            match arch {
                "aarch64" => "/lib/ld-linux-aarch64.so.1".to_string(),
                "x86_64" => "/lib64/ld-linux-x86-64.so.2".to_string(),
                "i386" => "/lib/ld-linux.so.2".to_string(),
                "arm" => "/lib/ld-linux-armhf.so.3".to_string(),
                _ => "/lib64/ld-linux-x86-64.so.2".to_string(),
            }
        };

        cmd.arg("-pie");
        cmd.arg("--dynamic-linker").arg(&dynamic_linker);
        cmd.arg("-o").arg(out);

        if is_android || termux {
            let termux_prefix = "/data/data/com.termux/files/usr";
            if std::path::Path::new(termux_prefix).exists() {
                cmd.arg(format!("--sysroot={}", termux_prefix));
            }
            if arch == "aarch64" {
                cmd.arg("--fix-cortex-a53-843419");
            }
            cmd.arg("-z").arg("now");
            cmd.arg("-z").arg("relro");
            cmd.arg("-z").arg("max-page-size=16384");
            cmd.arg("--no-rosegment");
            cmd.arg("--hash-style=gnu");
            cmd.arg("--eh-frame-hdr");
            let emu = match arch {
                "aarch64" => "aarch64linux",
                "x86_64" => "elf_x86_64",
                "i386" => "elf_i386",
                "arm" => "armelf_linux_eabi",
                _ => "aarch64linux",
            };
            cmd.arg("-m").arg(emu);
            cmd.arg("-rpath").arg(format!("{}/lib", termux_prefix));

            let crtbegin = format!("{}/crtbegin_dynamic.o", termux_lib);
            let crtend = format!("{}/crtend_android.o", termux_lib);
            if std::path::Path::new(&crtbegin).exists() { cmd.arg(&crtbegin); }
            cmd.arg(obj);
            if std::path::Path::new(termux_lib).exists() { cmd.arg("-L").arg(termux_lib); }
            let syslib64 = "/system/lib64";
            let syslib = "/system/lib";
            if std::path::Path::new(syslib64).exists() { cmd.arg("-L").arg(syslib64); }
            if std::path::Path::new(syslib).exists() { cmd.arg("-L").arg(syslib); }

            let builtins = find_clang_builtins(triple);
            if let Some(ref b) = builtins { cmd.arg(b); }
            if std::path::Path::new(&format!("{}/libunwind.a", termux_lib)).exists() {
                cmd.arg("-l:libunwind.a");
            }
            cmd.arg("-ldl");
            cmd.arg("-lc");
            if let Some(ref b) = builtins { cmd.arg(b); }
            if std::path::Path::new(&format!("{}/libunwind.a", termux_lib)).exists() {
                cmd.arg("-l:libunwind.a");
            }
            cmd.arg("-ldl");
            if std::path::Path::new(&crtend).exists() { cmd.arg(&crtend); }
        } else {
            // generic glibc linux
            let multiarch = match arch {
                "aarch64" => "aarch64-linux-gnu",
                "x86_64" => "x86_64-linux-gnu",
                "i386" => "i386-linux-gnu",
                "arm" => "arm-linux-gnueabihf",
                _ => "x86_64-linux-gnu",
            };
            let crt1 = first_existing(&[
                format!("/usr/lib/{}/Scrt1.o", multiarch),
                format!("/usr/lib/{}/crt1.o", multiarch),
                "/usr/lib64/Scrt1.o".to_string(),
                "/usr/lib/Scrt1.o".to_string(),
            ]);
            let crti = first_existing(&[
                format!("/usr/lib/{}/crti.o", multiarch),
                "/usr/lib64/crti.o".to_string(),
                "/usr/lib/crti.o".to_string(),
            ]);
            let crtn = first_existing(&[
                format!("/usr/lib/{}/crtn.o", multiarch),
                "/usr/lib64/crtn.o".to_string(),
                "/usr/lib/crtn.o".to_string(),
            ]);
            // try to find gcc crtbegin/end
            let crtbegin = find_gcc_crt(multiarch, "crtbeginS.o").or_else(|| find_gcc_crt(multiarch, "crtbegin.o"));
            let crtend = find_gcc_crt(multiarch, "crtendS.o").or_else(|| find_gcc_crt(multiarch, "crtend.o"));

            if let Some(p) = crt1 { cmd.arg(p); }
            if let Some(p) = crti { cmd.arg(p); }
            if let Some(p) = crtbegin { cmd.arg(p); }
            cmd.arg(obj);
            let libdirs = vec![
                format!("/usr/lib/{}", multiarch),
                "/usr/lib64".to_string(),
                "/usr/lib".to_string(),
                "/lib64".to_string(),
                "/lib".to_string(),
            ];
            for p in &libdirs {
                if std::path::Path::new(p).exists() { cmd.arg("-L").arg(p); }
            }
            if let Some(p) = find_gcc_libdir(multiarch) { cmd.arg("-L").arg(p); }
            cmd.arg("-lc");
            cmd.arg("-lgcc_s");
            cmd.arg("-lgcc");
            if let Some(p) = crtend { cmd.arg(p); }
            if let Some(p) = crtn { cmd.arg(p); }
        }
    } else {
        fail_with_hint(
            &format!("unsupported target for built-in linker: {}", triple),
            Some("use --emit-llvm to emit IR, or use --freestanding for an object file"),
        );
    }

    if strip && !is_windows {
        cmd.arg("-s");
        cmd.arg("--build-id=none");
    } else if strip && is_windows {
        cmd.arg("-s");
    }

    let status = cmd.status().unwrap_or_else(|_| fail_with_hint(
        &format!("linker not found: {}", linker),
        Some("install LLVM lld (`ld.lld`) or a system linker, or use --emit-llvm/--freestanding"),
    ));
    if !status.success() {
        fail_with_hint(
            "linking failed",
            Some("check linker diagnostics above; install lld/libc development files for the target, or use --emit-llvm to inspect the generated IR"),
        );
    }
}

fn find_mingw_gcc_crt(mingw_arch: &str, name: &str) -> Option<String> {
    let root = format!("/usr/lib/gcc/{}", mingw_arch);
    if let Ok(entries) = std::fs::read_dir(&root) {
        let mut versions: Vec<String> = entries.filter_map(|e| e.ok()).map(|e| e.path().to_string_lossy().to_string()).collect();
        versions.sort();
        versions.reverse();
        for v in versions {
            let p = format!("{}/{}", v, name);
            if std::path::Path::new(&p).exists() { return Some(p); }
        }
    }
    None
}

fn find_clang_builtins(triple: &str) -> Option<String> {
    let arch = if triple.starts_with("aarch64") { "aarch64" }
        else if triple.starts_with("x86_64") { "x86_64" }
        else if triple.starts_with("i686") || triple.starts_with("i386") { "i686" }
        else if triple.starts_with("arm") { "arm" }
        else { "" };
    if arch.is_empty() { return None; }
    let os = if triple.contains("android") { "android" } else if triple.contains("linux") { "linux" } else { "" };
    if os.is_empty() { return None; }
    let name = format!("libclang_rt.builtins-{}-{}.a", arch, os);
    // common Termux/clang layouts
    let roots = [
        "/data/data/com.termux/files/usr/lib/clang".to_string(),
        "/usr/lib/clang".to_string(),
        "/usr/lib/llvm".to_string(),
    ];
    for root in &roots {
        if let Ok(entries) = std::fs::read_dir(root) {
            let mut versions: Vec<String> = entries.filter_map(|e| e.ok()).map(|e| e.path().to_string_lossy().to_string()).collect();
            versions.sort();
            versions.reverse();
            for v in versions {
                let p = format!("{}/lib/linux/{}", v, name);
                if std::path::Path::new(&p).exists() { return Some(p); }
                // also try lib/<triple>/
                let p2 = format!("{}/lib/{}/{}", v, triple.split('-').take(2).collect::<Vec<_>>().join("-"), name);
                if std::path::Path::new(&p2).exists() { return Some(p2); }
            }
        }
    }
    None
}

fn find_mingw_gcc_dir(mingw_arch: &str) -> Option<String> {
    let root = format!("/usr/lib/gcc/{}", mingw_arch);
    if let Ok(entries) = std::fs::read_dir(&root) {
        let mut versions: Vec<String> = entries.filter_map(|e| e.ok()).map(|e| e.path().to_string_lossy().to_string()).collect();
        versions.sort();
        versions.reverse();
        for v in versions {
            if std::path::Path::new(&v).is_dir() { return Some(v); }
        }
    }
    None
}

fn find_gcc_crt(multiarch: &str, name: &str) -> Option<String> {
    let roots = [format!("/usr/lib/gcc/{}", multiarch), "/usr/lib/gcc".to_string()];
    for root in &roots {
        if let Ok(entries) = std::fs::read_dir(root) {
            let mut versions: Vec<String> = entries.filter_map(|e| e.ok()).map(|e| e.path().to_string_lossy().to_string()).collect();
            versions.sort();
            versions.reverse();
            for v in versions {
                let p = format!("{}/{}", v, name);
                if std::path::Path::new(&p).exists() { return Some(p); }
                // sometimes nested as /usr/lib/gcc/x86_64-linux-gnu/13/crtbeginS.o
            }
        }
    }
    None
}

fn find_gcc_libdir(multiarch: &str) -> Option<String> {
    let root = format!("/usr/lib/gcc/{}", multiarch);
    if let Ok(entries) = std::fs::read_dir(&root) {
        let mut versions: Vec<String> = entries.filter_map(|e| e.ok()).map(|e| e.path().to_string_lossy().to_string()).collect();
        versions.sort();
        versions.reverse();
        for v in versions {
            if std::path::Path::new(&v).is_dir() { return Some(v); }
        }
    }
    None
}

fn upgrade_help_text() -> String {
    "qorxc upgrade — upgrade qorxc from GitHub releases\n\nUsage:\n  qorxc upgrade [options]\n\nOptions:\n  --check            Check for updates without installing\n  --force            Allow reinstall or downgrade\n  -y, --yes          Skip confirmation prompt\n  --version <tag>    Install a specific release tag (vX.Y.Z or X.Y.Z)\n  -h, --help         Show this help\n".to_string()
}

fn have_cmd(name: &str) -> bool {
    Command::new(name).arg("--version").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok()
        || Command::new(name).arg("-V").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok()
}

fn http_get_text(url: &str) -> Result<String, String> {
    if have_cmd("curl") {
        let out = Command::new("curl").args(["-fsSL", "-H", "Accept: application/vnd.github+json", "-H", "User-Agent: qorxc-upgrade", url]).output().map_err(|e| e.to_string())?;
        if !out.status.success() { return Err(format!("curl failed for {}", url)); }
        return String::from_utf8(out.stdout).map_err(|_| "curl returned non-utf8".to_string());
    }
    if have_cmd("wget") {
        let out = Command::new("wget").args(["-qO-", "--header=Accept: application/vnd.github+json", "--header=User-Agent: qorxc-upgrade", url]).output().map_err(|e| e.to_string())?;
        if !out.status.success() { return Err(format!("wget failed for {}", url)); }
        return String::from_utf8(out.stdout).map_err(|_| "wget returned non-utf8".to_string());
    }
    Err("neither curl nor wget was found (required for `qorxc upgrade`)".to_string())
}

fn download_file(url: &str, out: &std::path::Path) -> Result<(), String> {
    if have_cmd("curl") {
        let st = Command::new("curl").args(["-fL", "-o"]).arg(out).arg(url).status().map_err(|e| e.to_string())?;
        if st.success() { return Ok(()); }
        return Err(format!("failed to download {}", url));
    }
    if have_cmd("wget") {
        let st = Command::new("wget").arg("-O").arg(out).arg(url).status().map_err(|e| e.to_string())?;
        if st.success() { return Ok(()); }
        return Err(format!("failed to download {}", url));
    }
    Err("neither curl nor wget was found (required for `qorxc upgrade`)".to_string())
}

fn normalize_release_tag(tag: &str) -> String {
    let t = tag.trim();
    if t.is_empty() { return String::new(); }
    if t.starts_with('v') { t.to_string() } else { format!("v{}", t) }
}

fn json_find_string(hay: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\"", key);
    let mut pos = 0usize;
    while let Some(i) = hay[pos..].find(&needle) {
        let i = pos + i + needle.len();
        let rest = &hay[i..];
        let colon = rest.find(':')?;
        let after = rest[colon+1..].trim_start();
        if let Some(stripped) = after.strip_prefix('"') {
            let mut out = String::new();
            let mut esc = false;
            for ch in stripped.chars() {
                if esc { out.push(ch); esc = false; continue; }
                if ch == '\\' { esc = true; continue; }
                if ch == '"' { return Some(out); }
                out.push(ch);
            }
        }
        pos = i;
    }
    None
}

fn json_find_all_strings(hay: &str, key: &str) -> Vec<String> {
    let needle = format!("\"{}\"", key);
    let mut out = Vec::new();
    let mut pos = 0usize;
    while let Some(i) = hay[pos..].find(&needle) {
        let i = pos + i + needle.len();
        let rest = &hay[i..];
        if let Some(colon) = rest.find(':') {
            let after = rest[colon+1..].trim_start();
            if let Some(stripped) = after.strip_prefix('"') {
                let mut val = String::new();
                let mut esc = false;
                let mut end = 0usize;
                for (idx, ch) in stripped.char_indices() {
                    if esc { val.push(ch); esc = false; end = idx + ch.len_utf8(); continue; }
                    if ch == '\\' { esc = true; end = idx + ch.len_utf8(); continue; }
                    if ch == '"' { end = idx + ch.len_utf8(); out.push(val); break; }
                    val.push(ch); end = idx + ch.len_utf8();
                }
                pos = i + colon + 1 + 1 + end;
                continue;
            }
        }
        pos = i;
    }
    out
}

fn release_target() -> String {
    if cfg!(all(target_arch = "aarch64", target_os = "linux")) {
        "aarch64-unknown-linux-gnu".to_string()
    } else if cfg!(all(target_arch = "x86_64", target_os = "linux")) {
        "x86_64-unknown-linux-gnu".to_string()
    } else if cfg!(all(target_arch = "aarch64", target_os = "android")) {
        "aarch64-unknown-linux-gnu".to_string()
    } else {
        let t = target_triple();
        if t.contains("aarch64") { "aarch64-unknown-linux-gnu".to_string() } else { "x86_64-unknown-linux-gnu".to_string() }
    }
}

fn parse_semver(tag: &str) -> Option<(i64,i64,i64)> {
    let t = tag.trim().trim_start_matches('v');
    let mut parts = t.split('.');
    let a = parts.next()?.parse::<i64>().ok()?;
    let b = parts.next()?.parse::<i64>().ok()?;
    let c = parts.next()?.parse::<i64>().ok()?;
    Some((a,b,c))
}

fn semver_cmp(a: &str, b: &str) -> i32 {
    let pa = parse_semver(a);
    let pb = parse_semver(b);
    match (pa,pb) {
        (Some((a1,a2,a3)), Some((b1,b2,b3))) => {
            if a1!=b1 { return if a1<b1 {-1} else {1}; }
            if a2!=b2 { return if a2<b2 {-1} else {1}; }
            if a3!=b3 { return if a3<b3 {-1} else {1}; }
            0
        }
        _ => if a==b {0} else if a<b {-1} else {1}
    }
}

fn version_distance(a: &str, b: &str) -> i64 {
    let pa = parse_semver(a); let pb = parse_semver(b);
    match (pa,pb) {
        (Some((a1,a2,a3)), Some((b1,b2,b3))) => ((a1-b1).abs()*10000 + (a2-b2).abs()*100 + (a3-b3).abs()),
        _ => 999999
    }
}

fn find_release_json(tag: &str) -> Result<String, String> {
    let tag = normalize_release_tag(tag);
    let url = format!("https://api.github.com/repos/RydzzKen/qorxc/releases/tags/{}", tag);
    http_get_text(&url)
}

fn list_release_tags() -> Result<Vec<String>, String> {
    let json = http_get_text("https://api.github.com/repos/RydzzKen/qorxc/releases?per_page=20")?;
    let tags = json_find_all_strings(&json, "tag_name");
    let mut out = Vec::new();
    for t in tags {
        if !out.iter().any(|x| x==&t) { out.push(t); }
    }
    Ok(out)
}

fn release_asset_url(release_json: &str, asset_name: &str) -> Option<String> {
    // simple scan: find asset object containing name then browser_download_url nearby
    let mut pos = 0usize;
    while let Some(i) = release_json[pos..].find("\"name\"") {
        let i = pos + i;
        // attempt to parse this name
        if let Some(name) = json_find_string(&release_json[i..i+std::cmp::min(500, release_json.len()-i)], "name") {
            if name == asset_name {
                // search forward for browser_download_url
                let window_end = std::cmp::min(release_json.len(), i + 4000);
                if let Some(url) = json_find_string(&release_json[i..window_end], "browser_download_url") {
                    return Some(url);
                }
            }
        }
        pos = i + 6;
    }
    None
}

fn sha256_of_file(path: &std::path::Path) -> Result<String, String> {
    if have_cmd("sha256sum") {
        let out = Command::new("sha256sum").arg(path).output().map_err(|e| e.to_string())?;
        if !out.status.success() { return Err("sha256sum failed".to_string()); }
        let s = String::from_utf8_lossy(&out.stdout);
        return Ok(s.split_whitespace().next().unwrap_or("").to_string());
    }
    if have_cmd("shasum") {
        let out = Command::new("shasum").args(["-a","256"]).arg(path).output().map_err(|e| e.to_string())?;
        if !out.status.success() { return Err("shasum failed".to_string()); }
        let s = String::from_utf8_lossy(&out.stdout);
        return Ok(s.split_whitespace().next().unwrap_or("").to_string());
    }
    Err("no SHA256 tool found (need sha256sum or shasum)".to_string())
}

fn verify_sha256sum_file(sumfile: &std::path::Path, asset_name: &str, asset_path: &std::path::Path) -> Result<(), String> {
    let content = std::fs::read_to_string(sumfile).map_err(|e| format!("cannot read SHA256SUMS: {}", e))?;
    let mut expected = String::new();
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() { continue; }
        let mut parts = line.split_whitespace();
        let hash = parts.next().unwrap_or("");
        let name = parts.next().unwrap_or("").trim_start_matches('*');
        if name == asset_name { expected = hash.to_string(); break; }
    }
    if expected.is_empty() { return Err(format!("checksum entry not found for {}", asset_name)); }
    let actual = sha256_of_file(asset_path)?;
    if actual.to_lowercase() != expected.to_lowercase() {
        return Err(format!("SHA256 mismatch for {} (expected {}, got {})", asset_name, expected, actual));
    }
    Ok(())
}

fn confirm_prompt(msg: &str) -> bool {
    use std::io::{self, Write};
    eprint!("{} [y/N] ", msg);
    io::stderr().flush().ok();
    let mut line = String::new();
    if io::stdin().read_line(&mut line).is_err() { return false; }
    let a = line.trim().to_lowercase();
    a == "y" || a == "yes"
}

fn cmd_upgrade(args: &[String]) {
    let mut check_only = false;
    let mut force = false;
    let mut yes = false;
    let mut version: Option<String> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--check" => check_only = true,
            "--force" => force = true,
            "-y" | "--yes" => yes = true,
            "--version" => {
                let v = it.next().unwrap_or_else(|| fail_with_hint("missing value for --version", Some("usage: qorxc upgrade [--check] [--force] [-y|--yes] [--version <tag>]")));
                version = Some(normalize_release_tag(v));
            }
            "-h" | "--help" => { println!("{}", upgrade_help_text()); return; }
            other => fail_with_hint(&format!("unknown option: {}", other), Some("usage: qorxc upgrade [--check] [--force] [-y|--yes] [--version <tag>]")),
        }
    }

    let color = color_stdout();
    let cerr = color_stderr();
    let (b, d, r, g, bg, y, red, c, gr) = if color {
        ("\x1b[1m", "\x1b[2m", "\x1b[0m", "\x1b[32m", "\x1b[92m", "\x1b[33m", "\x1b[31m", "\x1b[36m", "\x1b[90m")
    } else { ("","","","","","","","","") };
    let (rb, rr, rg, ry, rc, rgr) = if cerr {
        ("\x1b[1m", "\x1b[0m", "\x1b[32m", "\x1b[33m", "\x1b[36m", "\x1b[90m")
    } else { ("","","","","","") };
    let _ = (d, red, rb, rr, rg, ry, rc, rgr);

    let current = normalize_release_tag(VERSION);
    let target = release_target();
    let latest_json = match http_get_text("https://api.github.com/repos/RydzzKen/qorxc/releases/latest") {
        Ok(s) => s,
        Err(e) => fail_with_hint(&format!("failed to check latest release: {}", e), Some("check your internet connection and make sure curl/wget is installed")),
    };
    let latest = json_find_string(&latest_json, "tag_name").unwrap_or_else(|| "unknown".to_string());

    let selected = if let Some(v) = version.clone() { v } else { latest.clone() };
    let selected_json = if version.is_some() {
        match find_release_json(&selected) {
            Ok(s) => s,
            Err(_) => {
                let tags = list_release_tags().unwrap_or_default();
                eprintln!("{} release tag not found: {}{}{}", err_prefix(), if cerr{"\x1b[33m"}else{""}, selected, if cerr{"\x1b[0m"}else{""});
                if !tags.is_empty() {
                    let mut best: Option<String> = None;
                    let mut bestd = i64::MAX;
                    for t in &tags {
                        let d = version_distance(&selected, t);
                        if d < bestd { bestd = d; best = Some(t.clone()); }
                    }
                    if let Some(b) = best {
                        if bestd <= 20 && b != selected {
                            eprintln!();
                            eprintln!("Did you mean?");
                            eprintln!("  {}{}{}", if cerr{"\x1b[32m"}else{""}, b, if cerr{"\x1b[0m"}else{""});
                        }
                    }
                    eprintln!();
                    eprintln!("Available versions:");
                    for (i,t) in tags.iter().enumerate() {
                        if i == 0 { eprintln!("  {}{}{} {}(latest){}", if cerr{"\x1b[32m"}else{""}, t, if cerr{"\x1b[0m"}else{""}, if cerr{"\x1b[90m"}else{""}, if cerr{"\x1b[0m"}else{""}); }
                        else { eprintln!("  {}{}{}", if cerr{"\x1b[36m"}else{""}, t, if cerr{"\x1b[0m"}else{""}); }
                    }
                }
                eprintln!();
                eprintln!("Use `qorxc upgrade --version <tag>` with a valid release tag.");
                exit(1);
            }
        }
    } else {
        latest_json.clone()
    };

    let selected_tag = json_find_string(&selected_json, "tag_name").unwrap_or_else(|| selected.clone());
    let cur_col = if semver_cmp(&current, &latest) == 0 { g } else { y };
    println!("Current version:  {}{}{}", cur_col, current, r);
    println!("Latest release:   {}{}{} {}(latest){}", g, latest, r, gr, r);
    if version.is_some() { println!("Selected release: {}{}{}", y, selected_tag, r); }
    println!("Target:           {}{}{}", c, target, r);
    println!();

    if check_only {
        match semver_cmp(&current, &latest) {
            -1 => { println!("Update available: {}{}{} -> {}{}{}", y, current, r, g, latest, r); println!("Run {b}qorxc upgrade{r} to install."); }
            0 => { println!("{bg}{b}qorxc is already up to date.{r}"); }
            _ => { println!("Current version is newer than latest release ({}{}{} > {}{}{}).", g, current, r, y, latest, r); }
        }
        return;
    }

    let cmp_sel = semver_cmp(&current, &selected_tag);
    if cmp_sel == 0 && !force {
        println!("{bg}{b}qorxc is already up to date.{r}");
        println!("Use {b}--force{r} to reinstall the same version.");
        return;
    }
    if cmp_sel == 1 && !force {
        println!("{y}{b}Warning:{r} selected version is older than current version ({}{}{} -> {}{}{}).", g, current, r, y, selected_tag, r);
        println!("Downgrade requires {b}--force{r}.");
        println!("Run {b}qorxc upgrade --version {selected_tag} --force{r} to downgrade.");
        return;
    }
    if cmp_sel == -1 && version.is_none() {
        // normal upgrade
    }

    let asset_name = format!("qorxc-{}-{}.tar.gz", selected_tag, target);
    let sums_name = "SHA256SUMS".to_string();
    let asset_url = release_asset_url(&selected_json, &asset_name).unwrap_or_else(|| format!("https://github.com/RydzzKen/qorxc/releases/download/{}/{}", selected_tag, asset_name));
    let sums_url = release_asset_url(&selected_json, &sums_name).unwrap_or_else(|| format!("https://github.com/RydzzKen/qorxc/releases/download/{}/SHA256SUMS", selected_tag));

    if cmp_sel == 0 && force { println!("{y}Reinstall requested with --force.{r}"); }
    if cmp_sel == 1 && force { println!("{y}Downgrade requested with --force.{r}"); }

    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("qorxc"));
    let install_path = exe.canonicalize().unwrap_or(exe);
    if !yes {
        let prompt = format!("Install qorxc {}{}{} to {}{}{}?", g, selected_tag, r, c, install_path.display(), r);
        let ok = confirm_prompt(&prompt);
        if !ok { println!("Cancelled."); return; }
    }

    let tmp = std::env::temp_dir().join(format!("qorxc-upgrade-{}-{}", std::process::id(), selected_tag.trim_start_matches('v')));
    let _ = std::fs::create_dir_all(&tmp);
    let asset_path = tmp.join(&asset_name);
    let sums_path = tmp.join(&sums_name);

    println!("Downloading: {}{}{}", c, asset_name, r);
    if let Err(e) = download_file(&asset_url, &asset_path) { let _ = std::fs::remove_dir_all(&tmp); fail_with_hint(&e, Some("check your internet connection and release assets")); }
    println!("Downloading: {}{}{}", c, sums_name, r);
    if let Err(e) = download_file(&sums_url, &sums_path) { let _ = std::fs::remove_dir_all(&tmp); fail_with_hint(&e, Some("check your internet connection and release assets")); }
    print!("Verifying SHA256... ");
    use std::io::{self, Write};
    io::stdout().flush().ok();
    if let Err(e) = verify_sha256sum_file(&sums_path, &asset_name, &asset_path) { let _ = std::fs::remove_dir_all(&tmp); fail_with_hint(&e, Some("the downloaded file may be corrupted; try again")); }
    println!("{g}ok{r}");

    let extract_dir = tmp.join("extract");
    let _ = std::fs::create_dir_all(&extract_dir);
    let tar_status = Command::new("tar").arg("-xzf").arg(&asset_path).arg("-C").arg(&extract_dir).status();
    match tar_status {
        Ok(st) if st.success() => {}
        _ => { let _ = std::fs::remove_dir_all(&tmp); fail_with_hint("failed to extract release archive (need `tar`)", Some("install tar and try again")); }
    }
    let mut new_bin = extract_dir.join("qorxc");
    if !new_bin.exists() {
        // release archives may contain a versioned directory
        let nested = extract_dir.join(format!("qorxc-{}-{}", selected_tag, target)).join("qorxc");
        if nested.exists() {
            new_bin = nested;
        } else {
            // fallback: search one level deep
            if let Ok(rd) = std::fs::read_dir(&extract_dir) {
                for ent in rd.flatten() {
                    let cand = ent.path().join("qorxc");
                    if cand.exists() { new_bin = cand; break; }
                }
            }
        }
    }
    if !new_bin.exists() { let _ = std::fs::remove_dir_all(&tmp); fail_with_hint("archive did not contain `qorxc` binary", Some("check the release asset contents")); }

    let backup = install_path.with_extension("old");
    let tmp_install = install_path.with_extension("new");
    if tmp_install.exists() { let _ = std::fs::remove_file(&tmp_install); }
    std::fs::copy(&new_bin, &tmp_install).unwrap_or_else(|e| { let _ = std::fs::remove_dir_all(&tmp); fail_with_hint(&format!("cannot write {}: {}", tmp_install.display(), e), Some("check permissions for the install location; you may need to run with appropriate permissions")); });
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp_install, std::fs::Permissions::from_mode(0o755));
    }
    if install_path.exists() {
        let _ = std::fs::rename(&install_path, &backup);
    }
    std::fs::rename(&tmp_install, &install_path).unwrap_or_else(|e| {
        // try restore
        if backup.exists() { let _ = std::fs::rename(&backup, &install_path); }
        let _ = std::fs::remove_dir_all(&tmp);
        fail_with_hint(&format!("cannot install to {}: {}", install_path.display(), e), Some("check permissions for the install location; you may need to run with appropriate permissions"));
    });
    let _ = std::fs::remove_file(&backup);
    let _ = std::fs::remove_dir_all(&tmp);

    let verb = if cmp_sel == 0 { "Reinstalled" } else if cmp_sel == 1 { "Downgraded" } else { "Upgraded" };
    println!("{g}{b}{verb} qorxc:{r} {}{}{} -> {}{}{}", y, current, r, g, selected_tag, r);
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("{}", help_text(color_stderr()));
        exit(1);
    }

    match args[0].as_str() {
        "new" => {
            let rest = args[1..].to_vec();
            pkg::cmd_new(&rest);
            return;
        }
        "init" => {
            let rest = args[1..].to_vec();
            pkg::cmd_init(&rest);
            return;
        }
        "build" => {
            let rest = args[1..].to_vec();
            pkg::cmd_build(&rest);
            return;
        }
        "run" => {
            let rest = &args[1..];
            let first = rest.first().map(|s| s.as_str());
            let is_help = matches!(first, Some("-h") | Some("--help"));
            let has_manifest = PathBuf::from("qorx.toml").exists();
            let mut has_qrx = false;
            let mut has_manifest_path = false;
            let mut i = 0usize;
            while i < rest.len() {
                let a = rest[i].as_str();
                if a == "--" {
                    break;
                }
                if matches!(a, "-o" | "--target" | "--manifest-path") {
                    if a == "--manifest-path" {
                        has_manifest_path = true;
                    }
                    i += 2;
                    continue;
                }
                if a.ends_with(".qrx") {
                    has_qrx = true;
                }
                i += 1;
            }
            let first_pkg = matches!(
                first,
                Some("--release") | Some("--manifest-path") | Some("--target") | Some("--strip") | Some("-s") | Some("--obf-paths") | Some("--obf-strings") | Some("--obfuscate")
            );
            if !is_help
                && !has_qrx
                && (rest.is_empty() || has_manifest || has_manifest_path || first_pkg)
            {
                let r = rest.to_vec();
                pkg::cmd_run(&r);
                return;
            }
        }
        _ => {}
    }
    if args[0] == "std" {
        let rest = args[1..].to_vec();
        cmd_std(&rest);
        return;
    }
    if args[0] == "install-std" {
        let rest = args[1..].to_vec();
        cmd_std_install(&rest);
        return;
    }
    if args[0] == "--help-std" {
        println!("{}", std_help_text(color_stdout()));
        return;
    }
    if args[0] == "upgrade" {
        let rest = args[1..].to_vec();
        cmd_upgrade(&rest);
        return;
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
    let mut release = false;
    let mut obf_paths = false;
    let mut obf_strings = false;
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
            "--release" => release = true,
            "-s" | "--strip" | "--stripped" => strip = true,
            "--obf-paths" => obf_paths = true,
            "--obf-strings" => obf_strings = true,
            "--obfuscate" => { obf_paths = true; obf_strings = true; strip = true; },
            _ if a.starts_with('-') => fail_with_help(&format!("unknown option: {}", a)),
            _ if input.is_none() => input = Some(a),
            _ => fail_with_help(&format!("unexpected argument: {}", a)),
        }
    }
    let input = input.unwrap_or_else(|| fail_with_help("missing input file"));
    let obf = obf::PathObf::new(obf_paths);
    let shown_input = obf.disp(&input);
    let path = PathBuf::from(&input);
    if path.extension().and_then(|e| e.to_str()) != Some(EXT) {
        fail_with_hint(
            &format!("expected a .{} source file, got: {}", EXT, shown_input),
            Some("pass a Qorx source file such as `main.qrx`"),
        );
    }
    let src = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| fail_with_hint(
            &format!("cannot read '{}': {}", shown_input, e),
            Some("check that the file exists and that you have permission to read it"),
        ));
    let triple = normalize_target(&target.unwrap_or_else(|| if freestanding { "i386-unknown-none".to_string() } else { target_triple() }));
    let (toks, warnings) = match lexer::lex(&src) {
        Ok(v) => v,
        Err(d) => { d.print(&shown_input, &src); exit(1) }
    };
    for w in &warnings { w.print(&shown_input, &src); }
    let mut prog = match parser::parse(toks) {
        Ok(v) => v,
        Err(d) => { d.print(&shown_input, &src); exit(1) }
    };

    // Module loader: resolve local file imports and standard modules.
    let base = path.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
    let mut seen = std::collections::HashSet::new();
    if let Ok(c) = std::fs::canonicalize(&path) {
        seen.insert(c.display().to_string());
    }

    #[derive(Clone)]
    struct ModItem {
        use_decl: parser::UseDecl,
        base: PathBuf,
        file: String,
        source: Rc<String>,
    }
    let root_source = Rc::new(src.clone());
    let mut queue: Vec<ModItem> = prog
        .uses
        .iter()
        .cloned()
        .map(|u| ModItem {
            use_decl: u,
            base: base.clone(),
            file: input.clone(),
            source: root_source.clone(),
        })
        .collect();
    let mut i = 0;
    let mut loaded_modules: std::collections::HashMap<String, std::rc::Rc<parser::Program>> = std::collections::HashMap::new();

    while i < queue.len() {
        let item = queue[i].clone();
        i += 1;
        let u = item.use_decl.path.clone();
        let resolved = match resolve_module(&u, &item.base, &obf) {
            Ok(Some(m)) => m,
            Ok(None) => continue, // builtin module: no source file needed
            Err(e) => {
                let d = diag::Diag::new("E201", e.msg, item.use_decl.span).with_help(e.help);
                d.print(&obf.disp(&item.file), &item.source);
                exit(1);
            }
        };
        let first_load = seen.insert(resolved.key.clone());
        let sub_prog: std::rc::Rc<parser::Program> = if let Some(cached) = loaded_modules.get(&resolved.key) {
            cached.clone()
        } else {
            let sub_src = resolved.src.clone();
            let (sub_toks, sub_warnings) = match lexer::lex(&sub_src) {
                Ok(v) => v,
                Err(d) => { d.print(&obf.disp(&resolved.display), &sub_src); exit(1) }
            };
            for w in &sub_warnings { w.print(&obf.disp(&resolved.display), &sub_src); }
            let parsed = match parser::parse(sub_toks) {
                Ok(v) => v,
                Err(d) => { d.print(&obf.disp(&resolved.display), &sub_src); exit(1) }
            };
            let sub_base = resolved.base.clone();
            let sub_rc = Rc::new(sub_src);
            for nu in &parsed.uses {
                queue.push(ModItem {
                    use_decl: nu.clone(),
                    base: sub_base.clone(),
                    file: resolved.display.clone(),
                    source: sub_rc.clone(),
                });
            }
            let rc = std::rc::Rc::new(parsed);
            loaded_modules.insert(resolved.key.clone(), rc.clone());
            rc
        };
        // If module was already merged before, only apply alias/selective bindings.
        let merge_defs = first_load;

        // Namespace/alias handling
        let alias = item.use_decl.alias.clone();
        let items = item.use_decl.items.clone();
        let mut extra_funcs: Vec<parser::Func> = Vec::new();
        let mut extra_structs: Vec<parser::StructDef> = Vec::new();
        let mut extra_externs: Vec<parser::ExternFunc> = Vec::new();
        let mut extra_enums: Vec<parser::EnumDef> = Vec::new();

        let mut funcs: Vec<parser::Func> = Vec::new();
        let mut structs: Vec<parser::StructDef> = Vec::new();
        let mut externs: Vec<parser::ExternFunc> = Vec::new();
        let mut enums: Vec<parser::EnumDef> = Vec::new();

        if !items.is_empty() {
            // selective import: only listed symbols (+ optional local alias)
            for (name, local_alias) in &items {
                let mut found = false;
                if let Some(f) = sub_prog.funcs.iter().find(|f| &f.name == name) {
                    let mut nf = f.clone();
                    if let Some(a) = local_alias { nf.name = a.clone(); } else { nf.name = name.clone(); }
                    funcs.push(nf);
                    found = true;
                } else if let Some(st) = sub_prog.structs.iter().find(|s| &s.name == name) {
                    let mut ns = st.clone();
                    if let Some(a) = local_alias { ns.name = a.clone(); } else { ns.name = name.clone(); }
                    structs.push(ns);
                    found = true;
                } else if let Some(e) = sub_prog.externs.iter().find(|e| &e.name == name) {
                    let mut ne = e.clone();
                    if let Some(a) = local_alias { ne.name = a.clone(); } else { ne.name = name.clone(); }
                    externs.push(ne);
                    found = true;
                } else if let Some(en) = sub_prog.enums.iter().find(|en| &en.name == name) {
                    let mut nen = en.clone();
                    if let Some(a) = local_alias { nen.name = a.clone(); } else { nen.name = name.clone(); }
                    enums.push(nen);
                    found = true;
                }
                if !found {
                    let mut avail: Vec<String> = Vec::new();
                    for f in &sub_prog.funcs { avail.push(f.name.clone()); }
                    for s in &sub_prog.structs { avail.push(s.name.clone()); }
                    for e in &sub_prog.externs { avail.push(e.name.clone()); }
                    for en in &sub_prog.enums { avail.push(en.name.clone()); }
                    avail.sort();
                    avail.dedup();
                    let d = diag::Diag::new(
                        "E202",
                        format!("module `{}` has no exported item `{}`", u, name),
                        item.use_decl.span,
                    )
                    .with_help(format!(
                        "available items in `{}`: {}",
                        obf.disp(&resolved.display),
                        if avail.is_empty() { "(none)".to_string() } else { avail.join(", ") }
                    ));
                    d.print(&obf.disp(&item.file), &item.source);
                    exit(1);
                }
            }
        } else if merge_defs {
            // import all symbols (only once per module)
            funcs = sub_prog.funcs.clone();
            structs = sub_prog.structs.clone();
            externs = sub_prog.externs.clone();
            enums = sub_prog.enums.clone();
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
            for en in &sub_prog.enums {
                let mut nn = en.clone();
                nn.name = format!("{}.{}", a, en.name);
                extra_enums.push(nn);
            }
        }

        funcs.extend(extra_funcs);
        structs.extend(extra_structs);
        externs.extend(extra_externs);
        enums.extend(extra_enums);

        // merge imported declarations first (base defs only once; aliases/selective bindings always)
        let mut all_funcs = funcs; all_funcs.extend(prog.funcs); prog.funcs = all_funcs;
        let mut all_structs = structs; all_structs.extend(prog.structs); prog.structs = all_structs;
        let mut all_externs = externs; all_externs.extend(prog.externs); prog.externs = all_externs;
        let mut all_enums = enums; all_enums.extend(prog.enums); prog.enums = all_enums;
        if merge_defs {
            prog.uses.extend(sub_prog.uses.clone());
        }
    }

    if !freestanding && !emit {
        let has_main = prog.funcs.iter().any(|f| f.name == "main");
        if !has_main {
            let d = diag::Diag::new(
                "E109",
                "missing `main` function",
                diag::Span { start: 0, end: 0 },
            )
            .with_help("define an entry point: `fn main() -> i32 { ... }` (or use `--freestanding` for object-only builds without a C runtime entry point)");
            d.print(&shown_input, &src);
            exit(1);
        }
    }

    let source_id = if obf.enabled() { Some(shown_input.clone()) } else { None };
    let ir = match codegen::generate(&prog, &triple, freestanding, source_id.as_deref(), obf_strings) {
        Ok(ir) => ir,
        Err(d) => { d.print(&shown_input, &src); exit(1) }
    };

    let out = output.unwrap_or_else(|| {
        if freestanding {
            path.with_extension("o")
        } else if triple.contains("windows") {
            path.with_extension("exe")
        } else {
            path.with_extension("")
        }
    });
    let ll = out.with_extension("ll");
    std::fs::write(&ll, ir).unwrap_or_else(|e| fail_with_hint(
        &format!("cannot write '{}': {}", ll.display(), e),
        Some("check that the output directory exists and is writable, or choose another path with `-o`"),
    ));
    if emit {
        return;
    }

    let obj = if freestanding {
        out.clone()
    } else {
        out.with_extension("o")
    };

    let llc_path = find_tool("llc");
    let clang_path = find_tool("clang");

    if freestanding {
        let llc = llc_path.clone().unwrap_or_else(|| fail_with_hint(
            "llc not found (required to emit freestanding object files)",
            Some("install LLVM tools, set QORX_LLVM_TOOLS to the LLVM bin directory, or use --emit-llvm to inspect the generated IR"),
        ));
        let mut cmd = Command::new(&llc);
        cmd.arg("-filetype=obj");
        cmd.arg(format!("-mtriple={}", triple));
        if release { cmd.arg("-O2"); }
        cmd.arg(&ll).arg("-o").arg(&obj);
        let st = cmd.status().unwrap_or_else(|_| fail_with_hint(
            "failed to run llc",
            Some("check that `llc` is executable, or set QORX_LLVM_TOOLS to the LLVM bin directory"),
        ));
        if !st.success() {
            fail_with_hint(
                "llc failed while emitting object",
                Some("inspect the llc diagnostics above, check that the target is supported by your LLVM installation, or use --emit-llvm to inspect the generated IR"),
            );
        }
    } else {
        // Prefer clang for hosted IR->object emission for compatibility; fall back to llc.
        if let Some(clang) = clang_path.clone() {
            let mut cc = Command::new(&clang);
            cc.arg("-c").arg("-x").arg("ir").arg(&ll).arg("-o").arg(&obj);
            cc.arg("-target").arg(&triple);
            if !triple.contains("windows") { cc.arg("-fPIC"); }
            if release { cc.arg("-O2"); }
            let st = cc.status().unwrap_or_else(|_| fail_with_hint(
                "failed to run clang for object emission",
                Some("check that `clang` is executable, or set QORX_LLVM_TOOLS to the LLVM bin directory"),
            ));
            if !st.success() {
                fail_with_hint(
                    "clang failed while emitting object",
                    Some("inspect the clang diagnostics above, check that the target toolchain is installed, or use --emit-llvm to inspect the generated IR"),
                );
            }
        } else if let Some(llc) = llc_path.clone() {
            let mut cmd = Command::new(&llc);
            cmd.arg("-filetype=obj");
            cmd.arg(format!("-mtriple={}", triple));
            if !triple.contains("windows") { cmd.arg("--relocation-model=pic"); }
            if release { cmd.arg("-O2"); }
            cmd.arg(&ll).arg("-o").arg(&obj);
            let st = cmd.status().unwrap_or_else(|_| fail_with_hint(
                "failed to run llc",
                Some("check that `llc` is executable, or set QORX_LLVM_TOOLS to the LLVM bin directory"),
            ));
            if !st.success() {
                fail_with_hint(
                    "llc failed while emitting object",
                    Some("inspect the llc diagnostics above, check that the target is supported by your LLVM installation, or use --emit-llvm to inspect the generated IR"),
                );
            }
        } else {
            fail_with_hint(
                "no tool found to emit object files (need `clang` or `llc`)",
                Some("install clang or LLVM tools, set QORX_LLVM_TOOLS to the LLVM bin directory, or use --emit-llvm to inspect the generated IR"),
            );
        }
    }

    if !freestanding {
        link_object(&obj, &out, &triple, strip);
        let _ = std::fs::remove_file(&obj);
    }

    if run {
        if freestanding {
            fail_with_hint(
                "cannot run freestanding output",
                Some("remove --freestanding when using `qorxc run`, or compile with -o to produce an object file"),
            );
        }
        // Prefix "./" so a bare name is not looked up in PATH
        let exe = if out.is_relative() { PathBuf::from(".").join(&out) } else { out };
        let status = Command::new(&exe)
            .status()
            .unwrap_or_else(|e| fail(&e.to_string()));
        exit(status.code().unwrap_or(1));
    }
}
