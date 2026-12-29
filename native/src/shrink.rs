//! Makes the streams of a new file smaller: plain and outdated encodings are replaced by Flate, and when asked for everything is
//! compressed again. As `render/shrink.blood` does.
use crate::file::{deflated, name, put_value};
use hayro_interpret::hayro_syntax::Filter;
use hayro_interpret::hayro_syntax::object::{Array, MaybeRef, Object, Stream};

/// Shorter streams are not worth a filter.
const MIN_PACKED: usize = 48;
/// Bytes that a stream may unpack to here.
const MOST: usize = 512 << 20;

/// Another way to write a stream: the entries that go, those that come, and the bytes.
pub struct Repacked {
    pub drop: &'static [&'static [u8]],
    pub entries: Vec<u8>,
    pub data: Vec<u8>,
}

/// Every entry that says how a stream is packed.
const PACKING: &[&[u8]] = &[b"Length", b"Filter", b"DecodeParms", b"DP"];

pub fn repacked(s: &Stream<'_>, smaller: bool, level: u8) -> Option<Repacked> {
    let d = s.dict();
    // The bytes of a few streams are in another file.
    if d.contains_key("F") {
        return None;
    }
    let filters = s.filters();
    let count = match d.get::<Object<'_>>("Filter") {
        None => 0,
        Some(Object::Array(a)) => a.raw_iter().count(),
        Some(_) => 1,
    };
    // One that hayro doesn't know.
    if filters.len() != count {
        return None;
    }
    let raw = s.raw_data();
    // The cipher of its own that a stream names is undone in `raw`.
    let sealed = filters.first() == Some(&Filter::Crypt);
    if filters.is_empty() && name(d, "Type") == b"Metadata" {
        // Programs that know nothing of PDF look for this one.
        return None;
    }
    if filters[..] == [Filter::FlateDecode] {
        let bare = smaller.then(|| miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&raw, MOST).ok()).flatten()?;
        let data = deflated(&bare, level);
        return (data.len() < raw.len()).then_some(Repacked { drop: &[b"Length"], entries: vec![], data });
    }
    use Filter::*;
    if filters[..] == [Crypt] && name(d, "Type") == b"Metadata" {
        return Some(Repacked { drop: PACKING, entries: vec![], data: raw.into_owned() });
    }
    if filters.iter().all(|f| matches!(f, Crypt | FlateDecode | LzwDecode | Ascii85Decode | AsciiHexDecode | RunLengthDecode)) {
        if raw.len() < MIN_PACKED && !sealed {
            return None;
        }
        if let Ok(bare) = s.decoded_data() {
            let data = deflated(&bare, level);
            if data.len() < raw.len() {
                return Some(Repacked { drop: PACKING, entries: b"/Filter/FlateDecode".to_vec(), data });
            }
            if sealed {
                return Some(Repacked { drop: PACKING, entries: vec![], data: bare.into_owned() });
            }
        }
    }
    if !sealed {
        return None;
    }
    // The others stay.
    let mut entries = vec![];
    for (key, of) in [("Filter", d.get::<Array<'_>>("Filter")), ("DecodeParms", d.get::<Array<'_>>("DecodeParms"))] {
        let Some(all) = of else { continue };
        entries.extend(format!("/{key}[").as_bytes());
        for i in all.raw_iter().skip(1) {
            put_plain(&mut entries, i);
        }
        entries.push(b']');
    }
    Some(Repacked { drop: PACKING, entries, data: raw.into_owned() })
}

/// Writes a filter or its settings. References would have to be followed, which no such file is known to need.
fn put_plain(out: &mut Vec<u8>, v: MaybeRef<Object<'_>>) {
    match v {
        MaybeRef::Ref(_) => out.extend(b" null"),
        v => {
            put_value(out, &v, 0);
            out.push(b' ');
        }
    }
}
