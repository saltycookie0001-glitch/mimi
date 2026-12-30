//! The QR picture: the link as an SVG data: URL (the page's CSP already allows img-src data:).
//! The SVG has its own size: whole pixels per module, so the page shows it 1:1 and every module stays sharp.
use qrcode::{EcLevel, QrCode, render::svg};

/// CSS pixels for one module (the phone camera needs at least 3).
const MODULE: u32 = 4;
/// White border in modules (the QR standard asks for 4; the crate's quiet_zone(true) draws 4).
#[cfg(test)]
const QUIET: u32 = 4;

fn svg_of(text: &str) -> Option<(String, usize)> {
    let code = QrCode::with_error_correction_level(text.as_bytes(), EcLevel::M).ok()?;
    let n = code.width();
    let svg = code.render::<svg::Color>().module_dimensions(MODULE, MODULE).quiet_zone(true).dark_color(svg::Color("#141118")).light_color(svg::Color("#ffffff")).build();
    Some((svg, n))
}

/// None when the text does not fit in a QR code (a link never does not).
pub fn data_url(text: &str) -> Option<String> {
    let (svg, _) = svg_of(text)?;
    Some(format!("data:image/svg+xml;base64,{}", crate::media::base64(svg.as_bytes())))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: &str = "http://192.168.100.100:65535/0123456789abcdef0123456789abcdef";

    fn size_of(svg: &str, attr: &str) -> u32 {
        let i = svg.find(&format!("{attr}=\"")).unwrap() + attr.len() + 2;
        svg[i..].split('"').next().unwrap().parse().unwrap()
    }

    #[test]
    fn link_becomes_svg() {
        let u = data_url("http://192.168.1.20:49152/0123456789abcdef0123456789abcdef").unwrap();
        assert!(u.starts_with("data:image/svg+xml;base64,"));
        assert!(u.len() > 400);
    }

    #[test]
    fn quiet_zone_and_module_size() {
        for text in [LONG, "http://10.0.0.5:1024/0123456789abcdef0123456789abcdef"] {
            let (svg, n) = svg_of(text).unwrap();
            let side = (n as u32 + 2 * QUIET) * MODULE;
            assert_eq!((size_of(&svg, "width"), size_of(&svg, "height")), (side, side), "whole modules, 4 quiet modules each side");
            assert!(svg.contains(&format!("viewBox=\"0 0 {side} {side}\"")));
            assert!(svg.contains("#ffffff"), "light background");
        }
    }

    #[test]
    fn longest_link_fits_a_small_code_with_error_correction_m() {
        let code = QrCode::with_error_correction_level(LONG.as_bytes(), EcLevel::M).unwrap();
        assert_eq!(code.error_correction_level(), EcLevel::M);
        assert!(code.width() <= 33, "version 4 or smaller: {} modules", code.width());
        assert!(data_url(LONG).is_some());
    }
}
