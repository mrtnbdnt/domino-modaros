//! Writes a Windows `.res` file (icon + version information) for build scripts, so the exe gets
//! its icon in Explorer and its name, version and credit in Properties → Details.
//! MSVC `link.exe` accepts the `.res` file directly as an input, so no `rc.exe` is needed.

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;
const LANG_EN_US: u16 = 0x0409;

pub struct VersionInfo<'a> {
    pub version: &'a str,
    pub description: &'a str,
    pub product: &'a str,
    pub internal_name: &'a str,
    pub original_filename: &'a str,
    pub copyright: &'a str,
}

fn pad4(v: &mut Vec<u8>) {
    while v.len() % 4 != 0 {
        v.push(0);
    }
}

fn utf16z(s: &str) -> Vec<u8> {
    s.encode_utf16().chain(std::iter::once(0)).flat_map(|c| c.to_le_bytes()).collect()
}

/// One resource entry: header (ordinal type and name) followed by the data, padded to 4 bytes.
fn entry(out: &mut Vec<u8>, kind: u16, id: u16, flags: u16, data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&32u32.to_le_bytes()); // header size
    out.extend_from_slice(&[0xFF, 0xFF]);
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(&[0xFF, 0xFF]);
    out.extend_from_slice(&id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // data version
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&LANG_EN_US.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // version
    out.extend_from_slice(&0u32.to_le_bytes()); // characteristics
    out.extend_from_slice(data);
    pad4(out);
}

/// A node of the VS_VERSIONINFO tree: wLength, wValueLength, wType, key, value, children.
fn node(key: &str, value: &[u8], value_len: u16, text: bool, children: &[Vec<u8>]) -> Vec<u8> {
    let mut v = vec![0, 0];
    v.extend_from_slice(&value_len.to_le_bytes());
    v.extend_from_slice(&(text as u16).to_le_bytes());
    v.extend(utf16z(key));
    pad4(&mut v);
    v.extend_from_slice(value);
    for c in children {
        pad4(&mut v);
        v.extend_from_slice(c);
    }
    let n = v.len() as u16;
    v[..2].copy_from_slice(&n.to_le_bytes());
    v
}

fn string(key: &str, value: &str) -> Vec<u8> {
    let w = utf16z(value);
    node(key, &w, (w.len() / 2) as u16, true, &[])
}

fn version_words(v: &str) -> [u16; 4] {
    let mut out = [0u16; 4];
    for (i, part) in v.split(['.', '-', '+']).take(4).enumerate() {
        out[i] = part.parse().unwrap_or(0);
    }
    out
}

fn version_resource(info: &VersionInfo) -> Vec<u8> {
    let [a, b, c, d] = version_words(info.version);
    let ms = ((a as u32) << 16) | b as u32;
    let ls = ((c as u32) << 16) | d as u32;
    let mut fixed = Vec::new();
    for x in [0xFEEF_04BDu32, 0x0001_0000, ms, ls, ms, ls, 0x3F, 0, 0x0004_0004, 1, 0, 0, 0] {
        fixed.extend_from_slice(&x.to_le_bytes());
    }
    let strings = [
        string("CompanyName", "@mrtnbdnt"),
        string("FileDescription", info.description),
        string("FileVersion", info.version),
        string("InternalName", info.internal_name),
        string("LegalCopyright", info.copyright),
        string("OriginalFilename", info.original_filename),
        string("ProductName", info.product),
        string("ProductVersion", info.version),
    ];
    let table = node("040904b0", &[], 0, true, &strings);
    let sfi = node("StringFileInfo", &[], 0, true, &[table]);
    let translation = node("Translation", &[0x09, 0x04, 0xB0, 0x04], 4, false, &[]);
    let vfi = node("VarFileInfo", &[], 0, true, &[translation]);
    node("VS_VERSION_INFO", &fixed, fixed.len() as u16, false, &[sfi, vfi])
}

/// Builds the `.res` bytes from a `.ico` file (as made by `icon::ico`) and version details.
pub fn res(ico: &[u8], info: &VersionInfo) -> Vec<u8> {
    let mut out = Vec::new();
    entry(&mut out, 0, 0, 0, &[]); // the empty first entry every .res starts with
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let mut group = vec![0, 0, 1, 0];
    group.extend_from_slice(&(count as u16).to_le_bytes());
    for i in 0..count {
        let e = &ico[6 + 16 * i..6 + 16 * (i + 1)];
        let size = u32::from_le_bytes([e[8], e[9], e[10], e[11]]) as usize;
        let offset = u32::from_le_bytes([e[12], e[13], e[14], e[15]]) as usize;
        let id = (i + 1) as u16;
        entry(&mut out, RT_ICON, id, 0x1010, &ico[offset..offset + size]);
        group.extend_from_slice(&e[..12]);
        group.extend_from_slice(&id.to_le_bytes());
    }
    entry(&mut out, RT_GROUP_ICON, 1, 0x1030, &group);
    entry(&mut out, RT_VERSION, 1, 0x0030, &version_resource(info));
    out
}

/// Writes the `.res` into OUT_DIR and tells cargo to link it into the binaries (MSVC only).
pub fn embed(ico: &[u8], info: &VersionInfo) {
    let windows_msvc = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    if !windows_msvc {
        return;
    }
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR")).join("app.res");
    std::fs::write(&out, res(ico, info)).expect("write .res");
    println!("cargo:rustc-link-arg-bins={}", out.display());
}
