# Guards rights, data: a flag is written only to the file that was read, whole or not at all
"""Run the recorded protocol, then exercise filesystem behavior cases cannot express."""
import json
import os
import subprocess
import tempfile
from pathlib import Path
from unittest.mock import patch

import file
import main

kind = json.loads(Path("artifact-type.json").read_text())


def events(old, result):
    if "gone" in result:
        return ["gone"]
    if "reading" not in result:
        return []
    reading = result["reading"]
    new = dict(reading["fields"], version=reading["version"])
    fired = []
    for event in kind["events"]:
        rule = event["when"]
        a, b = old.get(rule["field"]), new[rule["field"]]
        if a is None or b is None or a == b:
            continue
        if ("changes" in rule or rule.get("becomes") == b
                or "risesTo" in rule and a < rule["risesTo"] <= b):
            fired.append(event["name"])
    old.update((k, v) for k, v in new.items() if v is not None)
    return fired


def replay(path, folder):
    known = {}
    for step in json.loads(path.read_text().replace("{folder}", str(folder)))["steps"]:
        for name, contents in step.get("files", {}).items():
            if contents is None:
                (folder / name).unlink()
            else:
                (folder / name).write_text(contents)
        question = dict(format=1, **step["ask"])
        raw = subprocess.check_output(kind["command"], input=json.dumps(question) + "\n", text=True)
        answers = list(map(json.loads, raw.splitlines()))
        assert answers == step["answers"] + [{"done": True}], (path, answers)
        if question["question"] == "look":
            fired = [event for a in answers[:-1] for event in events(known.setdefault(a["id"], {}), a)]
            assert fired == step["events"], (path, fired)
        for name, contents in step.get("filesAfter", {}).items():
            assert (folder / name).read_bytes() == contents.encode()
    print(path)


def mac_exchange():
    with patch("file.sys.platform", "darwin"), patch("file.ctypes.CDLL") as library:
        rename = library.return_value.renameatx_np
        rename.return_value = 0
        file.exchange(7, "one", "two")
        rename.assert_called_once_with(7, b"one", 7, b"two", 2)
        rename.return_value = -1
        try:
            file.exchange(7, "one", "two")
        except OSError:
            return
        raise AssertionError("macOS exchange failure went unnoticed")


def filesystem(folder):
    path = folder / "a#b.json"
    alias = folder / "alias"
    alias.symlink_to(path)
    source = Path("example.json").read_bytes().replace(b"\n", b"\r\n")
    path.write_bytes(source)
    path.chmod(0o640)
    identity = main.answer(dict(question="find", text=f"{alias}#menu"))[0]["found"]["id"]
    assert identity == f"{path}#menu"
    artifact = dict(id=identity, version=main.look(identity)["reading"]["version"])
    request = dict(artifact=artifact, action="switch", input={"state": "off"})
    assert "did" in main.act(request)
    assert alias.is_symlink() and path.stat().st_mode & 0o777 == 0o640
    assert path.read_bytes() == source.replace(b"ENABLED", b"DISABLED")
    moved = path.rename(folder / "moved")
    assert "unknown" in main.look(identity), "the flag can be in the file that was moved"
    path.symlink_to(moved)
    assert "unknown" in main.look(identity)
    path.unlink()
    moved.rename(path)
    alias.unlink()
    os.link(path, alias)
    assert "unknown" in main.look(identity)
    alias.unlink()
    path.write_bytes(source)
    with patch("file.exchange", side_effect=OSError()), patch("file.os.fsync") as sync:
        result = main.answer(dict(question="act", **request))[0]
        assert "Nothing was saved" in result["refused"]
        sync.assert_not_called()
    assert path.read_bytes() == source and not list(folder.glob(".orchard-*"))
    other = source + b" "
    real_snapshot = file.snapshot

    def concurrent(fd, name):
        observed = real_snapshot(fd, name)
        path.write_bytes(other)
        return observed

    with patch("file.snapshot", concurrent):
        result = main.act(request)
    assert "unsure" in result
    assert next(folder.glob(".orchard-*")).read_bytes() == other
    print("links, moves, mode, CRLF and concurrent replacement")


