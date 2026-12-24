#!/usr/bin/env python3
"""Checks library/games.json against Steam's catalogue: does each app id exist,
is its folder spelled right, and does the game take a controller by itself?

  check-library.py              every game with a Steam id
  check-library.py 1245620 ...  what Steam says about these, to add them

It asks api.steamcmd.net, a public copy of the catalogue. Only this script for
contributors does; padkit itself never uses the network.
"""
import json, pathlib, sys, urllib.request
from concurrent.futures import ThreadPoolExecutor

LIBRARY = pathlib.Path(__file__).parent.parent / "library/games.json"


def steam(appid):
    request = urllib.request.Request(f"https://api.steamcmd.net/v1/info/{appid}", headers={"User-Agent": "check-library"})
    for attempt in range(3):
        try:
            with urllib.request.urlopen(request, timeout=40) as r:
                return json.load(r)["data"][str(appid)]
        except (OSError, KeyError, ValueError) as e:
            error = e
    raise SystemExit(f"{appid}: {error}")


def facts(info):
    common, config = info.get("common", {}), info.get("config", {})
    programs = {l.get("executable") for l in (config.get("launch") or {}).values()}
    return common.get("name"), config.get("installdir"), common.get("controller_support", "none"), sorted(filter(None, programs))


def fetch(ids):
    with ThreadPoolExecutor(4) as pool:
        return dict(zip(ids, pool.map(lambda i: facts(steam(i)), ids)))


if len(sys.argv) > 1:
    for appid, (name, folder, pad, programs) in fetch(sys.argv[1:]).items():
        print(f"{name}\n  steam {appid}, folder {folder!r}, controller support: {pad}\n  starts {', '.join(programs)}")
    raise SystemExit

games = [g for g in json.loads(LIBRARY.read_text()) if "steam" in g]
found = fetch([g["steam"] for g in games])
wrong = 0
for g in games:
    name, folder, pad, _ = found[g["steam"]]
    if folder not in g["folders"]:
        wrong += 1
        print(f"WRONG  {g['name']}: {name} installs into {folder!r}, not {g['folders']}")
    native = g.get("profile", "gamepad").startswith("gamepad")
    if native and pad == "none":
        print(f"look   {g['name']}: no controller support, but it gets a virtual controller")
    if not native and pad == "full":
        print(f"look   {g['name']}: has full controller support; does it need keys?")
print(f"{len(games)} games checked, {wrong} wrong")
raise SystemExit(bool(wrong))
