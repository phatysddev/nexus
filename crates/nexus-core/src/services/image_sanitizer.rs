use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::NexusError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SanitizedImage {
    pub bytes: Vec<u8>,
    pub mime_type: String,
    pub extension: &'static str,
    pub width: u32,
    pub height: u32,
    pub sha256: String,
    pub exif_stripped: bool,
    pub original_size_bytes: u64,
}

const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

/// Validates PNG, JPEG, or WebP bytes, enforces `max_bytes`, extracts image
/// dimensions, computes SHA-256, and strips EXIF/metadata chunks when `strip_exif == true`.
pub fn validate_and_sanitize_image(
    raw: &[u8],
    max_bytes: u64,
    strip_exif: bool,
) -> Result<SanitizedImage, NexusError> {
    if raw.is_empty() {
        return Err("Reference image payload is empty.".into());
    }
    let original_size_bytes = raw.len() as u64;
    if original_size_bytes > max_bytes {
        return Err(format!(
            "Reference image ({original_size_bytes} bytes) exceeds maxReferenceImageBytes limit ({max_bytes} bytes)."
        )
        .into());
    }

    let (bytes, mime_type, extension, width, height, exif_stripped) = if raw.starts_with(PNG_SIG) {
        let (cleaned, w, h, stripped) = sanitize_png(raw, strip_exif)?;
        (cleaned, "image/png".to_string(), "png", w, h, stripped)
    } else if raw.len() >= 2 && raw[0] == 0xFF && raw[1] == 0xD8 {
        let (cleaned, w, h, stripped) = sanitize_jpeg(raw, strip_exif)?;
        (cleaned, "image/jpeg".to_string(), "jpg", w, h, stripped)
    } else if raw.len() >= 12 && &raw[0..4] == b"RIFF" && &raw[8..12] == b"WEBP" {
        let (cleaned, w, h, stripped) = sanitize_webp(raw, strip_exif)?;
        (cleaned, "image/webp".to_string(), "webp", w, h, stripped)
    } else {
        return Err(
            "Unsupported image format. Only PNG, JPEG, and WebP reference images are supported."
                .into(),
        );
    };

    let sha256 = sha256_hex(&bytes);
    Ok(SanitizedImage {
        bytes,
        mime_type,
        extension,
        width,
        height,
        sha256,
        exif_stripped,
        original_size_bytes,
    })
}

/// Resolves `relative_path` strictly inside `base_dir`, denying traversal (`..`),
/// absolute paths, and symlink escapes.
pub fn resolve_safe_asset_path(base_dir: &Path, relative_path: &str) -> Result<PathBuf, NexusError> {
    let trimmed = relative_path.trim();
    if trimmed.is_empty() {
        return Err("Asset path cannot be empty.".into());
    }
    let rel = Path::new(trimmed);
    if rel.is_absolute()
        || rel.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(format!("Path traversal denied for asset `{trimmed}`.").into());
    }

    std::fs::create_dir_all(base_dir)?;
    let canonical_base = base_dir.canonicalize()?;
    let joined = canonical_base.join(rel);

    if joined.exists() {
        let canonical = joined.canonicalize()?;
        if !canonical.starts_with(&canonical_base) {
            return Err(format!("Asset `{trimmed}` escapes NEXUS assets directory.").into());
        }
        return Ok(canonical);
    }

    let mut cursor = joined.as_path();
    let mut tail = Vec::new();
    while !cursor.exists() {
        let Some(name) = cursor.file_name() else {
            break;
        };
        tail.push(name.to_os_string());
        let Some(parent) = cursor.parent() else {
            break;
        };
        cursor = parent;
    }
    let mut resolved = cursor.canonicalize()?;
    for seg in tail.into_iter().rev() {
        resolved.push(seg);
    }
    if !resolved.starts_with(&canonical_base) {
        return Err(format!("Asset `{trimmed}` escapes NEXUS assets directory.").into());
    }
    Ok(resolved)
}

pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn sanitize_png(raw: &[u8], strip_exif: bool) -> Result<(Vec<u8>, u32, u32, bool), NexusError> {
    let mut pos = PNG_SIG.len();
    let mut out = Vec::with_capacity(raw.len());
    out.extend_from_slice(PNG_SIG);

    let mut width = 0u32;
    let mut height = 0u32;
    let mut saw_ihdr = false;
    let mut stripped_any = false;

    while pos + 12 <= raw.len() {
        let len = u32::from_be_bytes([raw[pos], raw[pos + 1], raw[pos + 2], raw[pos + 3]]) as usize;
        let chunk_type = &raw[pos + 4..pos + 8];
        let total = 12usize
            .checked_add(len)
            .ok_or_else(|| NexusError::Message("Corrupt PNG chunk length.".into()))?;
        if pos + total > raw.len() {
            return Err("Truncated PNG chunk.".into());
        }
        let data = &raw[pos + 8..pos + 8 + len];
        if chunk_type == b"IHDR" {
            if len < 8 {
                return Err("Invalid PNG IHDR chunk.".into());
            }
            width = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
            height = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
            saw_ihdr = true;
        }

        let is_meta = matches!(
            chunk_type,
            b"eXIf" | b"tEXt" | b"zTXt" | b"iTXt" | b"tIME"
        );
        if strip_exif && is_meta {
            stripped_any = true;
        } else {
            out.extend_from_slice(&raw[pos..pos + total]);
        }

        pos += total;
        if chunk_type == b"IEND" {
            break;
        }
    }

    if !saw_ihdr || width == 0 || height == 0 {
        return Err("Invalid PNG image: missing IHDR dimensions.".into());
    }

    Ok((out, width, height, stripped_any))
}

