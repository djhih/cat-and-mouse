// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! The two windows and the real pointer. With a compositor the windows are translucent. Without one there is no
//! translucency on X11, so they are cut out along the edge of the picture.
use super::{Atoms, plain};
use crate::app::{Desktop, Layer, Picture, Shape};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::errors::{ConnectionError, ReplyOrIdError};
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xfixes::ConnectionExt as _;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

/// So long after the last movement of the dot, the compositor has done its work.
const SETTLE: Duration = Duration::from_millis(150);
/// More opaque than this counts as part of the cat if there is no translucency.
const SOLID_ALPHA: u32 = 128;

#[derive(Clone, Copy, Default)]
struct Overlay { window: Window, pixmap: Pixmap, gc: Gcontext, size: u16, at: Option<(i16, i16)>, mapped: bool }

pub struct Stage<'a> {
    conn: &'a RustConnection,
    root: Window,
    atoms: Atoms,
    /// Never visible; holds the selection of the program.
    pub keeper: Window,
    compositor: Atom,
    translucent: Option<Visualid>,
    opaque: (u8, Visualid),
    composited: bool,
    depth: u8,
    colormap: Colormap,
    overlays: [Overlay; 2],   // in the order of Layer
    bytes: Vec<u8>,
    big_endian: bool,
    /// When to paint the dot once more: see paint_again().
    pub settled: Option<Instant>,

    pub shape: Shape,
    wish: (bool, bool),       // the last hide_pointer()
    hidden: bool,
}

impl<'a> Stage<'a> {
    pub fn new(conn: &'a RustConnection, screen: &Screen, atoms: Atoms, compositor: Atom) -> Result<Stage<'a>, ReplyOrIdError> {
        let visual = |depth| {
            let visuals = screen.allowed_depths.iter().filter(move |d| d.depth == depth).flat_map(|d| &d.visuals);
            visuals.into_iter().find(|v| v.class == VisualClass::TRUE_COLOR && v.red_mask == 0xff_0000 && v.blue_mask == 0xff).map(|v| v.visual_id)
        };
        let keeper = conn.generate_id()?;
        conn.create_window(0, keeper, screen.root, -1, -1, 1, 1, 0, WindowClass::INPUT_ONLY, x11rb::COPY_FROM_PARENT, &CreateWindowAux::new().override_redirect(1))?;
        let mut stage = Stage {
            conn, root: screen.root, atoms, keeper, compositor, translucent: visual(32), opaque: visual(24).map_or((screen.root_depth, screen.root_visual), |id| (24, id)),
            composited: false, depth: 0, colormap: x11rb::NONE, overlays: Default::default(), bytes: Vec::new(),
            big_endian: conn.setup().image_byte_order == ImageOrder::MSB_FIRST, settled: None, shape: Shape::Arrow, wish: (false, true), hidden: false,
        };
        stage.open()?;
        Ok(stage)
    }

    fn open(&mut self) -> Result<(), ReplyOrIdError> {
        self.composited = self.translucent.is_some() && self.conn.get_selection_owner(self.compositor)?.reply()?.owner != x11rb::NONE;
        let (depth, visual) = self.translucent.filter(|_| self.composited).map_or(self.opaque, |visual| (32, visual));
        self.depth = depth;
        self.colormap = self.conn.generate_id()?;
        self.conn.create_colormap(ColormapAlloc::NONE, self.colormap, self.root, visual)?;
        for overlay in &mut self.overlays {
            *overlay = Overlay { window: self.conn.generate_id()?, size: 1, ..Overlay::default() };
            let attributes = CreateWindowAux::new().override_redirect(1).background_pixel(0).border_pixel(0).colormap(self.colormap);
            self.conn.create_window(depth, overlay.window, self.root, 0, 0, 1, 1, 0, WindowClass::INPUT_OUTPUT, visual, &attributes)?;
            self.conn.shape_rectangles(SO::SET, SK::INPUT, ClipOrdering::UNSORTED, overlay.window, 0, 0, &[])?;
            // As what follows the pointer during drag and drop. Compositors give it no shadow, and GNOME Shell does not take it
            // for an open menu, which would make its panel ignore clicks.
            self.conn.change_property32(PropMode::REPLACE, overlay.window, self.atoms._NET_WM_WINDOW_TYPE, AtomEnum::ATOM, &[self.atoms._NET_WM_WINDOW_TYPE_DND])?;
            self.conn.change_property8(PropMode::REPLACE, overlay.window, AtomEnum::WM_CLASS, AtomEnum::STRING, b"catandmouse\0catandmouse\0")?;
            self.conn.change_property8(PropMode::REPLACE, overlay.window, self.atoms._NET_WM_NAME, self.atoms.UTF8_STRING, b"Cat and Mouse")?;
        }
        Ok(())
    }

    /// Opens the windows again, translucent or not, depending on whether there is a compositor now. They are not in use.
    pub fn restart(&mut self) -> Result<(), ConnectionError> {
        for overlay in std::mem::take(&mut self.overlays) {
            self.conn.destroy_window(overlay.window)?;
            if overlay.pixmap != x11rb::NONE {
                self.conn.free_pixmap(overlay.pixmap)?;
                self.conn.free_gc(overlay.gc)?;
            }
        }
        self.conn.free_colormap(self.colormap)?;
        self.open().map_err(|error| match error {
            ReplyOrIdError::ConnectionError(error) => error,
            _ => ConnectionError::UnknownError,
        })
    }

    /// xfwm4 only shows a window whose contents have changed since it knows it, and forgets that when a lock screen or a
    /// fullscreen program ends. The cat moves now and then, but the dot would stay invisible until the next movement.
    pub fn paint_again(&mut self) -> Result<(), ConnectionError> {
        self.settled = None;
        let dot = self.overlays[Layer::Dot as usize];
        if dot.mapped {
            self.conn.clear_area(false, dot.window, 0, 0, 0, 0)?;
        }
        Ok(())
    }

    pub fn visible(&self) -> bool { self.overlays[Layer::Cat as usize].mapped }
    pub fn owns(&self, window: Window) -> bool { window != x11rb::NONE && (window == self.keeper || self.overlays.iter().any(|o| o.window == window)) }

    /// The dot on top and the cat directly below it. The server does nothing if that is so already.
    ///
    /// `again`: opens both windows once more. GNOME Shell does not notice a new order among the windows that it does not
    /// manage; there a menu that opens after the cat would stay above it. New windows are always on top.
    pub fn raise(&self, again: bool) -> Result<(), ConnectionError> {
        let [cat, dot] = self.overlays;
        if cat.mapped {
            if again {
                for overlay in [cat, dot] {
                    self.conn.unmap_window(overlay.window)?;
                    self.conn.map_window(overlay.window)?;
                }
            }
            self.conn.configure_window(dot.window, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE))?;
            self.conn.configure_window(cat.window, &ConfigureWindowAux::new().sibling(dot.window).stack_mode(StackMode::BELOW))?;
        }
        Ok(())
    }

