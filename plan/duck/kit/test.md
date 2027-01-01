# The boards come back from the factory: test them in a jig

**For one duck this page can be left out**: measure by hand, as [the board](board.html) says. From five boards on the jig is quicker, and forgets nothing.

- **What it is.** Five printed parts that hold 23 spring contacts. The board is pressed onto them, and a program leads through the test: {steps} steps, some 3 minutes a board. Each step says what to
  connect and what to read, and the end is "PASS" or "FAIL".
- **How to begin.** With Python installed, `python3 test.py --practise` in the folder `board/test` goes through all of it without any hardware; `--check` says what the bench lacks.
- **What it finds.** Of 1339 mistakes of assembly it finds 41 %. Another 295 are only seen by looking, so look at the joints too. A board that passed can still be bad: go by [First steps](first.html) all the same.
- **Nobody has built this jig.** Its sizes come from the data sheets. Print the bed first and try a board and one receptacle in it before the rest.

What follows was written by the program: what to print, what to buy, where each wire goes.

