"""Compares every installed file of the given distributions with the hashes in their RECORD."""
import base64, csv, hashlib, importlib.metadata as md, sys
bad = 0
for name in sys.argv[1:]:
    d = md.distribution(name)
    rec = d.read_text("RECORD")
    ok = nohash = wrong = missing = 0
    listed = set()
    for path, h, size in csv.reader(rec.splitlines()):
        f = d.locate_file(path)
        listed.add(str(f.resolve()))
        if not f.exists():
            missing += 1; print("MISSING", path); continue
        if not h:
            nohash += 1
            if not (path.endswith(".pyc") or path.endswith("RECORD")): print("NO HASH", path)
            continue
        algo, want = h.split("=", 1)
        got = base64.urlsafe_b64encode(hashlib.new(algo, f.read_bytes()).digest()).rstrip(b"=").decode()
        if got == want and (not size or int(size) == f.stat().st_size): ok += 1
        else: wrong += 1; print("WRONG", path)
    # files in the package's own directories that RECORD does not know
    import pathlib
    tops = {p.split("/")[0] for p, _, _ in csv.reader(rec.splitlines()) if "/" in p and not p.startswith("..")}
    extra = []
    for t in tops:
        root = pathlib.Path(str(d.locate_file(t)))
        if root.is_dir():
            for f in root.rglob("*"):
                if f.is_file() and str(f.resolve()) not in listed and f.suffix != ".pyc": extra.append(str(f.relative_to(root.parent)))
    print(f"{name} {d.version}: {ok} files agree, {wrong} differ, {missing} missing, {nohash} without a hash, {len(extra)} not in RECORD {extra[:5]}")
    print("   installer:", (d.read_text("INSTALLER") or "").strip(), " direct_url:", d.read_text("direct_url.json"))
    print("   sha256 of RECORD:", hashlib.sha256(rec.encode()).hexdigest())
    bad += wrong + missing
sys.exit(bool(bad))
