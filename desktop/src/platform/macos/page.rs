// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! The window of the settings page, which is a process of its own, and messages.
//!
//! WebKit is loaded only here, by name: linked in the ordinary way it would also be in the memory of the cat all day.
use super::text::text;
use crate::platform::Result;
use objc2::rc::{Allocated, Retained, autoreleasepool};
use objc2::runtime::{AnyClass, AnyObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSAlert, NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSBackingStoreType, NSMenu, NSMenuItem, NSView, NSWindow, NSWindowDelegate, NSWindowStyleMask};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSBundle, NSDate, NSNotification, NSObject, NSRunLoop, NSString, NSURL, NSURLRequest, ns_string};

define_class!(
    // SAFETY: NSObject may be subclassed freely, and there is no Drop.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    struct Closer;

    // SAFETY: no requirements.
    unsafe impl NSObjectProtocol for Closer {}

    // SAFETY: the signatures are the documented ones.
    unsafe impl NSApplicationDelegate for Closer {
        /// Somebody has opened the program or clicked on it in the Dock. As this process belongs to it as well, the system
        /// has not started a cat, which may be missing. One that is there, but paused, should not be woken by this.
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn reopened(&self, _: &NSApplication, _: bool) -> bool {
            if super::only_one().is_ok() {
                let _ = std::env::current_exe().and_then(|program| std::process::Command::new(program).spawn());
            }
            true   // and shows its window
        }
    }

    // SAFETY: the signature is the documented one.
    unsafe impl NSWindowDelegate for Closer {
        #[unsafe(method(windowWillClose:))]
        fn window_will_close(&self, _: &NSNotification) {
            NSApplication::sharedApplication(self.mtm()).stop(None);   // run() returns after the click has been handled
        }
    }
);

/// Shows a local address in a window of its own and returns when the window is closed.
pub fn open_page(url: &str) -> Result {
    let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;
    let url = NSURL::URLWithString(&NSString::from_str(url)).ok_or(text().no_settings)?;
    // SAFETY: a framework of the system, whose loading has no conditions.
    let loaded = NSBundle::bundleWithPath(ns_string!("/System/Library/Frameworks/WebKit.framework")).is_some_and(|webkit| unsafe { webkit.load() });
    let class = |name| AnyClass::get(name).filter(|_| loaded).ok_or(text().no_settings);
    let (view_class, configuration_class, store_class) = (class(c"WKWebView")?, class(c"WKWebViewConfiguration")?, class(c"WKWebsiteDataStore")?);
    let app = NSApplication::sharedApplication(mtm);
    autoreleasepool(|_| {
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);   // in the Dock and in Cmd+Tab for as long as the window is there
        app.setMainMenu(Some(&main_menu(mtm)));

        let frame = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(980.0, 760.0));
        let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable | NSWindowStyleMask::Resizable;
        // SAFETY: called once on a new object; the window is not released when it closes, because Rust owns it.
        let window = unsafe {
            let window = NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), frame, style, NSBackingStoreType::Buffered, false);
            window.setReleasedWhenClosed(false);
            window
        };
        // SAFETY: on the main thread, with the types of WebKit's headers; a WKWebView is an NSView. This store keeps
        // everything in memory, so nothing is written to the disk.
        let web = unsafe {
            let configuration: Retained<AnyObject> = msg_send![configuration_class, new];
            let store: Retained<AnyObject> = msg_send![store_class, nonPersistentDataStore];
            let _: () = msg_send![&configuration, setWebsiteDataStore: &*store];
            let web: Allocated<NSView> = msg_send![view_class, alloc];
            let web: Retained<NSView> = msg_send![web, initWithFrame: frame, configuration: &*configuration];
            let _: Option<Retained<AnyObject>> = msg_send![&web, loadRequest: &*NSURLRequest::requestWithURL(&url)];
            web
        };
        // SAFETY: NSObject's init has this signature.
        let closer: Retained<Closer> = unsafe { msg_send![Closer::alloc(mtm), init] };
        window.setDelegate(Some(ProtocolObject::from_ref(&*closer)));   // weak: closer lives until the end of this block
        app.setDelegate(Some(ProtocolObject::from_ref(&*closer)));
        window.setTitle(&NSString::from_str(text().name));
        window.setContentView(Some(&web));
        window.makeFirstResponder(Some(&web));   // the keyboard works without a click first
        window.center();
        window.makeKeyAndOrderFront(None);
        window.orderFrontRegardless();
        activate(&app);
        app.run();
        window.setContentView(None);
        app.setDelegate(None);
        drop(web);
        // The page is closed only now, and may have a last change to send.
        NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.5));
    });
    app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);   // out of the Dock while the process says goodbye
    Ok(())
}

/// Brings this program to the front. The method is deprecated since macOS 14, but its successor is missing in macOS 13.
pub fn activate(app: &NSApplication) {
    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
}

/// Keyboard shortcuts such as Cmd+C work only through entries of the main menu.
fn main_menu(mtm: MainThreadMarker) -> Retained<NSMenu> {
    let text = text();
    let bar = NSMenu::new(mtm);
    let program: &[(&str, Sel, &str)] = &[(text.close, sel!(performClose:), "w"), (text.quit, sel!(performClose:), "q")];
    let edit: &[(&str, Sel, &str)] = &[(text.cut, sel!(cut:), "x"), (text.copy, sel!(copy:), "c"), (text.paste, sel!(paste:), "v"), (text.select_all, sel!(selectAll:), "a")];
    for (title, entries) in [(text.name, program), (text.edit, edit)] {
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(title));
        for &(title, action, key) in entries {
            menu.addItem(&menu_item(title, Some(action), key, mtm));
        }
        let item = menu_item(title, None, "", mtm);
        item.setSubmenu(Some(&menu));
        bar.addItem(&item);
    }
    bar
}

/// Without a target the action goes to whatever has the focus.
pub fn menu_item(title: &str, action: Option<Sel>, key: &str, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    // SAFETY: every action used here is a method with one object as argument.
    unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &NSString::from_str(title), action, &NSString::from_str(key)) }
}

/// Waits until the user has read it.
pub fn complain(message: &str) {
    eprintln!("catandmouse: {message}");
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(text().name));
    alert.setInformativeText(&NSString::from_str(message));
    alert.addButtonWithTitle(&NSString::from_str(text().ok));
    activate(&app);
    alert.runModal();
}
