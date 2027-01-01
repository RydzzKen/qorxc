use std::collections::{BTreeMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::process::{exit, Command};

pub struct PkgError {
    pub msg: String,
    pub help: Option<String>,
}

impl PkgError {
    fn new(msg: impl Into<String>) -> Self {
        PkgError { msg: msg.into(), help: None }
    }
    fn with_help(msg: impl Into<String>, help: impl Into<String>) -> Self {
        PkgError { msg: msg.into(), help: Some(help.into()) }
    }
}

type PResult<T> = Result<T, PkgError>;

#[derive(Clone, Debug)]
struct Manifest {
    name: String,
    version: String,
    main: String,
    deps: Vec<(String, String)>, // name -> raw path
}

#[derive(Clone, Debug)]
struct ResolvedDep {
    name: String,
    version: String,
    root: PathBuf,
    manifest: PathBuf,
    raw_path: String,
}

struct Plan {
    manifest_path: PathBuf,
    root: PathBuf,
    manifest: Manifest,
    deps: Vec<ResolvedDep>,
}

fn clean_value(v: &str) -> PResult<String> {
    let v = v.trim();
    if v.starts_with('"') {
        if !v.ends_with('"') || v.len() < 2 {
            return Err(PkgError::new("unterminated string in qorx.toml"));
        }
        let inner = &v[1..v.len() - 1];
        let mut out = String::new();
        let mut esc = false;
        for c in inner.chars() {
            if esc {
                out.push(match c {
                    'n' => '\n',
                    't' => '\t',
                    'r' => '\r',
                    other => other,
                });
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else {
                out.push(c);
            }
        }
        if esc {
            return Err(PkgError::new("unterminated escape in qorx.toml string"));
        }
        Ok(out)
    } else if v.starts_with('{') {
        Err(PkgError::new(format!("expected a scalar value, found inline table `{}`", v)))
    } else {
        Ok(v.to_string())
    }
}

fn parse_inline_path(v: &str) -> PResult<Option<String>> {
    let v = v.trim();
    if !(v.starts_with('{') && v.ends_with('}')) {
        return Ok(None);
    }
    let inner = v[1..v.len() - 1].trim();
    let mut found = None;
    if inner.is_empty() {
        return Ok(None);
    }
    for part in inner.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (k, val) = part
            .split_once('=')
            .ok_or_else(|| PkgError::new(format!("invalid inline table entry `{}`", part)))?;
        if k.trim() == "path" {
            found = Some(clean_value(val.trim())?);
        }
    }
    Ok(found)
}

fn strip_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_str = false;
    let mut esc = false;
    for (i, b) in bytes.iter().enumerate() {
        if in_str {
            if esc {
                esc = false;
            } else if *b == b'\\' {
                esc = true;
            } else if *b == b'"' {
                in_str = false;
            }
        } else if *b == b'"' {
            in_str = true;
        } else if *b == b'#' {
            return &line[..i];
        }
    }
    line
}

