#!/usr/bin/env python3
"""Everything that whoever builds the duck needs, in one directory and one zip file.

    nihilo -C examples/duck solids --words words.zh.csv
    python plan/duck/kit/kit.py examples/duck/build/solids OUT [--board examples/duck/board/build/fab] [--en]

OUT/duck is the directory, OUT/duck.zip the same. It begins with one page, in Chinese or with --en in English. Without --board that page says that the board cannot be
ordered yet. Needs Python 3.9 and the package `markdown`; nothing of it is needed by whoever reads the pages."""
import argparse, csv, html, json, re, shutil, sys, zipfile
from pathlib import Path

import markdown
from markdown.extensions.toc import slugify_unicode

ROOT = Path(__file__).resolve().parents[3]
DUCK, BOARD, PLAN = ROOT / "examples/duck", ROOT / "examples/duck/board", ROOT / "plan/duck"
LOOKS = (
    "body{font:17px/1.55 system-ui,sans-serif;color:#1d1f22;background:#fff;max-width:900px;margin:0 auto;padding:12px;overflow-wrap:break-word}"
    "h1{font-size:1.5em}h2{font-size:1.25em;margin-top:2em;border-top:3px solid #f78f24;padding-top:.5em}h3{font-size:1.05em}"
    "img{max-width:min(100%,620px);height:auto;display:block;border-radius:6px}table{border-collapse:collapse;margin:1em 0}"
    "td,th{padding:6px 14px 6px 0;vertical-align:top;text-align:left;border-bottom:1px solid #d5d8dc}td p{margin:0}"
    "pre{background:#f1f2f4;padding:10px;overflow-x:auto;border-radius:6px}code{font-size:.92em}a{color:#b34d00}.wide{overflow-x:auto}"
    ".no{background:#fff1e0;border-left:4px solid #f78f24;padding:8px 14px}nav{font-size:.95em}"
)
WORDS = {
    "zh": {
        "start": "从这里开始", "back": "回到开始", "buy": "买什么", "print": "打印", "board": "主板", "first": "第一次上电", "steps": "组装", "test": "上治具测板子",
        "jig": "。做五块以上：先[上治具测一遍](test.html)",
        "no board": "**主板现在还不能订。** 工厂文件要等一次很长的检查跑完。买、打印、组装的说明都可以先看。",
        "colours": {"any colour": "随便什么颜色", "#111111": "黑", "#3a3d42": "炭黑", "#f08a1c": "橙", "#f4efe4": "暖白", "#ffffff": "白", "#1c1c1c": "黑"},
    },
    "en": {
        "start": "START-HERE", "back": "Back to the beginning", "buy": "What to buy", "print": "Printing", "board": "The board", "first": "First steps", "steps": "Steps", "test": "The test of a board",
        "jig": ". From five boards on, [a jig](test.html) tests them",
        "no board": "**The board cannot be ordered yet.** Its files for the factory wait for the end of a long check. What to buy, how to print and how it goes together can be read already.",
        "colours": {"any colour": "any colour", "#111111": "black", "#3a3d42": "charcoal", "#f08a1c": "orange", "#f4efe4": "warm white", "#ffffff": "white", "#1c1c1c": "black"},
    },
}
# What of the letter that came with the board belongs to whoever builds one: its headings. The rest answers its first reader.
FOR_BUILDERS = {
    "zh": ("您还要做、还要买", "成品板放在桌上时", "第一次插舵机以前要量什么", "怎么用"),
    "en": ("What you still have to do and to buy", "When a finished board lies on your table", "Before you plug in the first servo", "How to use it"),
}


def sections(text, wanted):
    """The parts below these headings, in this order."""
    parts = dict(re.findall(r"^## (.+?)\n(.*?)(?=^## |\Z)", text, flags=re.M | re.S))
    missing = [w for w in wanted if w not in parts]
    assert not missing, f"no heading {missing}, but {list(parts)}"
    return "\n".join(f"## {w}\n{parts[w]}" for w in wanted)


