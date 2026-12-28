"""The electronics of the walker as a project of Nihilo: the board of examples/arm-driver with other servos on its sockets."""
import re
import shutil
from pathlib import Path

ARM = Path(__file__).resolve().parent.parent / "arm-driver"


def write(where, angles):
    """`angles`: where each joint stands at the start, in degrees. The servos are numbered from 1 in that order."""
    where = Path(where)
    shutil.copytree(ARM, where, ignore=shutil.ignore_patterns("build", "nihilo.lock"))
    main = where / "hw/main.nhl"
    text = main.read_text()

    def change(pattern, by):
        nonlocal text
        text, n = re.subn(pattern, lambda _: by, text, flags=re.S | re.M)
        assert n == 1, f"examples/arm-driver no longer has: {pattern}"

    servos = "".join(
        f"    s{i}: Sts3215C018(id: {i}, angle: {a:.4f})\n    s{i}.VCC -- VSERVO; s{i}.GND -- GND; s{i}.SIGNAL -- SERVO\n"
        for i, a in enumerate(angles, 1)
    )
    change(r"^    // The follower of an SO-101.*?(?=^    harness \{)", servos + "\n")
    start = ", ".join([f"joints: {len(angles)}"] + [f"a{i}: {a:.4f}" for i, a in enumerate(angles, 1)])
    shafts = "".join(f"        s{i}.out -- limbs.s{i}\n" for i in range(1, len(angles) + 1))
    change(r"^        arm: So101\(.*?(?=^        // Somebody's screwdriver)", f"        limbs: Limbs({start})\n{shafts}")
    change(r"^use world/so101$", "use world/limbs")
    change(r"^// The supply comes on; the computer reads where the arm lies.*\Z", "")
    # They were named there.
    change(r"^        // Two things are wrong there already before a part breaks:[^\n]*\n        accidents [^\n]*\n", "")
    main.write_text(text)
