import { atom, read, update } from 'claude-code'
import type { EngineInterface, Register } from 'claude-code'

import type { ClawdState, Mood } from '../types'
import { frame, toRgba } from './sprite'

const fresh = (): ClawdState => ({
  mood: 'idle',
  detail: '',
  since: Date.now(),
  running: false,
  turnStart: 0,
  active: 0,
  lastToolEnd: 0,
  tools: 0,
  turns: 0,
  lastMs: 0,
  waiting: '',
})

// Change a tag when its value's fields change: it declines what an earlier
// version stored, which outlives a reload.
const pet = atom({ plugin: 'clawd-mini', key: 'pet' } as const, fresh(), {
  shape: 'pet-2',
})
const tick = atom({ plugin: 'clawd-mini', key: 'tick' } as const, 0, {
  shape: 'tick-1',
})

const LINES: Record<Mood, string[]> = {
  idle: ['Acá estoy', 'Esperándote', 'Todo tranqui'],
  thinking: ['Pensando…', 'Mmm, dejame ver', 'Armando el plan'],
  typing: ['Tecleando…', 'Metiéndole código', 'Escribiendo'],
  reading: ['Leyendo', 'Chusmeando el código', 'Buscando'],
  web: ['Navegando', 'Buscando en la web', 'Mirando una página'],
  helpers: ['Llamando ayudantes', 'Mandé un mini-Clawd', 'Trabajo en equipo'],
  asking: ['¿Me ayudás a decidir?', 'Tengo una duda', 'Te toca a vos'],
  thanks: ['¡Gracias!', '¡Dale, sigo!', '¡Entendido!'],
  done: ['¡Listo!', '¡Terminé!', 'Hecho'],
  error: ['Uy, algo falló', 'Se rompió algo', 'Algo salió mal'],
  aborted: ['¡Frenado!', 'Paré', 'Ok, me detengo'],
}

const WAITING: Record<string, string> = {
  'permission prompt': 'Necesito tu permiso',
  'input needed': 'Te toca a vos',
  'dialog open': 'Tengo una pregunta',
  'goal proposal': '¿Va este plan?',
}

const ASK = new Set(['AskUserQuestion', 'ExitPlanMode'])
const TYPE = new Set(['Edit', 'Write', 'NotebookEdit', 'MultiEdit', 'Bash', 'PowerShell'])
const READ = new Set(['Read', 'Grep', 'Glob', 'LSP'])
const WEB = new Set(['WebFetch', 'WebSearch'])
const HELP = new Set(['Agent', 'Task'])

function moodFor(tool: string): Mood {
  if (ASK.has(tool)) return 'asking'
  if (TYPE.has(tool)) return 'typing'
  if (READ.has(tool)) return 'reading'
  if (WEB.has(tool) || /Browser|chrome|web-fetch/i.test(tool)) return 'web'
  if (HELP.has(tool)) return 'helpers'
  return 'typing'
}

const base = (p: unknown) =>
  typeof p === 'string' ? (p.split(/[\\/]/).pop() ?? p) : ''

const cut = (text: string, n = 30) => (text.length > n ? `${text.slice(0, n - 1)}…` : text)

function detailFor(e: Record<string, unknown>): string {
  const tool = String(e.tool)
  const file = base(e.file_path ?? e.notebook_path ?? e.path)
  if (file) return `${tool} · ${cut(file)}`
  if (typeof e.pattern === 'string') return `${tool} · ${cut(e.pattern)}`
  if (typeof e.command === 'string') return `${tool} · ${cut(e.command)}`
  if (typeof e.description === 'string') return `${tool} · ${cut(e.description)}`
  if (typeof e.url === 'string') return `${tool} · ${cut(e.url.replace(/^https?:\/\//, ''))}`
  if (tool.startsWith('mcp__')) return cut(tool.split('__').slice(1).join(' · '), 36)
  return tool
}

const secs = (ms: number) =>
  ms < 60_000
    ? `${Math.round(ms / 1000)} s`
    : `${Math.floor(ms / 60_000)} min ${Math.round((ms % 60_000) / 1000)} s`

/** What to show now: brief moods fade back, gaps between tools read as thinking. */
function shown(s: ClawdState, now: number): Mood {
  if (s.waiting) return 'asking'
  if ((s.mood === 'done' || s.mood === 'aborted') && now - s.since > 5000) return 'idle'
  if (s.mood === 'thanks' && now - s.since > 2500) return s.running ? 'thinking' : 'idle'
  if (
    s.running &&
    s.active === 0 &&
    s.mood !== 'asking' &&
    s.mood !== 'thinking' &&
    now - s.lastToolEnd > 1500
  )
    return 'thinking'
  return s.mood
}

type View = { mood: Mood; sleepy: boolean; rows: string[]; line: string; detail: string; stats: string }

/** Everything both the band and the floating window draw. */
function view(s: ClawdState, t: number, now: number): View {
  const mood = shown(s, now)
  const sleepy = mood === 'idle' && now - s.since > 90_000
  const pool = sleepy ? ['Zzz… esperándote'] : LINES[mood]
  const line = s.waiting ? (WAITING[s.waiting] ?? pool[0]!) : pool[s.turns % pool.length]!
  const quiet = mood === 'idle' || mood === 'thinking' || mood === 'done' || s.waiting !== ''
  const stats = s.running
    ? `${s.tools} herramientas · ${secs(now - s.turnStart)}`
    : s.lastMs
      ? `Último turno: ${secs(s.lastMs)}`
      : 'Sesión nueva'
  return { mood, sleepy, rows: frame(mood, t, now - s.since), line, detail: quiet ? '' : s.detail, stats }
}

