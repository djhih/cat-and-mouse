# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
"""Plays the part of a desktop panel: waits for an icon, prints what it says about itself, and clicks on its menu when told to."""
import json, sys
import dbus, dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

WATCHER = "org.kde.StatusNotifierWatcher"
DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()


def plain(value):
    if isinstance(value, dbus.Dictionary):
        return {str(k): plain(v) for k, v in value.items()}
    if isinstance(value, dbus.Array) and value.signature == "y":
        return len(value)
    if isinstance(value, (dbus.Array, dbus.Struct)):
        return [plain(v) for v in value]
    return bool(value) if isinstance(value, dbus.Boolean) else int(value) if isinstance(value, int) else str(value)


def tell(**what):
    print(json.dumps(what, ensure_ascii=False), flush=True)


class Watcher(dbus.service.Object):
    @dbus.service.method(WATCHER, in_signature="s", sender_keyword="sender")
    def RegisterStatusNotifierItem(self, service, sender=None):
        GLib.idle_add(self.look, service, sender)

    def look(self, service, sender):
        item = bus.get_object(service, "/StatusNotifierItem")
        properties = item.GetAll("org.kde.StatusNotifierItem", dbus_interface=dbus.PROPERTIES_IFACE)
        one = item.Get("org.kde.StatusNotifierItem", "Title", dbus_interface=dbus.PROPERTIES_IFACE)
        self.menu = dbus.Interface(bus.get_object(service, properties["Menu"]), "com.canonical.dbusmenu")
        self.menu.connect_to_signal("LayoutUpdated", lambda revision, parent: tell(updated=int(revision), layout=self.layout()))
        group = self.menu.GetGroupProperties(dbus.Array([1, 5], signature="i"), dbus.Array([], signature="s"))
        try:
            self.menu.NoSuchThing()
            refused = False
        except dbus.DBusException as error:
            refused = "UnknownMethod" in error.get_dbus_name()
        tell(same=service == sender, title=str(one), item=plain(properties), layout=self.layout(), group=plain(group), refused=refused)

    def layout(self):
        return plain(self.menu.GetLayout(0, -1, dbus.Array([], signature="s"))[1])


def command(source, _):
    line = source.readline()
    if not line:
        loop.quit()
        return False
    entry, alone = line.split()
    if alone == "alone":
        watcher.menu.Event(int(entry), "clicked", dbus.String("", variant_level=1), dbus.UInt32(0))
    else:   # as libdbusmenu does it
        events = [(entry, "hovered", 0), (entry, "clicked", 0)]
        watcher.menu.EventGroup(dbus.Array([(int(e), kind, dbus.Int32(value, variant_level=1), dbus.UInt32(0)) for e, kind, value in events], signature="(isvu)"))
    return True


name = dbus.service.BusName(WATCHER, bus)
watcher = Watcher(bus, "/StatusNotifierWatcher")
GLib.io_add_watch(sys.stdin, GLib.IO_IN | GLib.IO_HUP, command)
loop = GLib.MainLoop()
loop.run()
