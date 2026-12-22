// Clawd in pixel art: pure functions. One frame = rows of palette letters.
// Palette letters are unique ignoring case (PowerShell reads the JSON).
import type { Mood } from '../types'

export const W = 30
export const H = 26
const TX = 7 // torso left
const TY = 11 // torso top

export const PALETTE: Record<string, string> = {
  o: '#D97757', // body
  a: '#EA946F', // body light (top edge)
  d: '#B35A3C', // body shade (bottom edge)
  l: '#C26746', // legs
  k: '#1F1A17', // eyes
  r: '#E5484D', // red
  g: '#B9BAC0', // laptop lid
  h: '#6E6E74', // laptop base
  w: '#FFFFFF',
  y: '#F5C542', // stars, ? !
  b: '#7CC4FF', // blue light
  n: '#3F86C4', // blue dark
}

type Grid = string[][]

const blank = (): Grid => Array.from({ length: H }, () => Array.from({ length: W }, () => '.'))

const px = (g: Grid, x: number, y: number, c: string) => {
  if (y >= 0 && y < H && x >= 0 && x < W) g[y]![x] = c
}

const rect = (g: Grid, x: number, y: number, w: number, h: number, c: string) => {
  for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) px(g, x + i, y + j, c)
}

const art = (g: Grid, x: number, y: number, rows: string[]) =>
  rows.forEach((row, j) => [...row].forEach((c, i) => c !== '.' && px(g, x + i, y + j, c)))

const QUESTION = ['.yyy.', 'y...y', '....y', '...y.', '..y..', '.....', '..y..']
const HEART = ['.r.r.', 'rrrrr', 'rrrrr', '.rrr.', '..r..']
const ANGRY = ['r...r', '.r.r.', '..r..', '.r.r.', 'r...r']
const ZED = ['bbb', '..b', '.b.', 'b..', 'bbb']
const CLOUD = ['.wwwwww.', 'wwwwwwww', 'wwwwwwww', '.wwwwww.']
const LENS = ['.nnn.', 'nbwbn', 'nbbbn', 'nbbbn', '.nnn.']
const MINI = ['ooooo', 'okoko', 'ooooo', 'o.o.o']

/** Body, arms and legs. Arm rows are offsets from the torso top. */
function body(g: Grid, tx: number, ty: number, armL = 3, armR = 3) {
  rect(g, tx, ty, 16, 8, 'o')
  rect(g, tx, ty, 16, 1, 'a')
  rect(g, tx, ty + 7, 16, 1, 'd')
  for (const [x, y] of [[tx, ty], [tx + 15, ty], [tx, ty + 7], [tx + 15, ty + 7]] as const) px(g, x, y, '.')
  for (const [ax, ay] of [[tx - 2, ty + armL], [tx + 16, ty + armR]] as const) {
    rect(g, ax, ay, 2, 3, 'o')
    rect(g, ax, ay, 2, 1, 'a')
    rect(g, ax, ay + 2, 2, 1, 'd')
  }
  for (const i of [1, 5, 9, 13]) {
    rect(g, tx + i, ty + 8, 2, 3, 'l')
    rect(g, tx + i, ty + 10, 2, 1, 'd')
  }
}

type Eyes = 'open' | 'blink' | 'sleep' | 'happy' | 'confused' | 'wide' | 'x'

function eyes(g: Grid, tx: number, ty: number, style: Eyes, dx = 0, dy = 0) {
  const ey = ty + 2 + dy
  for (const ex of [tx + 4 + dx, tx + 10 + dx]) {
    switch (style) {
      case 'open': rect(g, ex, ey, 2, 3, 'k'); break
      case 'blink': rect(g, ex, ey + 1, 2, 1, 'k'); break
      case 'sleep': rect(g, ex, ey + 1, 2, 1, 'd'); break
      case 'happy':
        px(g, ex, ey + 1, 'k'); px(g, ex + 1, ey, 'k'); px(g, ex + 2, ey + 1, 'k'); break
      case 'wide':
        rect(g, ex, ey - 1, 2, 4, 'k'); px(g, ex, ey - 1, 'w'); break
      case 'x':
        px(g, ex, ey, 'r'); px(g, ex + 2, ey, 'r'); px(g, ex + 1, ey + 1, 'r')
        px(g, ex, ey + 2, 'r'); px(g, ex + 2, ey + 2, 'r'); break
      case 'confused':
        // one eye open, the other squinting
        if (ex === tx + 4 + dx) rect(g, ex, ey, 2, 3, 'k')
        else rect(g, ex, ey + 1, 2, 1, 'k')
        break
    }
  }
}

