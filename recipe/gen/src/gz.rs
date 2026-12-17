use std::io::{Read, Write};
use std::path::Path;

use flate2::{Compression, GzBuilder, read::GzDecoder};

pub const PACKS: [&str; 4] = ["nt.recipe", "ot.recipe", "nt.full.recipe", "ot.full.recipe"];

/// The same bytes on every machine: miniz_oxide at level 9, no name, mtime 0, OS 255.
pub fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut out = GzBuilder::new()
        .mtime(0)
        .operating_system(255)
        .write(Vec::new(), Compression::best());
    out.write_all(bytes).expect("writing to a Vec");
    out.finish().expect("writing to a Vec")
}

pub fn gunzip(bytes: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::new();
    GzDecoder::new(bytes).read_to_end(&mut out)?;
    Ok(out)
}

pub fn packs(dir: &Path) -> Result<(), String> {
    for name in PACKS {
        let path = dir.join(name);
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let packed = gzip(&bytes);
        if gunzip(&packed).map_err(|e| format!("{name}.gz: {e}"))? != bytes {
            return Err(format!("{name}.gz does not unzip to {name}"));
        }
        crate::write(&dir.join(format!("{name}.gz")), &packed)?;
        println!("{name}.gz  {} → {} bytes", bytes.len(), packed.len());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{gunzip, gzip};

    #[test]
    fn gzip_is_fixed_bytes_and_unzips_to_its_input() {
        let text = "Νῶε ".repeat(1000);
        let packed = gzip(text.as_bytes());
        assert_eq!(packed[..10], [0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 2, 255]);
        assert_eq!(gzip(text.as_bytes()), packed);
        assert_eq!(gunzip(&packed).unwrap(), text.as_bytes());
    }
}
