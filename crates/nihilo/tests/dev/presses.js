// The mouse goes down on the button for the board and stays there until the page says that it is held, or `unanswered`. A crowded computer lets a sign come too late:
// only when the page says that the press counts no more, or that the board has stopped by itself, is there another.
"use strict";
module.exports = (page) => async (wanted = "held") => {
  for (;;) {
    // That the board has stopped may still stand there of the press before.
    await page.evaluate(() => { self.cleared = false; });
    await page.mouse.down();
    const how = await page.waitForFunction((wanted) => {
      const { stopped, button } = self.nihilo.now.real();
      self.cleared ||= !stopped;
      if (button === wanted) return "so";
      return (self.nihilo.now.unsent().includes("counts as let go") || (self.cleared && stopped)) && "spent";
    }, wanted);
    if ((await how.jsonValue()) === "so") return;
    await page.mouse.up();
  }
};
