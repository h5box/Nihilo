// The large sheet of paper on the desk: a light grid of 10 cm squares and a few flat pictures, as in a picture book for small children.
// Everything is drawn here, in millimetres, each picture around the middle of its square: x to the right, y down.

"use strict";

const INK = "#3d3731", CREAM = "#f6e7c8", BRICK = "#cd5a41", ROSE = "#e9b09c", GOLD = "#e8ae3f", SAGE = "#9db48f", GREEN = "#55826a", DEEP = "#35605c", SKY = "#a9ccd3", BLUE = "#6fa3b6", BROWN = "#94694a", STONE = "#c9c0ad",
  WHITE = "#fffaf0";

/** Which picture lies in which square: rows count away from the child, columns to the left of the house. Free stay the squares behind the words
 *  of the page at the first look (rows 2 and 3 on the left) and those that a square of steps goes through. */
const DRAWINGS = [["house", 0, 0], ["snail", 0, 2], ["mill", 0, -3], ["apple", 1, 2], ["flowers", 1, -2], ["cat", 2, -3], ["pond", 3, -1], ["balloon", 3, -3], ["pines", 4, 2], ["sun", 4, 1], ["school", 4, -2]];

/** Draws the sheet, `dots` pixels to a millimetre, and gives the canvas. */
function drawSheet({ x0, x1, y0, y1 }, dots) {
  const wide = y1 - y0, high = x1 - x0, canvas = document.createElement("canvas"), c = canvas.getContext("2d");
  [canvas.width, canvas.height] = [Math.round(wide * dots), Math.round(high * dots)];
  c.scale(canvas.width / wide, canvas.height / high);
  c.fillStyle = "#faf5e9";
  c.fillRect(0, 0, wide, high);
  c.lineJoin = c.lineCap = "round";

  const fill = (colour, d) => { c.fillStyle = colour; c.fill(new Path2D(d)); };
  const line = (colour, width, d) => { c.strokeStyle = colour; c.lineWidth = width; c.stroke(new Path2D(d)); };
  const disc = (colour, x, y, r, s = r) => { c.fillStyle = colour; c.beginPath(); c.ellipse(x, y, r, s, 0, 0, 2 * Math.PI); c.fill(); };
  const rect = (colour, x, y, w, h, r = 0) => { c.fillStyle = colour; c.beginPath(); c.roundRect ? c.roundRect(x, y, w, h, r) : c.rect(x, y, w, h); c.fill(); };
  const turned = (x, y, a, draw) => { c.save(); c.translate(x, y); c.rotate((a * Math.PI) / 180); draw(); c.restore(); };
  /** A leaf from its stalk at 0, 0 to its tip at l, 0. */
  const leaf = (colour, x, y, a, l, w, vein) => turned(x, y, a, () => { fill(colour, `M0 0C${l * 0.3} ${-w} ${l * 0.75} ${-w * 0.8} ${l} 0C${l * 0.75} ${w * 0.8} ${l * 0.3} ${w} 0 0Z`); if (vein) line(vein, 0.7, `M${l * 0.12} 0H${l * 0.8}`); });

  // The grid: thin, and a little cross where lines meet.
  for (let x = 12; x <= wide - 12 + 0.1; x += 100) line("#d9cfb9", 0.6, `M${x} 12V${high - 12}`);
  for (let y = 12; y <= high - 12 + 0.1; y += 100) line("#d9cfb9", 0.6, `M12 ${y}H${wide - 12}`);
  for (let x = 12; x <= wide; x += 100) for (let y = 12; y <= high; y += 100) line("#c3b799", 0.9, `M${x - 2.4} ${y}h4.8M${x} ${y - 2.4}v4.8`);

  const pictures = {
    house() {
      disc(SAGE, 0, 30, 43, 8);
      fill(CREAM, "M-5 27L-9 42H9L5 27Z");
      rect(ROSE, 9, -38, 7, 18, 1);
      rect(WHITE, -26, -10, 52, 39, 1.5);
      fill(BRICK, "M-33 -8L-19 -31Q-18 -32.500 -16 -32.500H16Q18 -32.500 19 -31L33 -8Q34 -5.500 31 -5.500H-31Q-34 -5.500 -33 -8Z");
      line("#b84d36", 0.9, "M-26 -14H26M-22 -21H22M-17.500 -27.500H17.500");
      fill(DEEP, "M-6 29V10A6 6 0 0 1 6 10V29Z");
      disc(GOLD, 3.4, 18, 1.1);
      for (const x of [-20, 11]) { rect(GOLD, x, 4, 9.5, 11, 1); line(WHITE, 1, `M${x + 4.75} 4v11M${x} 9.500h9.500`); rect(ROSE, x - 1, 15.6, 11.5, 2, 0.8); }
      for (const [x, r] of [[-33, 8], [-25, 5.5], [31, 7], [24, 5]]) disc(GREEN, x, 29 - r * 0.55, r);
      line(STONE, 2.2, "M13 -42q5 -4 1 -8q-4 -4 2 -8");
    },
    school() {
      disc(SAGE, 0, 31, 46, 7);
      rect(GOLD, -42, -4, 84, 34, 1.2);
      rect(BRICK, -44, -8.5, 88, 5.5, 1);
      rect(CREAM, -13, -24, 26, 54, 1.2);
      fill(BRICK, "M-17 -22L-1.500 -36Q0 -37 1.500 -36L17 -22Q18 -20 16 -20H-16Q-18 -20 -17 -22Z");
      line(INK, 1.1, "M0 -36V-46");
      fill(BRICK, "M0.500 -46Q5 -48.500 8 -46T15 -46V-39Q11.500 -37 8 -39T0.500 -39Z");
      disc(WHITE, 0, -12.5, 6.4); line(INK, 1.1, "M0 -16.500V-12.500L2.900 -10.800");
      for (const x of [-38, -28.5, 21.5, 31]) for (const y of [1, 14]) { rect(DEEP, x, y, 7, 9, 0.8); line(SKY, 0.7, `M${x + 1.2} ${y + 6.8}L${x + 4.4} ${y + 1.4}`); }
      fill(BROWN, "M-7.500 30V14A7.500 7.500 0 0 1 7.500 14V30Z"); line(CREAM, 0.9, "M0 7V30");
      disc(CREAM, -1.9, 20, 0.8); disc(CREAM, 1.9, 20, 0.8);
      for (const [x, r] of [[-40, 5], [40, 5.5]]) disc(GREEN, x, 30 - r * 0.6, r);
    },
    cat() {
      disc("#eee3cc", 0, 33, 33, 5);
      line(GOLD, 8, "M15 28C36 30 37 10 27 5");
      line(BRICK, 8, "M30 9.500C29 7.500 28.300 6 27 5");
      fill(GOLD, "M-20 32C-23 12 -15 -4 0 -4S23 12 20 32Q19 34 16 34H-16Q-19 34 -20 32Z");
      fill("#f3cf8a", "M-9 34C-11 20 -7 9 0 9S11 20 9 34Z");
      line("#cf9330", 1, "M-9.500 25V33.500M9.500 25V33.500");
      fill(GOLD, "M-21 -34L-9.500 -27H9.500L21 -34Q23.500 -20 20 -11C16.500 -2 8 0.500 0 0.500S-16.500 -2 -20 -11Q-23.500 -20 -21 -34Z");
      fill(ROSE, "M-18.500 -29L-12.500 -25L-18.800 -20Z"); fill(ROSE, "M18.500 -29L12.500 -25L18.800 -20Z");
      line(BRICK, 2, "M0 -26V-20.500M-5 -25.500L-4 -21M5 -25.500L4 -21");
      line(INK, 1.5, "M-12 -13.500Q-9 -10.500 -6 -13.500M6 -13.500Q9 -10.500 12 -13.500");
      fill(BRICK, "M-2.200 -9.500H2.200L0 -7.200Z"); line(INK, 1, "M0 -7Q-1.500 -4 -4 -5.200M0 -7Q1.500 -4 4 -5.200");
      line(INK, 0.6, "M-14 -8L-24 -9.500M-14 -6L-23.500 -4.500M14 -8L24 -9.500M14 -6L23.500 -4.500");
      for (const y of [10, 17]) line(BRICK, 2, `M-19 ${y}L-13.500 ${y + 1.5}M19 ${y}L13.500 ${y + 1.5}`);
    },
    pond() {
      fill(SAGE, "M-44 6C-46 -18 -24 -30 -2 -27C22 -34 45 -18 43 4C46 24 22 35 0 31C-22 37 -43 26 -44 6Z");
      fill(BLUE, "M-37 5C-39 -13 -20 -23 -2 -20C18 -26 37 -14 36 4C38 19 18 28 0 24.500C-18 30 -36 21 -37 5Z");
      fill("#84b4c4", "M-29 5C-30 -8 -15 -15 -1 -13C14 -18 28 -9 27 3C29 14 13 20 0 17.500C-14 22 -28 16 -29 5Z");
      line(WHITE, 1.1, "M-17 10q4 -2.600 8 0t8 0M6 14q3.500 -2.400 7 0M-24 -2q3 -2 6 0");
      // A duck, and a small one behind it.
      const duck = (x, y, s, body) => { c.save(); c.translate(x, y); c.scale(s, s); fill(body, "M-14 -3C-10 1 -5 -1 -2 -3C-3 -7 -5 -15 2 -17C8 -18.500 12 -13 10 -8C9 -5 12 -3 12 1C12 7 5 9 -2 9C-10 9 -14 5 -14 -3Z"); fill(GOLD, "M9.800 -13.500L16 -11.200L10 -9Z"); disc(INK, 5.6, -12.6, 1.05); line(STONE, 1.2, "M-7 3Q-1 6 4 2"); c.restore(); };
      duck(4, -2, 1, WHITE); duck(-19, 1.5, 0.52, GOLD);
      for (const [x, y, r] of [[-22, 14, 5], [22, 9, 5.6], [18, -11, 3.8]]) { c.fillStyle = GREEN; c.beginPath(); c.moveTo(x, y); c.ellipse(x, y, r, r * 0.66, 0, 0.5, 2 * Math.PI - 0.15); c.fill(); }
      fill(ROSE, "M20 7.500q-2 -3 0 -5.500q1 1.200 2 2q1 -0.800 2 -2q2 2.500 0 5.500Z");
      line(GREEN, 1.4, "M33 -8V-34M37.500 -5V-28M29 -11V-27"); for (const [x, y] of [[33, -36], [37.5, -30], [29, -29]]) rect(BROWN, x - 1.6, y - 3, 3.2, 9, 1.6);
    },
    apple() {
      disc("#eee3cc", 0, 38, 28, 4.5);
      fill(BROWN, "M-5 38C-3 26 -4 15 -8 6L-4 5L0 12L5 4L8.500 6C4.500 15 4 27 6 38Z");
      for (const [x, y, r] of [[-17, -4, 15], [17, -5, 15], [0, -18, 20], [-10, -20, 14], [12, -19, 14], [0, 0, 14]]) disc(GREEN, x, y, r);
      for (const [x, y, r] of [[-14, -16, 9], [6, -26, 8]]) disc("#669479", x, y, r);
      for (const [x, y] of [[-20, -3], [-6, -9], [10, -16], [21, -4], [4, 3], [-8, -27]]) { disc(BRICK, x, y, 3.7, 3.5); line(BROWN, 0.8, `M${x} ${y - 3}l0.900 -2.200`); }
      disc(BRICK, 20, 36, 3.6, 3.4); line(BROWN, 0.8, "M20 33l0.900 -2.200");
      leaf(SAGE, 21, 31.4, -20, 4, 1.4);
    },
    pines() {
      disc("#eee3cc", 0, 36, 40, 5);
      const pine = (x, y, s, dark, pale) => { c.save(); c.translate(x, y); c.scale(s, s); rect(BROWN, -2.6, -4, 5.2, 10, 0.6); for (const [top, foot, half, k] of [[-28, -2, 17, dark], [-40, -17, 13.5, pale], [-51, -32, 10, dark]]) fill(k, `M-1.300 ${top + 1.5}Q0 ${top - 0.6} 1.300 ${top + 1.5}L${half} ${foot - 1.6}Q${half + 0.8} ${foot} ${half - 1.4} ${foot}H${-half + 1.4}Q${-half - 0.8} ${foot} ${-half} ${foot - 1.6}Z`); c.restore(); };
      pine(-21, 29, 0.86, DEEP, "#437069"); pine(21, 30, 0.78, GREEN, "#669479"); pine(1, 33, 1.22, GREEN, "#669479");
      rect(CREAM, 32.6, 28, 4, 8, 1.6); fill(BRICK, "M27.500 29.500C28 22 41 22 41.600 29.500Q41.600 30.500 40 30.500H29Q27.500 30.500 27.500 29.500Z"); disc(WHITE, 31.8, 27.4, 1.2); disc(WHITE, 36.8, 26.3, 1.1);
    },
    flowers() {
      disc("#eee3cc", 0, 37, 34, 4.5);
      line(GREEN, 2, "M-20 36C-21 20 -19 8 -20 -4M1 37C2 18 -1 2 1 -16M22 36C21 26 23 16 21.500 6");
      leaf(GREEN, -20, 24, -150, 13, 4, SAGE); leaf(GREEN, -20, 28, -35, 12, 4, SAGE); leaf(SAGE, 1, 22, -155, 14, 4.2, GREEN); leaf(SAGE, 1, 14, -30, 14, 4.2, GREEN); leaf(GREEN, 22, 29, -140, 11, 3.6, SAGE);
      fill(BRICK, "M-29 -18Q-25 -14 -20 -22Q-15 -14 -11 -18Q-9 -3 -20 -2Q-31 -3 -29 -18Z"); fill("#dd7a62", "M-20 -22Q-15.500 -13 -20 -2Q-24.500 -13 -20 -22Z");
      for (let i = 0; i < 10; i++) turned(1, -24, i * 36, () => disc(i % 2 ? "#eec3b2" : ROSE, 0, -9, 3.1, 6.4));
      disc(GOLD, 1, -24, 5);
      for (let i = 0; i < 5; i++) turned(21.5, 0, i * 72, () => disc(BLUE, 0, -5.6, 4.4, 5)); disc(CREAM, 21.5, 0, 3);
      disc(GOLD, 26, 22, 2.6, 3.4); line(INK, 0.8, "M24 21h4M23.600 23.200h4.800"); disc("#dfeaea", 24.2, 17.6, 2.4, 1.6); disc("#dfeaea", 28, 17.8, 2.4, 1.6);
    },
    mill() {
      disc(SAGE, 0, 34, 42, 8);
      fill(CREAM, "M-13 34L-9 -10H9L13 34Z"); fill(STONE, "M4 34L2.500 -10H9L13 34Z");
      fill(DEEP, "M-11 -9Q-10 -22 0 -23Q10 -22 11 -9Z");
      fill(BROWN, "M-4.500 34V25A4.500 4.500 0 0 1 4.500 25V34Z"); disc(DEEP, 0, 6, 2.8);
      for (let i = 0; i < 4; i++) turned(0, -13, 20 + i * 90, () => { line(BROWN, 1.6, "M0 0V-31"); rect(i % 2 ? BRICK : GOLD, 0.8, -31, 8.5, 22, 0.8); line(WHITE, 0.7, "M0.800 -24H9.300M0.800 -17H9.300M5 -31V-9"); });
      disc(INK, 0, -13, 2.6);
      for (const [x, y] of [[-27, 31], [-21, 35], [28, 32]]) { disc(BRICK, x, y, 1.6); disc(GOLD, x + 5, y + 1.6, 1.3); }
    },
    sun() {
      for (let i = 0; i < 14; i++) turned(8, -6, (i * 360) / 14, () => fill(i % 2 ? GOLD : "#efc56c", "M-2.800 -23L0 -34L2.800 -23Z"));
      disc(GOLD, 8, -6, 19.5); disc("#efc56c", 8, -6, 14.5);
      line(INK, 1.3, "M1 -9q2 -2 4 0M12 -9q2 -2 4 0M4 -1.500Q8.500 3 13 -1.500");
      fill(WHITE, "M-36 24C-43 23 -43 11 -34 11C-33 1 -19 -1 -15 7C-9 2 0 6 0 13C9 12 11 24 2 24Z");
      line(SKY, 1.5, "M-36 24C-43 23 -43 11 -34 11C-33 1 -19 -1 -15 7C-9 2 0 6 0 13C9 12 11 24 2 24Z");
      for (const [x, y] of [[-29, 30], [-20, 33], [-11, 30], [-2, 33]]) leaf(SKY, x, y, 105, 6, 1.7);
    },
    snail() {
      disc("#eee3cc", 0, 27, 36, 4.5);
      fill(ROSE, "M-34 27Q-30 21 -18 20L18 19C24 17 23 6 25 1C27 -5 37 -4 36.500 4C36 14 33 27 22 27Z");
      line(ROSE, 2, "M29 -2L26 -13M33.500 -2L36 -12.500"); disc(INK, 25.8, -13.6, 1.7); disc(INK, 36.2, -13.2, 1.7);
      line(INK, 1, "M31 5.500q2 1.600 3.600 0");
      disc(BRICK, -2, 2, 21, 20.5); disc(GOLD, -2, 2, 15.5, 15); disc(BRICK, -1, 3, 10.5, 10); disc(GOLD, -1, 3.6, 5.6, 5.2); disc(BRICK, 0, 4, 2);
      line(GREEN, 1.5, "M-40 28C-39 20 -41 15 -38 9M-40 24C-43 20 -44 18 -44 14");
    },
    balloon() {
      line(BROWN, 0.8, "M-10 4L-5 22M10 4L5 22M0 8V22");
      disc(CREAM, 0, -16, 23, 24);
      c.save(); c.beginPath(); c.ellipse(0, -16, 23, 24, 0, 0, 2 * Math.PI); c.clip();
      fill(BRICK, "M-24 -42H-14C-19 -28 -18 -8 -8 10H-24Z"); fill(BRICK, "M24 -42H14C19 -28 18 -8 8 10H24Z"); fill(BLUE, "M-6 -42H6C8 -26 7 -8 3 10H-3C-7 -8 -8 -26 -6 -42Z"); c.restore();
      fill(DEEP, "M-9.500 5H9.500L8 9.500H-8Z");
      rect(GOLD, -7, 21, 14, 11, 2); line("#c98f2c", 0.9, "M-7 25H7M-7 28.500H7M-2.500 21V32M2.500 21V32");
      fill(WHITE, "M-40 30C-44 29 -44 22 -38 22C-37 16 -28 16 -27 21C-22 19 -18 24 -21 28C-21 30 -23 30 -24 30Z"); line(SKY, 1.2, "M-40 30C-44 29 -44 22 -38 22C-37 16 -28 16 -27 21C-22 19 -18 24 -21 28C-21 30 -23 30 -24 30Z");
      line(INK, 1, "M26 14q3 -3 5 0q2 -3 5 0M33 23q2.500 -2.400 4 0q1.500 -2.400 4 0");
    },
  };
  for (const [name, i, j] of DRAWINGS) { c.save(); c.translate(y1 - 100 * j, x1 - 100 * i); c.lineJoin = c.lineCap = "round"; pictures[name](); c.restore(); }

  // Ink that did not take everywhere: a few pale specks, as in a book printed in flat colours.
  let seed = 11;
  const random = () => ((seed = (seed * 48271) % 2147483647) / 2147483647);
  c.fillStyle = "rgba(255, 250, 238, .30)";
  for (let i = 0; i < 5200; i++) { const r = 0.12 + 0.3 * random() ** 3; c.fillRect(random() * wide, random() * high, r, r); }
  return canvas;
}
