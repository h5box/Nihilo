# The reader: numbers out of datasheets

Branch `claude/nihilo-read`. Since 1 January 2027, when the reading by guests ended. You own `plan/reading` with all that is in it, and `tools/parts/looked-up.csv`; `parts-base` writes the packages from what you settle, and owns the
programs in `tools/parts`.

The rules are in [reading/README.md](../reading/README.md) and [reading/forms.md](../reading/forms.md): two people read the same document and do not know of each other; what both have alike counts, the rest is asked again or stays `?`. Your helpers are these people: a helper reads, you
compare. Never tell one what the other has found, never tell one what you expect, and let none of them see `agreed/`, `missing.csv` with its reasons, or the package of a part. A small model reads well if it gets one document and a few items at a time; take
it for the reading, and look yourself at what the two have differently. At most five helpers at a time.

1. **The last numbers**: 257 parts lack some three each; [reading/gaps.csv](../reading/gaps.csv) has them for seven readers, and `gaps.py` hands them out, checks and settles. One directory for each reader, outside of each other's sight. First those
   whose `then` is `yes`: 182 packages come of them. What is settled goes into `agreed/` by a program, and `parts-base` gets a letter for every fifty parts.
   Done on 1 January: 231 of them are read by two, 91 of these become packages, and 140 do not, 114 because their documents do not say the number. Of 26 the
   documents are out of reach. The title of commit c2e8b3ec1 says 257, which is wrong.
2. **What is wrong already**: take thirty packages by lot of those that were written from tables, read ten numbers of each again with fresh eyes, and hold them against the package. How many were wrong goes into docs/STATUS.md as it is.
3. **The next list**, four hundred parts that one would miss first, by what the devices in `examples`, the three of [make.md](make.md) and a humanoid need: sensors of place, force and distance, encoders, motor and gate drivers,
   USB-C and Power Delivery, displays and electronic paper with their connectors, cameras' connectors, memory, audio, protection, board-to-board and wire connectors, motors and servos whose maker publishes curves. Only parts in stock, with a public document. Chips with cores are
   `cortex`'s. Write the list, then read it.

On the web a refusal is an answer: no other name for the client, no second way to the same file. No drawings from EasyEDA or LCSC's part pages. Nothing about the person or the project in a query. Sentences of a document stay out of the repository; numbers, page and title of the document come in.
