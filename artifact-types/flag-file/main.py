import hashlib
import json
import math
import os
import sys
import time
from pathlib import Path
import unicodedata
from fractions import Fraction
from urllib.parse import quote, unquote

from file import REMOVE, Changed, Refusal, directory, install, parse, patch, snapshot


def clean(name):
    return (isinstance(name, str) and 0 < len(name) <= 2000 and name == name.strip()
            and all(unicodedata.category(c) not in {"Cc", "Cf", "Cs", "Zl", "Zp"}
                    and c not in "\u034f\u115f\u1160\u17b4\u17b5\u3164\uffa0" for c in name))


def identify(path, key):
    return path + "#" + quote(key, safe="")


def split(identity):
    path, _, encoded = identity.rpartition("#")
    key = unquote(encoded, errors="strict")
    if (not path.startswith("/") or ".." in path.split("/") or not clean(identity)
            or not clean(key) or len(identity) > 500 or identity != identify(path, key)):
        raise Refusal("Use an absolute path and a percent-encoded flag key after #.")
    return path, key


def variable(expr):
    return isinstance(expr, dict) and list(expr) == ["var"] and isinstance(expr["var"], str)


def distribution(rule, variants):
    if not isinstance(rule, dict) or list(rule) != ["fractional"]:
        return []
    parts = rule["fractional"]
    if not isinstance(parts, list) or not parts:
        return []
    if isinstance(parts[0], dict):
        seed = parts[0]
        if not variable(seed):
            if list(seed) != ["cat"] or not isinstance(seed["cat"], list) or not seed["cat"]:
                return []
            if not all(isinstance(item, str) or variable(item) for item in seed["cat"]):
                return []
        parts = parts[1:]
    weights = {}
    for pair in parts:
        if not isinstance(pair, list) or len(pair) not in (1, 2):
            return []
        name, weight = pair[0], pair[1] if len(pair) == 2 else 1
        if (not isinstance(name, str) or name not in variants or name in weights
                or type(weight) is not int or weight < 0):
            return []
        weights[name] = weight
    total = sum(weights.values())
    if not 0 < total <= 2147483647:
        return []
    return [[name, 100 * weight / total] for name, weight in weights.items()]


