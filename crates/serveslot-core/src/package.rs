//! `.slot` packages: one file carrying a plugin for every architecture.
//!
//! Format (docs/PACKAGE.md): an uncompressed ustar archive with
//! `slot.toml`, `bin/<arch>/<exec>` per architecture (detected from the ELF
//! header; `any` for scripts), optional `data/<path>` files, and last
//! `SHA256SUMS` listing every other member, then optionally `SIGNATURE`
//! (Ed25519 over SHA256SUMS, see [`crate::sign`]). Readers accept regular files
//! only, reject unsafe paths and oversized members, and verify every sum.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use crate::manifest::{self, Manifest};
use crate::sha256::{self, Sha256};
use crate::sign::{self, Signer, Trust, SIGNATURE};

pub const SUMS: &str = "SHA256SUMS";
/// Largest member accepted (a plugin binary or data file).
pub const MAX_MEMBER: u64 = 64 << 20;
/// Largest package accepted, all members together.
pub const MAX_TOTAL: u64 = 256 << 20;
pub const MAX_MEMBERS: usize = 4096;
const MAX_NAME: usize = 100;
/// Largest slot.toml, SHA256SUMS and SIGNATURE (faz-8/06a): text members
/// that are parsed whole.
pub const MAX_MANIFEST: u64 = 64 << 10;
pub const MAX_SUMS: u64 = 1 << 20;
const MAX_SIGNATURE: u64 = 64 << 10;
const BLOCK: usize = 512;

/// Architectures a package can carry, as named in `bin/<arch>/`.
pub const ARCHES: [&str; 5] = ["aarch64", "armv7", "x86_64", "i686", "any"];

/// The architecture this runtime was built for.
pub fn native_arch() -> &'static str {
    if cfg!(target_arch = "x86_64") {
        "x86_64"
    } else if cfg!(target_arch = "x86") {
        "i686"
    } else if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else {
        "armv7"
    }
}

/// Architectures this runtime's kernel can usually run, best first: native,
/// then the 32-bit compat ABI, then scripts.
pub fn runnable_arches() -> Vec<&'static str> {
    let mut v = vec![native_arch()];
    match native_arch() {
        "x86_64" => v.push("i686"),
        "aarch64" => v.push("armv7"),
        _ => {}
    }
    v.push("any");
    v
}

/// Architecture of an executable from its first bytes: an ELF header
/// gives the machine; anything else (a script) is `any`.
pub fn detect_arch(head: &[u8]) -> Result<&'static str, String> {
    if head.get(..4) != Some(b"\x7fELF") {
        return Ok("any");
    }
    let (Some(&class), Some(&data)) = (head.get(4), head.get(5)) else {
        return Err("truncated ELF header".into());
    };
    if data != 1 {
        return Err("big-endian ELF is not supported".into());
    }
    let machine = head
        .get(18..20)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .ok_or("truncated ELF header")?;
    match (class, machine) {
        (2, 0x3E) => Ok("x86_64"),
        (1, 0x03) => Ok("i686"),
        (2, 0xB7) => Ok("aarch64"),
        (1, 0x28) => Ok("armv7"),
        _ => Err(format!(
            "unsupported ELF (class {class}, machine {machine:#x})"
        )),
    }
}

/// Checks a member path: relative, plain components, short enough.
fn check_path(name: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > MAX_NAME {
        return Err(format!("bad member name length: {name:?}"));
    }
    // Split by hand: Path::components() silently drops "." and empty
    // parts ("a/./b", "a//b"), which must be refused, not normalised.
    let plain = name.split('/').all(portable_component);
    if !plain {
        return Err(format!("unsafe member path: {name:?}"));
    }
    Ok(())
}