fn sanitize_jpeg(raw: &[u8], strip_exif: bool) -> Result<(Vec<u8>, u32, u32, bool), NexusError> {
    let mut out = Vec::with_capacity(raw.len());
    out.extend_from_slice(&raw[0..2]);

    let mut pos = 2usize;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut stripped_any = false;

    while pos < raw.len() {
        if raw[pos] != 0xFF {
            return Err("Invalid JPEG marker framing.".into());
        }
        while pos < raw.len() && raw[pos] == 0xFF {
            pos += 1;
        }
        if pos >= raw.len() {
            break;
        }
        let marker = raw[pos];
        pos += 1;

        if marker == 0xD9 {
            out.extend_from_slice(&[0xFF, 0xD9]);
            break;
        }
        if marker == 0x00 || marker == 0x01 || (0xD0..=0xD8).contains(&marker) {
            out.extend_from_slice(&[0xFF, marker]);
            continue;
        }

        if pos + 2 > raw.len() {
            return Err("Truncated JPEG segment length.".into());
        }
        let seg_len = u16::from_be_bytes([raw[pos], raw[pos + 1]]) as usize;
        if seg_len < 2 || pos + seg_len > raw.len() {
            return Err("Invalid JPEG segment length.".into());
        }
        let seg_end = pos + seg_len;
        let seg_data = &raw[pos + 2..seg_end];

        let is_sof = matches!(
            marker,
            0xC0 | 0xC1 | 0xC2 | 0xC3 | 0xC5 | 0xC6 | 0xC7 | 0xC9 | 0xCA | 0xCB
        );
        if is_sof && seg_data.len() >= 5 {
            height = u16::from_be_bytes([seg_data[1], seg_data[2]]) as u32;
            width = u16::from_be_bytes([seg_data[3], seg_data[4]]) as u32;
        }

        if marker == 0xDA {
            // Start of Scan: copy header + entropy data through end of image.
            out.extend_from_slice(&[0xFF, marker]);
            out.extend_from_slice(&raw[pos..]);
            break;
        }

        let is_meta = matches!(marker, 0xE1 | 0xED | 0xFE);
        if strip_exif && is_meta {
            stripped_any = true;
        } else {
            out.extend_from_slice(&[0xFF, marker]);
            out.extend_from_slice(&raw[pos..seg_end]);
        }

        pos = seg_end;
    }

    if width == 0 || height == 0 {
        return Err("Invalid JPEG image: missing SOF dimensions.".into());
    }

    Ok((out, width, height, stripped_any))
}

