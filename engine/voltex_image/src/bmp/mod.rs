//! 무압축 24/32bpp BMP 디코더 → RGBA8.

/// In-memory decoded BMP image (RGBA pixel rows).
pub struct BmpImage {
    /// Pixel width.
    pub width: u32,
    /// Pixel height.
    pub height: u32,
    /// Pixel data — `width * height * 4` bytes, RGBA.
    pub pixels: Vec<u8>,
}

/// Hard cap on either dimension we'll decode. Matches the typical GPU texture
/// limit (`max_texture_dimension_2d = 16384`) on desktop adapters and prevents
/// adversarial BMP headers from triggering huge allocations or arithmetic
/// overflow on the size computation below.
pub const BMP_MAX_DIMENSION: u32 = 16_384;

/// BITMAPFILEHEADER(14) + BITMAPINFOHEADER(40).
const BMP_HEADER_SIZE: usize = 54;

/// Decode an uncompressed 24- or 32-bit BMP into top-down RGBA8 rows.
pub fn parse_bmp(data: &[u8]) -> crate::Result<BmpImage> {
    let header = BmpHeader::parse(data)?;
    let row_size = checked_row_size(data, &header)?;
    let pixels = to_top_down_rgba(data, &header, row_size)?;
    Ok(BmpImage { width: header.width, height: header.height, pixels })
}

struct BmpHeader {
    pixel_offset: usize,
    width: u32,
    height: u32,
    bits_per_pixel: usize,
    /// 양수 높이 = 아래 행부터 저장된 비트맵.
    bottom_up: bool,
}

impl BmpHeader {
    fn parse(data: &[u8]) -> crate::Result<Self> {
        if data.len() < BMP_HEADER_SIZE {
            return Err(format!("BMP too small: {} bytes", data.len()).into());
        }
        if data[0] != b'B' || data[1] != b'M' {
            return Err("Not a BMP file: missing 'BM' signature".into());
        }

        let pixel_offset = u32::from_le_bytes(data[10..14].try_into().unwrap()) as usize;
        let width_raw = i32::from_le_bytes(data[18..22].try_into().unwrap());
        let height_raw = i32::from_le_bytes(data[22..26].try_into().unwrap());
        let bpp = u16::from_le_bytes(data[28..30].try_into().unwrap());
        let compression = u32::from_le_bytes(data[30..34].try_into().unwrap());

        if bpp != 24 && bpp != 32 {
            return Err(format!("Unsupported BMP bpp: {} (only 24 and 32 supported)", bpp).into());
        }
        if compression != 0 {
            return Err(format!(
                "Unsupported BMP compression: {} (only 0/uncompressed supported)",
                compression
            )
            .into());
        }

        let width = width_raw.unsigned_abs();
        let height = height_raw.unsigned_abs();

        if width == 0 || height == 0 {
            return Err(format!("BMP zero dimension: {}x{}", width, height).into());
        }
        if width > BMP_MAX_DIMENSION || height > BMP_MAX_DIMENSION {
            return Err(format!(
                "BMP exceeds max dimension {}: {}x{}",
                BMP_MAX_DIMENSION, width, height
            )
            .into());
        }

        Ok(Self {
            pixel_offset,
            width,
            height,
            bits_per_pixel: bpp as usize,
            bottom_up: height_raw > 0,
        })
    }
}

/// 한 행의 바이트 수. 픽셀 데이터가 파일 안에 다 있는지도 함께 확인한다.
fn checked_row_size(data: &[u8], header: &BmpHeader) -> crate::Result<usize> {
    // 각 행은 4바이트 경계로 패딩된다.
    let row_size = header
        .bits_per_pixel
        .checked_mul(header.width as usize)
        .ok_or("BMP row size overflow")?
        .div_ceil(32)
        .checked_mul(4)
        .ok_or("BMP row size overflow")?;
    let row_bytes = row_size
        .checked_mul(header.height as usize)
        .ok_or("BMP pixel block size overflow")?;
    let required_data_size = header
        .pixel_offset
        .checked_add(row_bytes)
        .ok_or("BMP data offset overflow")?;

    if data.len() < required_data_size {
        return Err(format!(
            "BMP data too small: need {} bytes, got {}",
            required_data_size,
            data.len()
        )
        .into());
    }
    Ok(row_size)
}

fn to_top_down_rgba(data: &[u8], header: &BmpHeader, row_size: usize) -> crate::Result<Vec<u8>> {
    let (width, height) = (header.width as usize, header.height as usize);
    let bytes_per_pixel = header.bits_per_pixel / 8;
    let rgba_size = width
        .checked_mul(height)
        .and_then(|v| v.checked_mul(4))
        .ok_or("BMP output size overflow")?;

    let mut pixels = Vec::with_capacity(rgba_size);
    for row in 0..height {
        let src_row = if header.bottom_up { height - 1 - row } else { row };
        let row_start = header.pixel_offset + src_row * row_size;
        let row_pixels = &data[row_start..row_start + width * bytes_per_pixel];
        for pixel in row_pixels.chunks_exact(bytes_per_pixel) {
            // BMP는 BGR(A) 순서다.
            let alpha = pixel.get(3).copied().unwrap_or(255);
            pixels.extend_from_slice(&[pixel[2], pixel[1], pixel[0], alpha]);
        }
    }
    Ok(pixels)
}

#[cfg(test)]
mod tests;
