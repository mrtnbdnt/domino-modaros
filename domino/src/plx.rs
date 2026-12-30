//! Reader for Diamino marker order files (`.PLX`, text, "#!/usr/lectra/bin/lanceplx").
//!
//! The file starts with one header line per record type ("LEZ:TNUM:LLEZ:…"); every data line
//! starts with the number of its header (1-based) followed by the field values, separated by ':'.
//! In values, `\|` stands for ':' and `\\` for '\'; other bytes appear as `\NNN` (octal).
//! Lengths are in tenths of a millimetre.
//!
//! An order holds the fabric width, spacing, size variants with quantities and the background
//! image, but not piece shapes: those come from the model (`.MDL`) or from a DXF-AAMA export of it.

use std::collections::HashMap;

/// One record: field name → value.
pub type Record = HashMap<String, String>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Variant {
    /// Modaris model name, e.g. "STYLE-01 B".
    pub model: String,
    /// Size, e.g. "80B".
    pub size: String,
    /// Garments to cut.
    pub quantity: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Image {
    pub path: String,
    pub width_mm: f64,
    pub height_mm: f64,
    pub x_mm: f64,
    pub y_mm: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Order {
    pub name: String,
    pub fabric_width_mm: f64,
    pub max_length_mm: f64,
    pub spacing_mm: f64,
    pub variants: Vec<Variant>,
    /// Total pieces listed in the order.
    pub piece_count: usize,
    pub image: Option<Image>,
    /// Every record by type, for anything not interpreted above.
    pub records: HashMap<String, Vec<Record>>,
}

impl Order {
    /// Distinct model names, in order of appearance.
    pub fn models(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for v in &self.variants {
            if !out.contains(&v.model) {
                out.push(v.model.clone());
            }
        }
        out
    }

    /// Names of the pieces the order lists for a size variant.
    pub fn piece_names(&self, v: &Variant) -> Vec<String> {
        let text = |r: &Record, f: &str| r.get(f).map(|t| t.trim().to_string()).unwrap_or_default();
        let of = |kind: &str| self.records.get(kind).into_iter().flatten();
        let nums: Vec<String> = of("VMDL").filter(|r| text(r, "VNMD") == v.model.trim() && text(r, "VTAN") == v.size.trim()).map(|r| text(r, "VNUM")).collect();
        let mut out: Vec<String> = Vec::new();
        for r in of("IBA").filter(|r| nums.contains(&text(r, "VNUM"))) {
            let name = text(r, "INAM");
            if !out.contains(&name) {
                out.push(name);
            }
        }
        out
    }

    pub fn garments(&self) -> u32 {
        self.variants.iter().map(|v| v.quantity).sum()
    }
}

fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 1 < b.len() {
            match b[i + 1] {
                b'|' => {
                    out.push(b':');
                    i += 2;
                }
                b'\\' => {
                    out.push(b'\\');
                    i += 2;
                }
                d if d.is_ascii_digit() && i + 3 < b.len() && b[i + 1..i + 4].iter().all(|c| (b'0'..=b'7').contains(c)) => {
                    let v = (b[i + 1] - b'0') as u32 * 64 + (b[i + 2] - b'0') as u32 * 8 + (b[i + 3] - b'0') as u32;
                    out.push(v as u8);
                    i += 4;
                }
                _ => {
                    out.push(b[i]);
                    i += 1;
                }
            }
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Splits on ':' (escaped colons are written `\|`, so every ':' separates fields).
fn fields(line: &str) -> Vec<String> {
    line.split(':').map(unescape).collect()
}

/// True for Diamino `.PLX` text. Older files start with `#!/usr/lectra/bin/lanceplx`; Diamino V6R2
/// starts with `#` comment lines (machine, version) and then the `UNT:` header.
pub fn looks_like_plx(text: &str) -> bool {
    let mut lines = text.lines().map(|l| l.trim_end_matches('\r'));
    let Some(first) = lines.next() else { return false };
    if first.starts_with("#!") && first.contains("lanceplx") {
        return true;
    }
    std::iter::once(first).chain(lines).find(|l| !l.trim().is_empty() && !l.starts_with('#')).is_some_and(|l| l.starts_with("UNT:") || l.starts_with("PLC:"))
}

pub fn parse(text: &str) -> Result<Order, String> {
    if !looks_like_plx(text) {
        return Err("Not a Diamino order file (.PLX).".into());
    }
    let lines = text.lines();
    let mut headers: Vec<Vec<String>> = Vec::new();
    let mut records: HashMap<String, Vec<Record>> = HashMap::new();
    for line in lines {
        let line = line.trim_end_matches(['\r', ' ']);
        if line.is_empty() || line.starts_with('#') || line == "EOF" {
            continue;
        }
        let f = fields(line);
        match f[0].parse::<usize>() {
            Ok(n) if n >= 1 && n <= headers.len() => {
                let h = &headers[n - 1];
                let mut rec = Record::new();
                for (k, name) in h.iter().enumerate().skip(1) {
                    rec.insert(name.clone(), f.get(k).cloned().unwrap_or_default());
                }
                records.entry(h[0].clone()).or_default().push(rec);
            }
            Ok(_) => {}
            Err(_) => headers.push(f),
        }
    }
    if headers.is_empty() {
        return Err("The .PLX file has no record definitions.".into());
    }

    let one = |kind: &str, field: &str| records.get(kind).and_then(|r| r.first()).and_then(|r| r.get(field)).cloned().unwrap_or_default();
    let tenths = |s: String| s.trim().parse::<f64>().map(|v| v / 10.0).unwrap_or(0.0);
    let mut order = Order {
        name: one("PLC", "PNAM"),
        fabric_width_mm: tenths(one("LEZ", "LLEZ")),
        max_length_mm: tenths(one("LEZ", "LLNG")),
        spacing_mm: tenths(one("PGEO", "PESP")),
        piece_count: records.get("IBA").map_or(0, |r| r.len()),
        ..Default::default()
    };

    let models: HashMap<String, (String, String)> = records
        .get("VMDL")
        .map(|r| r.iter().map(|x| (x.get("VNUM").cloned().unwrap_or_default(), (x.get("VNMD").cloned().unwrap_or_default(), x.get("VTAN").cloned().unwrap_or_default()))).collect())
        .unwrap_or_default();
    for v in records.get("VART").map(|r| r.as_slice()).unwrap_or(&[]) {
        let num = v.get("VNUM").cloned().unwrap_or_default();
        let (model, size) = models.get(&num).cloned().unwrap_or_default();
        order.variants.push(Variant { model, size, quantity: v.get("VQTY").and_then(|q| q.trim().parse().ok()).unwrap_or(0) });
    }

    let img = one("IMAGE", "NAME");
    if !img.trim().is_empty() {
        order.image = Some(Image {
            path: img,
            width_mm: tenths(one("IMAGE", "LONG")),
            height_mm: tenths(one("IMAGE", "LARG")),
            x_mm: tenths(one("IMAGE", "POSX")),
            y_mm: tenths(one("IMAGE", "POSY")),
        });
    }
    order.records = records;
    Ok(order)
}

pub fn read(path: &std::path::Path) -> Result<Order, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    parse(&String::from_utf8_lossy(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Same structure as a real Diamino V6R2 order, trimmed and with made-up names.
    const SAMPLE: &str = "#!/usr/lectra/bin/lanceplx
UNT:UPOS:USRF:UANG:CVER:UVER:UKEY
PLC:PNUM:TNUM:PNAM:PCOD:PTMC:PDAC:PTMT:PDAT:PCOM
PGEO:PNUM:PESP:PDEP:PROT:PEFD:PVEC
LEZ:TNUM:LLEZ:LLNG:LLIS:LLPX:LLNX:LLPY:LLNY
IMAGE:PNUM:NAME:LUMI:CNTR:POSX:POSY:LONG:LARG:GAPX:GAPY:REPX:REPY:RATI:LSEL:HSEL:SELX:SELY:CENT:ROTA
VART:VNUM:PNUM:VQTY:VGRP:VGEN:VSNS:VGFN:VEXT:VCAN:VCOD:VCNF:VSTA:VCOM
VMDL:VNUM:VNMD:VTAN
IBA:INUM:VNUM:INLV:INAM:IEXT:IART:ICAN:ISIG:IFLG:IFLP:ISSS:ISPD:IFI1
#
# PLC:PNUM:TNUM:PNAM:PCOD:PTMC:PDAC:PTMT:PDAT:PCOM
#
1::::107:107:xyz
2:1:1:STYLE-01::1797993487:23122026:0
3:1:15:0:0:0:0
4:1:13978:1000000:0:0:0:0:0
5:1:D\\|\\\\PATTERNS\\\\LACE-23CM.png:100:100:0:0:925:2300:0:0:0:0:1:0:0:0:0:0:0
6:1:1:5:1:0:0:STYLE:MDL
6:2:1:10:1:0:0:STYLE:MDL
7:1:STYLE A:80A
7:2:STYLE B:85B
8:1:1:0:1::CUP:8/12/2026:PP:7:0:1:0:0
8:2:1:0:4:P\\235Q:9001:8/12/2026:PP:7:0:0:0:0
#
EOF
";

    #[test]
    fn reads_order_fields() {
        let o = parse(SAMPLE).unwrap();
        assert_eq!(o.name, "STYLE-01");
        assert!((o.fabric_width_mm - 1397.8).abs() < 1e-9);
        assert!((o.spacing_mm - 1.5).abs() < 1e-9);
        assert_eq!(o.variants, vec![
            Variant { model: "STYLE A".into(), size: "80A".into(), quantity: 5 },
            Variant { model: "STYLE B".into(), size: "85B".into(), quantity: 10 },
        ]);
        assert_eq!(o.models(), vec!["STYLE A".to_string(), "STYLE B".to_string()]);
        assert_eq!(o.garments(), 15);
        assert_eq!(o.piece_count, 2);
        let img = o.image.unwrap();
        assert_eq!(img.path, r"D:\PATTERNS\LACE-23CM.png");
        assert!((img.width_mm - 92.5).abs() < 1e-9 && (img.height_mm - 230.0).abs() < 1e-9);
        assert!(o.records["IBA"][1]["IEXT"].starts_with('P'));
    }

    #[test]
    fn rejects_other_files() {
        assert!(parse("0\nSECTION\n").is_err());
    }
}
