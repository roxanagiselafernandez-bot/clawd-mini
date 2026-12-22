export type Mood =
  | 'idle'
  | 'thinking'
  | 'typing'
  | 'reading'
  | 'web'
  | 'helpers'
  | 'asking'
  | 'thanks'
  | 'done'
  | 'error'
  | 'aborted'

export type ClawdState = {
  mood: Mood
  detail: string
  since: number
  running: boolean
  turnStart: number
  active: number
  lastToolEnd: number
  tools: number
  turns: number
  lastMs: number
  waiting: string
}

declare module 'claude-code' {
  interface PluginState {
    'clawd-mini': { pet: Shaped<ClawdState>; tick: Shaped<number> }
  }
}
