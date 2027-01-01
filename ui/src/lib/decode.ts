const NOISE = "[]{}:;=~-_^.";

/** Text that settles from left to right. `k` runs from 0 to 1, `random` is a number source for tests. */
export function decode(text: string, k: number, random: () => number = Math.random): string {
  const each = 0.4 / Math.max(text.length, 1);
  return [...text]
    .map((char, i) => {
      const settled = k >= 0.6 + i * each - (text.length - i) * each;
      if (k >= 1 || settled || char === " ") return char;
      return NOISE[Math.floor(random() * NOISE.length)];
    })
    .join("");
}
