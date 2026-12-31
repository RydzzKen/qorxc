use std::borrow::Cow;
use std::io::Read;
use std::time::{SystemTime, UNIX_EPOCH};

/// Compile-time path obfuscator for `--obf-paths`.
///
/// Each path is hashed together with a random per-compilation seed into an
/// 8-character hex ID. The same path maps to the same ID within one
/// compilation, while separate compilations use different IDs.
pub struct PathObf {
    enabled: bool,
    seed: u64,
}

impl PathObf {
    pub fn new(enabled: bool) -> Self {
        let seed = if enabled { random_seed() } else { 0 };
        PathObf { enabled, seed }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    fn id_for(&self, path: &str) -> String {
        let canon = std::fs::canonicalize(path).ok();
        let key: Cow<'_, str> = match canon {
            Some(p) => Cow::Owned(p.to_string_lossy().into_owned()),
            None => Cow::Borrowed(path),
        };
        let h = hash_bytes(self.seed, key.as_bytes());
        format!("{:08x}", (h ^ (h >> 32)) as u32)
    }

    pub fn disp(&self, path: &str) -> String {
        if self.enabled {
            self.id_for(path)
        } else {
            path.to_string()
        }
    }
}

fn hash_bytes(seed: u64, bytes: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64 ^ seed;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51afd7ed558ccd);
    h ^= h >> 33;
    h
}

fn random_seed() -> u64 {
    let mut buf = [0u8; 8];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        if f.read_exact(&mut buf).is_ok() {
            let v = u64::from_le_bytes(buf);
            if v != 0 {
                return v;
            }
        }
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9e3779b97f4a7c15);
    nanos ^ ((std::process::id() as u64) << 32).wrapping_add(0x9e3779b97f4a7c15)
}
