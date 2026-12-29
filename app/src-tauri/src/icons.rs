//! Icons of installed programs, drawn by the system.

use std::path::Path;

/// A PNG as a data URL, or `None` when this system cannot tell.
#[cfg(target_os = "macos")]
pub(crate) fn of(app: &Path) -> Option<String> {
    use objc2::{AllocAnyThread, rc::autoreleasepool};
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSWorkspace};
    use objc2_foundation::{
        NSDataBase64EncodingOptions, NSDictionary, NSPoint, NSRect, NSSize, NSString,
    };

    /// Twice the size on screen, for sharp displays.
    const SIDE: f64 = 64.0;

    autoreleasepool(|_| {
        let icon = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(app.to_str()?));
        let mut frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(SIDE, SIDE));
        // SAFETY: `frame` is a live local for the whole call, and there are no hints.
        let image =
            unsafe { icon.CGImageForProposedRect_context_hints(&raw mut frame, None, None) }?;
        let bitmap = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &image);
        // SAFETY: an empty dictionary has no value of a wrong type.
        let png = unsafe {
            bitmap.representationUsingType_properties(
                NSBitmapImageFileType::PNG,
                &NSDictionary::new(),
            )
        }?;
        let text = png.base64EncodedStringWithOptions(NSDataBase64EncodingOptions::empty());
        Some(format!("data:image/png;base64,{text}"))
    })
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn of(_app: &Path) -> Option<String> {
    None
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    #[test]
    fn a_system_program_has_a_small_icon() {
        let icon = super::of(std::path::Path::new("/System/Applications/Calculator.app")).unwrap();
        assert!(icon.starts_with("data:image/png;base64,iVBOR"));
        assert!(icon.len() < 60_000, "{}", icon.len());
    }
}
