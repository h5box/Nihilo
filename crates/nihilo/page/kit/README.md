# The kit

What the page of `nihilo view` and `nihilo dev` is made of: some 400 lines of our own, no packages, no build step of others.

| file | what is in it |
|---|---|
| `core.js` | `cell`, `derived`, `effect`: values that know who reads them. `h`, `when`, `each`, `mount`: elements made of them. `registry`: a list to which any file adds its own |
| `widgets.js` | buttons, sliders, ticks, tabs, logs: whatever panels are made of |
| `words.js`, `numbers.js`, `style.js` | the language of the reader, numbers with their units, colours for a canvas |

## Rules

- **A function is what changes, everything else stays.** `h("p", {}, () => x())` writes its text again when `x` changes. No other node is touched: what has the focus keeps it, a
  slider that is held stays in the hand.
- **A component is a function that is called once.** `h(Slider, { of: speed, on: speed.set, range: [0, 1] })`. It has no life cycle; `leaving(f)` says what is to be done when it goes.
- **`cell` for what is chosen or told, `derived` for what follows from it.** Nobody keeps two cells in step by hand.
- **Numbers of a run are no cells**, there are thousands in a second. They are read inside `live(() => ..)` of `store.js`, which asks again eight times in a second; curves are drawn
  from the history by `Drawing`.
- Text only ever becomes text. There is no way to put markup into the page.
- Colours, sizes and spaces are those of `style.css`. A panel has no style of its own.

## Another panel

One file in `panels/`, named in `FILES` of `src/page.rs` and imported in `main.js`:

```js
import { h } from "../kit/core.js";
import { Section, Slider } from "../kit/widgets.js";
import { T } from "../kit/words.js";
import { controls, panels } from "../store.js";

panels.add({
  id: "light", order: 50, title: T("light"),
  // Shown only where there is something for it.
  when: () => controls().some((c) => c.id.endsWith(".light")),
  view: () => h(Section, { title: T("light") }, ..),
});
```

It asks the description, plan/things.md, for what there is and never for the name of a device. Its sentences go into `texts.js`, in every language.

## How it gets into one file

The files are modules as any browser and `node` take them. `src/bundle.rs` puts them into one script in the order in which they need each other. It takes the two forms that are used
here: `import { a, b as c } from "./x.js";` at the beginning of a line, and `export` before a `const`, `function` or `class` or as `export { a, b };`.