/** One frame for a mood at tick `t`; `idleMs` lets idle turn sleepy. */
export function frame(mood: Mood, t: number, idleMs = 0): string[] {
  const g = blank()
  const blink = t % 14 === 0
  const sleepy = mood === 'idle' && idleMs > 90_000
  let tx = TX
  let ty = TY
  let armL = 3
  let armR = 3

  if (mood === 'done' || mood === 'thanks') { ty -= (t % 2) * 2; armL = 1; armR = 1 }
  if (mood === 'thinking' && t % 4 === 0) ty -= 1
  if (mood === 'asking') tx += t % 4 < 2 ? 0 : 1
  if (mood === 'idle' && !sleepy) tx += t % 20 < 10 ? 0 : 1
  if (mood === 'error') tx += t % 2 ? 1 : -1
  if (mood === 'typing') { armL = t % 2 ? 2 : 4; armR = t % 2 ? 4 : 2 }
  if (mood === 'helpers') { armL = 1 + (t % 2); armR = 2 - (t % 2) }
  const bob = t % 4 < 2 ? 0 : 1
  if (mood === 'reading') armR = 2 + bob

  body(g, tx, ty, armL, armR)

  switch (mood) {
    case 'idle':
      eyes(g, tx, ty, sleepy ? 'sleep' : blink ? 'blink' : 'open')
      if (sleepy) {
        const rise = Math.floor((t % 8) / 2)
        art(g, 21, 8 - rise, ZED)
        art(g, 25, 2 + ((rise + 2) % 4), ZED)
      }
      break

    case 'thinking': {
      eyes(g, tx, ty, blink ? 'blink' : 'open', 0, -1)
      const p = t % 6
      if (p >= 1) rect(g, 21, 9, 2, 2, 'w')
      if (p >= 2) rect(g, 23, 6, 2, 2, 'w')
      if (p >= 3) {
        art(g, 21, 0, CLOUD)
        for (let i = 0; i < p - 2; i++) px(g, 23 + i * 2, 2, 'g')
      }
      break
    }

    case 'typing': {
      eyes(g, tx, ty, blink ? 'blink' : 'open')
      rect(g, tx + 1, ty + 5, 14, 6, 'g')
      rect(g, tx + 1, ty + 5, 14, 1, 'w')
      rect(g, tx + 7, ty + 7, 2, 2, 'w')
      rect(g, tx - 1, ty + 11, 18, 1, 'h')
      if (t % 3 === 0) px(g, tx + 2 + ((t * 5) % 12), ty + 3, 'y')
      break
    }

    case 'reading': {
      eyes(g, tx, ty, blink ? 'blink' : 'open', 1)
      art(g, 25, 10 + bob, LENS)
      px(g, 25, 15 + bob, 'h')
      break
    }

    case 'web': {
      eyes(g, tx, ty, blink ? 'blink' : 'open', 0, -1)
      const cx = 3
      const m = t % 3
      for (let y = 0; y < 7; y++)
        for (let x = 0; x < 7; x++) {
          const r2 = (x - cx) ** 2 + (y - 3) ** 2
          if (r2 > 10.5) continue
          let c = r2 > 6.5 ? 'n' : 'b'
          if (r2 <= 6.5 && (Math.abs(x - cx) === m || y === 2 || y === 4)) c = 'w'
          px(g, 22 + x, 1 + y, c)
        }
      break
    }

    case 'helpers': {
      eyes(g, tx, ty, blink ? 'blink' : 'happy')
      const hop = t % 2
      art(g, 0, 12 + hop, MINI)
      art(g, 25, 13 - hop, MINI)
      break
    }

    case 'asking':
      eyes(g, tx, ty, 'confused')
      // lopsided "hmm" mouth
      rect(g, tx + 8, ty + 6, 3, 1, 'k'); px(g, tx + 11, ty + 5, 'k')
      art(g, 23, 1 + (t % 4 < 2 ? 0 : 1), QUESTION)
      break

    case 'thanks':
      eyes(g, tx, ty, 'happy')
      art(g, 24, 2 - (t % 2), HEART)
      break

    case 'done': {
      eyes(g, tx, ty, 'happy')
      const spots: [number, number][] = [[2, 4], [26, 3], [4, 17], [27, 14], [24, 8]]
      spots.forEach(([x, y], i) => {
        if ((t + i) % 2) return
        px(g, x, y, 'y'); px(g, x - 1, y, 'y'); px(g, x + 1, y, 'y')
        px(g, x, y - 1, 'y'); px(g, x, y + 1, 'y')
      })
      break
    }

    case 'error':
      eyes(g, tx, ty, 'x')
      if (t % 2) art(g, 24, 1, ANGRY)
      break

    case 'aborted':
      eyes(g, tx, ty, 'wide')
      rect(g, tx + 7, ty + 5, 2, 2, 'k')
      rect(g, 25, 1, 2, 5, 'y')
      rect(g, 25, 7, 2, 2, 'y')
      break
  }

  return g.map(row => row.join(''))
}

const hex = (c: string): [number, number, number] => [
  parseInt(c.slice(1, 3), 16),
  parseInt(c.slice(3, 5), 16),
  parseInt(c.slice(5, 7), 16),
]

const ALPHABET = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/'

function base64(bytes: number[]): string {
  let out = ''
  for (let i = 0; i < bytes.length; i += 3) {
    const a = bytes[i]!
    const b = bytes[i + 1]
    const c = bytes[i + 2]
    out += ALPHABET[a >> 2]! + ALPHABET[((a & 3) << 4) | ((b ?? 0) >> 4)]!
    out += b === undefined ? '=' : ALPHABET[((b & 15) << 2) | ((c ?? 0) >> 6)]!
    out += c === undefined ? '=' : ALPHABET[c & 63]!
  }
  return out
}

/** RGBA bytes (base64) of a frame, each pixel an exact `scale` square: no blur. */
export function toRgba(rows: string[], scale: number): { rgba: string; width: number; height: number } {
  const width = W * scale
  const height = H * scale
  const bytes: number[] = []
  for (let y = 0; y < height; y++) {
    const row = rows[Math.floor(y / scale)]!
    for (let x = 0; x < width; x++) {
      const c = row[Math.floor(x / scale)]!
      const color = c === '.' ? undefined : PALETTE[c]
      if (color) bytes.push(...hex(color), 255)
      else bytes.push(0, 0, 0, 0)
    }
  }
  return { rgba: base64(bytes), width, height }
}