def page(title, text, links, words, start=False):
    """One page. A link to something that is not here becomes its words."""
    made = markdown.Markdown(extensions=["tables", "sane_lists", "toc"], extension_configs={"toc": {"slugify": slugify_unicode}}, tab_length=3)
    body = made.convert(text)

    def turn(m):
        to, said = html.unescape(m[1]), m[2]
        if re.match(r"https?://", to):
            return m[0]
        to, _, at = to.partition("#")
        to = links.get(to, to if not to or to.split("/")[0] in ("print", "pictures", "board", "programs") or to.endswith((".html", ".csv")) and "/" not in to else None)
        if to == "steps.html":
            at = ""  # that page has other headings
        return said if to is None else f'<a href="{html.escape(to + ("#" + at if at else ""))}">{said}</a>'

    body = re.sub(r'<a href="([^"]*)">(.*?)</a>', turn, body, flags=re.S)
    body = body.replace("<table>", '<div class="wide"><table>').replace("</table>", "</table></div>")
    lang = "zh-CN" if words is WORDS["zh"] else "en"
    nav = "" if start else f'<nav><a href="{words["start"]}.html">{words["back"]}</a></nav>'
    return (
        f'<!DOCTYPE html>\n<html lang="{lang}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{html.escape(title)}</title>'
        f"<style>{LOOKS}</style></head><body>\n{nav}\n{body}\n</body></html>\n"
    )


def names(lang):
    """What people call each solid."""
    source = (DUCK / "hw/main.nhl").read_text(encoding="utf-8")
    said = {}
    for one in re.split(r"^(?=solid |assembly |link |machine )", source, flags=re.M):
        if m := re.match(r'solid (\w+) \{.*?brief "([^"]+)"', one, flags=re.S):
            said[m[1]] = m[2]
    if lang == "zh":
        with open(DUCK / "words.zh.csv", encoding="utf-8", newline="") as f:
            table = {r[0]: r[1] for r in csv.reader(f) if len(r) > 1 and r[1]}
        said = {name: table[brief] for name, brief in said.items()}
    return said


def counted(solids, steps):
    """The numbers that the first page tells."""
    text = (solids / "print.md").read_text(encoding="utf-8")
    pieces, hours, grams = re.search(r"(\d+) pieces, some (\d+) h of one printer and (\d+) g", text).groups()
    marks = re.findall(r"</label><b>(\d+)(?:–(\d+))?</b>", steps)
    assert marks and len(marks) == steps.count("<figure>"), "the page of steps has another form"
    many = sum(int(b or a) - int(a) + 1 for a, b in marks)
    return {"pieces": pieces, "hours": hours, "grams": grams, "beds": len(set(re.findall(r"print/bed-(\d+)", text))), "steps": many, "pictures": len(marks)}


def printing(solids, lang, words, n):
    """The sheet of the printer, told for hands: `print.md` has every number, this has what to do."""
    text = (solids / "print.md").read_text(encoding="utf-8")
    pieces, hours, grams = n["pieces"], n["hours"], n["grams"]
    called = names(lang)

    def said(one):
        n, _, name = one.rpartition(" x ")
        what = called.get(name, name)
        return (f"{what} {n} 件" if lang == "zh" else f"{n} x {what}") if n else what

    rows = re.findall(r"^\| \d+ \| `(print/bed-(\d+)\.3mf)` \| (\w+), ([^|]+?) \| (\d+) \| (\d+) \| (\d+) \| ([\d:]+) \|$", text, flags=re.M)
    on = {n: what for n, what in re.findall(r"^Bed (\d+), [^:]+: (.+)$", text, flags=re.M)}
    assert rows and len(rows) == len(on), "print.md has another form"
    zh = lang == "zh"
    out = [f"# {words['print']}", ""]
    if zh:
        out += [
            f"一共 {pieces} 件，分在 {len(rows)} 盘上，一台打印机约 {hours} 小时，用料 {grams} 克（算上支撑）。时间和重量是按 PrusaSlicer 2.7.2 估的，快的打印机只要一半时间。还没有人打印过这些文件。", "",
            "平台要 220 × 220 毫米，最高的件 195 毫米。每个文件打开就是摆好的一盘，**不要让切片软件重新摆放，也不要转动零件**：朝下的那一面是算过的。", "",
            "- 层高 0.2，外壁两圈，填充 15%。", "- **支撑要自己打开**，文件里没有开。用网格支撑。", "- 贴着平台的地方很小的件（外壳、眼睛、翅膀）加一圈裙边（brim），不然会倒。",
            "- 头几层看着它打。一盘里有一件松了，整盘都没用了。打印机不太稳的话，高的那几件单独打。", "- 第 16、17 盘是软料 TPU：速度调到你那卷料的建议值，会比表里慢。TPU 的盘没有人试着切过片。", "",
            "只要重打一件：`print` 文件夹里每一件都有自己的文件。先试的那条小腿：[腿的隔块](print/LegSpacer.stl)、[左侧板](print/KneeToAnkleLeftSheet.stl)、[右侧板](print/KneeToAnkleRightSheet.stl)，各一件。", "",
        ]
    else:
        out += [
            f"{pieces} pieces on {len(rows)} beds, some {hours} hours of one printer and {grams} g with supports. Time and weight are estimates after PrusaSlicer 2.7.2; a fast printer takes half as long. Nobody has printed these files.", "",
            "The bed has to be 220 x 220 mm, and the highest piece is 195 mm. Each file opens as a bed that is laid out already. **Do not let the slicer arrange or turn anything**: which side lies down was computed.", "",
            "- Layers of 0.2 mm, two lines around, 15 % filled.", "- **Switch the supports on yourself**, as a grid; the files do not.", "- A brim for what rests on little: shells, eyes, wings. Else it falls over.",
            "- Watch the first layers. If one piece comes loose, its whole bed is lost. Print the tall ones alone if your printer is not to be trusted.",
            "- Beds 16 and 17 are of rubber (TPU): as fast as your filament allows, slower than the table says. Nobody has tried to slice them.", "",
            "One piece alone: each has a file of its own in `print`. For the shank that comes first: [spacer](print/LegSpacer.stl), [left sheet](print/KneeToAnkleLeftSheet.stl), [right sheet](print/KneeToAnkleRightSheet.stl), one of each.", "",
        ]
    for file, n, stuff, colour, count, high, weighs, takes in rows:
        what = ("、" if zh else ", ").join(said(x) for x in on[n].split(", "))
        colour = words["colours"][colour]
        h, m = map(int, takes.split(":"))
        takes = (f"{h} 小时 {m} 分" if h else f"{m} 分钟") if zh else (f"{h} h {m} min" if h else f"{m} min")
        weighs = weighs if weighs != "0" else ("不到 1" if zh else "less than 1")
        out += [f"## {'第 ' + n + ' 盘：' if zh else 'Bed ' + n + ': '}{stuff}{'，' if zh else ', '}{colour}", ""]
        out += [f"[bed-{n}.3mf]({file})" + (f"，{count} 件，最高 {high} 毫米，{weighs} 克，{takes}：{what}。" if zh else f", {count} {'piece' if count == '1' else 'pieces'}, {high} mm high, {weighs} g, {takes}: {what}."), "", f"![{n}](print/bed-{n}.png)", ""]
    return "\n".join(out)