fn parse_manifest(path: &Path) -> PResult<Manifest> {
    let text = std::fs::read_to_string(path).map_err(|e| {
        PkgError::with_help(
            format!("cannot read manifest `{}`: {}", path.display(), e),
            "run `qorxc init` to create a package manifest",
        )
    })?;
    let mut name = None::<String>;
    let mut version = "0.1.0".to_string();
    let mut main = "src/main.qrx".to_string();
    let mut deps: BTreeMap<String, String> = BTreeMap::new();
    enum Section {
        None,
        Package,
        Dependencies,
        DepTable(String),
        Other,
    }
    let mut section = Section::None;
    for (idx, raw) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = strip_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let sec = line[1..line.len() - 1].trim();
            section = if sec == "package" {
                Section::Package
            } else if sec == "dependencies" {
                Section::Dependencies
            } else if let Some(rest) = sec.strip_prefix("dependencies.") {
                Section::DepTable(rest.trim().trim_matches('"').to_string())
            } else {
                Section::Other
            };
            continue;
        }
        let (key, val) = line.split_once('=').ok_or_else(|| {
            PkgError::with_help(
                format!("{}:{}: expected `key = value`", path.display(), line_no),
                "use a valid qorx.toml manifest",
            )
        })?;
        let key = key.trim().trim_matches('"').to_string();
        let val = val.trim();
        match &section {
            Section::Package => match key.as_str() {
                "name" => {
                    let n = clean_value(val)?;
                    let ok = !n.is_empty()
                        && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
                    if !ok {
                        return Err(PkgError::with_help(
                            format!("{}:{}: invalid package name `{}`", path.display(), line_no, n),
                            "use letters, digits, `_`, or `-`",
                        ));
                    }
                    name = Some(n);
                }
                "version" => version = clean_value(val)?,
                "main" | "entry" => main = clean_value(val)?,
                _ => {}
            },
            Section::Dependencies => {
                if val.trim().starts_with('{') {
                    if let Some(p) = parse_inline_path(val)? {
                        deps.insert(key, p);
                    } else {
                        return Err(PkgError::with_help(
                            format!("{}:{}: dependency `{}` needs a `path` field", path.display(), line_no, key),
                            "example: dep = { path = \"../dep\" }",
                        ));
                    }
                } else {
                    let v = clean_value(val)?;
                    // Treat a quoted/bare path as a path dependency. Version-only
                    // dependencies are not supported without a registry.
                    if v.starts_with('.') || v.starts_with('/') || v.contains('/') || v.contains('\\') {
                        deps.insert(key, v);
                    } else {
                        return Err(PkgError::with_help(
                            format!("{}:{}: registry dependency `{} = \"{}\"` is not supported", path.display(), line_no, key, v),
                            format!("use a local path dependency: {} = {{ path = \"../{}\" }}", key, key),
                        ));
                    }
                }
            }
            Section::DepTable(dep) => {
                if key == "path" {
                    deps.insert(dep.clone(), clean_value(val)?);
                }
            }
            Section::None | Section::Other => {}
        }
    }
    let name = name.ok_or_else(|| {
        PkgError::with_help(
            format!("manifest `{}` is missing `[package] name`", path.display()),
            "add `[package]` with `name = \"myapp\"`",
        )
    })?;
    Ok(Manifest { name, version, main, deps: deps.into_iter().collect() })
}

fn collect_deps(
    stack: &mut Vec<PathBuf>,
    seen: &mut BTreeMap<String, ResolvedDep>,
    parent_root: &Path,
    parent_manifest: &Path,
    manifest: &Manifest,
    out: &mut Vec<ResolvedDep>,
) -> PResult<()> {
    for (dep_name, raw_path) in &manifest.deps {
        let p = parent_root.join(raw_path);
        let manifest_path = if p.is_dir() { p.join("qorx.toml") } else { p.clone() };
        let manifest_path = std::fs::canonicalize(&manifest_path).map_err(|_| {
            PkgError::with_help(
                format!("cannot find dependency `{}` at `{}`", dep_name, manifest_path.display()),
                format!("check the `path` for `{}` in `{}`", dep_name, parent_manifest.display()),
            )
        })?;
        let dep_root = manifest_path.parent().unwrap_or(Path::new(".")).to_path_buf();
        if stack.contains(&manifest_path) {
            return Err(PkgError::with_help(
                format!("dependency cycle detected at `{}`", dep_name),
                "remove the cyclic path dependency from qorx.toml",
            ));
        }
        if let Some(prev) = seen.get(dep_name) {
            if prev.root != dep_root {
                return Err(PkgError::with_help(
                    format!(
                        "dependency `{}` resolves to two different paths: `{}` and `{}`",
                        dep_name,
                        prev.root.display(),
                        dep_root.display()
                    ),
                    "use the same package path for a given dependency name",
                ));
            }
            if out.iter().any(|d| d.name == *dep_name) {
                continue;
            }
        }
        let dep_manifest = parse_manifest(&manifest_path)?;
        if dep_manifest.name != *dep_name {
            return Err(PkgError::with_help(
                format!(
                    "dependency `{}` points to package `{}` at `{}`",
                    dep_name,
                    dep_manifest.name,
                    manifest_path.display()
                ),
                "rename the dependency key to match the package name or fix its manifest",
            ));
        }
        stack.push(manifest_path.clone());
        let mut nested = Vec::new();
        collect_deps(stack, seen, &dep_root, &manifest_path, &dep_manifest, &mut nested)?;
        stack.pop();
        let resolved = ResolvedDep {
            name: dep_name.clone(),
            version: dep_manifest.version.clone(),
            root: dep_root.clone(),
            manifest: manifest_path.clone(),
            raw_path: raw_path.clone(),
        };
        seen.insert(dep_name.clone(), resolved.clone());
        if !out.iter().any(|d| d.name == *dep_name) {
            out.push(resolved);
        }
        for n in nested {
            if !out.iter().any(|d| d.name == n.name) {
                out.push(n);
            }
        }
    }
    Ok(())
}

