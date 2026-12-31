//! Links the icon and manifest, and writes the SHA-256 of every script the launcher may run with
//! administrator rights into the program, so that the elevated side can refuse a changed one.
use std::{env, fs, path::Path};

fn main() {
    let dir = env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rerun-if-changed=src/app.o");
    let o = format!("{dir}/src/app.o");
    if Path::new(&o).exists() {
        println!("cargo:rustc-link-arg-bins={o}");
    }

    let root = Path::new(&dir).parent().unwrap().to_path_buf();
    let mut files: Vec<String> = ["install.ps1", "uninstall.ps1", "LICENSE"].iter().map(|s| s.to_string()).collect();
    for (folder, endings) in [
        ("optimizer", &["ps1", "json"][..]),
        ("optimizer/tweaks", &["json"][..]),
        ("iso", &["ps1", "xml"][..]),
        ("back-to-normal", &["ps1", "bat"][..]),
    ] {
        println!("cargo:rerun-if-changed=../{folder}");
        let mut here: Vec<String> = fs::read_dir(root.join(folder))
            .unwrap_or_else(|e| panic!("cannot read {folder}: {e}"))
            .filter_map(|e| e.ok())
            .filter(|e| e.path().is_file() && e.path().extension().and_then(|x| x.to_str()).is_some_and(|x| endings.contains(&x)))
            .map(|e| format!("{folder}/{}", e.file_name().to_string_lossy()))
            .collect();
        here.sort();
        files.extend(here);
    }
    // the built programs that go into an ISO: only known when dist\ is filled before this build
    // (build.ps1 builds the launcher last). DaniOS.exe itself is not part of the list.
    println!("cargo:rerun-if-changed=../dist");
    let mut dist = vec![];
    if root.join("dist/DaniMixer.exe").is_file() {
        walk(&root.join("dist"), "dist", &mut dist);
        dist.retain(|f| !f.eq_ignore_ascii_case("dist/DaniOS.exe"));
        dist.sort();
    }

    let table = |doc: &str, name: &str, list: &[String]| {
        let mut out = format!("/// {doc}\npub const {name}: &[(&str, &str)] = &[\n");
        for f in list {
            println!("cargo:rerun-if-changed=../{f}");
            let bytes = fs::read(root.join(f)).unwrap_or_else(|e| panic!("cannot read {f}: {e}"));
            out.push_str(&format!("    (r\"{}\", \"{}\"),\n", f.replace('/', "\\"), sha256(&bytes)));
        }
        out + "];\n"
    };
    let out = table("(path inside the DaniOS folder, SHA-256) of every script, as it was when this program was built.", "SCRIPTS", &files)
        + &table("The same for the files of dist\\; empty when the launcher was built without them.", "DIST", &dist);
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("scripts.rs"), out).unwrap();
}

fn walk(dir: &Path, rel: &str, out: &mut Vec<String>) {
    for e in fs::read_dir(dir).unwrap().filter_map(|e| e.ok()) {
        let name = format!("{rel}/{}", e.file_name().to_string_lossy());
        let kind = e.file_type().unwrap();
        assert!(!kind.is_symlink(), "{name} is a link");
        if kind.is_dir() {
            walk(&e.path(), &name, out);
        } else {
            out.push(name);
        }
    }
}

fn sha256(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut m = data.to_vec();
    m.push(0x80);
    while m.len() % 64 != 56 {
        m.push(0);
    }
    m.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for block in m.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(block[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let t1 = hh.wrapping_add(e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25)).wrapping_add((e & f) ^ (!e & g)).wrapping_add(K[i]).wrapping_add(w[i]);
            let t2 = (a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22)).wrapping_add((a & b) ^ (a & c) ^ (b & c));
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(y);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}
