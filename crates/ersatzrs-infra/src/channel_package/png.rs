//! Decode static package artwork before accepting it. The shared artwork
//! signature check alone cannot detect truncated pixels or excessive dimensions.

use std::io::Cursor;

const INVALID: &str = "expected a complete, static PNG image";
const TOO_LARGE: &str = "PNG exceeds 4096 pixels per side or 32 MiB decoded";
const MAX_PIXELS_PER_SIDE: u32 = 4096;
const MAX_DECODED_BYTES: usize = 32 * 1024 * 1024;

pub(super) fn validate_png(bytes: &[u8]) -> Result<(), &'static str> {
    decode_static_png(bytes, png::Transformations::IDENTITY).map(|_| ())
}

/// Reuse package dimension, checksum and expansion guards for exported artwork.
pub(crate) fn decode_static_png(
    bytes: &[u8],
    transformations: png::Transformations,
) -> Result<(png::OutputInfo, Vec<u8>), &'static str> {
    let mut input = Cursor::new(bytes);
    let decoded = {
        let mut decoder = png::Decoder::new(&mut input);
        decoder.set_transformations(transformations);
        decoder.set_limits(png::Limits {
            bytes: MAX_DECODED_BYTES,
        });
        decoder.set_ignore_text_chunk(true);
        decoder.set_ignore_iccp_chunk(true);
        decoder.ignore_checksums(false);
        let mut reader = decoder.read_info().map_err(|_| INVALID)?;
        let info = reader.info();
        if info.animation_control.is_some() || info.frame_control.is_some() {
            return Err(INVALID);
        }
        if info.width > MAX_PIXELS_PER_SIDE || info.height > MAX_PIXELS_PER_SIDE {
            return Err(TOO_LARGE);
        }
        let size = reader
            .output_buffer_size()
            .filter(|&size| size <= MAX_DECODED_BYTES)
            .ok_or(TOO_LARGE)?;
        let mut pixels = vec![0; size];
        let output = reader.next_frame(&mut pixels).map_err(|_| INVALID)?;
        reader.finish().map_err(|_| INVALID)?;
        (output, pixels)
    };
    if input.position() != bytes.len() as u64 {
        return Err(INVALID);
    }
    Ok(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(width: u32, animated: bool) -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, width, 1);
            if animated {
                encoder.set_animated(1, 0).unwrap();
            }
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&vec![0; width as usize]).unwrap();
            writer.finish().unwrap();
        }
        bytes
    }

    #[test]
    fn bounds_static_images_before_decoding() {
        assert_eq!(validate_png(&image(4096, false)), Ok(()));
        assert_eq!(validate_png(&image(4097, false)), Err(TOO_LARGE));
        assert_eq!(validate_png(&image(1, true)), Err(INVALID));
    }

    #[test]
    fn rejects_missing_end_corrupt_data_and_trailing_content() {
        let mut bytes = image(1, false);
        assert_eq!(validate_png(&bytes[..bytes.len() - 12]), Err(INVALID));
        let offset = bytes.windows(4).position(|w| w == b"IDAT").unwrap() + 4;
        bytes[offset] ^= 1;
        assert_eq!(validate_png(&bytes), Err(INVALID));
        bytes[offset] ^= 1;
        bytes.extend_from_slice(b"trailing content");
        assert_eq!(validate_png(&bytes), Err(INVALID));
    }
}
