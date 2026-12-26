// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! A small transparent window that shows one picture above everything and lets every click through.
use super::logic::{Area, LEVEL};
use crate::app::Picture;
use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSBackingStoreType, NSColor, NSPanel, NSView, NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowStyleMask};
use objc2_core_foundation::{CFData, CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo, CGImageByteOrderInfo, kCGColorSpaceSRGB};
use objc2_quartz_core::{CALayer, CATransaction};

pub struct Panel { window: Retained<NSPanel>, root: Retained<CALayer>, layer: Retained<CALayer>, frame: Area, inside: Area, visible: bool }

impl Panel {
    /// Panels with a higher `order` are above the others.
    pub fn new(order: isize, mtm: MainThreadMarker) -> Panel {
        // Such a panel never becomes the active window, and only a panel may lie above the fullscreen window of another program.
        let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
        let nowhere = rect(Area { x: 0.0, y: 0.0, w: 1.0, h: 1.0 });
        let window = NSPanel::initWithContentRect_styleMask_backing_defer(NSPanel::alloc(mtm), nowhere, style, NSBackingStoreType::Buffered, false);
        // SAFETY: Rust owns the window; closing it must not release it once more.
        unsafe { window.setReleasedWhenClosed(false) };
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        window.setHasShadow(false);
        window.setIgnoresMouseEvents(true);
        window.setHidesOnDeactivate(false);
        window.setCanHide(false);   // "Hide Others" would take the cat away and leave the pointer hidden
        window.setAnimationBehavior(NSWindowAnimationBehavior::None);
        window.setLevel(LEVEL as isize + order);   // menus and dragged things are below
        window.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::IgnoresCycle);

        let (root, layer) = (CALayer::layer(), CALayer::layer());
        root.addSublayer(&layer);
        let view = NSView::initWithFrame(NSView::alloc(mtm), nowhere);
        view.setLayer(Some(&root));   // before setWantsLayer: then the layers are ours and AppKit never draws into them
        view.setWantsLayer(true);
        window.setContentView(Some(&view));
        Panel { window, root, layer, frame: Area::default(), inside: Area::default(), visible: false }
    }

    /// For watch::windows().
    pub fn number(&self) -> Option<u32> { self.visible.then(|| self.window.windowNumber()).and_then(|number| number.try_into().ok()) }

    pub fn show(&mut self, picture: Option<Picture>, density: f64, first_screen_height: f64) {
        let Some(picture) = picture else {
            self.window.orderOut(None);
            self.visible = false;
            return;
        };
        // Windows get whole points here, because it is nowhere written that AppKit keeps halves. The picture has its
        // exact place inside, so that its pixels meet those of the screen.
        let extent = picture.size as f64 / density;
        let (left, top, side) = (picture.x.floor(), picture.y.floor(), extent.ceil() + 1.0);
        let frame = Area { x: left, y: top, w: side, h: side }.flipped(first_screen_height);
        let inside = Area { x: picture.x - left, y: picture.y - top, w: extent, h: extent }.flipped(side);
        if picture.changed || inside != self.inside {
            CATransaction::begin();
            CATransaction::setDisableActions(true);   // or every change would fade in slowly
            if picture.changed && let Some(image) = image(picture.pixels, picture.size, CGImageAlphaInfo::PremultipliedFirst) {
                // SAFETY: a CGImage is one of the types that `contents` accepts.
                unsafe { self.layer.setContents(Some(image.as_ref())) };
            }
            self.root.setFrame(rect(Area { x: 0.0, y: 0.0, w: side, h: side }));
            self.layer.setFrame(rect(inside));
            CATransaction::commit();
            self.inside = inside;
        }
        if frame != self.frame {
            self.window.setFrame_display(rect(frame), false);
            self.frame = frame;
        }
        if !self.visible {
            self.window.orderFrontRegardless();   // this program is never the active one
            self.visible = true;
        }
    }
}

fn rect(area: Area) -> CGRect { CGRect::new(CGPoint::new(area.x, area.y), CGSize::new(area.w, area.h)) }

/// `pixels` are 0xAARRGGBB.
pub fn image(pixels: &[u32], size: usize, alpha: CGImageAlphaInfo) -> Option<CFRetained<CGImage>> {
    assert_eq!(pixels.len(), size * size);
    // SAFETY: any u32 can be read as four bytes.
    let bytes = unsafe { std::slice::from_raw_parts(pixels.as_ptr().cast(), size_of_val(pixels)) };
    let provider = CGDataProvider::with_cf_data(Some(&CFData::from_bytes(bytes)))?;   // has a copy
    // SAFETY: a constant of the system.
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    let layout = CGBitmapInfo(alpha.0 | CGImageByteOrderInfo::Order32Little.0);
    // SAFETY: the data has `size` rows of `size` pixels with 32 bits; null means that no values are mapped.
    unsafe { CGImage::new(size, size, 8, 32, size * 4, Some(&space), layout, Some(&provider), std::ptr::null(), false, CGColorRenderingIntent::RenderingIntentDefault) }
}
