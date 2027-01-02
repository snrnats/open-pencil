use open_pencil_fig::Blobs;
use serde::Serialize;

use super::interner::Mark;
use super::{Error, Kept, Packer, utf16_length};

#[derive(Serialize)]
struct Row {
    kind: &'static str,
    name: String,
    points: Vec<[f64; 2]>,
}

fn row(name: &str, x: f64) -> Row {
    Row {
        kind: "FRAME",
        name: name.to_owned(),
        points: vec![[x, 0.5]],
    }
}

#[test]
fn a_piece_holds_only_what_no_earlier_one_does() {
    let mut packer = Packer::new();
    packer.row(&row("first", 1.5)).unwrap();
    let first = packer.take().unwrap();
    packer.row(&row("first", 1.5)).unwrap();
    let same = packer.take().unwrap();
    // The header, then the row: its template and that nothing differs from it.
    assert_eq!(same.len(), 8 * 4 + 2 * 4);
    assert!(first.len() > same.len());
    packer.row(&row("second", 1.5)).unwrap();
    let named = packer.take().unwrap();
    // One string and its length, and the field that differs.
    assert_eq!(named.len(), same.len() + "second".len() + 4 + 2 * 4);
}

#[test]
fn a_row_is_an_object() {
    let mut packer = Packer::new();
    assert!(matches!(packer.row(&[1, 2]), Err(Error::NotAnObject)));
    assert!(matches!(packer.row(&"text"), Err(Error::NotAnObject)));
    packer.row(&row("after", 1.0)).unwrap();
}

#[test]
fn text_is_measured_as_a_host_holds_it() {
    for text in ["", "plain", "café", "漢字", "👩‍🎨 𝒳"] {
        let units = u32::try_from(text.encode_utf16().count()).unwrap();
        assert_eq!(utf16_length(text.as_bytes()), units, "{text}");
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Outline {
    commands_blob: u32,
}

#[derive(Serialize)]
struct Kinds {
    own: Outline,
    again: Outline,
    missing: Outline,
    source: Kept<Outline>,
}

#[test]
fn a_named_blob_is_written_once_however_often_a_layer_names_it() {
    let blobs = Blobs::from_iter([&b"first"[..], b"second"]);
    let row = Kinds {
        own: Outline { commands_blob: 1 },
        again: Outline { commands_blob: 1 },
        missing: Outline { commands_blob: 7 },
        source: Kept(Outline { commands_blob: 1 }),
    };
    let mut packer = Packer::with_blobs(&blobs);
    packer.row(&row).unwrap();
    let piece = packer.take().unwrap();
    assert!(piece.ends_with(b"second"));
    assert_eq!(packer.bytes.since(&Mark::default()).1, b"second");
    // The outline, the one naming a blob the file lacks, and the kept blob with its own outline.
    assert_eq!(packer.values.since(&Mark::default()).0.count(), 4);

    let mut indexed = Packer::new();
    indexed.row(&row).unwrap();
    assert!(indexed.bytes.since(&Mark::default()).1.is_empty());
}
