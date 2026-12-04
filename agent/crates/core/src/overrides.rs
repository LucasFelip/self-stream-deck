//! A name or a picture of the person's own over an app's (`appOverrides` in `config.json`): what may be kept. It applies to pinned and
//! added apps alike, and taking it away brings the original back.
use std::collections::HashMap;
use std::io::Cursor;

use serde_json::Value;

use crate::custom::check_name;

pub const MAX_ICON_BYTES: usize = 256 * 1024;
pub const MAX_ICON_SIDE: u32 = 256;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Override {
    pub name: Option<String>,
    /// SHA-1 (hex) of the picture kept in `custom-icons/<id>.png`: part of its address, so panels fetch a new one
    pub icon: Option<String>,
}

/// The ids this applies to: of a pinned shortcut or of an added app. It also names a file, so nothing else gets through.
fn is_app_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// The overrides of the config; what is not valid is left out, field by field.
pub fn parse(value: Option<&Value>) -> HashMap<String, Override> {
    let Some(Value::Object(map)) = value else {
        return HashMap::new();
    };
    map.iter()
        .filter(|(id, _)| is_app_id(id))
        .map(|(id, entry)| {
            let text = |key: &str| entry.get(key).and_then(Value::as_str);
            let found = Override {
                name: text("name").and_then(|name| check_name(name).ok()),
                icon: text("icon")
                    .filter(|hash| hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
                    .map(str::to_owned),
            };
            (id.clone(), found)
        })
        .filter(|(_, found)| *found != Override::default())
        .collect()
}

/// Whether these bytes are a whole PNG picture of up to 256×256 and 256 KB: every chunk read, every pixel decoded, ending where a PNG
/// ends.
pub fn is_icon(bytes: &[u8]) -> bool {
    // the last chunk of every PNG: no data, "IEND" and its checksum
    const END: [u8; 12] = [0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82];
    if bytes.len() > MAX_ICON_BYTES || !bytes.ends_with(&END) {
        return false;
    }
    let mut decoder = png::Decoder::new_with_limits(
        Cursor::new(bytes),
        png::Limits {
            bytes: 4 * 1024 * 1024,
        },
    );
    decoder.set_ignore_text_chunk(true);
    let Ok(mut reader) = decoder.read_info() else {
        return false;
    };
    let (width, height) = (reader.info().width, reader.info().height);
    let fits = |side: u32| (1..=MAX_ICON_SIDE).contains(&side);
    if !fits(width) || !fits(height) {
        return false;
    }
    let Some(size) = reader.output_buffer_size() else {
        return false;
    };
    let mut pixels = vec![0; size];
    reader.next_frame(&mut pixels).is_ok() && reader.finish().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn png_of(width: u32, height: u32) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, width, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer
                .write_image_data(&vec![7; (width * height * 4) as usize])
                .unwrap();
        }
        out
    }

    /// The checksum of a PNG chunk (CRC-32 over its name and data).
    fn crc(bytes: &[u8]) -> u32 {
        !bytes.iter().fold(!0u32, |mut crc, &byte| {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1));
            }
            crc
        })
    }

    /// The same picture with another width written in its header (and the header's checksum made right again).
    fn claiming(mut png: Vec<u8>, width: u32) -> Vec<u8> {
        png[16..20].copy_from_slice(&width.to_be_bytes());
        let sum = crc(&png[12..29]);
        png[29..33].copy_from_slice(&sum.to_be_bytes());
        png
    }

    #[test]
    fn only_a_whole_small_png_is_an_icon() {
        for (width, height) in [(1, 1), (64, 64), (256, 256), (256, 10)] {
            assert!(is_icon(&png_of(width, height)), "{width}x{height}");
        }
        assert!(!is_icon(&png_of(257, 1)));
        assert!(!is_icon(&png_of(1, 257)));
        let good = png_of(32, 32);
        assert!(!is_icon(b""));
        assert!(!is_icon(b"GIF89a"));
        assert!(!is_icon(&[0xff, 0xd8, 0xff, 0xe0, 0, 0]));
        for cut in [8, 20, 40, good.len() / 2, good.len() - 1, good.len() - 12] {
            assert!(!is_icon(&good[..cut]), "cut at {cut}");
        }
        // an end glued onto half a picture
        let mut glued = good[..good.len() / 2].to_vec();
        glued.extend_from_slice(&good[good.len() - 12..]);
        assert!(!is_icon(&glued));
        // a header that claims another size: with a wrong checksum, bigger than the data, or huge
        let mut forged = good.clone();
        forged[19] = 200;
        assert!(!is_icon(&forged));
        assert!(!is_icon(&claiming(good.clone(), 200)));
        assert!(!is_icon(&claiming(good.clone(), 100_000)));
        assert!(!is_icon(&claiming(good.clone(), 0)));
        // something after the end, and a picture over the limit
        let mut tail = good.clone();
        tail.extend_from_slice(b"extra");
        assert!(!is_icon(&tail));
        assert!(!is_icon(&vec![0; MAX_ICON_BYTES + 1]));
    }

    #[test]
    fn a_hand_edited_list_keeps_the_good_fields() {
        let hash = "a".repeat(40);
        let found = parse(Some(&json!({
            "aaaa": { "name": " Meu ", "icon": hash },
            "bbbb": { "name": "", "icon": "../../x" },
            "cccc": { "name": 3, "icon": "b".repeat(40) },
            "../x": { "name": "n" },
            "dddd": "nada",
        })));
        assert_eq!(found.len(), 2);
        assert_eq!(found["aaaa"].name.as_deref(), Some("Meu"));
        assert_eq!(found["aaaa"].icon.as_deref(), Some(hash.as_str()));
        assert_eq!(found["cccc"].name, None);
        assert!(parse(Some(&json!([]))).is_empty() && parse(None).is_empty());
    }
}
