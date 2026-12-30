//! The records of an `.MDL` file, kept exactly as they are, so a few can be changed and the rest
//! written back byte for byte. The format is described in `mdl.rs`.

/// One entry of the file. Names, layouts and fillers are never changed.
#[derive(Clone)]
enum Item {
    Raw(Vec<u8>),
    /// Values in field order, without the lengths of the arrays.
    Rec { layout: usize, vals: Vec<Vec<u8>> },
}

struct Layout {
    name: u16,
    fields: Vec<(u16, u8, u8)>,
}

pub struct Store {
    items: Vec<Item>,
    syms: Vec<String>,
    layouts: Vec<Layout>,
    /// Place in `items` of each record, by record number. Number 0 is not used.
    at: Vec<usize>,
    /// The number each record had when the file was read; 0 for a new one.
    was: Vec<i64>,
}

const SHORT: &str = "the model file is cut short";

fn take<'a>(b: &'a [u8], i: &mut usize, n: usize) -> Result<&'a [u8], String> {
    let s = i.checked_add(n).and_then(|e| b.get(*i..e)).ok_or(SHORT)?;
    *i += n;
    Ok(s)
}

fn is_array(t: u8) -> bool {
    t >= 0xF0
}

/// Whether a field holds the numbers of other records.
fn is_link(t: u8, size: u8) -> bool {
    (t == 3 || t == 0xFD) && size == 4
}

impl Store {
    pub fn parse(b: &[u8]) -> Result<Store, String> {
        let mut s = Store { items: Vec::new(), syms: vec![String::new()], layouts: vec![Layout { name: 0, fields: Vec::new() }], at: vec![usize::MAX], was: vec![0] };
        let mut i = 0;
        while i + 2 <= b.len() {
            let from = i;
            let t = take(b, &mut i, 2)?;
            let tag = i16::from_le_bytes([t[0], t[1]]);
            if tag < 0 {
                let name = take(b, &mut i, tag.unsigned_abs() as usize)?;
                s.syms.push(name.iter().map(|&c| c as char).collect());
                s.items.push(Item::Raw(b[from..i].to_vec()));
                continue;
            }
            if tag == 0 {
                let n = take(b, &mut i, 2)?;
                let n = u16::from_le_bytes([n[0], n[1]]) as usize;
                if n >= 2 {
                    let body = take(b, &mut i, n)?;
                    let fields = body[2..].chunks_exact(4).map(|c| (u16::from_le_bytes([c[0], c[1]]), c[2], c[3])).collect();
                    s.layouts.push(Layout { name: u16::from_le_bytes([body[0], body[1]]), fields });
                }
                s.items.push(Item::Raw(b[from..i].to_vec()));
                continue;
            }
            let layout = tag as usize;
            let fields = s.layouts.get(layout).ok_or("the model file has a record of an unknown kind")?.fields.clone();
            let mut vals = Vec::with_capacity(fields.len());
            for &(_, t, size) in &fields {
                vals.push(take(b, &mut i, if is_array(t) { 4 } else { size as usize })?.to_vec());
            }
            for (v, _) in vals.iter_mut().zip(&fields).filter(|(_, f)| is_array(f.1)) {
                let n = u32::from_le_bytes([v[0], v[1], v[2], v[3]]) as usize;
                *v = take(b, &mut i, n)?.to_vec();
            }
            s.was.push(s.at.len() as i64);
            s.at.push(s.items.len());
            s.items.push(Item::Rec { layout, vals });
        }
        if i < b.len() {
            s.items.push(Item::Raw(b[i..].to_vec()));
        }
        Ok(s)
    }

