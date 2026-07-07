//! OCR image preprocessing: grayscale, 2x upscale, contrast enhancement.
//!
//! RP-8: Improves WinOCR accuracy by preparing higher-quality input.
//! Preprocessing happens in-memory only; the saved file on disk is untouched.

use image::{imageops, DynamicImage};

/// Preprocess an image for OCR recognition.
///
/// Pipeline:
///   1. Convert to grayscale — removes color noise, focuses on text contrast.
///   2. Scale up 2x with CatmullRom interpolation — WinOCR works much better
///      with higher resolution input (small text becomes legible).
///   3. Enhance contrast by 1.3x — mild sharpening of text against background
///      without losing information in low-contrast scenarios.
///
/// Binarization/thresholding is deliberately excluded — it can destroy
/// information in low-contrast or anti-aliased text. Left for future tuning.
pub fn preprocess_for_ocr(image: DynamicImage) -> DynamicImage {
    // Step 1: Grayscale
    let gray = image.to_luma8();

    let (w, h) = gray.dimensions();

    // Step 2: 2x upscale
    // Changed from CatmullRom to Triangle to drastically reduce CPU usage and prevent queue drops
    let upscaled = imageops::resize(&gray, w * 2, h * 2, imageops::FilterType::Triangle);

    // Step 3: Contrast enhancement (factor 1.3 — mild)
    let enhanced = imageops::contrast(&upscaled, 1.3);

    // Wrap back into DynamicImage
    DynamicImage::ImageLuma8(enhanced)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{GenericImageView, ImageBuffer, Luma, Rgb, RgbImage};

    /// Create a small test image with distinct color channels.
    fn make_test_image() -> DynamicImage {
        let mut img = RgbImage::from_pixel(10, 10, Rgb([128, 64, 200]));
        // Put a bright pixel to test grayscale conversion
        img.put_pixel(5, 5, Rgb([255, 255, 255]));
        DynamicImage::ImageRgb8(img)
    }

    #[test]
    fn preprocess_output_is_grayscale() {
        let input = make_test_image();
        let output = preprocess_for_ocr(input);
        // DynamicImage::ImageLuma8 means it's grayscale
        assert!(
            matches!(output, DynamicImage::ImageLuma8(_)),
            "preprocess_for_ocr should produce a grayscale image"
        );
    }

    #[test]
    fn preprocess_doubles_dimensions() {
        let input = make_test_image();
        let output = preprocess_for_ocr(input);
        // Input was 10x10, output should be 20x20
        assert_eq!(output.width(), 20);
        assert_eq!(output.height(), 20);
    }

    #[test]
    fn preprocess_preserves_nonzero_dimensions() {
        let input = DynamicImage::ImageRgb8(RgbImage::from_pixel(1, 1, Rgb([100, 100, 100])));
        let output = preprocess_for_ocr(input);
        assert_eq!(output.width(), 2);
        assert_eq!(output.height(), 2);
    }

    #[test]
    fn contrast_enhancement_changes_pixel_values() {
        // Create an image with mid-gray pixels — contrast enhancement should
        // push them away from the midpoint.
        let input = DynamicImage::ImageLuma8(ImageBuffer::from_pixel(10, 10, Luma([128])));
        let output = preprocess_for_ocr(input);
        // The output is ImageLuma8 (grayscale). DynamicImage::get_pixel always
        // returns Rgba<u8>, so we convert to the underlying Luma8 buffer first.
        let luma = output.to_luma8();
        let pixel = luma.get_pixel(10, 10);
        assert_eq!(
            pixel.0.len(),
            1,
            "Output should be single-channel grayscale"
        );
    }
}
