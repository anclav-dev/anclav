/* A browser for render tests (carried over from veil): happy-dom's window,
   document and friends as globals of this test process. Import it before
   anything that touches the DOM (`test/render.ts` does). `node --test` runs
   each test file in its own process, so the globals do not leak into other
   files. */
import { GlobalRegistrator } from '@happy-dom/global-registrator'

if (!GlobalRegistrator.isRegistered) {
  // The dev server's address: code that reads `location` sees what it sees
  // in a browser preview.
  GlobalRegistrator.register({ url: 'http://localhost:5173/' })
}
// React reports updates outside `act()` only in a test environment.
;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