    /// Shapes that tell the user something are left to the server: nothing else shows them as quickly and exactly.
    pub fn set_pointer(&mut self) -> Result<(), ConnectionError> {
        let (hide, specials) = self.wish;
        let hide = hide && !(specials && self.shape == Shape::Special);
        if hide != self.hidden {
            self.hidden = hide;
            if hide { self.conn.xfixes_hide_cursor(self.root)? } else { self.conn.xfixes_show_cursor(self.root)? };
        }
        Ok(())
    }

    fn draw(&mut self, layer: Layer, picture: &Picture) -> Result<(), ReplyOrIdError> {
        let overlay = &mut self.overlays[layer as usize];
        let size = picture.size as u16;
        if overlay.size != size || overlay.pixmap == x11rb::NONE {
            if overlay.pixmap != x11rb::NONE {
                self.conn.free_pixmap(overlay.pixmap)?;
                self.conn.free_gc(overlay.gc)?;
            }
            (overlay.pixmap, overlay.gc) = (self.conn.generate_id()?, self.conn.generate_id()?);
            self.conn.create_pixmap(self.depth, overlay.pixmap, overlay.window, size, size)?;
            self.conn.create_gc(overlay.gc, overlay.pixmap, &CreateGCAux::new().graphics_exposures(0))?;
        }
        let (composited, big_endian) = (self.composited, self.big_endian);
        self.bytes.clear();
        self.bytes.extend(picture.pixels.iter().flat_map(|&pixel| {
            let pixel = if composited { pixel } else { plain(pixel) };
            if big_endian { pixel.to_be_bytes() } else { pixel.to_le_bytes() }
        }));
        self.conn.put_image(ImageFormat::Z_PIXMAP, overlay.pixmap, overlay.gc, size, size, 0, 0, 0, self.depth, &self.bytes)?;
        if !composited {
            self.conn.shape_rectangles(SO::SET, SK::BOUNDING, ClipOrdering::YX_BANDED, overlay.window, 0, 0, &solid(picture))?;
        }
        // As its background, the server draws the picture whenever that is necessary, without asking.
        self.conn.change_window_attributes(overlay.window, &ChangeWindowAttributesAux::new().background_pixmap(overlay.pixmap))?;
        self.conn.clear_area(false, overlay.window, 0, 0, 0, 0)?;
        Ok(())
    }

