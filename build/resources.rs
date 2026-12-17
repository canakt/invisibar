// Writes Windows resources (icon, version, manifest) as a COFF object file. This replaces windres and rc.exe,
// so the project builds with nothing but a Rust toolchain. Shared by the build scripts of `app` and `hook`.
use std::{env, fs, path::PathBuf};

const RT_ICON: u32 = 3;
const RT_GROUP_ICON: u32 = 14;
const RT_VERSION: u32 = 16;
const RT_MANIFEST: u32 = 24;
const LANGUAGE: u32 = 0x0409;

struct Resource {
    kind: u32,
    id: u32,
    data: Vec<u8>,
}

pub fn build(file_name: &str, icon: Option<&str>, manifest: Option<&str>) -> PathBuf {
    let mut resources = Vec::new();
    if let Some(path) = icon {
        println!("cargo:rerun-if-changed={path}");
        add_icon(&fs::read(path).expect("icon"), &mut resources);
    }
    resources.push(Resource { kind: RT_VERSION, id: 1, data: version_info(file_name) });
    if let Some(path) = manifest {
        println!("cargo:rerun-if-changed={path}");
        resources.push(Resource { kind: RT_MANIFEST, id: 1, data: fs::read(path).expect("manifest") });
    }
    println!("cargo:rerun-if-changed=../build/resources.rs");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("resources.o");
    fs::write(&out, coff(resources)).unwrap();
    out
}

fn add_icon(ico: &[u8], out: &mut Vec<Resource>) {
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let mut group = ico[..6].to_vec();
    for i in 0..count {
        let entry = &ico[6 + 16 * i..][..16];
        let size = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
        let id = i as u32 + 1;
        group.extend_from_slice(&entry[..12]);
        group.extend_from_slice(&(id as u16).to_le_bytes());
        out.push(Resource { kind: RT_ICON, id, data: ico[offset..offset + size].to_vec() });
    }
    out.push(Resource { kind: RT_GROUP_ICON, id: 1, data: group });
}

/// A node of VS_VERSIONINFO: length, value length, type, key, value, children, each aligned to 4 bytes.
fn node(key: &str, value: &[u8], value_len: usize, text: bool, children: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0; 2];
    b.extend((value_len as u16).to_le_bytes());
    b.extend((text as u16).to_le_bytes());
    b.extend(key.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    align(&mut b, 4);
    b.extend(value);
    for child in children {
        align(&mut b, 4);
        b.extend(child);
    }
    let len = b.len() as u16;
    b[..2].copy_from_slice(&len.to_le_bytes());
    b
}

fn string(key: &str, value: &str) -> Vec<u8> {
    let wide: Vec<u16> = value.encode_utf16().chain([0]).collect();
    let bytes: Vec<u8> = wide.iter().copied().flat_map(u16::to_le_bytes).collect();
    node(key, &bytes, wide.len(), true, &[])
}

fn version_info(file_name: &str) -> Vec<u8> {
    let number = |name: &str| env::var(name).unwrap().parse::<u32>().unwrap();
    let high = number("CARGO_PKG_VERSION_MAJOR") << 16 | number("CARGO_PKG_VERSION_MINOR");
    let low = number("CARGO_PKG_VERSION_PATCH") << 16;
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let kind = if file_name.ends_with(".dll") { 2 } else { 1 };
    let fixed: Vec<u8> = [0xFEEF_04BD, 0x0001_0000, high, low, high, low, 0x3F, 0, 0x0004_0004, kind, 0, 0, 0]
        .into_iter().flat_map(u32::to_le_bytes).collect();
    let strings = node("040904B0", &[], 0, true, &[
        string("CompanyName", "Invisibar"),
        string("FileDescription", &env::var("CARGO_PKG_DESCRIPTION").unwrap()),
        string("FileVersion", &version),
        string("InternalName", "Invisibar"),
        string("LegalCopyright", "MIT License"),
        string("OriginalFilename", file_name),
        string("ProductName", "Invisibar"),
        string("ProductVersion", &version),
    ]);
    let translation = node("Translation", &[0x09, 0x04, 0xB0, 0x04], 4, false, &[]);
    node("VS_VERSION_INFO", &fixed, fixed.len(), false, &[
        node("StringFileInfo", &[], 0, true, &[strings]),
        node("VarFileInfo", &[], 0, true, &[translation]),
    ])
}

