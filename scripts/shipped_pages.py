#!/usr/bin/env python3
"""Builds src-tauri/assets/shipped-pages.json: fingerprints of every Golf Deck page (and every key slot)
that a Sim Deck release ever shipped, tagged with the first profile set that shipped it.

The upgrade code (src-tauri/src/golfdeck_upgrade.rs) only replaces, removes or overwrites a page or a key
slot when it still matches one of these fingerprints, i.e. the user never edited it. The fingerprint
must be computed exactly like `page_fingerprint` / `slot_fingerprint` there; the Rust test
`shipped_index_matches_the_bundled_pages` and the harness parity test check that.

Usage: shipped_pages.py OUT.json SET:DIR [SET:DIR ...]
  DIR holds one release's golfdeck-profiles/*.json (from git or `7z e setup.exe 'golfdeck-profiles/*'`).
When the bundled pack changes: bump PROFILE_SET in golfdeck.rs and run this again with every earlier
release plus `<new set>:simtuner/profiles`.
"""
import base64, hashlib, json, os, sys, glob

STATE_DEFAULTS = {
    "image_scale": 100, "background_colour": "#000000", "show": True, "colour": "#FFFFFF",
    "stroke_colour": "#000000", "alignment": "middle", "family": "Liberation Sans", "style": "Regular",
    "size": 16, "stroke_size": 3, "underline": False,
}
STATE_FIELDS = ["image_scale", "background_colour", "show", "colour", "stroke_colour", "alignment", "family", "style", "size", "stroke_size", "underline"]


DECK_KEYS = 18  # 3 x 6; OpenDeck trims trailing empty slots, so a short array means empty slots.


def looks_like_device_id(value) -> bool:
    if not isinstance(value, str) or "-" not in value:
        return False
    ns, rest = value.split("-", 1)
    return (len(ns) == 2 and all(c in "0123456789abcdefABCDEF" for c in ns) and rest != "" and "--" not in value
            and all((c.isascii() and c.isalnum()) or c == "-" for c in value))


def without_device(value):
    """Device ids in settings are rewritten for each deck (golfdeck_seed::rewrite_device_ids): ignore them."""
    if isinstance(value, dict):
        out = {}
        for key, item in value.items():
            if key == "device" and (item is None or looks_like_device_id(item)):
                continue  # filled in per deck (or by the Switch Profile editor): not an edit
            elif key == "context" and isinstance(item, str):
                parts = item.split(".")
                if len(parts) == 5 and looks_like_device_id(parts[0]):
                    out[key] = ".".join(["<device>"] + parts[1:])
                else:
                    out[key] = item
            else:
                out[key] = without_device(item)
        return out
    if isinstance(value, list):
        return [without_device(item) for item in value]
    return value


def h(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()[:16]


def canon(value) -> str:
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def image_key(image):
    if image is None:
        return "none"
    if image.startswith("data:") and "/" in image and "," in image:
        payload = image.split(",", 1)[1]
        if ";base64," in image:
            try:
                return "img:" + h(base64.b64decode(image.split(";base64,", 1)[1], validate=False))
            except Exception:
                return "str:" + h(image.encode())
        return "img:" + h(payload.encode())
    return "str:" + h(image.replace("\\", "/").encode())


def state_key(state) -> str:
    text = state.get("text_override")
    if text == "":
        text = None
    parts = ["i=" + image_key(state.get("image_override")), "t=" + canon(text)]
    for field in STATE_FIELDS:
        value = state.get(field, STATE_DEFAULTS[field])
        if field in ("size", "stroke_size") and isinstance(value, str):
            value = int(value)
        parts.append(field + "=" + canon(value))
    return ";".join(parts)


def slot_canonical(slot):
    if not isinstance(slot, dict):
        return None
    uuid = ((slot.get("action") or {}).get("uuid") or "").strip()
    if not uuid:
        return None
    children = slot.get("children")
    child_part = "null" if children is None else "[" + ",".join(slot_fingerprint(c) for c in children) + "]"
    states = "/".join(state_key(s) for s in (slot.get("states") or []))
    return "u=" + uuid + "\ns=" + canon(without_device(slot.get("settings"))) + "\nc=" + child_part + "\nst=" + states


def slot_fingerprint(slot) -> str:
    text = slot_canonical(slot)
    return "-" if text is None else h(text.encode())


def field_fingerprints(page, field):
    slots = page.get(field)
    if not isinstance(slots, list):
        return []
    out = [slot_fingerprint(s) for s in slots]
    while out and out[-1] == "-":
        out.pop()
    return out


def page_fingerprint(page) -> str:
    text = "|".join(",".join(field_fingerprints(page, f)) for f in ("keys", "sliders", "infobars"))
    return h(text.encode())


def main():
    out_path = sys.argv[1]
    pages, slots, introduced = {}, {}, {}
    for arg in sys.argv[2:]:
        set_text, directory = arg.split(":", 1)
        profile_set = int(set_text)
        for path in sorted(glob.glob(os.path.join(directory, "*.json"))):
            name = os.path.basename(path)[:-5]
            with open(path, encoding="utf-8-sig") as handle:
                page = json.load(handle)
            introduced[name] = min(introduced.get(name, profile_set), profile_set)
            fp = page_fingerprint(page)
            entry = pages.setdefault(name, {})
            entry[fp] = min(entry.get(fp, profile_set), profile_set)
            keys = page.get("keys") or []
            for index in range(max(len(keys), DECK_KEYS)):
                sfp = slot_fingerprint(keys[index]) if index < len(keys) else "-"
                by_index = slots.setdefault(name, {}).setdefault(str(index), {})
                by_index[sfp] = min(by_index.get(sfp, profile_set), profile_set)
    body = {
        "format": 1,
        "note": "Generated by scripts/shipped_pages.py. Fingerprint -> first profile set that shipped it.",
        "introduced": dict(sorted(introduced.items())),
        "pages": {k: dict(sorted(v.items())) for k, v in sorted(pages.items())},
        "slots": {k: {i: dict(sorted(s.items())) for i, s in sorted(v.items(), key=lambda kv: int(kv[0]))} for k, v in sorted(slots.items())},
    }
    with open(out_path, "w", encoding="utf-8") as handle:
        json.dump(body, handle, indent=1, sort_keys=False)
        handle.write("\n")


if __name__ == "__main__":
    main()