const TICK_MS = 420

// Animations loop, so a few frames come back again and again: keep them encoded.
const pictures = new Map<string, ReturnType<typeof toRgba>>()
function picture(rows: string[]) {
  const key = rows.join('')
  let pic = pictures.get(key)
  if (!pic) {
    if (pictures.size > 96) pictures.clear()
    pic = toRgba(rows, 4)
    pictures.set(key, pic)
  }
  return pic
}

type Api = EngineInterface

// One state file per session, so parallel sessions never overwrite each other.
// The path stays fixed while the module lives: the open window is reading it.
let statePath = ''
let written = ''
async function stateFile($: Api): Promise<string> {
  statePath ||= `${$.plugin.root}/state-${await $.session.id()}.json`
  return statePath
}

// The floating window (Windows only) lives as long as this module. The window
// is one per session, with the session's name above it: opening it again in the
// same session does nothing.
async function openWindow($: Api): Promise<string> {
  const argv = [`${$.plugin.root}/bin/clawd-float.exe`, await stateFile($), '--id', await $.session.id()]
  const os = await $.session.machine().catch(() => undefined)
  if (os && !/windows/i.test(os.sysname)) return 'Clawd flotante solo en Windows.'
  void (async () => {
    for await (const piece of $.process.spawn({ argv })) {
      if (piece.stream === 'stderr') $.ui.log(`clawd: ${piece.text}`, { to: 'debug' })
    }
  })().catch(err => $.ui.log(`clawd: no arrancó la ventana (${String(err)})`, { to: 'debug' }))
  return 'Clawd activado en esta sesión.'
}

export const register: Register = on => {
  on('command.run', { command: 'clawd-pet' }, async $ => {
    return { text: await openWindow($) }
  })

  on('session.start', async ($, e, next) => {
    const started = await next(e)

    $.clock.every(TICK_MS, () => {
      void (async () => {
        await update($, tick, n => (n + 1) % 10_000)
        // The floating window animates by itself: it needs a write only when
        // what it shows changes, not on every tick.
        const v = view(await read($, pet), 0, Date.now())
        const json = JSON.stringify({ mood: v.mood, sleepy: v.sleepy, line: v.line, detail: v.detail })
        if (json === written) return
        written = json
        await $.fs.write(await stateFile($), json)
      })().catch(() => undefined)
    })

    await $.command.register({
      name: 'clawd-pet',
      description: 'Clawd pet: activa la mascota flotante en esta sesión',
      aliases: ['clawd'],
    }).catch(() => undefined)

    await openWindow($)
    return started
  })

  on('session.end', async ($, e, next) => {
    written = ''
    if (statePath) {
      await $.fs.remove(statePath).catch(() => undefined)
      await $.fs.remove(statePath.replace('state-', 'pos-')).catch(() => undefined)
    }
    return next(e)
  })

  on('session.state', async ($, e, next) => {
    await update($, pet, s => ({
      ...s,
      waiting: e.status === 'waiting' ? (e.waitingFor ?? 'input needed') : '',
    }))
    return next(e)
  })

  on('turn.start', async ($, e, next) => {
    if (!e.agentId) {
      const now = Date.now()
      await update($, pet, (s): ClawdState => ({
        ...s, mood: 'thinking', detail: '', since: now, running: true,
        turnStart: now, active: 0, tools: 0, turns: s.turns + 1,
      }))
    }
    return next(e)
  })

  on('tool.call', async ($, e, next) => {
    const tool = String(e.tool)
    const mood = moodFor(tool)
    const detail = detailFor(e as unknown as Record<string, unknown>)
    await update($, pet, (s): ClawdState => ({
      ...s, mood, detail, since: Date.now(), active: s.active + 1, tools: s.tools + 1,
    })).catch(() => undefined)
    try {
      return await next(e)
    } finally {
      await update($, pet, (s): ClawdState => ({
        ...s,
        active: Math.max(0, s.active - 1),
        lastToolEnd: Date.now(),
        ...(mood === 'asking' ? { mood: 'thanks' as Mood, since: Date.now() } : {}),
      })).catch(() => undefined)
    }
  })

  on('turn.complete', async ($, e, next) => {
    if (!e.agentId) {
      const mood: Mood =
        e.reason === 'aborted'
          ? 'aborted'
          : e.reason === 'error' || e.reason === 'refusal'
            ? 'error'
            : 'done'
      await update($, pet, (s): ClawdState => ({
        ...s, mood, detail: '', since: Date.now(), running: false, active: 0, lastMs: e.durationMs,
      }))
    }
    return next(e)
  })

  // Clawd sits in the band right above the chat box.
  on('ui.render', { component: 'AbovePrompt' }, async ($, e, next) => {
    if (e.props.hasSurvey) return next(e)
    const { Box, Image, Text } = $.ui.resolve(e)
    const v = view(await read($, pet), await read($, tick), Date.now())
    const pic = picture(v.rows)

    return (
      <Box flexDirection="row" alignItems="center" gap={2}>
        <Image
          key="clawd"
          source={{ rgba: pic.rgba, width: pic.width, height: pic.height }}
          columns={16}
          rows={7}
          alt={`[Clawd: ${v.mood}]`}
        />
        <Box flexDirection="column">
          <Text bold>{v.line}</Text>
          {v.detail !== '' && <Text dimColor>{v.detail}</Text>}
          <Text dimColor>{v.stats}</Text>
        </Box>
      </Box>
    )
  })
}


