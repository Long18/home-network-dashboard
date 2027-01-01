// The Home backdrop: a grid of dots that turns into running lines of text around the pointer.
// The lines are this computer's own files and packages. No DOM here except the canvas it is given.

export const CELL = { width: 11, height: 20 };
const REACH = 175;
const RUN = 7; // characters a second

export interface Box {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/** The letter a cell shows. Odd rows run the other way, and each row starts somewhere else. */
export function letter(lines: string[], row: number, column: number, travelled: number): string {
  const line = lines[row % lines.length];
  if (!line) return " ";
  const shift = Math.floor(travelled) * (row % 2 ? -1 : 1) + row * 13;
  return line[(((column + shift) % line.length) + line.length) % line.length] ?? " ";
}

/** 1 under the pointer, 0 out of reach. */
export function glow(distance: number, reach = REACH): number {
  const near = Math.max(0, 1 - distance / reach);
  return near * near * (3 - 2 * near);
}

export class Field {
  private x = 0;
  private y = 0;
  private aimX = 0;
  private aimY = 0;
  private power = 0;
  private aimPower = 0;
  private travelled = 0;
  private wave: { x: number; y: number; age: number } | null = null;
  private last = 0;
  private frame = 0;

  constructor(
    private canvas: HTMLCanvasElement,
    private lines: string[],
    /** Places the field leaves empty, so it never runs behind text. */
    private keepOut: () => Box[],
    private still: boolean,
  ) {}

  point(x: number, y: number) {
    // Coming in from outside starts at the pointer instead of flying across the window.
    if (this.power < 0.02) [this.x, this.y] = [x, y];
    [this.aimX, this.aimY, this.aimPower] = [x, y, 1];
    this.wake();
  }

  leave() {
    this.aimPower = 0;
    this.wake();
  }

  tap(x: number, y: number) {
    if (!this.still) this.wave = { x, y, age: 0 };
    this.wake();
  }

  wake() {
    if (this.frame) return;
    this.last = performance.now();
    this.frame = requestAnimationFrame(this.step);
  }

  stop() {
    cancelAnimationFrame(this.frame);
    this.frame = 0;
  }

  private step = (now: number) => {
    const seconds = Math.min((now - this.last) / 1000, 0.05);
    this.last = now;
    const ease = this.still ? 1 : 1 - Math.exp(-seconds * 11);
    this.x += (this.aimX - this.x) * ease;
    this.y += (this.aimY - this.y) * ease;
    this.power += (this.aimPower - this.power) * (this.still ? 1 : 1 - Math.exp(-seconds * 6));
    if (!this.still) this.travelled += seconds * RUN;
    if (this.wave && (this.wave.age += seconds) > 0.9) this.wave = null;
    this.draw();
    // Nothing lit and nothing moving: stop until the pointer comes back.
    const asleep = this.aimPower === 0 && this.power < 0.01 && !this.wave;
    this.frame = asleep || this.still ? 0 : requestAnimationFrame(this.step);
  };

  private draw() {
    const { canvas } = this;
    const context = canvas.getContext("2d");
    if (!context) return;
    const scale = devicePixelRatio || 1;
    const { clientWidth: width, clientHeight: height } = canvas;
    if (canvas.width !== Math.round(width * scale) || canvas.height !== Math.round(height * scale)) {
      canvas.width = Math.round(width * scale);
      canvas.height = Math.round(height * scale);
    }
    const style = getComputedStyle(canvas);
    const [rest, lit] = [style.color, style.accentColor];
    context.setTransform(scale, 0, 0, scale, 0, 0);
    context.clearRect(0, 0, width, height);
    context.font = `500 12px ${style.fontFamily}`;
    context.textAlign = "center";
    context.textBaseline = "middle";
    const boxes = this.keepOut();
    // Centred like everything else, so both edges end the same way.
    const columns = Math.floor(width / CELL.width);
    const rows = Math.floor(height / CELL.height);
    const startX = (width - (columns - 1) * CELL.width) / 2;
    const startY = (height - (rows - 1) * CELL.height) / 2;

    for (let row = 0; row < rows; row++) {
      const y = startY + row * CELL.height;
      for (let column = 0; column < columns; column++) {
        const x = startX + column * CELL.width;
        if (boxes.some((b) => x > b.left && x < b.right && y > b.top && y < b.bottom)) continue;
        let light = glow(Math.hypot(x - this.x, y - this.y)) * this.power;
        if (this.wave) {
          const front = this.wave.age * 620;
          const off = Math.abs(Math.hypot(x - this.wave.x, y - this.wave.y) - front);
          light = Math.max(light, glow(off, 46) * (1 - this.wave.age / 0.9));
        }
        const char = light > 0.06 ? letter(this.lines, row, column, this.travelled) : " ";
        if (char !== " ") {
          context.globalAlpha = light;
          context.fillStyle = lit;
          context.fillText(char, x, y);
        } else {
          context.globalAlpha = 0.2;
          context.fillStyle = rest;
          context.fillRect(x - 0.75, y - 0.75, 1.5, 1.5);
        }
      }
    }
    context.globalAlpha = 1;
  }
}
