// A stand-in for Google's Cast receiver framework, so tests can run the real
// receiver.js in jsdom or Chromium without a Cast device.

/**
 * Makes `window` look like a Cast device before receiver.js is imported: the user
 * agent says CrKey, `window.cast` is a scripted framework, and the framework script
 * the receiver appends "loads" at once instead of fetching from gstatic.com.
 *
 * Flow: install → import receiver.js → `await` a tick so `start()` finishes →
 * `fake.load(title, seconds)` like a sender's LOAD → `fake.deliver(window)` →
 * set `fake.time` and let the receiver's 50 ms tick run.
 *
 * Example: `const fake = installFakeCast(window); await import('receiver.js');
 * fake.load('Book', 30); fake.deliver({v: 1, type: 'window', …}); fake.time = 2`
 * then `fake.sent` holds the receiver's `need` messages.
 */
export function installFakeCast(window) {
  const listeners = {}
  const fake = {
    time: NaN,
    state: 'IDLE',
    senders: [],
    duration: 0,
    sent: [],
    interceptor: null,
    message: null,
    loaded: null,
  }
  const player = {
    setMessageInterceptor: (_type, handler) => {
      fake.interceptor = handler
    },
    addEventListener: (type, handler) => {
      listeners[type] = handler
    },
    getCurrentTimeSec: () => fake.time,
    getDurationSec: () => fake.duration,
    getPlayerState: () => fake.state,
    getPlaybackRate: () => 1.5,
    getMediaInformation: () => ({ metadata: { title: 'A Book' } }),
    load: async (load) => {
      fake.loaded = fake.interceptor(load)
    },
  }
  const context = {
    getPlayerManager: () => player,
    addCustomMessageListener: (_namespace, handler) => {
      fake.message = handler
    },
    sendCustomMessage: (_namespace, _sender, data) => fake.sent.push(data),
    start: () => {},
    getSenders: () => fake.senders,
    addEventListener: (type, handler) => {
      listeners[type] = handler
    },
  }
  window.cast = {
    framework: {
      CastReceiverContext: { getInstance: () => context },
      CastReceiverOptions: class {},
      events: {
        EventType: {
          PLAYER_LOAD_COMPLETE: 'loadcomplete',
          PLAYING: 'playing',
          PAUSE: 'pause',
          ENDED: 'ended',
          BUFFERING: 'buffering',
          ERROR: 'error',
        },
      },
      messages: {
        MessageType: { LOAD: 'LOAD' },
        LoadRequestData: class {},
      },
      system: {
        MessageType: { JSON: 'json' },
        EventType: { SENDER_CONNECTED: 'senderconnected' },
      },
    },
  }
  Object.defineProperty(window.navigator, 'userAgent', {
    configurable: true,
    get: () => 'Mozilla/5.0 CrKey/1.56',
  })
  const head = window.document.head
  const append = head.append.bind(head)
  head.append = (node) => node.src?.includes('caf_receiver') ? queueMicrotask(() => node.onload()) : append(node)
  fake.load = (title, durationSec) => {
    fake.interceptor({ media: { metadata: { title } } })
    fake.duration = durationSec
    listeners.loadcomplete()
  }
  fake.emit = (type) => listeners[type]()
  fake.deliver = (data) => fake.message({ data })
  return fake
}
