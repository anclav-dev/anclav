/* Re-exports the shared machine-work coordinator for profile feature modules
   (`ProvidersSection`, `useEndingGuard`, and existing tests). */
export {
  beginWork,
  machineWorks,
  pendingHarnessFor,
  publishHarnessesView,
  setHarnessPending,
  subscribeHarnesses,
  usePendingHarness,
} from '~/shared/machine-work'