    pub fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for it in &self.items {
            match it {
                Item::Raw(b) => out.extend(b),
                Item::Rec { layout, vals } => {
                    let f = &self.layouts[*layout].fields;
                    out.extend((*layout as u16).to_le_bytes());
                    for (v, f) in vals.iter().zip(f) {
                        if is_array(f.1) {
                            out.extend((v.len() as u32).to_le_bytes());
                        } else {
                            out.extend(v);
                        }
                    }
                    vals.iter().zip(f).filter(|(_, f)| is_array(f.1)).for_each(|(v, _)| out.extend(v));
                }
            }
        }
        out
    }

    /// Number of the last record.
    pub fn last(&self) -> usize {
        self.at.len() - 1
    }

    fn rec(&self, k: i64) -> Option<(&Layout, &Vec<Vec<u8>>)> {
        let at = usize::try_from(k).ok().filter(|k| *k > 0).and_then(|k| self.at.get(k))?;
        match &self.items[*at] {
            Item::Rec { layout, vals } => Some((&self.layouts[*layout], vals)),
            Item::Raw(_) => None,
        }
    }

    fn sym(&self, k: u16) -> &str {
        self.syms.get(k as usize).map_or("", String::as_str)
    }

    pub fn kind(&self, k: i64) -> &str {
        self.rec(k).map_or("", |(l, _)| self.sym(l.name))
    }

    fn field(&self, k: i64, f: &str) -> Option<(u8, u8, &[u8])> {
        let (l, v) = self.rec(k)?;
        let n = l.fields.iter().position(|x| self.sym(x.0) == f)?;
        Some((l.fields[n].1, l.fields[n].2, &v[n]))
    }

    pub fn has(&self, k: i64, f: &str) -> bool {
        self.field(k, f).is_some()
    }

    /// A whole number or link; 0 when the record has no such field.
    pub fn int(&self, k: i64, f: &str) -> i64 {
        match self.field(k, f) {
            Some((t, size, v)) if !is_array(t) && t != 1 => whole(v, size),
            _ => 0,
        }
    }

    pub fn ints(&self, k: i64, f: &str) -> Vec<i64> {
        match self.field(k, f) {
            Some((t, size, v)) if is_array(t) && t != 0xFF && size > 0 => v.chunks_exact(size as usize).map(|c| whole(c, size)).collect(),
            _ => Vec::new(),
        }
    }

    pub fn float(&self, k: i64, f: &str) -> Option<f64> {
        match self.field(k, f)? {
            (1, 4, v) => Some(f32::from_le_bytes(v.try_into().ok()?) as f64),
            _ => None,
        }
    }

    pub fn floats(&self, k: i64, f: &str) -> Vec<f64> {
        match self.field(k, f) {
            Some((0xFF, 4, v)) => v.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f64).collect(),
            _ => Vec::new(),
        }
    }

    fn set(&mut self, k: i64, f: &str, write: impl Fn(u8, u8) -> Option<Vec<u8>>) -> Result<(), String> {
        let missing = || format!("record {k} of the model has no field {f}");
        let (l, _) = self.rec(k).ok_or_else(missing)?;
        let n = l.fields.iter().position(|x| self.sym(x.0) == f).ok_or_else(missing)?;
        let new = write(l.fields[n].1, l.fields[n].2).ok_or_else(|| format!("the value does not fit field {f} of record {k}"))?;
        if let Item::Rec { vals, .. } = &mut self.items[self.at[k as usize]] {
            vals[n] = new;
        }
        Ok(())
    }

    pub fn set_float(&mut self, k: i64, f: &str, v: f64) -> Result<(), String> {
        self.set(k, f, |t, size| ((t, size) == (1, 4) && (v as f32).is_finite()).then(|| (v as f32).to_le_bytes().to_vec()))
    }

    pub fn set_floats(&mut self, k: i64, f: &str, v: &[f64]) -> Result<(), String> {
        self.set(k, f, |t, size| ((t, size) == (0xFF, 4) && v.iter().all(|v| (*v as f32).is_finite())).then(|| v.iter().flat_map(|v| (*v as f32).to_le_bytes()).collect()))
    }

    pub fn set_int(&mut self, k: i64, f: &str, v: i64) -> Result<(), String> {
        self.set(k, f, |t, size| if is_array(t) || t == 1 { None } else { put_whole(v, size) })
    }

    pub fn set_ints(&mut self, k: i64, f: &str, v: &[i64]) -> Result<(), String> {
        self.set(k, f, |t, size| {
            if !is_array(t) || t == 0xFF {
                return None;
            }
            v.iter().map(|&v| put_whole(v, size)).collect::<Option<Vec<_>>>().map(|v| v.concat())
        })
    }

    /// Makes a field that points at record `old` point at `new`.
    pub fn relink(&mut self, k: i64, f: &str, old: i64, new: i64) -> Result<(), String> {
        let list = self.field(k, f).is_some_and(|x| is_array(x.0));
        if list {
            let v: Vec<i64> = self.ints(k, f).into_iter().map(|x| if x == old { new } else { x }).collect();
            self.set_ints(k, f, &v)
        } else {
            self.set_int(k, f, new)
        }
    }

    /// The text a field holds.
    pub fn text(&self, k: i64, f: &str) -> &str {
        self.sym(u16::try_from(self.int(k, f)).unwrap_or(0))
    }

    /// Adds a text in front of the closing list and returns its number. Texts are numbered in the order in which
    /// they stand in the file, so none may follow.
    pub fn add_text(&mut self, text: &str) -> Result<i64, String> {
        let b: Vec<u8> = text.chars().map(|c| u8::try_from(c as u32)).collect::<Result<_, _>>().map_err(|_| "This name has a letter that the model cannot hold")?;
        let place = *self.at.last().ok_or(SHORT)?;
        let is_text = |i: &Item| matches!(i, Item::Raw(b) if b.len() > 2 && i16::from_le_bytes([b[0], b[1]]) < 0);
        if b.is_empty() || self.items[place..].iter().any(is_text) || self.syms.len() >= i16::MAX as usize {
            return Err("This model cannot take a new name".into());
        }
        let mut item = (-(b.len() as i16)).to_le_bytes().to_vec();
        item.extend(&b);
        self.items.insert(place, Item::Raw(item));
        self.at.iter_mut().filter(|a| **a != usize::MAX && **a >= place).for_each(|a| *a += 1);
        self.syms.push(text.to_string());
        Ok(self.syms.len() as i64 - 1)
    }

    /// All records of a kind, in file order.
    pub fn of_kind(&self, kind: &str) -> Vec<i64> {
        (1..=self.last() as i64).filter(|&k| self.kind(k) == kind).collect()
    }

    /// The records that point at `k`, with the field they do it in. The closing list of all
    /// objects (`NId`) does not count.
    pub fn users(&self, k: i64) -> Vec<(i64, String)> {
        let mut out = Vec::new();
        for n in 1..=self.last() as i64 {
            let Some((l, v)) = self.rec(n).filter(|(l, _)| self.sym(l.name) != "NId") else { continue };
            for (f, v) in l.fields.iter().zip(v).filter(|(f, _)| is_link(f.1, f.2)) {
                if v.chunks_exact(4).any(|c| whole(c, 4) == k) {
                    out.push((n, self.sym(f.0).to_string()));
                }
            }
        }
        out
    }

    /// How many links point at the record itself or a later one. Real files have next to none.
    pub fn forward_links(&self) -> usize {
        (1..=self.last() as i64)
            .filter_map(|n| self.rec(n).map(|r| (n, r)))
            .flat_map(|(n, (l, v))| l.fields.iter().zip(v).filter(|(f, _)| is_link(f.1, f.2)).flat_map(move |(_, v)| v.chunks_exact(4).filter(move |c| whole(c, 4) >= n)))
            .count()
    }

    /// The number a record has now, given its number when the file was read.
    pub fn now(&self, was: i64) -> Option<i64> {
        self.was.iter().position(|&w| w == was && w > 0).map(|k| k as i64)
    }

    /// The number a record had when the file was read; 0 for a new one.
    pub fn was(&self, now: i64) -> i64 {
        usize::try_from(now).ok().and_then(|n| self.was.get(n)).copied().unwrap_or(0)
    }

    /// Adds a copy of record `k` just in front of record `before`, takes over that number and returns it.
    /// Records in these files only point back to earlier ones, so a new one must stand before
    /// whatever will use it, and its pattern `k` must stand before it.
    pub fn add_like(&mut self, k: i64, before: i64) -> Result<i64, String> {
        if self.rec(k).is_none() || self.rec(before).is_none() || k >= before {
            return Err("The model has no earlier record to make this one like".into());
        }
        let copy = self.items[self.at[k as usize]].clone();
        let place = self.at[before as usize];
        self.items.insert(place, copy);
        self.renumber(|n| Some(if n >= before { n + 1 } else { n }));
        self.at.insert(before as usize, place);
        self.at[before as usize + 1..].iter_mut().for_each(|a| *a += 1);
        self.was.insert(before as usize, 0);
        // Every point, line and direction has a line in the closing list.
        let list = self.last() as i64;
        if self.kind(list) == "NId" && self.has(list, "id") && self.ints(list, "ref").contains(&k) {
            let (mut refs, mut ids) = (self.ints(list, "ref"), self.ints(list, "id"));
            ids.push(ids.iter().max().copied().unwrap_or(0) + 1);
            refs.push(before);
            self.set_ints(list, "ref", &refs)?;
            self.set_ints(list, "id", &ids)?;
        }
        Ok(before)
    }

    /// Takes a record out. It must not be in use. All later records move up by one number.
    pub fn remove(&mut self, k: i64) -> Result<(), String> {
        self.rec(k).ok_or_else(|| format!("the model has no record {k}"))?;
        if let Some((n, f)) = self.users(k).first() {
            return Err(format!("it is still used by {} {n} ({f})", self.kind(*n)));
        }
        let list = self.last() as i64;
        if self.kind(list) == "NId" && self.has(list, "ref") {
            let (refs, ids) = (self.ints(list, "ref"), self.ints(list, "id"));
            let keep: Vec<usize> = (0..refs.len()).filter(|&n| refs[n] != k).collect();
            if ids.len() == refs.len() {
                self.set_ints(list, "id", &keep.iter().map(|&n| ids[n]).collect::<Vec<_>>())?;
            }
            self.set_ints(list, "ref", &keep.iter().map(|&n| refs[n]).collect::<Vec<_>>())?;
        }
        let place = self.at.remove(k as usize);
        self.was.remove(k as usize);
        self.items.remove(place);
        self.at[k as usize..].iter_mut().for_each(|a| *a -= 1);
        self.renumber(|n| if n == k { None } else { Some(n - i64::from(n > k)) });
        Ok(())
    }

    /// Gives every link its new number.
    fn renumber(&mut self, new: impl Fn(i64) -> Option<i64>) {
        for it in &mut self.items {
            let Item::Rec { layout, vals } = it else { continue };
            for (v, _) in vals.iter_mut().zip(&self.layouts[*layout].fields).filter(|(_, f)| is_link(f.1, f.2)) {
                for c in v.chunks_exact_mut(4) {
                    let n = whole(c, 4);
                    if n > 0 {
                        c.copy_from_slice(&(new(n).unwrap_or(0) as i32).to_le_bytes());
                    }
                }
            }
        }
    }
}

fn whole(v: &[u8], size: u8) -> i64 {
    match (size, v) {
        (1, [a, ..]) => *a as i64,
        (2, [a, b, ..]) => i16::from_le_bytes([*a, *b]) as i64,
        (4, [a, b, c, d, ..]) => i32::from_le_bytes([*a, *b, *c, *d]) as i64,
        _ => 0,
    }
}

fn put_whole(v: i64, size: u8) -> Option<Vec<u8>> {
    match size {
        1 => u8::try_from(v).ok().map(|v| vec![v]),
        2 => i16::try_from(v).ok().map(|v| v.to_le_bytes().to_vec()),
        4 => i32::try_from(v).ok().map(|v| v.to_le_bytes().to_vec()),
        _ => None,
    }
}