def neighbors(folder):
    """An edit follows whoever saves another flag meanwhile, and stops for whoever saves this one."""
    path = folder / "flags.json"
    source = Path("example.json").read_bytes()
    path.write_bytes(source)
    artifact = dict(id=f"{path}#menu", version=main.look(f"{path}#menu")["reading"]["version"])
    request = dict(question="act", artifact=artifact, action="switch", input={"state": "off"})
    real_snapshot = file.snapshot

    def saved_meanwhile(*saves):
        """What the edit answers, and what stands in the file, if these are saved after each time that it reads."""
        path.write_bytes(source)
        left = list(saves)

        def then_somebody_saves(fd, name):
            try:
                return real_snapshot(fd, name)
            finally:
                if left:
                    now = left.pop(0)
                    path.unlink(missing_ok=True) if now is None else path.write_bytes(now)

        with patch("main.snapshot", then_somebody_saves), patch("main.time.sleep"):
            result, = main.answer(request)
        assert not list(folder.glob(".orchard-*"))
        return result, path.read_bytes(), len(left)

    def other(color):
        edited = source.replace(b'"Mint"', color)
        assert edited != source
        return edited

    def off(text):
        return text.replace(b"ENABLED", b"DISABLED", 1)

    result, now, _ = saved_meanwhile(other(b'"Rose"'))
    assert "did" in result and now == off(other(b'"Rose"')), "both edits are there"
    for moment in (source[:40], None):
        result, now, _ = saved_meanwhile(moment, other(b'"Rose"'))
        assert "did" in result and now == off(other(b'"Rose"')), "also after a file that was half written or gone"
    result, now, _ = saved_meanwhile(off(source))
    assert result == {"refused": "This flag has changed. Look again."} and now == off(source)
    # Git and many editors put a new file in place of the old one, here right after the artifact type opened that.
    real_fstat = os.fstat
    for at in (1, 2):
        path.write_bytes(source)
        opened = []

        def then_somebody_renames(number):
            opened.append(number)
            if len(opened) == at:
                (folder / "new").write_bytes(other(b'"Rose"'))
                (folder / "new").rename(path)
            return real_fstat(number)

        with patch("file.os.fstat", then_somebody_renames), patch("main.time.sleep"):
            result, = main.answer(request)
        assert "did" in result and path.read_bytes() == off(other(b'"Rose"')), (at, result)
        assert not list(folder.glob(".orchard-*"))
    many = [other(b'"Rose %d"' % n) for n in range(9)]
    result, now, left = saved_meanwhile(*many)
    assert result == {"refused": "The file changed during this edit."} and now == many[4] and left == 4
    print("another flag, this flag and a file that never rests during a save")


def home(folder):
    path = folder / "home.json"
    path.write_bytes(Path("example.json").read_bytes())
    with patch.dict(os.environ, HOME=str(folder)):
        found = main.answer(dict(question="find", text="~/home.json#menu"))[0]
    assert found["found"]["id"] == f"{path}#menu", found
    print("a path from the home folder")


def deleted():
    """Wherever it stands in the file, what is around it stays as it was."""
    flag = '{"state": "ENABLED", "variants": {"a": 1}}'
    for whole in ('{"flags": {%s}}', '{"x": 1, "flags": {\n  %s\n}, "y": 2}'):
        for names in (["k"], ["k", "b"], ["b", "k"], ["b", "k", "c"]):
            each = ", ".join(f'"{name}": {flag}' for name in names)
            left = json.loads(file.patch(whole % each, {("flags", "k"): file.REMOVE}))
            assert list(left["flags"]) == [name for name in names if name != "k"]
            assert left == dict(json.loads(whole % each), flags=left["flags"])
    print("a flag taken out of its file, also the only one")


def values():
    many = {f"text-{n}": "Good evening, and welcome to our kitchen. " * 9 for n in range(4)}
    said = main.told(many)
    assert len(said) <= 500 and all(name in said for name in many), said
    assert main.told({"old": "Hi", "new": {"a": 1}}) == 'old: "Hi", new: {"a": 1}'
    print("the values of all variants")


