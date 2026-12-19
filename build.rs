//! assets/app.ico를 실행 파일 아이콘으로 넣는다.
//! 리소스 컴파일러(rc/windres)가 없어도 되도록 .rsrc 섹션 하나짜리 COFF 오브젝트를
//! 직접 만들어 링커에 넘긴다 (GNU ld, MSVC link 모두 받음).
//! 아이콘을 다시 그리려면: cargo test --release write_app_ico -- --ignored

use std::path::PathBuf;

const RT_ICON: u32 = 3;
const RT_GROUP_ICON: u32 = 14;
const LANG: u32 = 0x0409;

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("x86_64")
    {
        return;
    }
    let ico = std::fs::read("assets/app.ico").expect("assets/app.ico");
    assert!(u16le(&ico, 0) == 0 && u16le(&ico, 2) == 1, "app.ico 형식 아님");
    let n = u16le(&ico, 4) as usize;

    // ICO 항목 → RT_ICON 이미지 + RT_GROUP_ICON 디렉터리
    let mut images: Vec<&[u8]> = Vec::new();
    let mut group = Vec::new();
    group.extend_from_slice(&[0, 0, 1, 0]);
    group.extend_from_slice(&(n as u16).to_le_bytes());
    for i in 0..n {
        let e = 6 + 16 * i;
        let (size, off) = (u32le(&ico, e + 8) as usize, u32le(&ico, e + 12) as usize);
        images.push(&ico[off..off + size]);
        group.extend_from_slice(&ico[e..e + 8]); // w, h, colors, reserved, planes, bitcount
        group.extend_from_slice(&(size as u32).to_le_bytes());
        group.extend_from_slice(&((i + 1) as u16).to_le_bytes());
    }

    // 리소스 트리: 루트(형식) → 이름(ID) → 언어 → 데이터 항목
    // (형식, [(ID, 데이터)])
    type Entries<'a> = Vec<(u32, &'a [u8])>;
    let types: Vec<(u32, Entries)> = vec![
        (RT_ICON, images.iter().enumerate().map(|(i, d)| ((i + 1) as u32, *d)).collect()),
        (RT_GROUP_ICON, vec![(1, &group[..])]),
    ];
    let dir = |entries: usize| 16 + 8 * entries;
    let mut off = dir(types.len());
    let name_dirs: Vec<usize> = types.iter().map(|(_, v)| { let o = off; off += dir(v.len()); o }).collect();
    let mut lang_dirs = Vec::new();
    for (_, v) in &types {
        lang_dirs.push(v.iter().map(|_| { let o = off; off += dir(1); o }).collect::<Vec<_>>());
    }
    let mut data_entries = Vec::new();
    for (_, v) in &types {
        data_entries.push(v.iter().map(|_| { let o = off; off += 16; o }).collect::<Vec<_>>());
    }
    let mut blobs = Vec::new();
    for (_, v) in &types {
        blobs.push(v.iter().map(|(_, d)| { off = off.next_multiple_of(8); let o = off; off += d.len(); o }).collect::<Vec<_>>());
    }
    let mut rsrc = vec![0u8; off.next_multiple_of(8)];
    let put32 = |b: &mut Vec<u8>, o: usize, v: u32| b[o..o + 4].copy_from_slice(&v.to_le_bytes());
    let header = |b: &mut Vec<u8>, o: usize, ids: usize| b[o + 14..o + 16].copy_from_slice(&(ids as u16).to_le_bytes());
    header(&mut rsrc, 0, types.len());
    let mut relocs = Vec::new();
    for (t, (ty, v)) in types.iter().enumerate() {
        put32(&mut rsrc, 16 + 8 * t, *ty);
        put32(&mut rsrc, 16 + 8 * t + 4, 0x8000_0000 | name_dirs[t] as u32);
        header(&mut rsrc, name_dirs[t], v.len());
        for (k, (id, d)) in v.iter().enumerate() {
            let e = name_dirs[t] + 16 + 8 * k;
            put32(&mut rsrc, e, *id);
            put32(&mut rsrc, e + 4, 0x8000_0000 | lang_dirs[t][k] as u32);
            header(&mut rsrc, lang_dirs[t][k], 1);
            put32(&mut rsrc, lang_dirs[t][k] + 16, LANG);
            put32(&mut rsrc, lang_dirs[t][k] + 20, data_entries[t][k] as u32);
            let de = data_entries[t][k];
            put32(&mut rsrc, de, blobs[t][k] as u32); // RVA: 링커가 재배치로 채움
            put32(&mut rsrc, de + 4, d.len() as u32);
            relocs.push(de as u32);
            rsrc[blobs[t][k]..blobs[t][k] + d.len()].copy_from_slice(d);
        }
    }

    // COFF: 헤더(20) + 섹션 헤더(40) + 원시 데이터 + 재배치(10씩) + 심볼(18) + 문자열 테이블(4)
    let raw_ptr = 20 + 40;
    let reloc_ptr = raw_ptr + rsrc.len();
    let sym_ptr = reloc_ptr + 10 * relocs.len();
    let mut obj = Vec::new();
    obj.extend_from_slice(&0x8664u16.to_le_bytes()); // AMD64
    obj.extend_from_slice(&1u16.to_le_bytes());
    obj.extend_from_slice(&0u32.to_le_bytes());
    obj.extend_from_slice(&(sym_ptr as u32).to_le_bytes());
    obj.extend_from_slice(&1u32.to_le_bytes());
    obj.extend_from_slice(&0u16.to_le_bytes());
    obj.extend_from_slice(&0u16.to_le_bytes());
    obj.extend_from_slice(b".rsrc\0\0\0");
    for v in [0u32, 0, rsrc.len() as u32, raw_ptr as u32, reloc_ptr as u32, 0] {
        obj.extend_from_slice(&v.to_le_bytes());
    }
    obj.extend_from_slice(&(relocs.len() as u16).to_le_bytes());
    obj.extend_from_slice(&0u16.to_le_bytes());
    obj.extend_from_slice(&0x4000_0040u32.to_le_bytes()); // INITIALIZED_DATA | MEM_READ
    obj.extend_from_slice(&rsrc);
    for r in relocs {
        obj.extend_from_slice(&r.to_le_bytes());
        obj.extend_from_slice(&0u32.to_le_bytes()); // 심볼 0 (.rsrc)
        obj.extend_from_slice(&3u16.to_le_bytes()); // IMAGE_REL_AMD64_ADDR32NB
    }
    obj.extend_from_slice(b".rsrc\0\0\0");
    obj.extend_from_slice(&0u32.to_le_bytes());
    obj.extend_from_slice(&1i16.to_le_bytes());
    obj.extend_from_slice(&0u16.to_le_bytes());
    obj.extend_from_slice(&[3, 0]); // IMAGE_SYM_CLASS_STATIC, 보조 심볼 없음
    obj.extend_from_slice(&4u32.to_le_bytes());

    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("app_icon.o");
    std::fs::write(&out, obj).unwrap();
    println!("cargo:rustc-link-arg-bins={}", out.display());
}
