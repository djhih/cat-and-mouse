// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
// An X11 program: a window whose pointer has the shape named in each line of standard input.
imports.gi.versions.Gdk = imports.gi.versions.Gtk = '3.0';
const {Gdk, GLib, Gtk} = imports.gi;

Gtk.init(null);
const window = new Gtk.Window({title: 'x11', default_width: 300, default_height: 200});
window.show_all();
print('ok');
GLib.io_add_watch(GLib.IOChannel.unix_new(0), GLib.PRIORITY_DEFAULT, GLib.IOCondition.IN | GLib.IOCondition.HUP, channel => {
    const [status, line] = channel.read_line();
    if (status !== GLib.IOStatus.NORMAL)
        return Gtk.main_quit(), false;
    window.get_window().set_cursor(Gdk.Cursor.new_from_name(window.get_display(), line.trim()));
    window.get_display().sync();
    print('ok');
    return true;
});
Gtk.main();