fn resolve_plan(manifest_arg: Option<&str>) -> PResult<Plan> {
    let manifest_path = match manifest_arg {
        Some(p) => {
            let p = PathBuf::from(p);
            if p.is_dir() { p.join("qorx.toml") } else { p }
        }
        None => PathBuf::from("qorx.toml"),
    };
    let manifest_path = std::fs::canonicalize(&manifest_path).map_err(|_| {
        PkgError::with_help(
            format!("manifest `{}` not found", manifest_path.display()),
            "run `qorxc init` in a package directory, or pass `--manifest-path`",
        )
    })?;
    let root = manifest_path.parent().unwrap_or(Path::new(".")).to_path_buf();
    let manifest = parse_manifest(&manifest_path)?;
    let mut seen = BTreeMap::new();
    let mut deps = Vec::new();
    let mut stack = vec![manifest_path.clone()];
    collect_deps(
        &mut stack,
        &mut seen,
        &root,
        &manifest_path,
        &manifest,
        &mut deps,
    )?;
    deps.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Plan { manifest_path, root, manifest, deps })
}

fn relative_path(from: &Path, to: &Path) -> String {
    let from_c: Vec<Component> = from.components().collect();
    let to_c: Vec<Component> = to.components().collect();
    let mut common = 0;
    while common < from_c.len() && common < to_c.len() && from_c[common] == to_c[common] {
        common += 1;
    }
    let mut parts: Vec<String> = Vec::new();
    for c in &from_c[common..] {
        if matches!(c, Component::Normal(_)) {
            parts.push("..".to_string());
        }
    }
    for c in &to_c[common..] {
        parts.push(c.as_os_str().to_string_lossy().to_string());
    }
    if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    }
}

fn write_lock(plan: &Plan) -> PResult<()> {
    let mut out = String::new();
    out.push_str("# Generated by qorxc. Do not edit by hand.\n");
    out.push_str("version = 1\n\n");
    out.push_str("[[package]]\n");
    out.push_str(&format!("name = \"{}\"\n", plan.manifest.name));
    out.push_str(&format!("version = \"{}\"\n", plan.manifest.version));
    out.push_str("source = \"root\"\n");
    out.push_str("path = \".\"\n");
    for d in &plan.deps {
        let rel = relative_path(&plan.root, &d.root);
        out.push_str("\n[[package]]\n");
        out.push_str(&format!("name = \"{}\"\n", d.name));
        out.push_str(&format!("version = \"{}\"\n", d.version));
        out.push_str("source = \"path\"\n");
        out.push_str(&format!("path = \"{}\"\n", rel.replace('\\', "/")));
        let _ = &d.manifest;
        let _ = &d.raw_path;
    }
    let lock_path = plan.root.join("qorx.lock");
    let old = std::fs::read_to_string(&lock_path).unwrap_or_default();
    if old != out {
        std::fs::write(&lock_path, out).map_err(|e| {
            PkgError::with_help(
                format!("cannot write `{}`: {}", lock_path.display(), e),
                "check write permissions for the package directory",
            )
        })?;
    }
    Ok(())
}

fn pkg_roots_env(plan: &Plan) -> String {
    let mut out = String::new();
    let root_src = plan.root.join("src");
    out.push_str(&plan.manifest.name);
    out.push('\t');
    out.push_str(&root_src.to_string_lossy());
    out.push('\n');
    for d in &plan.deps {
        let src = d.root.join("src");
        out.push_str(&d.name);
        out.push('\t');
        out.push_str(&src.to_string_lossy());
        out.push('\n');
    }
    out
}

fn current_exe() -> PResult<PathBuf> {
    std::env::current_exe().map_err(|e| PkgError::new(format!("cannot find qorxc executable: {}", e)))
}

