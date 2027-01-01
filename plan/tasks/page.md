# The page: one place where people look, press and try

Branch `claude/nihilo-page`. Since 1 January 2027; before, boards and chips did it on the side. You own `crates/nihilo/page`, and in `crates/nihilo/src` what makes the page and keeps it alive:
`view*`, `page.rs`, `dev*`, `live*`, `watch*`, `scene.rs`, the pictures in it, its words in other languages, and [view.md](../view.md), which says what the page is and why. Read that first, then [scene.md](../scene.md) and
[cameras.md](../cameras.md).

The owner of the project looks at it himself, on Windows and on a phone, and sees at once what jumps, blinks or differs from one device to the next. One page for everything: 3D on the left, the panel on the right, whatever
the device is. It is for people and judges nothing: speed comes before exactness, and the word of `sim` counts.

In this order:

1. **Look at it as he does.** `nihilo view` of `sentinel`, `blind/turtle-car/car`, `arm6`, `duck` and `blower`, at 390, 700 and 1440 pixels, light and dark, a film of turning and pulling. Write down what is ugly, slow or not clear, and repair it.
   The first picture within two seconds, sixty pictures a second on a small graphics card, no jump of light or shadow when something begins or stops to move.
2. **Nothing empty.** For each board of a machine the drawers board, heat and what is verified say nothing yet. A page of a device takes its numbers from the wire of `nihilo dev`, so that nobody waits for a simulation of the page's own.
3. **`view.toml`**: scene, looks, which instruments, which buttons, in which order; and a mode in which one arranges the panel by hand and the file is written from it. An agent has to be able to write it from docs/LANGUAGE.md alone.
4. **Cameras in the scene**: what a camera of the device sees, as a small picture in the panel. The pictures themselves, for a brain, come from `world`; agree on one way.
5. **The sheets for hands in the reader's language**: `order.md` and the sheet of the production test by the same table of words as the steps of assembly ([NEXT.md](../NEXT.md), section 6, 11).
6. **A real device on the page**, looked at and not moved, with [wlan.md](../wlan.md); nobody connects anything real before the person has agreed.

Tests: `-p nihilo --test page --test view --test words`, in a browser with Playwright. A picture is looked at by you before you hand it over, and comes with the letter as a path in your branch under `plan/looks/`, small.