fn align(b: &mut Vec<u8>, to: usize) {
    while b.len() % to != 0 {
        b.push(0);
    }
}

/// One `.rsrc` section: directories by type, id and language, then data entries, then the data itself.
fn coff(mut resources: Vec<Resource>) -> Vec<u8> {
    resources.sort_by_key(|r| (r.kind, r.id));
    let mut kinds: Vec<u32> = resources.iter().map(|r| r.kind).collect();
    kinds.dedup();

    let n = resources.len() as u32;
    let root = 16 + 8 * kinds.len() as u32;
    let ids = 16 * kinds.len() as u32 + 8 * n;
    let languages_at = root + ids;
    let entries_at = languages_at + 24 * n;
    let data_at = entries_at + 16 * n;

    fn directory(s: &mut Vec<u8>, count: usize) {
        s.extend([0u8; 12]);
        s.extend(0u16.to_le_bytes());
        s.extend((count as u16).to_le_bytes());
    }
    fn entry(s: &mut Vec<u8>, id: u32, offset: u32) {
        s.extend(id.to_le_bytes());
        s.extend(offset.to_le_bytes());
    }
    const SUBDIRECTORY: u32 = 0x8000_0000;

    let mut s = Vec::new();
    directory(&mut s, kinds.len());
    let mut offset = root;
    for &kind in &kinds {
        entry(&mut s, kind, offset | SUBDIRECTORY);
        offset += 16 + 8 * resources.iter().filter(|r| r.kind == kind).count() as u32;
    }
    for &kind in &kinds {
        let of_kind: Vec<usize> = (0..resources.len()).filter(|&i| resources[i].kind == kind).collect();
        directory(&mut s, of_kind.len());
        for i in of_kind {
            entry(&mut s, resources[i].id, (languages_at + 24 * i as u32) | SUBDIRECTORY);
        }
    }
    for i in 0..n {
        directory(&mut s, 1);
        entry(&mut s, LANGUAGE, entries_at + 16 * i);
    }
    let mut relocations = Vec::new();
    let mut at = data_at;
    for r in &resources {
        at = at.next_multiple_of(8);
        relocations.push(s.len() as u32);
        for value in [at, r.data.len() as u32, 0, 0] {
            s.extend(value.to_le_bytes());
        }
        at += r.data.len() as u32;
    }
    for r in &resources {
        align(&mut s, 8);
        s.extend(&r.data);
    }
    align(&mut s, 8);

    let raw_at = 20 + 40u32;
    let relocations_at = raw_at + s.len() as u32;
    let symbols_at = relocations_at + 10 * relocations.len() as u32;
    let mut o = Vec::new();
    // File header
    o.extend(0x8664u16.to_le_bytes());
    o.extend(1u16.to_le_bytes());
    o.extend(0u32.to_le_bytes());
    o.extend(symbols_at.to_le_bytes());
    o.extend(1u32.to_le_bytes());
    o.extend(0u32.to_le_bytes());
    // Section header
    o.extend(b".rsrc\0\0\0");
    for value in [0, 0, s.len() as u32, raw_at, relocations_at, 0] {
        o.extend(value.to_le_bytes());
    }
    o.extend((relocations.len() as u16).to_le_bytes());
    o.extend(0u16.to_le_bytes());
    o.extend(0x4040_0040u32.to_le_bytes()); // read, initialized data, align 8
    o.extend(&s);
    for address in relocations {
        o.extend(address.to_le_bytes());
        o.extend(0u32.to_le_bytes());
        o.extend(3u16.to_le_bytes()); // IMAGE_REL_AMD64_ADDR32NB
    }
    // Symbol of the section, then an empty string table
    o.extend(b".rsrc\0\0\0");
    o.extend(0u32.to_le_bytes());
    o.extend(1u16.to_le_bytes());
    o.extend(0u16.to_le_bytes());
    o.extend([3, 0]);
    o.extend(4u32.to_le_bytes());
    o
}
