//! Faces, QR codes and barcodes (`ImageDetectors.swift`): how their areas are padded and how a
//! code's payload decides its fill. Vision finds them (`clicke_mac::privacy_scan`).

use crate::codes::ScannedCode;
use crate::redact::{RedactionKind, RedactionProposal, SensitiveContentScanner, SensitiveTextPatterns};
use crate::text::Rect;

/// Faces (photos, video calls, avatars), as rectangles only: no landmarks, no attributes,
/// nothing that would identify or describe a person.
pub struct FaceDetector;

impl FaceDetector {
    pub const IDENTIFIER: &'static str = "pro.faces";

    /// The face's box grown to cover hair, ears and chin, clamped to the image.
    pub fn padded(rect: Rect, image_size: (f64, f64)) -> Option<Rect> {
        let grown = Rect::new(rect.min_x() - rect.width() * 0.15, rect.min_y() - rect.height() * 0.25, rect.width() * 1.3, rect.height() * 1.4);
        let padded = grown.integral().intersection(&Rect::new(0.0, 0.0, image_size.0, image_size.1))?;
        (padded.width() >= 2.0 && padded.height() >= 2.0).then_some(padded)
    }

    /// The proposals of faces found (whole-image pixels, confidence), merged.
    pub fn proposals(faces: &[(Rect, f32)], image_size: (f64, f64)) -> Vec<RedactionProposal> {
        let proposals = faces
            .iter()
            .filter_map(|&(rect, confidence)| {
                let padded = FaceDetector::padded(rect, image_size)?;
                Some(RedactionProposal::new(RedactionKind::Face, padded).with_confidence(confidence).with_detector(Self::IDENTIFIER))
            })
            .collect();
        SensitiveContentScanner::merged(proposals)
    }
}

/// QR codes and barcodes. Their payload decides how strictly they're hidden: two-factor seeds,
/// Wi-Fi passwords and URLs carrying tokens are secrets (solid fill).
pub struct CodeDetector;

impl CodeDetector {
    pub const IDENTIFIER: &'static str = "pro.codes";

    /// The code's box with a quiet-zone margin, clamped to the image.
    pub fn padded(rect: Rect, image_size: (f64, f64)) -> Option<Rect> {
        let margin = (rect.width().min(rect.height()) * 0.06).max(4.0);
        let padded = rect.inset(-margin, -margin).integral().intersection(&Rect::new(0.0, 0.0, image_size.0, image_size.1))?;
        (padded.width() >= 2.0 && padded.height() >= 2.0).then_some(padded)
    }

    /// Whether a code's payload is a secret: 2FA seeds, Wi-Fi credentials, keys, URLs or text
    /// with keys.
    pub fn is_secret(payload: Option<&str>) -> bool {
        let Some(payload) = payload.filter(|p| !p.is_empty()) else { return false };
        crate::codes::is_secret(payload) || SensitiveTextPatterns::matches(payload).iter().any(|m| m.kind.needs_solid_fill())
    }

    /// The proposals of the codes found, merged.
    pub fn proposals(codes: &[ScannedCode], image_size: (f64, f64)) -> Vec<RedactionProposal> {
        let proposals = codes
            .iter()
            .filter_map(|code| {
                let padded = CodeDetector::padded(code.rect, image_size)?;
                Some(
                    RedactionProposal::new(RedactionKind::Barcode, padded)
                        .with_confidence(code.confidence)
                        .with_detector(Self::IDENTIFIER)
                        .with_secret(CodeDetector::is_secret(Some(&code.payload))),
                )
            })
            .collect();
        SensitiveContentScanner::merged(proposals)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faces_are_padded_for_hair_and_chin() {
        let padded = FaceDetector::padded(Rect::new(100.0, 100.0, 100.0, 100.0), (1000.0, 1000.0));
        assert_eq!(padded, Some(Rect::new(85.0, 75.0, 130.0, 140.0)));
        let clamped = FaceDetector::padded(Rect::new(0.0, 0.0, 50.0, 50.0), (60.0, 60.0)).unwrap();
        assert!(clamped.min_x() >= 0.0 && clamped.min_y() >= 0.0 && clamped.max_x() <= 60.0 && clamped.max_y() <= 60.0);
        assert_eq!(FaceDetector::padded(Rect::new(100.0, 100.0, 10.0, 10.0), (60.0, 60.0)), None);
    }

    #[test]
    fn code_payloads_decide_the_severity() {
        assert!(CodeDetector::is_secret(Some("otpauth://totp/Example:alice?secret=JBSWY3DPEHPK3PXP")));
        assert!(CodeDetector::is_secret(Some("WIFI:T:WPA;S:Home;P:hunter22;;")));
        assert!(CodeDetector::is_secret(Some("https://example.com/login?token=abcdef123456")));
        assert!(CodeDetector::is_secret(Some("sk-proj-Q7f2LmZ9xK4vB8nR3tY6wE1u")));
        assert!(!CodeDetector::is_secret(Some("https://clicke.app")));
        assert!(!CodeDetector::is_secret(Some("")));
        assert!(!CodeDetector::is_secret(None));
    }

    #[test]
    fn codes_get_a_margin_and_their_fill() {
        let codes = [
            ScannedCode { symbology: "QR Code".into(), payload: "https://clicke.app".into(), rect: Rect::new(120.0, 140.0, 200.0, 200.0), confidence: 1.0 },
            ScannedCode {
                symbology: "QR Code".into(),
                payload: "https://example.com/?token=abcdef123456".into(),
                rect: Rect::new(400.0, 140.0, 50.0, 50.0),
                confidence: 0.8,
            },
        ];
        let proposals = CodeDetector::proposals(&codes, (600.0, 600.0));
        assert_eq!(proposals.len(), 2);
        assert_eq!(proposals[0].rect, Rect::new(108.0, 128.0, 224.0, 224.0));
        assert!(!proposals[0].needs_solid_fill());
        assert_eq!(proposals[1].rect, Rect::new(396.0, 136.0, 58.0, 58.0));
        assert!(proposals[1].needs_solid_fill() && proposals[1].confidence == 0.8);
        assert!(proposals.iter().all(|p| p.kind == RedactionKind::Barcode && p.detector_id == CodeDetector::IDENTIFIER));
    }

    #[test]
    fn faces_become_merged_proposals() {
        let faces = [(Rect::new(100.0, 100.0, 100.0, 100.0), 0.9), (Rect::new(105.0, 100.0, 100.0, 100.0), 0.7)];
        let proposals = FaceDetector::proposals(&faces, (1000.0, 1000.0));
        assert_eq!(proposals.len(), 1);
        assert_eq!(proposals[0].kind, RedactionKind::Face);
        assert_eq!(proposals[0].confidence, 0.9);
    }
}
