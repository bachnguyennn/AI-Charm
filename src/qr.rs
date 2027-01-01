use crate::raster::Rect;
use qrcodegen_no_heap::{DataTooLong, QrCode, QrCodeEcc, Version};

pub const PORTFOLIO_URL: &str = "https://bachnguyennn.github.io/";

const QR_DARK_COLOR: u32 = 0x001A_1210;
const QR_LIGHT_COLOR: u32 = 0x00FF_FFFF;
const QUIET_ZONE_MODULES: usize = 4;
const MAX_QR_PIXELS: usize = 252;
const MAX_VERSION: Version = Version::new(10);

/// Memory that holds an encoded QR code.
pub type QrStorage = [u8; MAX_VERSION.buffer_len()];
pub const EMPTY_QR_STORAGE: QrStorage = [0; MAX_VERSION.buffer_len()];

pub fn encode_portfolio_qr(storage: &mut QrStorage) -> Result<QrCode<'_>, DataTooLong> {
    encode_qr(PORTFOLIO_URL, storage)
}

pub fn encode_qr<'a>(text: &str, storage: &'a mut QrStorage) -> Result<QrCode<'a>, DataTooLong> {
    QrCode::encode_text(
        text,
        &mut EMPTY_QR_STORAGE.clone(),
        storage,
        QrCodeEcc::High,
        Version::MIN,
        MAX_VERSION,
        None,
        true,
    )
}

/// Returns the area of the code with its white border.
pub fn draw_qr_code(
    buffer: &mut [u32],
    width: usize,
    height: usize,
    qr_code: &QrCode,
) -> Result<Rect, &'static str> {
    let Some(required_len) = width.checked_mul(height) else {
        return Err("QR framebuffer dimensions overflow");
    };
    if width == 0 || height == 0 || buffer.len() < required_len {
        return Err("QR framebuffer is smaller than its dimensions");
    }

    let module_count = qr_code.size() as usize;
    let total_modules = module_count + QUIET_ZONE_MODULES * 2;
    let scale = (MAX_QR_PIXELS / total_modules).max(1);
    let rendered_size = total_modules * scale;
    if rendered_size > width.min(height) {
        return Err("QR code does not fit in the framebuffer");
    }

    let start_x = (width - rendered_size) / 2;
    let start_y = (height - rendered_size) / 2;
    for pixel_y in 0..rendered_size {
        let module_y = (pixel_y / scale) as i32 - QUIET_ZONE_MODULES as i32;
        for pixel_x in 0..rendered_size {
            let module_x = (pixel_x / scale) as i32 - QUIET_ZONE_MODULES as i32;
            let is_dark = module_x >= 0
                && module_y >= 0
                && module_x < qr_code.size()
                && module_y < qr_code.size()
                && qr_code.get_module(module_x, module_y);
            buffer[(start_y + pixel_y) * width + start_x + pixel_x] = if is_dark {
                QR_DARK_COLOR
            } else {
                QR_LIGHT_COLOR
            };
        }
    }

    Ok(Rect {
        left: start_x as i32,
        top: start_y as i32,
        right: (start_x + rendered_size) as i32,
        bottom: (start_y + rendered_size) as i32,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        EMPTY_QR_STORAGE, PORTFOLIO_URL, QR_DARK_COLOR, QR_LIGHT_COLOR, draw_qr_code,
        encode_portfolio_qr,
    };
    use quircs::Quirc;

    #[test]
    fn generated_portfolio_qr_decodes_to_the_configured_url() {
        let mut storage = EMPTY_QR_STORAGE;
        let qr_code = encode_portfolio_qr(&mut storage).unwrap();
        let width = 360;
        let height = 360;
        let mut buffer = vec![0; width * height];

        draw_qr_code(&mut buffer, width, height, &qr_code).unwrap();

        let grayscale = buffer
            .iter()
            .map(|pixel| if *pixel == QR_DARK_COLOR { 0 } else { 255 })
            .collect::<Vec<_>>();
        let decoded_payload = Quirc::new()
            .identify(width, height, &grayscale)
            .filter_map(Result::ok)
            .find_map(|code| code.decode().ok())
            .expect("The rendered QR code should be independently decodable")
            .payload;

        assert_eq!(String::from_utf8(decoded_payload).unwrap(), PORTFOLIO_URL);
    }

    #[test]
    fn renderer_preserves_pixels_outside_the_centered_qr_area() {
        let mut storage = EMPTY_QR_STORAGE;
        let qr_code = encode_portfolio_qr(&mut storage).unwrap();
        let width = 360;
        let height = 360;
        let background = 0x0018_1818;
        let mut buffer = vec![background; width * height];

        let area = draw_qr_code(&mut buffer, width, height, &qr_code).unwrap();

        for (index, pixel) in buffer.iter().enumerate() {
            let (x, y) = ((index % width) as i32, (index / width) as i32);
            let inside =
                (area.left..area.right).contains(&x) && (area.top..area.bottom).contains(&y);
            assert_eq!(*pixel != background, inside, "{x},{y}");
        }
        assert!(buffer.contains(&QR_LIGHT_COLOR));
        assert!(buffer.contains(&QR_DARK_COLOR));
    }

    #[test]
    fn renderer_rejects_short_framebuffers() {
        let mut storage = EMPTY_QR_STORAGE;
        let qr_code = encode_portfolio_qr(&mut storage).unwrap();
        let mut short_buffer = vec![0; 10];
        assert!(draw_qr_code(&mut short_buffer, 360, 360, &qr_code).is_err());

        let mut narrow_buffer = vec![0; 100 * 360];
        assert!(draw_qr_code(&mut narrow_buffer, 100, 360, &qr_code).is_err());
    }
}