    fn try_show(&mut self, layer: Layer, picture: Option<Picture>) -> Result<(), ReplyOrIdError> {
        let index = layer as usize;
        let Some(picture) = picture else {
            let cat = self.visible() && layer != Layer::Cat;
            let overlay = &mut self.overlays[index];
            if cat {
                // Only moved away for a moment: some compositors fade windows in and out.
                let away = -(overlay.size as i16) - 1;
                overlay.at = Some((away, away));
                self.conn.configure_window(overlay.window, &ConfigureWindowAux::new().x(i32::from(away)).y(i32::from(away)))?;
            } else if overlay.mapped {
                overlay.mapped = false;
                self.conn.unmap_window(overlay.window)?;
            }
            return Ok(());
        };
        let size = picture.size as u16;
        if picture.changed || self.overlays[index].size != size || self.overlays[index].pixmap == x11rb::NONE {
            self.draw(layer, &picture)?;
        }
        let overlay = &mut self.overlays[index];
        let at = (picture.x as i16, picture.y as i16);
        let moved = (overlay.at, overlay.size) != (Some(at), size);
        if layer == Layer::Dot && self.composited && (moved || !overlay.mapped) {
            self.settled = Some(Instant::now() + SETTLE);
        }
        if moved {
            (overlay.at, overlay.size) = (Some(at), size);
            let place = ConfigureWindowAux::new().x(i32::from(at.0)).y(i32::from(at.1)).width(u32::from(size)).height(u32::from(size));
            self.conn.configure_window(overlay.window, &place)?;
        }
        if !overlay.mapped {
            overlay.mapped = true;
            self.conn.map_window(overlay.window)?;
            self.raise(false)?;
        }
        Ok(())
    }
}

/// The parts of the picture that are visible without translucency, row by row.
fn solid(picture: &Picture) -> Vec<Rectangle> {
    let mut parts = Vec::new();
    for (y, row) in picture.pixels.chunks_exact(picture.size).enumerate() {
        let mut x = 0;
        for run in row.chunk_by(|a, b| (a >> 24 >= SOLID_ALPHA) == (b >> 24 >= SOLID_ALPHA)) {
            if run[0] >> 24 >= SOLID_ALPHA {
                parts.push(Rectangle { x, y: y as i16, width: run.len() as u16, height: 1 });
            }
            x += run.len() as i16;
        }
    }
    parts
}

/// A lost connection is noticed by the main loop.
impl Desktop for Stage<'_> {
    fn show(&mut self, layer: Layer, picture: Option<Picture>) { let _ = self.try_show(layer, picture); }
    fn hide_pointer(&mut self, hide: bool, specials: bool) {
        self.wish = (hide, specials);
        let _ = self.set_pointer();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solid_parts_follow_the_rows() {
        let (full, faint) = (0xff00_0000, 0x1000_0000);
        let pixels = [0, full, full, faint, 0, 0, full, 0, full];
        let parts = solid(&Picture { pixels: &pixels, size: 3, x: 0.0, y: 0.0, changed: true });
        let parts: Vec<_> = parts.iter().map(|r| (r.x, r.y, r.width)).collect();
        assert_eq!(parts, [(1, 0, 2), (0, 2, 1), (2, 2, 1)]);
    }

    #[test]
    fn colours_come_back() {
        assert_eq!((plain(0), plain(0xff12_3456), plain(0x8040_2000)), (0, 0xff12_3456, 0x8080_4000));
    }
}
