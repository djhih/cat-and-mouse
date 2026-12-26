#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
# SPDX-License-Identifier: GPL-2.0-or-later
"""Starts, kills, installs and removes the program and looks whether the pointer is there afterwards.

    windows.py OUT PROBE.exe PROGRAM.exe [SETUP.exe]      PROBE is made from desktop/windows/test/probe.rs

For a real Windows, such as the runners of GitHub; it really replaces the pointer for some seconds. windows.sh runs it
under Wine, where everything but the replacing works. Needs Pillow for the pictures that it leaves in OUT."""
import os
import subprocess
import sys
import time
from pathlib import Path

from PIL import ImageGrab

REAL = os.name == "nt"
OUT, PROBE, PROGRAM = Path(sys.argv[1]).resolve(), *(Path(name).resolve() for name in sys.argv[2:4])
SETUP = Path(sys.argv[4]).resolve() if len(sys.argv) > 4 else None
LIST = r"HKCU\Software\Microsoft\Windows\CurrentVersion"
failures = []


def run(*command, seconds=90):
    """What a Windows program prints."""
    with open(OUT / "last.txt", "w+b") as file:   # a pipe would be kept open by everything that the program starts
        subprocess.run([*([] if REAL else ["wine"]), *map(str, command)], stdout=file, stderr=subprocess.DEVNULL, timeout=seconds)
        file.seek(0)
        return file.read().decode(errors="replace")


def start(*command):
    subprocess.Popen([*([] if REAL else ["wine"]), *map(str, command)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def until(condition, seconds=15.0):
    end = time.time() + seconds
    while not (result := condition()) and time.time() < end:
        time.sleep(0.1)
    return result


def check(name, good, detail=""):
    print(f"{'ok  ' if good else 'FAIL'} {name}{'' if good else f'   {detail}'}", flush=True)
    if not good:
        failures.append(name)


def cannot(name, reason):
    print(f"{'::warning::' if REAL else '--   '}not tested: {name} ({reason})", flush=True)


def windows(): return [line.split() for line in run(PROBE, "windows").splitlines()]
def cat(): return next((row[1] for row in windows() if row[0] == "CatAndMouse"), None)   # its process
def shown(): return [row for row in windows() if row[0] == "CatAndMouseLayer" and row[6] == "1"]
def processes(): return run("tasklist").count("catandmouse.exe")
def arrow(): return run(PROBE, "arrow").strip()
def query(key, name): return run("reg", "query", rf"{LIST}\{key}", "/v", name)
def folder(variable): return Path(os.environ[variable] if REAL else subprocess.run(["winepath", "-u", run("cmd", "/c", f"echo %{variable}%").strip()], capture_output=True, text=True).stdout.strip())


def picture(name): ImageGrab.grab(**({} if REAL else {"xdisplay": os.environ["DISPLAY"]})).save(OUT / f"{name}.png")


def awake(name):
    """Moves the mouse until the cat is there. False if this computer does not let it out."""
    for _ in range(20):
        run(PROBE, "hand", *["7", "3"] * 15, *["-7", "-3"] * 15)
        if shown():   # without the dot if the pointer happens to be over text; under Wine always
            time.sleep(1)
            picture(name)
            if REAL:
                check(f"{name}: the arrow is hidden", until(lambda: arrow() == "blank"), arrow())
            return True
    picture(name)
    return False


def back(name): check(f"{name}: the pointer is there", until(lambda: arrow() == "visible"), arrow())


def try_program():
    back("before")
    start(PROGRAM)
    check("the program runs", until(cat))
    if not awake("cat"):
        flags, *_, remote = run(PROBE, "pointer").split()
        cannot("cat and hidden arrow", "remote session" if remote != "0" else f"the system shows no pointer, flags {flags}")
    if REAL:
        print(run("powershell", "-NoProfile", "-Command", "Get-Process catandmouse | Format-Table Id, CPU, WorkingSet64, PrivateMemorySize64"))
        guards = 'Get-CimInstance Win32_Process -Filter "Name=\'catandmouse.exe\'" | Where-Object CommandLine -like "*--watch*" | ForEach-Object ProcessId'
        guard = lambda: run("powershell", "-NoProfile", "-Command", guards).split()
        if before := guard():
            run("taskkill", "/F", "/PID", before[0])
            check("a new guard takes over", until(lambda: guard() not in ([], before)), guard())
            check("and the arrow is hidden again", until(lambda: arrow() == "blank"), arrow())
    run("taskkill", "/F", "/PID", cat())
    check("killed: it is gone", until(lambda: not cat() and not shown()), windows())
    back("killed")

    start(PROGRAM)
    until(cat)
    awake("again")
    run("taskkill", "/F", "/IM", PROGRAM.name)   # with its guard
    print(f"     cat and guard killed together: the arrow is {arrow()}")
    run(PROGRAM, "--quit")
    back("--quit after that")

    start(PROGRAM)
    until(cat)
    awake("once more")
    run(PROGRAM, "--quit")
    check("--quit: it is gone", until(lambda: not cat(), 1), windows())
    back("--quit")


def try_setup():
    place = folder("LOCALAPPDATA") / "Programs/CatAndMouse"
    installed, menu = place / "catandmouse.exe", folder("APPDATA") / "Microsoft/Windows/Start Menu/Programs/Cat and Mouse"
    run(SETUP, "/S")
    check("installed", installed.is_file() and (place / "uninstall.exe").is_file(), sorted(place.glob("*")))
    check("it is in the start menu", len(list(menu.glob("*.lnk"))) == 2, sorted(menu.glob("*")))
    check("Windows knows it as an installed program", "CatAndMouse" in query(r"Uninstall\CatAndMouse", "UninstallString"))
    check("it does not start by itself", not cat())

    start(installed)
    first = until(cat)
    awake("installed")
    start(installed, "--settings")   # keeps the file in use as well
    time.sleep(3)
    run(SETUP, "/S")
    check("updated while it was running, and it runs again", until(lambda: cat() not in (None, first)), (first, cat()))
    awake("updated")

    run("reg", "add", rf"{LIST}\Run", "/v", "CatAndMouse", "/d", f'"{installed}"' if REAL else f'"{run("winepath", "-w", installed).strip()}"', "/f")
    run(place / "uninstall.exe", "/S")
    check("removed", until(lambda: not place.exists()), sorted(place.glob("*")))
    check("nothing runs any more", until(lambda: not processes()), run("tasklist"))
    back("removed")
    check("nothing is left in the start menu", until(lambda: not menu.exists()), sorted(menu.glob("*")))
    check("Windows has forgotten it", "CatAndMouse" not in query(r"Uninstall\CatAndMouse", "UninstallString") + query("Run", "CatAndMouse"))


OUT.mkdir(parents=True, exist_ok=True)
try:
    try_program()
    if SETUP:
        try_setup()
finally:
    run(PROGRAM, "--quit")
    picture("end")
print(f"{len(failures)} failed" if failures else "all good")
sys.exit(bool(failures))