def told(variants):
    """Each with its value, for an agent that cannot see the panel. Orchard keeps 500 characters."""
    room = max(10, 480 // len(variants) - max(map(len, variants)) - 4)
    values = {name: json.dumps(value, ensure_ascii=False) for name, value in variants.items()}
    return ", ".join(f"{name}: {value if len(value) <= room else value[:room] + '…'}"
                     for name, value in values.items())


def shared_rules(flag, evaluators):
    """Those of `$evaluators` that this flag refers to, also through one another, without one that is absent."""
    found = {}
    left = [flag]
    while left:
        part = left.pop()
        if isinstance(part, dict):
            name = part.get("$ref")
            if isinstance(name, str) and name in evaluators and name not in found:
                found[name] = evaluators[name]
                left.append(found[name])
            left.extend(part.values())
        elif isinstance(part, list):
            left.extend(part)
    return found


def part_of(whole, name):
    """What flagd finds there: Go takes a name in any capitals, and joins what stands under several of them."""
    found = {}
    for key, part in whole.items():
        if key.casefold() == name and isinstance(part, dict):
            found.update(part)
    return found


def version_of(flag, root):
    """Of this flag alone. Another one in the file can change without a word to whoever decides about this one."""
    parts = [flag, shared_rules(flag, part_of(root, "$evaluators"))]
    # It says for whom the flags are that say nothing of their own, such as the shop or its test. The rest of
    # the metadata changes nothing.
    whose = part_of(root, "metadata")
    if "flagSetId" in whose and "flagSetId" not in part_of(flag, "metadata"):
        parts.append(whose["flagSetId"])
    return hashlib.sha256(json.dumps(parts, sort_keys=True).encode()).hexdigest()


class Gone(Exception):
    pass


def read(text, key):
    root = parse(text)
    flags = root["flags"]
    if isinstance(flags, list):
        if any(not clean(item["key"]) for item in flags) or len({f["key"] for f in flags}) != len(flags):
            raise ValueError()
        index = next((i for i, f in enumerate(flags) if f["key"] == key), None)
        if index is None:
            raise Gone()
    elif isinstance(flags, dict):
        if key not in flags:
            raise Gone()
        index = key
    else:
        raise ValueError()
    flag = flags[index]
    state = {"ENABLED": "on", "DISABLED": "off"}[flag["state"]]
    variants = flag["variants"]
    default = flag.get("defaultVariant")
    if (not isinstance(variants, dict) or not variants or not all(map(clean, variants))
            or default is not None and default not in variants):
        raise ValueError()
    kinds = {"number" if type(v) in (int, float) else type(v) for v in variants.values()}
    if len(kinds) != 1 or type(None) in kinds:
        raise ValueError()
    rule = flag.get("targeting")
    shares = distribution(rule, variants)
    mode = "fractional" if shares else "static" if "targeting" not in flag or rule == {} else "more_complex"
    # The panel may abbreviate labels. A decision needs complete, unambiguous names.
    weights = dict(shares)
    # People without a rule answer also get the default. Only 100% is exact for it.
    fallback = default if state == "on" and shares and weights.get(default) != 100 else None
    portions = {}
    for name, value in variants.items():
        if name == "off" and value is False:
            continue
        if state == "off":
            portions[name] = 0
        elif shares:
            portions[name] = None if name == fallback else weights.get(name, 0)
        elif mode == "static" and default is not None:
            portions[name] = 100 if name == default else 0
        else:
            portions[name] = None
    encoded = json.dumps(portions, ensure_ascii=False, separators=(",", ":"))
    fields = dict(state=state, default_variant=default,
                  variant_shares=encoded if len(encoded) <= 500 else None, targeting=mode,
                  variant=shares[0][0] if shares else None,
                  percent=shares[0][1] if shares and shares[0][0] != fallback else None,
                  variants=told(variants))
    data = dict(variants=variants, shares=shares, targeting=rule)
    if len(json.dumps(data, allow_nan=False)) > 240000:
        raise Refusal("This flag exceeds the panel data limit.")
    return ("flags", index), flag, dict(title=key[:300], version=version_of(flag, root), fields=fields, entries=[], data=data)


def winner(reading):
    if reading["fields"]["state"] == "on":
        return next((name for name, share in reading["data"]["shares"] if share == 100), None)


def weights_for(pairs, variant, percent):
    if type(percent) not in (int, float) or not 0 <= percent <= 100:
        raise Refusal("Use a percentage from 0 to 100.")
    weights = {p[0]: p[1] if len(p) == 2 else 1 for p in pairs}
    if variant not in weights or len(weights) < 2:
        raise Refusal("Choose a variant from a rule that divides people between two or more variants.")
    weights[variant] = 0
    if not sum(weights.values()) and percent != 100:
        if len(weights) != 2:
            raise Refusal("The rule does not say how to divide the rest between the other variants.")
        for name in weights:
            weights[name] = int(name != variant)
    share = Fraction(str(percent)) / 100
    remaining = sum(weights.values()) or 1
    ratios = [share if name == variant else (1 - share) * w / remaining for name, w in weights.items()]
    total = math.lcm(*(r.denominator for r in ratios))
    if total > 2147483647:
        raise Refusal("Use fewer decimal places for this share.")
    if 100 % total == 0:
        total = 100
    return [int(r * total) for r in ratios]


def change(path, flag, reading, action, inputs):
    if action == "switch" and inputs in ({"state": "on"}, {"state": "off"}):
        return {(*path, "state"): "ENABLED" if inputs["state"] == "on" else "DISABLED"}
    variant = inputs.get("variant")
    if variant not in flag["variants"]:
        raise Refusal("Choose an existing variant.")
    edits = {}
    if action in ("advance", "set_share", "roll_out") and inputs.keys() == {"variant", "percent"}:
        shares = reading["data"]["shares"]
        if not shares:
            raise Refusal("This rule is too complex to change with a percentage.")
        if action == "advance" and (reading["fields"]["state"] != "on"
                                    or variant != shares[0][0] or inputs["percent"] <= shares[0][1]):
            raise Refusal("Turn the flag on and choose a larger share for the first variant in the rule.")
        # The share in a reading is the one of the first variant, so nobody could see another one move.
        if action == "roll_out" and variant != shares[0][0]:
            raise Refusal("The rule has to name this variant first.")
        if action == "roll_out":
            edits[(*path, "state")] = "ENABLED"
        parts = flag["targeting"]["fractional"]
        offset = len(parts) - len(shares)
        weights = weights_for(parts[offset:], variant, inputs["percent"])
        for i, weight in enumerate(weights, offset):
            pair = (*path, "targeting", "fractional", i)
            if len(parts[i]) == 1:
                edits[pair] = lambda _, w=weight: f", {w}"
            else:
                edits[(*pair, 1)] = weight
        return edits
    if inputs.keys() != {"variant"} or action not in ("set_default", "finish_rollout"):
        raise Refusal("Unknown action or unexpected input.")
    if action == "finish_rollout":
        if winner(reading) != variant:
            raise Refusal("The flag must be on with this variant at 100%.")
        edits[(*path, "targeting")] = REMOVE
    if "defaultVariant" in flag:
        edits[(*path, "defaultVariant")] = variant
    else:
        edits[path] = lambda _: ', "defaultVariant": ' + json.dumps(variant)
    return edits


def act(q):
    path, key = split(q["artifact"]["id"])
    tries = 5
    with directory(path, writing=True) as fd:
        # A refusal ends a rule by itself for this version of the flag, which somebody who
        # saves another flag does not change. So that one stays, and this edit follows it.
        for left in reversed(range(tries)):
            try:
                return edit(fd, os.path.basename(path), key, q)
            except (Changed, FileNotFoundError, ValueError):  # also one that is only half written
                if not left:
                    raise
            time.sleep(0.05 * (tries - left))


def edit(fd, name, key, q):
    text, info = snapshot(fd, name)
    location, flag, reading = read(text, key)
    if reading["version"] != q["artifact"]["version"]:
        return {"refused": "This flag has changed. Look again."}
    if q.get("question") == "end":
        # Shared rules stay, because another flag may use them.
        problem = install(fd, name, text, info, patch(text, {location: REMOVE}))
        return problem or {"did": {"says": "The flag is no longer in the file."}}
    after = patch(text, change(location, flag, reading, q["action"], q["input"]))
    version = read(after, key)[2]["version"]
    problem = install(fd, name, text, info, after) if after != text else None
    return problem or {"did": {"says": "The flag has the requested setting.", "version": version}}


def did_it(q):
    """A reading can confirm the target. The file has no log to distinguish a restore from no write."""
    if q["action"] == "end":
        return did_end(q)
    now = look(q["artifact"]["id"]).get("reading")
    if q["action"] != "roll_out" or not now:
        return {"unsure": "Nobody can read this flag now."}
    asked = dict(state="on", **q["input"])
    if all(now["fields"][name] == value for name, value in asked.items()):
        return {"did": {"says": "The flag has the requested setting.", "version": now["version"]}}
    if now["version"] == q["artifact"]["version"]:
        return {"unsure": "The flag is as it was before. Somebody may have restored it."}
    return {"unsure": "The flag changed, and it says something else."}


def did_end(q):
    """A file that is absent says nothing: somebody can have moved it, with the flag in it."""
    path, key = split(q["artifact"]["id"])
    try:
        with directory(path) as fd:
            now = read(snapshot(fd, os.path.basename(path))[0], key)[2]
    except Gone:
        return {"unsure": "The flag is gone. Nobody knows who removed it."}
    except (Refusal, *errors):
        return {"unsure": "Nobody can read this file now."}
    if now["version"] == q["artifact"]["version"]:
        return {"unsure": "The flag is there as before. Somebody may have restored it."}
    return {"unsure": "There is a flag with this name, and it says something else."}


def look(identity):
    try:
        path, key = split(identity)
        with directory(path) as fd:
            text, _ = snapshot(fd, os.path.basename(path))
        reading = read(text, key)[2]
        # Orchard refuses a longer one, and without it only the owner changes this flag.
        if len(path) <= 300:
            reading["place"] = path
        return dict(id=identity, reading=reading)
    except Gone:
        return dict(id=identity, gone="The flag is absent.")
    except FileNotFoundError:
        # Somebody can have moved it, with the flag in it. A flag that is gone ends the work on it for good.
        return dict(id=identity, unknown="The file is absent at this path.")
    except Refusal as error:
        return dict(id=identity, unknown=str(error))
    except errors:
        return dict(id=identity, unknown="Cannot read a flagd definition here.")


errors = (OSError, ValueError, TypeError, KeyError, AttributeError, RecursionError, OverflowError)


def answer(q):
    if q["question"] == "find":
        text = os.path.expanduser(q["text"]) if q["text"].startswith("~/") else q["text"]
        path, _, key = text.rpartition("#")
        if not path or not key:
            # An agent can ask too, so this says nothing of what the file holds.
            return [{"not_mine": "A flag needs the path of its file, then # and its name, such as /home/kim/flags.json#menu."}]
        try:
            identity = identify(str(Path(path).resolve(strict=True)), unquote(key, errors="strict"))
            result = look(identity)
            if "reading" in result:
                kept = {name: result["reading"][name] for name in ("title", "place") if name in result["reading"]}
                return [{"found": {"id": identity, **kept}}]
        except (RuntimeError, *errors):
            pass
        return [{"failed": "Cannot find a readable flag at this path and key."}]
    if q["question"] == "look":
        return [look(a["id"]) for a in q["artifacts"]]
    if q["question"] in ("act", "end"):
        try:
            return [act(q)]
        except Refusal as error:
            return [{"refused": str(error)}]
        except (Gone, *errors):
            return [{"refused": "Cannot safely read or replace this flag file."}]
    if q["question"] == "did_it":
        return [did_it(q)]
    if q["question"] == "moment":
        a = q["artifact"]
        reading = look(a["id"]).get("reading")
        if (q["moment"]["name"] == "task_done" and reading
                and reading["version"] == a["version"] and winner(reading)):
            return [{"proposals": [dict(action="finish_rollout", input=dict(variant=winner(reading)),
                                       why="The task is done and everyone already gets this variant. Make it the default and remove the rule.")]}]
        return [{"proposals": []}]


if __name__ == "__main__":
    for line in answer(json.loads(sys.stdin.readline())) + [{"done": True}]:
        print(json.dumps(line, allow_nan=False))
