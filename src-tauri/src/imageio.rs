//! Thumbnails and previews with Apple's ImageIO, inside the app (no `sips` process, no temp files).
//!
//! ImageIO decodes HEIC/JPEG/PNG/DNG with the Mac's hardware decoder, shrinks while decoding,
//! applies the photo's orientation, and writes a JPEG — typically in a few milliseconds.
//!
//! This uses ImageIO's plain C API directly. It is compiled on macOS only; on other systems
//! (and in CI on Linux) `make_jpeg` returns `None` and callers fall back to other methods.
//! To type-check this file on Linux: `RUSTFLAGS="--cfg check_macos" cargo check`.

/// Make a JPEG no larger than `max_px` on its longest side from encoded image bytes.
#[cfg(any(target_os = "macos", check_macos))]
pub fn make_jpeg(image: &[u8], max_px: u32, quality: f64) -> Option<Vec<u8>> {
    use std::ffi::c_void;
    use std::ptr;

    type CFTypeRef = *const c_void;
    type CFIndex = isize;

    #[cfg_attr(target_os = "macos", link(name = "CoreFoundation", kind = "framework"))]
    unsafe extern "C" {
        static kCFTypeDictionaryKeyCallBacks: u8;
        static kCFTypeDictionaryValueCallBacks: u8;
        static kCFBooleanTrue: CFTypeRef;
        fn CFDataCreate(allocator: CFTypeRef, bytes: *const u8, length: CFIndex) -> CFTypeRef;
        fn CFDataCreateMutable(allocator: CFTypeRef, capacity: CFIndex) -> CFTypeRef;
        fn CFDataGetLength(data: CFTypeRef) -> CFIndex;
        fn CFDataGetBytePtr(data: CFTypeRef) -> *const u8;
        fn CFNumberCreate(allocator: CFTypeRef, the_type: CFIndex, value_ptr: *const c_void) -> CFTypeRef;
        fn CFDictionaryCreate(
            allocator: CFTypeRef,
            keys: *const CFTypeRef,
            values: *const CFTypeRef,
            num_values: CFIndex,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> CFTypeRef;
        fn CFStringCreateWithCString(allocator: CFTypeRef, c_str: *const u8, encoding: u32) -> CFTypeRef;
        fn CFRelease(cf: CFTypeRef);
    }

    #[cfg_attr(target_os = "macos", link(name = "ImageIO", kind = "framework"))]
    unsafe extern "C" {
        static kCGImageSourceCreateThumbnailFromImageAlways: CFTypeRef;
        static kCGImageSourceCreateThumbnailWithTransform: CFTypeRef;
        static kCGImageSourceThumbnailMaxPixelSize: CFTypeRef;
        static kCGImageDestinationLossyCompressionQuality: CFTypeRef;
        fn CGImageSourceCreateWithData(data: CFTypeRef, options: CFTypeRef) -> CFTypeRef;
        fn CGImageSourceCreateThumbnailAtIndex(source: CFTypeRef, index: usize, options: CFTypeRef) -> CFTypeRef;
        fn CGImageDestinationCreateWithData(
            data: CFTypeRef,
            uti: CFTypeRef,
            count: usize,
            options: CFTypeRef,
        ) -> CFTypeRef;
        fn CGImageDestinationAddImage(dest: CFTypeRef, image: CFTypeRef, properties: CFTypeRef);
        fn CGImageDestinationFinalize(dest: CFTypeRef) -> bool;
    }

    const K_CF_NUMBER_SINT64: CFIndex = 4;
    const K_CF_NUMBER_FLOAT64: CFIndex = 6;
    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

    /// Releases a Core Foundation object when dropped.
    struct Owned(CFTypeRef);
    impl Drop for Owned {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CFRelease(self.0) }
            }
        }
    }
    fn owned(p: CFTypeRef) -> Option<Owned> {
        (!p.is_null()).then_some(Owned(p))
    }

    unsafe {
        let data = owned(CFDataCreate(ptr::null(), image.as_ptr(), image.len() as CFIndex))?;
        let source = owned(CGImageSourceCreateWithData(data.0, ptr::null()))?;

        let max = max_px as i64;
        let max_num = owned(CFNumberCreate(ptr::null(), K_CF_NUMBER_SINT64, &max as *const i64 as *const c_void))?;
        let keys = [
            kCGImageSourceCreateThumbnailFromImageAlways,
            kCGImageSourceCreateThumbnailWithTransform,
            kCGImageSourceThumbnailMaxPixelSize,
        ];
        let values = [kCFBooleanTrue, kCFBooleanTrue, max_num.0];
        let options = owned(CFDictionaryCreate(
            ptr::null(),
            keys.as_ptr(),
            values.as_ptr(),
            keys.len() as CFIndex,
            (&raw const kCFTypeDictionaryKeyCallBacks).cast(),
            (&raw const kCFTypeDictionaryValueCallBacks).cast(),
        ))?;
        let thumb = owned(CGImageSourceCreateThumbnailAtIndex(source.0, 0, options.0))?;

        let out = owned(CFDataCreateMutable(ptr::null(), 0))?;
        let jpeg_uti = owned(CFStringCreateWithCString(ptr::null(), c"public.jpeg".as_ptr().cast(), K_CF_STRING_ENCODING_UTF8))?;
        let dest = owned(CGImageDestinationCreateWithData(out.0, jpeg_uti.0, 1, ptr::null()))?;
        let q_num = owned(CFNumberCreate(ptr::null(), K_CF_NUMBER_FLOAT64, &quality as *const f64 as *const c_void))?;
        let q_keys = [kCGImageDestinationLossyCompressionQuality];
        let q_values = [q_num.0];
        let props = owned(CFDictionaryCreate(
            ptr::null(),
            q_keys.as_ptr(),
            q_values.as_ptr(),
            1,
            (&raw const kCFTypeDictionaryKeyCallBacks).cast(),
            (&raw const kCFTypeDictionaryValueCallBacks).cast(),
        ))?;
        CGImageDestinationAddImage(dest.0, thumb.0, props.0);
        if !CGImageDestinationFinalize(dest.0) {
            return None;
        }
        let len = CFDataGetLength(out.0);
        let bytes = CFDataGetBytePtr(out.0);
        if len <= 0 || bytes.is_null() {
            return None;
        }
        Some(std::slice::from_raw_parts(bytes, len as usize).to_vec())
    }
}

#[cfg(not(any(target_os = "macos", check_macos)))]
pub fn make_jpeg(_image: &[u8], _max_px: u32, _quality: f64) -> Option<Vec<u8>> {
    None
}
