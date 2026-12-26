# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
"""Looks whether GNOME Shell takes the extension from the package. The real tests are in gnome/tests. Started by debs.sh."""
import os
import subprocess
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '../../gnome/tests'))
from shell import UUID, Shell, gsettings, wait

failures = 0


def check(what, passed):
    global failures
    failures += not passed
    print(('ok    ' if passed else 'FAIL  ') + what, flush=True)


gsettings('set', 'org.gnome.shell', 'enabled-extensions', f"['{UUID}']")
shell = Shell(sys.argv[1], install=False)
check('it comes from the package', shell.run('extension?.path') == f'/usr/share/gnome-shell/extensions/{UUID}')
shell.go(400, 300)
check('the cat is there and the pointer is hidden', wait(lambda: (shell.cat or {}).get('active') and not shell.pointer_visible))
shell.screenshot(f'{sys.argv[1]}/cat.png')
subprocess.run(['gnome-extensions', 'disable', UUID], check=True)
check('switched off: the pointer is back', wait(lambda: not shell.cat and shell.pointer_visible))
check('no complaints in the log', not shell.complaints())
print(*shell.complaints(), sep='')
shell.stop()
sys.exit(failures > 0)
