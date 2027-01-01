//! The calls to macOS, after VectorCraft's extensions (storytold/vectorcraft#11941). The only
//! module that may use `unsafe`: it defines two Objective-C classes and answers Quick Look.
#![allow(unsafe_code)]

use std::ffi::{CString, c_char, c_int};
use std::os::unix::ffi::OsStringExt as _;
use std::process::ExitCode;
use std::ptr::NonNull;

use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject};
use objc2::{AnyThread as _, ClassType as _, Message, define_class};
use objc2_core_foundation::{CFData, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGColorRenderingIntent, CGContext, CGDataProvider, CGImage, CGInterpolationQuality};
use objc2_foundation::{NSData, NSError, NSObjectProtocol, NSURL, ns_string};
use objc2_quick_look_thumbnailing::{QLFileThumbnailRequest, QLThumbnailProvider, QLThumbnailReply};
use objc2_quick_look_ui::{QLFilePreviewRequest, QLPreviewProvider, QLPreviewReply, QLPreviewingController};
use objc2_uniform_type_identifiers::UTTypePNG;

use crate::picture::{self, Picture};

#[link(name = "Foundation", kind = "framework")]
// SAFETY: Foundation exports NSExtensionMain with this C ABI.
unsafe extern "C" {
    fn NSExtensionMain(argc: c_int, argv: *mut *mut c_char) -> c_int;
}

/// An app extension's `main`: macOS finds the bundle's principal class by name, then asks it for
/// previews or thumbnails until it ends the process.
pub fn run() -> ExitCode {
    // Registers both classes with the Objective-C runtime.
    let _ = (PreviewProvider::class(), ThumbnailProvider::class());
    let mut args: Vec<Vec<u8>> = std::env::args_os().filter_map(|a| CString::new(a.into_vec()).ok()).map(CString::into_bytes_with_nul).collect();
    let mut argv: Vec<*mut c_char> = args.iter_mut().map(|a| a.as_mut_ptr().cast()).collect();
    let argc = c_int::try_from(argv.len()).unwrap_or(0);
    argv.push(std::ptr::null_mut());
    // SAFETY: `argv` holds `argc` NUL-terminated strings and a null pointer, and outlives the call.
    let code = unsafe { NSExtensionMain(argc, argv.as_mut_ptr()) };
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}

fn open(url: &NSURL) -> Option<Picture> {
    picture::saved(std::io::BufReader::new(std::fs::File::open(url.to_file_path()?).ok()?))
}

/// Gives Quick Look what `reply` makes, or an error: it then shows the file's icon. A panic is an
/// error too, as it must not unwind into Objective-C.
fn answer<T: Message>(handler: &DynBlock<dyn Fn(*mut T, *mut NSError)>, reply: impl FnOnce() -> Option<Retained<T>>) {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(reply)).ok().flatten() {
        Some(reply) => handler.call((Retained::as_ptr(&reply).cast_mut(), std::ptr::null_mut())),
        None => {
            let error = NSError::new(1, ns_string!("ai.storyteller.figcraft.quicklook"));
            handler.call((std::ptr::null_mut(), Retained::as_ptr(&error).cast_mut()));
        }
    }
}

define_class!(
    // SAFETY: QLPreviewProvider is an NSObject subclass that asks nothing of its subclasses.
    #[unsafe(super(QLPreviewProvider, NSObject))]
    #[name = "FCPreviewProvider"]
    struct PreviewProvider;

    // SAFETY: inherited from NSObject.
    unsafe impl NSObjectProtocol for PreviewProvider {}

    // SAFETY: the method has the selector and signature Quick Look declares.
    unsafe impl QLPreviewingController for PreviewProvider {
        #[unsafe(method(providePreviewForFileRequest:completionHandler:))]
        fn provide(&self, request: &QLFilePreviewRequest, handler: &DynBlock<dyn Fn(*mut QLPreviewReply, *mut NSError)>) {
            answer(handler, || preview(request));
        }
    }
);

define_class!(
    // SAFETY: QLThumbnailProvider is an NSObject subclass that asks nothing of its subclasses.
    #[unsafe(super(QLThumbnailProvider, NSObject))]
    #[name = "FCThumbnailProvider"]
    struct ThumbnailProvider;

    // SAFETY: inherited from NSObject.
    unsafe impl NSObjectProtocol for ThumbnailProvider {}

    impl ThumbnailProvider {
        // SAFETY: the selector and signature are the ones Quick Look declares.
        #[unsafe(method(provideThumbnailForFileRequest:completionHandler:))]
        fn provide(&self, request: &QLFileThumbnailRequest, handler: &DynBlock<dyn Fn(*mut QLThumbnailReply, *mut NSError)>) {
            answer(handler, || thumbnail(request));
        }
    }
);

/// The saved PNG as it is, at one point per pixel.
fn preview(request: &QLFilePreviewRequest) -> Option<Retained<QLPreviewReply>> {
    // SAFETY: a plain property read.
    let url = unsafe { request.fileURL() };
    let picture = open(&url)?;
    let size = CGSize::new(picture.width.into(), picture.height.into());
    let data = NSData::from_vec(picture.png);
    let make = RcBlock::new(move |_: NonNull<QLPreviewReply>, _: *mut *mut NSError| -> *mut NSData { Retained::autorelease_return(data.clone()) });
    // SAFETY: the block returns PNG data, the type given here.
    Some(unsafe { QLPreviewReply::initWithDataOfContentType_contentSize_dataCreationBlock(QLPreviewReply::alloc(), UTTypePNG, size, &make) })
}

/// The saved picture, as large as fits the size Finder asks for.
fn thumbnail(request: &QLFileThumbnailRequest) -> Option<Retained<QLThumbnailReply>> {
    // SAFETY: plain property reads.
    let (url, min, max) = unsafe { (request.fileURL(), request.minimumSize(), request.maximumSize()) };
    let picture = open(&url)?;
    let provider = CGDataProvider::with_cf_data(Some(&CFData::from_bytes(&picture.png)))?;
    // SAFETY: a null decode array is allowed: the samples are used as they are.
    let image = unsafe { CGImage::with_png_data_provider(Some(&provider), std::ptr::null(), true, CGColorRenderingIntent::RenderingIntentDefault) }?;
    let (w, h) = (f64::from(picture.width), f64::from(picture.height));
    let fit = (max.width / w).min(max.height / h);
    // A long thin page still gets the smallest size Finder takes, with room beside it.
    let size = CGSize::new((w * fit).max(min.width).min(max.width), (h * fit).max(min.height).min(max.height));
    let draw = RcBlock::new(move |cx: NonNull<CGContext>| -> Bool {
        // SAFETY: Quick Look passes the context it makes the thumbnail from.
        let cx = Some(unsafe { cx.as_ref() });
        let b = CGContext::clip_bounding_box(cx);
        let fit = (b.size.width / w).min(b.size.height / h);
        let at = CGPoint::new(b.origin.x + (b.size.width - w * fit) / 2.0, b.origin.y + (b.size.height - h * fit) / 2.0);
        CGContext::set_interpolation_quality(cx, CGInterpolationQuality::High);
        CGContext::draw_image(cx, CGRect::new(at, CGSize::new(w * fit, h * fit)), Some(&image));
        Bool::YES
    });
    // SAFETY: the block owns the image it draws.
    Some(unsafe { QLThumbnailReply::replyWithContextSize_drawingBlock(size, &draw) })
}
