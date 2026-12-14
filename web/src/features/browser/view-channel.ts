/* The browser's screen as noVNC wants it: an object that behaves like an open
   WebSocket (noVNC's `RFB` takes one in place of a URL), carried by the app's
   `view_open` channel. Nothing listens on a network: the bytes go
   page → Tauri command → the machine's `view.sock`. */
import { api, type ViewHandle } from '~/shared/api'

const OPEN = 1
const CLOSED = 3

type MessageListener = ((e: { data: ArrayBuffer }) => void) | null

function fromBase64(data: string): ArrayBuffer {
  const bin = atob(data)
  const out = new Uint8Array(bin.length)
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i)
  return out.buffer
}

function bytesOf(data: ArrayBuffer | ArrayBufferView): Uint8Array {
  return data instanceof ArrayBuffer ? new Uint8Array(data) : new Uint8Array(data.buffer, data.byteOffset, data.byteLength)
}

function toBase64(parts: Uint8Array[]): string {
  let bin = ''
  for (const bytes of parts) for (const b of bytes) bin += String.fromCharCode(b)
  return btoa(bin)
}

/** WebSocket's shape, as much of it as noVNC reads. */
export class ViewChannel {
  binaryType = 'arraybuffer'
  protocol = ''
  readyState = OPEN
  onopen: (() => void) | null = null
  onclose: ((e: { code: number; reason: string; wasClean: boolean }) => void) | null = null
  onerror: ((e: unknown) => void) | null = null
  private listener: MessageListener = null
  /** Screen bytes that came before noVNC listened. */
  private early: ArrayBuffer[] = []
  private handle: ViewHandle | null = null
  /** The page's bytes not sent yet, and whether a write is on its way: writes go
   *  one after another, so the screen gets them in order. */
  private pending: Uint8Array[] = []
  private writing = false

  get onmessage(): MessageListener {
    return this.listener
  }

  set onmessage(l: MessageListener) {
    this.listener = l
    // After noVNC has finished attaching: it sets this listener before it
    // marks the connection open, and the screen's first bytes need that.
    if (l && this.early.length > 0) queueMicrotask(() => this.replay())
  }

  private replay() {
    const l = this.listener
    if (!l) return
    for (const data of this.early.splice(0)) l({ data })
  }

  /** Connects to the profile's browser screen; resolves once it is there. */
  static async open(onClosed: () => void, profileId?: string): Promise<ViewChannel> {
    const ch = new ViewChannel()
    ch.handle = await api.openView(e => {
      if (e.kind === 'data') {
        const data = fromBase64(e.data)
        // Behind the bytes that wait, in order.
        if (ch.listener && ch.early.length === 0) ch.listener({ data })
        else ch.early.push(data)
      } else {
        ch.ended()
        onClosed()
      }
    }, profileId)
    return ch
  }

  send(data: ArrayBuffer | ArrayBufferView) {
    if (this.readyState !== OPEN || !this.handle) return
    // A copy: noVNC reuses its buffer.
    this.pending.push(bytesOf(data).slice())
    this.flush()
  }

  private flush() {
    if (this.writing || this.pending.length === 0 || this.readyState !== OPEN || !this.handle) return
    this.writing = true
    const data = toBase64(this.pending.splice(0))
    this.handle.write(data).then(
      () => {
        this.writing = false
        this.flush()
      },
      (e: unknown) => {
        this.writing = false
        this.onerror?.(e)
      },
    )
  }

  close() {
    if (this.readyState === CLOSED) return
    void this.handle?.close()
    this.ended()
  }

  private ended() {
    if (this.readyState === CLOSED) return
    this.readyState = CLOSED
    this.onclose?.({ code: 1000, reason: '', wasClean: true })
  }
}