def kit(solids, out, fab, lang):
    words, to = WORDS[lang], out / "duck"
    if to.exists():
        sys.exit(f"{to} is there already")
    for d in ("print", "pictures", "programs"):
        (to / d).mkdir(parents=True)
    zh = lang == "zh"
    ending = ".zh.md" if zh else ".md"
    read = lambda p: p.read_text(encoding="utf-8")  # noqa: E731
    # Where the sources of the pages point, and where that is here.
    links = {
        "README.md": "first.html", "README.zh.md": "first.html", "purchases.csv": "purchases.csv", "../first/README.md": "first.html", "../first/README.zh.md": "first.html",
        "../inside/README.md": "steps.html", "../skin/duckling.png": "pictures/duckling.png", "../../../examples/duck/board/HANDOVER.md": "board.html",
        "../../../examples/duck/board/HANDOVER.en.md": "board.html", "../../../plan/duck/first/README.md": "first.html", "../../../plan/duck/first/README.zh.md": "first.html",
    }
    write = lambda name, title, text, start=False: (to / f"{name}.html").write_text(page(title, text, links, words, start), encoding="utf-8")  # noqa: E731

    board = "" if fab else f'<p class="no" markdown="0">{markdown.markdown(words["no board"])[3:-4]}</p>'
    jig = fab and (fab / "test/jig.md").exists()
    steps = read(solids / ("steps.zh.html" if zh else "steps.html"))
    n = counted(solids, steps)
    start = read(PLAN / f"kit/start{ending}").replace("{board}", board).replace("{test}", words["jig"] if jig else "")
    for name, number in n.items():
        start = start.replace(f"{{{name}}}", str(number))
    assert not re.search(r"\{\w+\}", start), "the first page asks for a number that nobody counts"
    write(words["start"], words["start"], start, True)
    write("buy", words["buy"], re.sub(r"\n(?:English|中文)[^\n]*\n", "\n", read(PLAN / f"buy/purchases{ending}"), count=1))
    write("print", words["print"], printing(solids, lang, words, n))
    if jig:
        does = len(json.loads(read(fab / "test/plan.json"))["steps"])
        said = re.sub(r"^# .*\n", "", read(fab / "test/jig.md"), count=1)
        write("test", words["test"], read(PLAN / f"kit/test{ending}").replace("{steps}", str(does)) + said)
    letter = sections(read(BOARD / ("HANDOVER.md" if zh else "HANDOVER.en.md")), FOR_BUILDERS[lang])
    top = "`board/report/board-top.png`" if fab else "`board/report/board-top.png`（和工厂文件一起来）" if zh else "`board/report/board-top.png` (it comes with the files for the factory)"
    letter = letter.replace("`device/pi/", "`programs/").replace("`device/build/fab", "`board").replace("`device/build/draft/board-top.png`", top)
    write("board", words["board"], f"# {words['board']}\n\n{'' if fab else board}\n\n{letter}")

    first = read(PLAN / f"first/README{ending}")
    here = [
        ("2. 在这个文件夹里输入：", "2. 在 `programs` 文件夹里输入：") if zh else ("2. In this directory: ", "2. In the directory `programs`: "),
        ("4. 在你的电脑上，进到这个项目的文件夹，", "4. 在你的电脑上，进到 `programs` 文件夹，") if zh else ("4. On your computer, in the directory of this project, ", "4. On your computer, in the directory `programs`, "),
        ("plan/duck/first/duck.py plan/duck/first/servos.py plan/duck/walk/program.py plan/duck/walk/BEST_WALK_ONNX.onnx examples/duck/board/pi/duck_senses.py",
         "duck.py servos.py program.py BEST_WALK_ONNX.onnx duck_senses.py"),
        ("examples/duck/board/pi/config.txt", "config.txt"),
    ]
    for a, b in here:
        assert first.count(a) == 1, f"first/README{ending} does not say {a!r} once"
        first = first.replace(a, b)
    first = re.sub(r"\n(?:English|中文)[^\n]*\n", "\n", first, count=1)
    write("first", words["first"], first)

    back = f'<body>\n<nav><a href="{words["start"]}.html">{words["back"]}</a></nav>'
    remember = (
        "<script>{const k='duck-steps';let d={};try{d=JSON.parse(localStorage.getItem(k)||'{}')}catch{}"
        "let of='';document.querySelectorAll('h2,figure').forEach(e=>{if(e.tagName==='H2'){of=e.textContent;return}const i=of+' '+e.querySelector('b').textContent,x=e.querySelector('input');"
        "x.checked=!!d[i];x.addEventListener('change',()=>{d[i]=x.checked;try{localStorage.setItem(k,JSON.stringify(d))}catch{}})})}</script></body>"
    )
    assert steps.count("<body>") == 1 and steps.count("</body>") == 1
    (to / "steps.html").write_text(steps.replace("<body>", back).replace("</body>", remember), encoding="utf-8")

    for f in [*(PLAN / "first").glob("servos.py"), PLAN / "first/duck.py", PLAN / "walk/program.py", PLAN / "walk/BEST_WALK_ONNX.onnx", BOARD / "pi/duck_senses.py", BOARD / "pi/config.txt"]:
        shutil.copy(f, to / "programs")
    shutil.copy(PLAN / "buy/purchases.csv", to)
    shutil.copy(PLAN / "skin/duckling.png", to / "pictures")
    listed = set(re.findall(r"`((?:print/)?\w+\.stl)`", read(solids / "print.md")))
    for f in sorted(listed):
        shutil.copy(solids / f, to / "print")
    for f in sorted((solids / "print").glob("bed-*")):
        shutil.copy(f, to / "print")
    if fab:
        shutil.copytree(fab, to / "board")
    for name in ("LICENSE", "NOTICE"):
        shutil.copy(ROOT / name, to)

    broken = [f"{p.name}: {x}" for p in to.glob("*.html") for x in re.findall(r'(?:href|src)="(?!https?:|data:|#)([^"#]+)', read(p)) if not (to / html.unescape(x)).exists()]
    assert not broken, f"links that lead nowhere: {broken}"
    for p in to.glob("*.html"):  # and into a page to where something is
        for x, at in re.findall(r'href="([\w-]*(?:\.html)?)#([^"]+)"', read(p)):
            assert f'id="{at}"' in read(to / x if x else p), f"{p.name}: nothing is called {at} in {x or p.name}"
    files = sorted(f for f in to.rglob("*") if f.is_file())
    with zipfile.ZipFile(out / "duck.zip", "w", zipfile.ZIP_DEFLATED) as z:
        for f in files:
            z.writestr(zipfile.ZipInfo(str(f.relative_to(out)), (2026, 12, 31, 0, 0, 0)), f.read_bytes(), zipfile.ZIP_DEFLATED)
    print(f"{len(files)} files, {sum(f.stat().st_size for f in files) / 1e6:.0f} MB; {out / 'duck.zip'} {(out / 'duck.zip').stat().st_size / 1e6:.0f} MB")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("solids", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("--board", type=Path)
    p.add_argument("--en", action="store_true")
    a = p.parse_args()
    kit(a.solids, a.out, a.board, "en" if a.en else "zh")
