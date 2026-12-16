//! Puts the icon into the Windows program, so Explorer, shortcuts and the taskbar show it.
//! Writes the small compiled-resource (.res) file directly, so no extra tool or library is needed.

use std::{env, fs, path::PathBuf};

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    let target = |k: &str| env::var(k).unwrap_or_default();
    if target("CARGO_CFG_TARGET_OS") != "windows" || target("CARGO_CFG_TARGET_ENV") != "msvc" {
        return;
    }
    let ico = fs::read("assets/icon.ico").expect("assets/icon.ico");
    let u16_at = |i: usize| u16::from_le_bytes([ico[i], ico[i + 1]]);
    let u32_at = |i: usize| u32::from_le_bytes([ico[i], ico[i + 1], ico[i + 2], ico[i + 3]]) as usize;

    // A .res file opens with an empty entry.
    let mut res = Vec::new();
    entry(&mut res, 0, 0, &[]);
    let count = u16_at(4);
    let mut group = ico[..6].to_vec();
    for i in 0..count {
        let at = 6 + 16 * i as usize;
        let (len, offset) = (u32_at(at + 8), u32_at(at + 12));
        entry(&mut res, RT_ICON, i + 1, &ico[offset..offset + len]);
        // The group entry matches the file's, with the image's number in place of its offset.
        group.extend_from_slice(&ico[at..at + 12]);
        group.extend_from_slice(&(i + 1).to_le_bytes());
    }
    entry(&mut res, RT_GROUP_ICON, 1, &group);

    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR")).join("icon.res");
    fs::write(&out, res).expect("write icon.res");
    println!("cargo:rustc-link-arg-bins={}", out.display());
}

/// One resource: a 32-byte header, then the data padded to four bytes.
fn entry(res: &mut Vec<u8>, kind: u16, name: u16, data: &[u8]) {
    let (flags, language): (u16, u16) = if kind == 0 { (0, 0) } else { (0x1030, 0x0409) };
    res.extend_from_slice(&(data.len() as u32).to_le_bytes());
    res.extend_from_slice(&32u32.to_le_bytes());
    for id in [kind, name] {
        res.extend_from_slice(&0xffffu16.to_le_bytes());
        res.extend_from_slice(&id.to_le_bytes());
    }
    res.extend_from_slice(&0u32.to_le_bytes()); // data version
    res.extend_from_slice(&flags.to_le_bytes());
    res.extend_from_slice(&language.to_le_bytes());
    res.extend_from_slice(&[0; 8]); // version, characteristics
    res.extend_from_slice(data);
    res.resize(res.len().next_multiple_of(4), 0);
}