fn build_plan(args: &[String]) -> PResult<(Plan, PathBuf, bool)> {
    let mut release = false;
    let mut manifest_arg = None::<String>;
    let mut target = None::<String>;
    let mut strip = false;
    let mut obf_paths = false;
    let mut obf_strings = false;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--release" => release = true,
            "-s" | "--strip" => strip = true,
            "--obf-paths" => obf_paths = true,
            "--obf-strings" => obf_strings = true,
            "--obfuscate" => { obf_paths = true; obf_strings = true; strip = true; },
            "--manifest-path" => {
                i += 1;
                if i >= args.len() {
                    return Err(PkgError::with_help(
                        "missing value for `--manifest-path`",
                        "usage: qorxc build [--release] [--manifest-path <file>]",
                    ));
                }
                manifest_arg = Some(args[i].clone());
            }
            "--target" => {
                i += 1;
                if i >= args.len() {
                    return Err(PkgError::with_help(
                        "missing value for `--target`",
                        "usage: qorxc build [--release] [--target <triple>] [--manifest-path <file>]",
                    ));
                }
                target = Some(args[i].clone());
            }
            other => {
                return Err(PkgError::with_help(
                    format!("unknown package build option `{}`", other),
                    "usage: qorxc build [--release] [--strip] [--obf-paths] [--obf-strings] [--obfuscate] [--target <triple>] [--manifest-path <file>]",
                ));
            }
        }
        i += 1;
    }
    let plan = resolve_plan(manifest_arg.as_deref())?;
    write_lock(&plan)?;
    let entry = plan.root.join(&plan.manifest.main);
    if !entry.exists() {
        return Err(PkgError::with_help(
            format!("package entry `{}` not found", entry.display()),
            format!("create it, or set `main = \"...\"` in `{}`", plan.manifest_path.display()),
        ));
    }
    let build_dir = plan.root.join("build");
    std::fs::create_dir_all(&build_dir).map_err(|e| {
        PkgError::with_help(
            format!("cannot create `{}`: {}", build_dir.display(), e),
            "check write permissions for the package directory",
        )
    })?;
    let mut out = build_dir.join(&plan.manifest.name);
    if let Some(t) = &target {
        if t.contains("windows") || t == "win64" {
            out.set_extension("exe");
        }
    }
    let mut cmd = Command::new(current_exe()?);
    cmd.arg(&entry).arg("-o").arg(&out);
    if release { cmd.arg("--release"); }
    if strip { cmd.arg("--strip"); }
    if obf_paths { cmd.arg("--obf-paths"); }
    if obf_strings { cmd.arg("--obf-strings"); }
    if let Some(t) = &target { cmd.arg("--target").arg(t); }
    cmd.env("QORX_PKG_ROOTS", pkg_roots_env(&plan));
    let status = cmd.status().map_err(|e| PkgError::new(format!("failed to run qorxc: {}", e)))?;
    if !status.success() {
        return Err(PkgError::new("package build failed"));
    }
    Ok((plan, out, release))
}

fn sanitize_pkg_name(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            out.push(c);
        } else if c == ' ' {
            out.push('-');
        }
    }
    if out.is_empty() {
        "app".to_string()
    } else {
        out
    }
}

fn init_at(dir: &Path) -> PResult<()> {
    let manifest = dir.join("qorx.toml");
    if manifest.exists() {
        return Err(PkgError::with_help(
            format!("`{}` already exists", manifest.display()),
            "edit the existing package manifest instead",
        ));
    }
    let dir_for_name = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let name = sanitize_pkg_name(
        dir_for_name
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("app"),
    );
    let src_dir = dir.join("src");
    std::fs::create_dir_all(&src_dir).map_err(|e| {
        PkgError::new(format!("cannot create `{}`: {}", src_dir.display(), e))
    })?;
    let toml = format!(
        "[package]\nname = \"{}\"\nversion = \"0.1.0\"\nmain = \"src/main.qrx\"\n\n[dependencies]\n",
        name
    );
    std::fs::write(&manifest, toml)
        .map_err(|e| PkgError::new(format!("cannot write `{}`: {}", manifest.display(), e)))?;
    let main_qrx = format!(
        "fn main() -> i32 {{\n    println \"Hello from {}!\"\n    return 0\n}}\n",
        name
    );
    let main_path = src_dir.join("main.qrx");
    std::fs::write(&main_path, main_qrx)
        .map_err(|e| PkgError::new(format!("cannot write `{}`: {}", main_path.display(), e)))?;
    let gitignore = dir.join(".gitignore");
    if !gitignore.exists() {
        let _ = std::fs::write(&gitignore, "build/\n");
    }
    println!("created package `{}` in {}", name, dir.display());
    Ok(())
}