/// A file name that is plain on every platform (faz-8/06b): no `.`/`..`,
/// no separator or drive colon (on Windows `C:x` joined to a folder
/// replaces it), no other character Windows refuses or reinterprets, no
/// trailing dot or space, no device name (CON, NUL, COM1, ...).
fn portable_component(c: &str) -> bool {
    const DEVICES: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let stem = c.split('.').next().unwrap_or(c).trim_end();
    !c.is_empty()
        && c != "."
        && c != ".."
        && !c.ends_with(['.', ' '])
        && !c.chars().any(|ch| {
            ch.is_control() || matches!(ch, '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
        && !DEVICES.iter().any(|d| stem.eq_ignore_ascii_case(d))
}

// ---- ustar ------------------------------------------------------------

fn octal(field: &mut [u8], v: u64) {
    let s = format!("{v:0w$o}", w = field.len() - 1);
    field[..s.len()].copy_from_slice(s.as_bytes());
    field[s.len()] = 0;
}

fn header(name: &str, size: u64, mode: u32) -> [u8; BLOCK] {
    let mut h = [0u8; BLOCK];
    h[..name.len()].copy_from_slice(name.as_bytes());
    octal(&mut h[100..108], u64::from(mode));
    octal(&mut h[108..116], 0);
    octal(&mut h[116..124], 0);
    octal(&mut h[124..136], size);
    octal(&mut h[136..148], 0); // mtime 0: reproducible packages
    h[156] = b'0';
    h[257..263].copy_from_slice(b"ustar\0");
    h[263..265].copy_from_slice(b"00");
    h[148..156].copy_from_slice(b"        ");
    let sum: u32 = h.iter().map(|&b| u32::from(b)).sum();
    let s = format!("{sum:06o}\0 ");
    h[148..156].copy_from_slice(s.as_bytes());
    h
}

fn parse_octal(field: &[u8]) -> Option<u64> {
    let s = std::str::from_utf8(field).ok()?;
    let s = s.trim_matches(|c| c == '\0' || c == ' ');
    if s.is_empty() {
        return Some(0);
    }
    u64::from_str_radix(s, 8).ok()
}

/// One archive member header, validated.
struct Member {
    name: String,
    size: u64,
}

fn read_header(h: &[u8; BLOCK]) -> Result<Option<Member>, String> {
    if h.iter().all(|&b| b == 0) {
        return Ok(None);
    }
    let want = parse_octal(&h[148..156]).ok_or("bad header checksum field")?;
    let sum: u64 = h
        .iter()
        .enumerate()
        .map(|(i, &b)| {
            if (148..156).contains(&i) {
                32
            } else {
                u64::from(b)
            }
        })
        .sum();
    if sum != want {
        return Err("header checksum mismatch".into());
    }
    if h[257..262] != *b"ustar" {
        return Err("not a ustar archive".into());
    }
    if !matches!(h[156], b'0' | 0) {
        return Err(format!(
            "member type {:?} not allowed (regular files only)",
            h[156] as char
        ));
    }
    if h[345..500].iter().any(|&b| b != 0) {
        return Err("long names (ustar prefix) are not allowed".into());
    }
    let end = h[..100].iter().position(|&b| b == 0).unwrap_or(100);
    let name = std::str::from_utf8(&h[..end])
        .map_err(|_| "member name is not UTF-8")?
        .to_string();
    check_path(&name)?;
    let size = parse_octal(&h[124..136]).ok_or("bad size field")?;
    if size > MAX_MEMBER {
        return Err(format!("{name}: {size} bytes exceeds {MAX_MEMBER}"));
    }
    Ok(Some(Member { name, size }))
}

/// Writes members in order; `finish` appends the end-of-archive blocks.
struct TarWriter<W: Write> {
    w: W,
}

impl<W: Write> TarWriter<W> {
    fn add(&mut self, name: &str, data: &[u8], mode: u32) -> io::Result<()> {
        check_path(name).map_err(io::Error::other)?;
        self.w.write_all(&header(name, data.len() as u64, mode))?;
        self.w.write_all(data)?;
        let pad = (BLOCK - data.len() % BLOCK) % BLOCK;
        self.w.write_all(&[0u8; BLOCK][..pad])
    }

    fn finish(mut self) -> io::Result<W> {
        self.w.write_all(&[0u8; 2 * BLOCK])?;
        self.w.flush()?;
        Ok(self.w)
    }
}

/// Reads every member, handing (name, data) to `f`; checks limits, unique
/// names and that SHA256SUMS comes last and matches, optionally followed by
/// one SIGNATURE member. Returns the sums text and the signature text.
fn read_all(
    r: &mut impl Read,
    mut f: impl FnMut(&str, &[u8]) -> Result<(), String>,
) -> Result<(String, Option<String>), String> {
    let mut sums: BTreeMap<String, String> = BTreeMap::new();
    let mut sums_text: Option<String> = None;
    let mut sig_text: Option<String> = None;
    let mut total = 0u64;
    let mut block = [0u8; BLOCK];
    loop {
        r.read_exact(&mut block)
            .map_err(|e| format!("truncated archive: {e}"))?;
        let Some(m) = read_header(&block)? else { break };
        if sig_text.is_some() || (sums_text.is_some() && m.name != SIGNATURE) {
            return Err(format!("{}: member after {SUMS}", m.name));
        }
        if sums.len() >= MAX_MEMBERS {
            return Err("too many members".into());
        }
        let text_limit = match m.name.as_str() {
            "slot.toml" => MAX_MANIFEST,
            SUMS => MAX_SUMS,
            SIGNATURE => MAX_SIGNATURE,
            _ => MAX_MEMBER,
        };
        if m.size > text_limit {
            return Err(format!("{}: {} bytes exceeds {text_limit}", m.name, m.size));
        }
        total += m.size;
        if total > MAX_TOTAL {
            return Err(format!("package exceeds {MAX_TOTAL} bytes"));
        }
        // Grows as bytes arrive: a header claiming a large size on a short
        // input does not allocate that size up front (faz-5/04).
        let mut data = Vec::new();
        r.by_ref()
            .take(m.size)
            .read_to_end(&mut data)
            .map_err(|e| format!("{}: {e}", m.name))?;
        if data.len() as u64 != m.size {
            return Err(format!("{}: truncated", m.name));
        }
        let pad = (BLOCK - data.len() % BLOCK) % BLOCK;
        r.read_exact(&mut block[..pad])
            .map_err(|e| format!("truncated archive: {e}"))?;
        if m.name == SIGNATURE {
            if sums_text.is_none() {
                return Err(format!("{SIGNATURE} before {SUMS}"));
            }
            sig_text = Some(String::from_utf8(data).map_err(|_| "SIGNATURE is not UTF-8")?);
            continue;
        }
        if m.name == SUMS {
            sums_text = Some(String::from_utf8(data).map_err(|_| "SHA256SUMS is not UTF-8")?);
            continue;
        }
        let mut h = Sha256::default();
        h.update(&data);
        if sums
            .insert(m.name.clone(), sha256::hex(&h.finish()))
            .is_some()
        {
            return Err(format!("{}: duplicate member", m.name));
        }
        f(&m.name, &data)?;
    }
    let text = sums_text.ok_or(format!("{SUMS} missing"))?;
    let mut listed = BTreeMap::new();
    for line in text.lines() {
        let (hash, name) = line
            .split_once("  ")
            .ok_or(format!("bad {SUMS} line: {line:?}"))?;
        if listed.insert(name.to_string(), hash.to_string()).is_some() {
            return Err(format!("{SUMS}: {name} listed twice"));
        }
    }
    if listed != sums {
        let bad: std::collections::BTreeSet<&String> = sums
            .keys()
            .chain(listed.keys())
            .filter(|n| sums.get(*n) != listed.get(*n))
            .collect();
        return Err(format!("content does not match {SUMS}: {bad:?}"));
    }
    Ok((text, sig_text))
}

// ---- pack / inspect / extract ---------------------------------------

/// What a package holds.
#[derive(Debug)]
pub struct Package {
    pub manifest: Manifest,
    pub manifest_text: String,
    /// Architectures with a binary, in [`ARCHES`] order.
    pub arches: Vec<String>,
    /// Every member (sums excluded) with its size.
    pub members: Vec<(String, u64)>,
    /// The SHA256SUMS text (what a signature covers).
    pub sums: String,
    /// The SIGNATURE text, if the package is signed (not yet verified).
    pub signature: Option<String>,
}

fn exec_name(m: &Manifest) -> Result<&str, String> {
    let e = m.exec.as_str();
    if !portable_component(e) {
        return Err(format!(
            "exec {e:?}: a packaged plugin's exec must be a plain file name"
        ));
    }
    Ok(e)
}

/// Data files of a plugin folder: everything but slot.toml and the exec.
fn data_files(dir: &Path, exec: &str) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        let entries =
            fs::read_dir(dir.join(&rel)).map_err(|e| format!("{}: {e}", dir.display()))?;
        for e in entries {
            let e = e.map_err(|e| e.to_string())?;
            let r = rel.join(e.file_name());
            let t = e.file_type().map_err(|e| e.to_string())?;
            if t.is_dir() {
                stack.push(r);
            } else if t.is_file() {
                if r != Path::new("slot.toml") && r != Path::new(exec) {
                    out.push(r);
                }
            } else {
                return Err(format!(
                    "{}: only regular files can be packaged",
                    r.display()
                ));
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Packs the plugin folder `dir` (slot.toml + data files) with one binary
/// per architecture into `out`. Without `bins`, `dir/<exec>` is used.
/// With `signer`, a SIGNATURE member over SHA256SUMS is appended.
pub fn pack(
    dir: &Path,
    bins: &[PathBuf],
    out: &Path,
    signer: Option<&Signer>,
) -> Result<Package, String> {
    let mpath = dir.join("slot.toml");
    let text = fs::read_to_string(&mpath).map_err(|e| format!("{}: {e}", mpath.display()))?;
    let m = manifest::parse(&mpath, &text).map_err(|d| d.to_string())?;
    let exec = exec_name(&m)?.to_string();
    let bins: Vec<PathBuf> = if bins.is_empty() {
        vec![dir.join(&exec)]
    } else {
        bins.to_vec()
    };
    let mut by_arch: BTreeMap<usize, (Vec<u8>, &'static str)> = BTreeMap::new();
    for b in &bins {
        let data = fs::read(b).map_err(|e| format!("{}: {e}", b.display()))?;
        let arch = detect_arch(&data).map_err(|e| format!("{}: {e}", b.display()))?;
        let rank = ARCHES.iter().position(|a| *a == arch).expect("known arch");
        if by_arch.insert(rank, (data, arch)).is_some() {
            return Err(format!("two binaries for {arch}"));
        }
    }
    let (tmp, file) = crate::osutil::create_temp_beside(out, 0o644)
        .map_err(|e| format!("{}: {e}", out.display()))?;
    let res = write_package(file, &text, &by_arch, dir, &exec, signer);
    let written = match res {
        Ok(w) => w,
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
    };
    crate::osutil::rename(&tmp, out).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })?;
    let (sums_text, signature, members) = written;
    Ok(Package {
        manifest: m,
        manifest_text: text,
        arches: by_arch.values().map(|(_, a)| a.to_string()).collect(),
        members,
        sums: sums_text,
        signature,
    })
}

/// Sums text, signature and members of a package written into `file`.
type Written = (String, Option<String>, Vec<(String, u64)>);

/// Writes the package members into `file` and syncs it.
fn write_package(
    file: File,
    text: &str,
    by_arch: &BTreeMap<usize, (Vec<u8>, &'static str)>,
    dir: &Path,
    exec: &str,
    signer: Option<&Signer>,
) -> Result<Written, String> {
    let mut w = TarWriter {
        w: io::BufWriter::new(file),
    };
    let mut sums = BTreeMap::new();
    let mut members = Vec::new();
    let mut add = |w: &mut TarWriter<_>, name: String, data: &[u8], mode| -> Result<(), String> {
        w.add(&name, data, mode).map_err(|e| e.to_string())?;
        sums.insert(name.clone(), sha256::hex(&sha256::digest(data)));
        members.push((name, data.len() as u64));
        Ok(())
    };
    add(&mut w, "slot.toml".into(), text.as_bytes(), 0o644)?;
    for (data, arch) in by_arch.values() {
        add(&mut w, format!("bin/{arch}/{exec}"), data, 0o755)?;
    }
    for rel in data_files(dir, exec)? {
        let data = fs::read(dir.join(&rel)).map_err(|e| e.to_string())?;
        // Member names always use '/', whatever this system's separator.
        let parts: Option<Vec<&str>> = rel.components().map(|c| c.as_os_str().to_str()).collect();
        let name = format!("data/{}", parts.ok_or("non-UTF-8 file name")?.join("/"));
        add(&mut w, name, &data, 0o644)?;
    }
    let sums_text: String = sums.iter().map(|(n, h)| format!("{h}  {n}\n")).collect();
    w.add(SUMS, sums_text.as_bytes(), 0o644)
        .map_err(|e| e.to_string())?;
    let signature = signer.map(|s| s.sign(&sums_text));
    if let Some(sig) = &signature {
        w.add(SIGNATURE, sig.as_bytes(), 0o644)
            .map_err(|e| e.to_string())?;
    }
    let f = w.finish().map_err(|e| e.to_string())?;
    f.into_inner()
        .map_err(|e| e.to_string())?
        .sync_all()
        .map_err(|e| e.to_string())?;
    Ok((sums_text, signature, members))
}

/// Reads and verifies a package without writing anything.
pub fn inspect(path: &Path) -> Result<Package, String> {
    inspect_reader(io::BufReader::new(
        File::open(path).map_err(|e| format!("{}: {e}", path.display()))?,
    ))
}

/// [`inspect`] from any reader (the package bytes).
pub fn inspect_reader(mut r: impl Read) -> Result<Package, String> {
    let mut text = None;
    let mut members = Vec::new();
    let (sums, signature) = read_all(&mut r, |name, data| {
        if name == "slot.toml" {
            text = Some(String::from_utf8(data.to_vec()).map_err(|_| "slot.toml is not UTF-8")?);
        }
        members.push((name.to_string(), data.len() as u64));
        Ok(())
    })?;
    finish(text, members, sums, signature)
}

fn finish(
    text: Option<String>,
    members: Vec<(String, u64)>,
    sums: String,
    signature: Option<String>,
) -> Result<Package, String> {
    let text = text.ok_or("slot.toml missing")?;
    let m = manifest::parse(Path::new("slot.toml"), &text).map_err(|d| d.to_string())?;
    let exec = exec_name(&m)?;
    let mut arches = Vec::new();
    for a in ARCHES {
        if members.iter().any(|(n, _)| *n == format!("bin/{a}/{exec}")) {
            arches.push(a.to_string());
        }
    }
    for (n, _) in &members {
        let ok = n == "slot.toml"
            || n.starts_with("data/")
            || ARCHES.iter().any(|a| *n == format!("bin/{a}/{exec}"));
        if !ok {
            return Err(format!("{n}: unexpected member"));
        }
    }
    if arches.is_empty() {
        return Err(format!("no binary for exec {exec:?}"));
    }
    Ok(Package {
        manifest: m,
        manifest_text: text,
        arches,
        members,
        sums,
        signature,
    })
}

/// Extracts into `dest` (must not exist): slot.toml, the binary for `arch`
/// (default: the best of [`runnable_arches`]) as `<exec>`, and data files.
/// Everything is verified, the signature against `trust` before anything
/// is written; on any error `dest` is removed. Returns the package, the
/// chosen architecture and who signed it.
pub fn extract(
    path: &Path,
    dest: &Path,
    arch: Option<&str>,
    trust: &Trust,
) -> Result<(Package, String, String), String> {
    let pkg = inspect(path)?;
    let signer = sign::verify(
        &pkg.sums,
        pkg.signature.as_deref(),
        trust,
        &pkg.manifest.name,
    )?;
    let chosen = match arch {
        Some(a) if pkg.arches.iter().any(|x| x == a) => a.to_string(),
        Some(a) => return Err(format!("package has no {a} binary (has {:?})", pkg.arches)),
        None => runnable_arches()
            .into_iter()
            .find(|a| pkg.arches.iter().any(|x| x == a))
            .ok_or(format!(
                "no binary this machine runs ({}); package has {:?}",
                native_arch(),
                pkg.arches
            ))?
            .to_string(),
    };
    unpack(path, dest, &pkg, &chosen)?;
    Ok((pkg, chosen, signer))
}

/// Creates `dest` and unpacks `path` into it, checking every member
/// against `pkg`'s sums; removes `dest` on failure.
fn unpack(path: &Path, dest: &Path, pkg: &Package, arch: &str) -> Result<(), String> {
    fs::create_dir(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let res = extract_into(path, dest, pkg, arch);
    if res.is_err() {
        let _ = fs::remove_dir_all(dest);
    }
    res
}

/// Test hook (faz-8/06e P6): unpacks `path` against the sums of `pkg`, an
/// earlier [`inspect`] (of possibly another file), for this machine's
/// architecture.
#[doc(hidden)]
pub fn extract_checked(path: &Path, dest: &Path, pkg: &Package) -> Result<(), String> {
    let arch = runnable_arches()
        .into_iter()
        .find(|a| pkg.arches.iter().any(|x| x == a))
        .ok_or("no runnable architecture")?;
    unpack(path, dest, pkg, arch)
}

fn extract_into(path: &Path, dest: &Path, pkg: &Package, arch: &str) -> Result<(), String> {
    let exec = exec_name(&pkg.manifest)?.to_string();
    let bin = format!("bin/{arch}/{exec}");
    let mut r = io::BufReader::new(File::open(path).map_err(|e| e.to_string())?);
    // The signed sums of the first read: every member is checked against
    // them before a byte of it is written (faz-8/06e P6); the file may have
    // changed since `inspect`.
    let signed: BTreeMap<&str, &str> = pkg
        .sums
        .lines()
        .filter_map(|l| l.split_once("  ").map(|(h, n)| (n, h)))
        .collect();
    // Second read: read_all verifies the sums again, and the result must
    // equal the first read.
    let read = read_all(&mut r, |name, data| {
        let mut h = Sha256::default();
        h.update(data);
        if signed.get(name).copied() != Some(sha256::hex(&h.finish()).as_str()) {
            return Err(format!(
                "{name}: not as signed (package changed while being extracted)"
            ));
        }
        let (rel, mode) = if name == "slot.toml" {
            (name.to_string(), 0o644)
        } else if name == bin {
            (exec.clone(), 0o755)
        } else if let Some(d) = name.strip_prefix("data/") {
            // data/arch/<arch>/...: files for one architecture (bundled
            // libraries of an imported image); the others are not unpacked.
            let for_arch = d.strip_prefix("arch/").and_then(|r| r.split('/').next());
            if for_arch.is_some_and(|a| a != arch && ARCHES.contains(&a)) {
                return Ok(());
            }
            (d.to_string(), 0o644)
        } else {
            return Ok(()); // another architecture
        };
        check_path(&rel)?;
        let target = dest.join(&rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        // create_new: never follows or overwrites anything already there.
        let mut f = crate::osutil::create_new(&target, mode)
            .map_err(|e| format!("{}: {e}", target.display()))?;
        f.write_all(data).map_err(|e| e.to_string())?;
        crate::osutil::set_mode(&f, mode).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())
    })?;
    if read.0 != pkg.sums || read.1 != pkg.signature {
        return Err("package changed while being extracted".into());
    }
    Ok(())
}

/// Human-readable summary for `serveslotd inspect`.
pub fn describe(p: &Package) -> String {
    let mut s = format!(
        "{} {}\n  arches   {}\n",
        p.manifest.name,
        p.manifest.version,
        p.arches.join(" ")
    );
    s += "  signed   ";
    match p
        .signature
        .as_deref()
        .map(|t| sign::check_lines(&p.sums, t))
    {
        None => s += "no\n",
        Some(Err(e)) => s += &format!("broken: {e}\n"),
        Some(Ok(lines)) => {
            let ids: Vec<String> = lines
                .iter()
                .map(|l| {
                    let id = sign::key_id(&l.key);
                    if l.valid {
                        id
                    } else {
                        format!("{id} (INVALID)")
                    }
                })
                .collect();
            s += &format!("{}\n", ids.join(" "));
        }
    }
    for (n, size) in &p.members {
        s += &format!("  {size:>10}  {n}\n");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn elf(class: u8, machine: u16) -> Vec<u8> {
        let mut h = vec![0u8; 64];
        h[..4].copy_from_slice(b"\x7fELF");
        h[4] = class;
        h[5] = 1;
        h[18..20].copy_from_slice(&machine.to_le_bytes());
        h.extend_from_slice(&[class; 100]);
        h
    }

    #[test]
    fn detects_architectures() {
        assert_eq!(detect_arch(&elf(2, 0x3E)).unwrap(), "x86_64");
        assert_eq!(detect_arch(&elf(1, 0x03)).unwrap(), "i686");
        assert_eq!(detect_arch(&elf(2, 0xB7)).unwrap(), "aarch64");
        assert_eq!(detect_arch(&elf(1, 0x28)).unwrap(), "armv7");
        assert_eq!(detect_arch(b"#!/bin/sh\n").unwrap(), "any");
        assert!(detect_arch(&elf(2, 0x08)).is_err());
        assert!(detect_arch(b"\x7fELF").is_err());
    }

    #[test]
    fn rejects_unsafe_paths() {
        for bad in [
            "",
            "/etc/passwd",
            "../x",
            "a/../b",
            "a/./b",
            "a//b",
            "a\\b",
            "data/C:/Windows/x",
            "data/C:x",
            "data/con.txt",
            "data/x.",
            "data/x ",
            "data/a|b",
        ] {
            assert!(check_path(bad).is_err(), "{bad:?}");
        }
        check_path("data/sub/file.py").unwrap();
    }

    #[test]
    fn header_roundtrip() {
        let h = header("bin/x86_64/meter", 1234, 0o755);
        let m = read_header(&h).unwrap().unwrap();
        assert_eq!((m.name.as_str(), m.size), ("bin/x86_64/meter", 1234));
        let mut bad = h;
        bad[0] ^= 1;
        assert!(read_header(&bad).is_err());
    }

    #[test]
    fn runnable_arches_prefer_native() {
        let r = runnable_arches();
        assert_eq!(r[0], native_arch());
        assert_eq!(*r.last().unwrap(), "any");
    }

    pub(crate) fn sample(dir: &Path) -> Vec<PathBuf> {
        fs::create_dir_all(dir.join("lib")).unwrap();
        fs::write(
            dir.join("slot.toml"),
            "name = \"meter\"\nversion = \"1.2.0\"\nexec = \"meter\"\n",
        )
        .unwrap();
        fs::write(dir.join("lib/table.csv"), "a,b\n1,2\n").unwrap();
        let mut bins = Vec::new();
        for (arch, class, machine) in [
            ("x86_64", 2, 0x3E),
            ("i686", 1, 3),
            ("aarch64", 2, 0xB7),
            ("armv7", 1, 0x28),
        ] {
            let p = dir.with_extension(arch);
            fs::write(&p, elf(class, machine)).unwrap();
            bins.push(p);
        }
        bins
    }

    #[test]
    fn pack_inspect_extract_every_arch() {
        let d = std::env::temp_dir().join(format!("serveslot-pkg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let src = d.join("src");
        let bins = sample(&src);
        for a in ["x86_64", "aarch64"] {
            fs::create_dir_all(src.join("arch").join(a)).unwrap();
            fs::write(src.join("arch").join(a).join("lib.so"), a).unwrap();
        }
        let out = d.join("meter.slot");
        let p = pack(&src, &bins, &out, None).unwrap();
        assert_eq!(p.arches, ["aarch64", "armv7", "x86_64", "i686"]);
        let q = inspect(&out).unwrap();
        assert_eq!(q.sums, p.sums);
        assert_eq!(q.manifest.version, "1.2.0");
        for (i, a) in ["x86_64", "i686", "aarch64", "armv7"].iter().enumerate() {
            let dest = d.join(format!("x-{a}"));
            let (_, chosen, _) = extract(&out, &dest, Some(a), &Trust::AllowUnsigned).unwrap();
            assert_eq!(chosen, *a);
            assert_eq!(
                fs::read(dest.join("meter")).unwrap(),
                fs::read(&bins[i]).unwrap()
            );
            assert_eq!(
                fs::read_to_string(dest.join("lib/table.csv")).unwrap(),
                "a,b\n1,2\n"
            );
            // Only this architecture's arch/<arch>/ files.
            let mut have: Vec<String> = fs::read_dir(dest.join("arch"))
                .map(|r| {
                    r.flatten()
                        .map(|e| e.file_name().to_string_lossy().into_owned())
                        .collect()
                })
                .unwrap_or_default();
            have.sort();
            let want: Vec<String> = ["x86_64", "aarch64"]
                .iter()
                .filter(|x| *x == a)
                .map(|x| x.to_string())
                .collect();
            assert_eq!(have, want, "{a}");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = fs::metadata(dest.join("meter"))
                    .unwrap()
                    .permissions()
                    .mode();
                assert_eq!(mode & 0o777, 0o755);
            }
            let l = crate::manifest::Loaded {
                manifest: crate::manifest::parse(
                    &dest.join("slot.toml"),
                    &fs::read_to_string(dest.join("slot.toml")).unwrap(),
                )
                .unwrap(),
                file: dest.join("slot.toml"),
            };
            assert_eq!(l.exec_path(), dest.join("meter"));
        }
        // Auto choice: the native binary.
        let (_, chosen, _) = extract(&out, &d.join("auto"), None, &Trust::AllowUnsigned).unwrap();
        assert_eq!(chosen, native_arch());
        // Existing destination: refused, left alone.
        assert!(extract(&out, &d.join("auto"), None, &Trust::AllowUnsigned).is_err());
        assert!(d.join("auto/meter").exists());
        // Packing is reproducible.
        let out2 = d.join("again.slot");
        pack(&src, &bins, &out2, None).unwrap();
        assert_eq!(fs::read(&out).unwrap(), fs::read(&out2).unwrap());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn tampered_package_is_rejected() {
        let d = std::env::temp_dir().join(format!("serveslot-pkg-t-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let src = d.join("src");
        let bins = sample(&src);
        let out = d.join("m.slot");
        pack(&src, &bins, &out, None).unwrap();
        let good = fs::read(&out).unwrap();
        // Flip one byte inside the first binary's data (after two headers).
        let mut bad = good.clone();
        let at = good.windows(4).position(|w| w == b"\x7fELF").unwrap() + 30;
        bad[at] ^= 1;
        fs::write(&out, &bad).unwrap();
        let e = inspect(&out).unwrap_err();
        assert!(e.contains("does not match"), "{e}");
        assert!(extract(&out, &d.join("x"), None, &Trust::AllowUnsigned).is_err());
        assert!(!d.join("x").exists());
        let _ = fs::remove_dir_all(&d);
    }

    /// Every member of a package, in order, SHA256SUMS and SIGNATURE included.
    fn members_of(path: &Path) -> Vec<(String, Vec<u8>)> {
        let mut out = Vec::new();
        let mut r = io::BufReader::new(File::open(path).unwrap());
        let (sums, sig) = read_all(&mut r, |n, d| {
            out.push((n.to_string(), d.to_vec()));
            Ok(())
        })
        .unwrap();
        out.push((SUMS.into(), sums.into_bytes()));
        out.extend(sig.map(|s| (SIGNATURE.to_string(), s.into_bytes())));
        out
    }

    fn write_members(path: &Path, members: &[(String, Vec<u8>)]) {
        let mut w = TarWriter {
            w: File::create(path).unwrap(),
        };
        for (n, d) in members {
            w.add(n, d, 0o644).unwrap();
        }
        w.finish().unwrap();
    }

    #[test]
    fn signature_is_required_and_checked() {
        let d = std::env::temp_dir().join(format!("serveslot-pkg-s-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("trusted")).unwrap();
        fs::create_dir_all(d.join("other")).unwrap();
        let (key, _) = sign::keygen(&d.join("trusted/dev"), "dev").unwrap();
        let (other_key, _) = sign::keygen(&d.join("other/x"), "").unwrap();
        let signer = Signer::load(&key).unwrap();
        let trust = Trust::from_dir(&d.join("trusted")).unwrap();
        let src = d.join("src");
        let bins = sample(&src);
        let n = std::cell::Cell::new(0);
        let dest = || {
            n.set(n.get() + 1);
            d.join(format!("out{}", n.get()))
        };

        // Signed by a trusted key: unpacks; describe names the signer.
        let good = d.join("good.slot");
        let p = pack(&src, &bins, &good, Some(&signer)).unwrap();
        assert!(describe(&p).contains(&sign::key_id(&signer.public())));
        let (_, _, by) = extract(&good, &dest(), None, &trust).unwrap();
        assert_eq!(by, sign::key_id(&signer.public()));

        // Unsigned: refused unless explicitly allowed; nothing written.
        let unsigned = d.join("unsigned.slot");
        pack(&src, &bins, &unsigned, None).unwrap();
        let t = dest();
        let e = extract(&unsigned, &t, None, &trust).unwrap_err();
        assert!(e.contains("not signed"), "{e}");
        assert!(!t.exists());
        extract(&unsigned, &dest(), None, &Trust::AllowUnsigned).unwrap();

        // Signed by an untrusted key.
        let wrong = d.join("wrong.slot");
        pack(
            &src,
            &bins,
            &wrong,
            Some(&Signer::load(&other_key).unwrap()),
        )
        .unwrap();
        let e = extract(&wrong, &dest(), None, &trust).unwrap_err();
        assert!(e.contains("trusted"), "{e}");

        // Modified binary, sums left alone: the sums check catches it.
        let mut m = members_of(&good);
        m[1].1[40] ^= 1;
        let f = d.join("bin.slot");
        write_members(&f, &m);
        assert!(extract(&f, &dest(), None, &trust)
            .unwrap_err()
            .contains("does not match"));

        // Modified manifest with recomputed sums and the old signature: the
        // signature no longer matches.
        let mut src2 = fs::read_to_string(src.join("slot.toml")).unwrap();
        src2 = src2.replace("1.2.0", "6.6.6");
        fs::write(src.join("slot.toml"), src2).unwrap();
        let evil = d.join("evil.slot");
        pack(&src, &bins, &evil, None).unwrap();
        let mut m = members_of(&evil);
        m.push(members_of(&good).pop().unwrap());
        assert_eq!(m.last().unwrap().0, SIGNATURE);
        write_members(&evil, &m);
        let e = extract(&evil, &dest(), None, &trust).unwrap_err();
        assert!(e.contains("(invalid)"), "{e}");
        assert!(describe(&inspect(&evil).unwrap()).contains("INVALID"));

        // Layout: SIGNATURE only right after SHA256SUMS, at most once.
        let mut m = members_of(&good);
        let sig = m.pop().unwrap();
        m.insert(0, sig.clone());
        write_members(&f, &m);
        assert!(inspect(&f).is_err());
        let mut m = members_of(&good);
        m.push(sig);
        write_members(&f, &m);
        assert!(inspect(&f).unwrap_err().contains("after"));
        let _ = fs::remove_dir_all(&d);
    }
}