def targeting():
    variants = {"blue": 1, "red": 2, "green": 3}
    for rule in [
        {"if": [True, {"fractional": [["blue"], ["red"]]}, "green"]},
        {"fractional": [["red", {"var": "weight"}], ["blue"]]},
        {"fractional": [["blue"], ["blue"]]},
        {"fractional": [["blue", 0], ["red", 0]]},
        {"fractional": [["missing"], ["blue"]]},
        {"fractional": [{"fractional": [["red"], ["blue"]]}, ["blue"]]},
        {"$ref": "shared"},
    ]:
        assert not main.distribution(rule, variants)
    assert main.weights_for([["red"], ["blue"], ["green", 3]], "red", 20) == [20, 20, 60]
    text = '{"flags":[{"key":"k","state":"ENABLED","variants":{"red":1,"blue":2},' \
           '"targeting":{"fractional":[{"var":"email"},["red"],["blue"]]}}]}'
    args = main.read(text, "k")
    assert args[2]["fields"]["percent"] == 50
    assert json.loads(args[2]["fields"]["variant_shares"]) == {"red": 50, "blue": 50}
    for default, expected in [("off", 0), ("new", 100)]:
        flag = dict(state="ENABLED", variants={"new": True, "off": False}, defaultVariant=default)
        reading = main.read(json.dumps({"flags": {"k": flag}}), "k")[2]
        assert json.loads(reading["fields"]["variant_shares"]) == {"new": expected}
    for pairs in [[["new", 0], ["classic", 100]], [["classic", 100], ["new", 0]], [["classic", 100]]]:
        flag = dict(state="ENABLED", variants={"new": True, "classic": False}, defaultVariant="new",
                    targeting={"fractional": [{"var": "email"}, *pairs]})
        reading = main.read(json.dumps({"flags": {"k": flag}}), "k")[2]
        fields = reading["fields"]
        assert json.loads(fields["variant_shares"]) == {"new": None, "classic": 100}
        assert fields["percent"] == (None if pairs[0][0] == "new" else 100)
        assert reading["data"]["shares"] == pairs
    for weight in [1, 50, 100]:
        pairs = [["new", weight], ["classic", 100 - weight]]
        for order in [pairs, pairs[::-1]]:
            flag = dict(state="ENABLED", variants={"new": True, "classic": False}, defaultVariant="new",
                        targeting={"fractional": [{"var": "email"}, *order]})
            reading = main.read(json.dumps({"flags": {"k": flag}}), "k")[2]
            fields = reading["fields"]
            known = 100 if weight == 100 else None
            assert json.loads(fields["variant_shares"]) == {"new": known, "classic": 100 - weight}
            assert fields["percent"] == (known if order[0][0] == "new" else 100 - weight)
            assert reading["data"]["shares"] == order
    for inputs in [dict(variant="blue", percent=55), dict(variant="red", percent=40)]:
        try:
            main.change(*args, "advance", inputs)
        except file.Refusal:
            continue
        raise AssertionError("unsafe step")
    edited = file.patch(text, main.change(*args, "advance", dict(variant="red", percent=100)))
    finished = file.patch(edited, main.change(*main.read(edited, "k"), "finish_rollout", dict(variant="red")))
    assert main.read(finished, "k")[1] == dict(key="k", state="ENABLED", variants={"red": 1, "blue": 2}, defaultVariant="red")
    print("dynamic rules, omitted weights, array flags, step guards and absent default")


def versions():
    def version(rules, first=(), name="$evaluators", own={}, **beside):
        flags = [*first, {"key": "k", "state": "ENABLED", "variants": {"a": 1}, "targeting": {"$ref": "one"}, **own}]
        return main.read(json.dumps({name: rules, **beside, "flags": flags}), "k")[2]["version"]

    rules = {"one": {"!": [{"$ref": "two"}]}, "two": {"var": "x"}, "three": {"var": "y"}}
    known = version(rules)
    other = {"key": "other", "state": "DISABLED", "variants": {"b": 2}}
    assert known == version(dict(rules, three={"var": "z"})) == version(rules, first=[other])
    assert known == version(dict(reversed(rules.items())))
    text = '{"flags": {"k": {%s, "targeting": {}}}}'
    one, two = '"state": "ENABLED"', '"variants": {"a": 1, "b": 2}'
    assert len({main.read(text % f"{a},{b}", "k")[2]["version"] for a, b in [(one, two), (two, one)]}) == 1
    # Through one another, also in a ring, and one that is absent until somebody adds it.
    assert known != version(dict(rules, two={"var": "z"}))
    ring = dict(rules, two={"$ref": "one"})
    assert version(ring) == version(dict(ring)) != known
    absent = {"one": rules["one"]}
    assert len({known, version(absent), version(dict(absent, two=None))}) == 3
    # Go reads these names in any capitals, and joins them.
    assert known == version(rules, name="$Evaluators") == version({"one": rules["one"]}, **{"$EVALUATORS": {"two": rules["two"]}})
    # For whom the whole file is, but not what else stands there, such as a number that each save raises.
    shop, test = (version(rules, metadata={"flagSetId": name}) for name in ("shop", "test"))
    assert len({known, shop, test}) == 3
    assert shop == version(rules, metadata={"flagSetId": "shop", "version": 2}) == version(rules, Metadata={"flagSetId": "shop"})
    assert known == version(rules, metadata={"version": 2}) == version(rules, metadata=None)
    own = {"metadata": {"flagSetId": "ours"}}
    assert version(rules, own=own) == version(rules, own=own, metadata={"flagSetId": "test"}) != known
    for wrong in (None, [], "one"):
        assert version(wrong) == version({})
    print("a version of one flag, with the shared rules that it uses")


if __name__ == "__main__":
    mac_exchange()
    targeting()
    versions()
    values()
    deleted()
    for case in sorted(Path("cases").glob("*.json")):
        with tempfile.TemporaryDirectory() as root:
            replay(case, Path(root).resolve())
    with tempfile.TemporaryDirectory() as root:
        filesystem(Path(root).resolve())
    with tempfile.TemporaryDirectory() as root:
        home(Path(root).resolve())
    with tempfile.TemporaryDirectory() as root:
        neighbors(Path(root).resolve())