fn sanitize_webp(raw: &[u8], strip_exif: bool) -> Result<(Vec<u8>, u32, u32, bool), NexusError> {
    let mut pos = 12usize;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut stripped_any = false;
    let mut chunks: Vec<([u8; 4], Vec<u8>)> = Vec::new();

    while pos + 8 <= raw.len() {
        let fourcc = [raw[pos], raw[pos + 1], raw[pos + 2], raw[pos + 3]];
        let size = u32::from_le_bytes([raw[pos + 4], raw[pos + 5], raw[pos + 6], raw[pos + 7]]) as usize;
        let payload_start = pos + 8;
        let payload_end = payload_start
            .checked_add(size)
            .ok_or_else(|| NexusError::Message("Corrupt WebP chunk size.".into()))?;
        if payload_end > raw.len() {
            return Err("Truncated WebP chunk.".into());
        }
        let mut payload = raw[payload_start..payload_end].to_vec();
        let padded = size + (size % 2);
        pos = payload_start + padded;

        match &fourcc {
            b"VP8 " if payload.len() >= 10
                && payload[3] == 0x9D
                && payload[4] == 0x01
                && payload[5] == 0x2A =>
            {
                width = (u16::from_le_bytes([payload[6], payload[7]]) & 0x3FFF) as u32;
                height = (u16::from_le_bytes([payload[8], payload[9]]) & 0x3FFF) as u32;
            }
            b"VP8L" if payload.len() >= 5 && payload[0] == 0x2F => {
                let bits = u32::from_le_bytes([payload[1], payload[2], payload[3], payload[4]]);
                width = (bits & 0x3FFF) + 1;
                height = ((bits >> 14) & 0x3FFF) + 1;
            }
            b"VP8X" if payload.len() >= 10 => {
                width = 1 + u32::from_le_bytes([payload[4], payload[5], payload[6], 0]);
                height = 1 + u32::from_le_bytes([payload[7], payload[8], payload[9], 0]);
                if strip_exif && (payload[0] & 0x0C) != 0 {
                    payload[0] &= !0x0C; // clear EXIF (0x08) and XMP (0x04) flags
                    stripped_any = true;
                }
            }
            _ => {}
        }

        if strip_exif && (&fourcc == b"EXIF" || &fourcc == b"XMP ") {
            stripped_any = true;
            continue;
        }

        chunks.push((fourcc, payload));
    }

    if width == 0 || height == 0 {
        return Err("Invalid WebP image: missing frame dimensions.".into());
    }

    let mut body = Vec::with_capacity(raw.len());
    body.extend_from_slice(b"WEBP");
    for (fourcc, payload) in chunks {
        body.extend_from_slice(&fourcc);
        body.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        body.extend_from_slice(&payload);
        if payload.len() % 2 == 1 {
            body.push(0);
        }
    }
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);

    Ok((out, width, height, stripped_any))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tempfile::TempDir;

    fn make_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(12 + data.len());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        out.extend_from_slice(&[0, 0, 0, 0]);
        out
    }

    pub(crate) fn minimal_png(width: u32, height: u32, with_exif: bool) -> Vec<u8> {
        let mut out = PNG_SIG.to_vec();
        let mut ihdr = Vec::with_capacity(13);
        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        out.extend_from_slice(&make_chunk(b"IHDR", &ihdr));
        if with_exif {
            out.extend_from_slice(&make_chunk(b"eXIf", b"GPS-LAT-LON-SECRET"));
            out.extend_from_slice(&make_chunk(b"tEXt", b"Software\0CameraSecret"));
        }
        out.extend_from_slice(&make_chunk(b"IDAT", b"\x78\x9c\x63\x00\x00\x00\x02\x00\x01"));
        out.extend_from_slice(&make_chunk(b"IEND", b""));
        out
    }

    pub(crate) fn minimal_jpeg(width: u16, height: u16, with_exif: bool) -> Vec<u8> {
        let mut out = vec![0xFF, 0xD8];
        if with_exif {
            let exif_payload = b"Exif\0\0GPS_COORDS_SECRET";
            let len = (exif_payload.len() + 2) as u16;
            out.extend_from_slice(&[0xFF, 0xE1]);
            out.extend_from_slice(&len.to_be_bytes());
            out.extend_from_slice(exif_payload);
        }
        // SOF0: precision(1), height(2), width(2), components(1) + 3 bytes
        let sof = [
            8u8,
            (height >> 8) as u8,
            height as u8,
            (width >> 8) as u8,
            width as u8,
            1,
            1,
            0x11,
            0,
        ];
        out.extend_from_slice(&[0xFF, 0xC0]);
        out.extend_from_slice(&((sof.len() + 2) as u16).to_be_bytes());
        out.extend_from_slice(&sof);
        out.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x08, 1, 1, 0, 0, 63, 0, 0x00, 0xFF, 0xD9]);
        out
    }

    #[test]
    fn validates_and_strips_exif_from_png_and_jpeg() {
        let png = minimal_png(64, 48, true);
        let cleaned_png = validate_and_sanitize_image(&png, 10_485_760, true).unwrap();
        assert_eq!(cleaned_png.mime_type, "image/png");
        assert_eq!((cleaned_png.width, cleaned_png.height), (64, 48));
        assert!(cleaned_png.exif_stripped);
        assert!(!cleaned_png.bytes.windows(4).any(|w| w == b"eXIf"));
        assert!(!cleaned_png.bytes.windows(10).any(|w| w == b"GPS-LAT-LO"));

        let jpg = minimal_jpeg(320, 240, true);
        let cleaned_jpg = validate_and_sanitize_image(&jpg, 10_485_760, true).unwrap();
        assert_eq!(cleaned_jpg.mime_type, "image/jpeg");
        assert_eq!((cleaned_jpg.width, cleaned_jpg.height), (320, 240));
        assert!(cleaned_jpg.exif_stripped);
        assert!(!cleaned_jpg.bytes.windows(15).any(|w| w == b"GPS_COORDS_SECR"));
    }

    #[test]
    fn enforces_max_bytes_format_and_path_traversal_denial() {
        let png = minimal_png(16, 16, false);
        let too_big = validate_and_sanitize_image(&png, 16, true).unwrap_err();
        assert!(too_big.to_string().contains("maxReferenceImageBytes"));

        let bad_fmt = validate_and_sanitize_image(b"not an image", 1024, true).unwrap_err();
        assert!(bad_fmt.to_string().contains("Unsupported image format"));

        let dir = TempDir::new().unwrap();
        let err = resolve_safe_asset_path(dir.path(), "../escape.png").unwrap_err();
        assert!(err.to_string().contains("traversal"));
    }
}
