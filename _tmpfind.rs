fn main() {
    let mut args = std::env::args().skip(1);
    let data = args.next().expect("usage");
    let pattern = args.next().unwrap_or_default().to_lowercase();
    let dir = std::path::PathBuf::from(&data);
    let names = ["patch-2.MPQ","patch.MPQ","dbc.MPQ","speech.MPQ","fonts.MPQ","interface.MPQ","misc.MPQ","sound.MPQ","wmo.MPQ","terrain.MPQ","texture.MPQ","model.MPQ"];
    let mut archives = Vec::new();
    for name in names {
        let path = dir.join(name);
        if !path.exists() { continue; }
        if let Ok(m) = benilla_mpq::Archive::open(&path) { archives.push((name.to_string(), m)); }
    }
    let mut found = std::collections::BTreeSet::new();
    for (_name, mpq) in &archives {
        for list_name in ["(listfile)", "(LISTFILE)", "(listfile).txt"] {
            let Ok(bytes) = mpq.read_file(list_name) else { continue; };
            let text = String::from_utf8_lossy(&bytes);
            for line in text.lines() {
                let line = line.trim().trim_matches('\0').trim();
                if line.is_empty() { continue; }
                let l = line.to_lowercase();
                if l.contains(&pattern) { found.insert(line.to_string()); }
            }
        }
    }
    for f in found.iter().take(120) { println!("{f}"); }
    eprintln!("-- {} matches", found.len());
}