pub fn cmd_new(args: &[String]) {
    if args.len() != 1 || args[0].starts_with('-') {
        pkg_fail(PkgError::with_help(
            "`qorxc new` expects a directory name",
            "usage: qorxc new <name>",
        ));
    }
    let dir = PathBuf::from(&args[0]);
    if dir.exists() && std::fs::read_dir(&dir).map(|mut it| it.next().is_some()).unwrap_or(false) {
        pkg_fail(PkgError::with_help(
            format!("directory `{}` already exists and is not empty", dir.display()),
            "choose a new directory name or use `qorxc init` inside an existing package",
        ));
    }
    if let Err(e) = std::fs::create_dir_all(&dir) {
        pkg_fail(PkgError::new(format!("cannot create `{}`: {}", dir.display(), e)));
    }
    if let Err(e) = init_at(&dir) {
        pkg_fail(e);
    }
}

pub fn cmd_init(args: &[String]) {
    if args.len() > 1 || args.first().map_or(false, |a| a.starts_with('-')) {
        pkg_fail(PkgError::with_help(
            "`qorxc init` expects at most one directory",
            "usage: qorxc init [dir]",
        ));
    }
    let dir = args.first().map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    if let Err(e) = init_at(&dir) {
        pkg_fail(e);
    }
}

pub fn cmd_build(args: &[String]) {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("usage: qorxc build [--release] [--strip] [--obf-paths] [--obf-strings] [--obfuscate] [--target <triple>] [--manifest-path <file>]");
        return;
    }
    match build_plan(args) {
        Ok((plan, out, _)) => {
            println!("built {} -> {}", plan.manifest.name, out.display());
        }
        Err(e) => pkg_fail(e),
    }
}

pub fn cmd_run(args: &[String]) {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("usage: qorxc run [--release] [--strip] [--obf-paths] [--obf-strings] [--obfuscate] [--manifest-path <file>] [--target <triple>] [-- <program args...>]");
        return;
    }
    let mut build_args: Vec<String> = Vec::new();
    let mut prog_args: Vec<String> = Vec::new();
    let mut i = 0usize;
    let mut passthrough = false;
    while i < args.len() {
        let a = args[i].as_str();
        if passthrough {
            prog_args.push(args[i].clone());
            i += 1;
            continue;
        }
        match a {
            "--" => { passthrough = true; }
            "--release" | "-s" | "--strip" | "--obf-paths" | "--obf-strings" | "--obfuscate" => build_args.push(args[i].clone()),
            "--manifest-path" | "--target" => {
                if i + 1 >= args.len() {
                    pkg_fail(PkgError::with_help(
                        format!("missing value for `{}`", a),
                        "usage: qorxc run [--release] [--strip] [--obf-paths] [--obf-strings] [--obfuscate] [--manifest-path <file>] [--target <triple>] [-- <program args...>]",
                    ));
                }
                build_args.push(args[i].clone());
                build_args.push(args[i + 1].clone());
                i += 1;
            }
            _ => {
                prog_args.push(args[i].clone());
            }
        }
        i += 1;
    }
    match build_plan(&build_args) {
        Ok((_plan, out, _)) => {
            if !out.exists() {
                pkg_fail(PkgError::new(format!("built binary `{}` not found", out.display())));
            }
            let status = Command::new(&out)
                .args(&prog_args)
                .status()
                .map_err(|e| PkgError::new(format!("cannot run `{}`: {}", out.display(), e)));
            match status {
                Ok(st) => exit(st.code().unwrap_or(1)),
                Err(e) => pkg_fail(e),
            }
        }
        Err(e) => pkg_fail(e),
    }
}

fn pkg_fail(e: PkgError) -> ! {
    let color = crate::diag::colors_enabled_stderr();
    if color {
        eprintln!("\x1b[1;91mError:\x1b[0m {}", e.msg);
    } else {
        eprintln!("Error: {}", e.msg);
    }
    if let Some(h) = e.help {
        if color {
            eprintln!("  \x1b[1;36m= help:\x1b[0m {}", h);
        } else {
            eprintln!("  = help: {}", h);
        }
    }
    exit(1)
}

// Read package roots passed by `qorxc build/run` to the compiler process.
pub fn package_roots_from_env() -> Vec<(String, PathBuf)> {
    let Some(raw) = std::env::var_os("QORX_PKG_ROOTS") else {
        return Vec::new();
    };
    let raw = raw.to_string_lossy();
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for line in raw.lines() {
        if let Some((name, path)) = line.split_once('\t') {
            if !name.is_empty() && seen.insert(name.to_string()) {
                out.push((name.to_string(), PathBuf::from(path)));
            }
        }
    }
    out
}
