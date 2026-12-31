/* Encrypted `.anclav` profile export & import dialogs rendered over the preview core. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api, CoreError, type ProfileSummary } from '../src/shared/api.ts'
import { previewBundleApi } from '../src/shared/api-preview-bundle.ts'
import { bundleErrorWords } from '../src/shared/bundle-words.ts'
import { ExportProfileDialog, ImportProfileDialog } from '../src/features/bundle/index.ts'

describe('profile bundle dialogs', () => {
  it('explains why full disk export is disabled while running, defaults to user data, and validates passphrase', async () => {
    const running = await api.getProfile('client-a')
    renderUi(h(ExportProfileDialog, { open: true, profile: running, onOpenChange: () => {} }))

    await waitFor(() => assert.ok(screen.getByText(/macOS ↔ Windows ↔ Linux/)))
    assert.ok(screen.getByText('Stop the machine first to include its disk safely.'))
    const fullRadio = screen.getByRole('radio', { name: /Full profile/ }) as HTMLButtonElement
    const dataRadio = screen.getByRole('radio', { name: /User data only/ }) as HTMLButtonElement
    assert.equal(fullRadio.disabled, true)
    assert.equal(dataRadio.getAttribute('aria-checked'), 'true')

    const exportBtn = screen.getByRole('button', { name: 'Choose location & export' }) as HTMLButtonElement
    assert.equal(exportBtn.disabled, true)

    const inputs = document.querySelectorAll<HTMLInputElement>('input[type="password"]')
    assert.equal(inputs.length, 2)
    fireEvent.change(inputs[0], { target: { value: 'short' } })
    assert.ok(screen.getByText('Passphrase must be at least 8 characters.'))
    assert.equal(exportBtn.disabled, true)

    fireEvent.change(inputs[0], { target: { value: 'strong-passphrase' } })
    fireEvent.change(inputs[1], { target: { value: 'different-pass' } })
    assert.ok(screen.getByText('Passphrases do not match.'))
    assert.equal(exportBtn.disabled, true)

    fireEvent.change(inputs[1], { target: { value: 'strong-passphrase' } })
    assert.equal(exportBtn.disabled, false)
  })

  for (const extra of [0, 1]) {
    it(extra ? 'rejects a sparse disk one byte over the limit' : 'defaults to full profile for a stopped disk at the limit', async () => {
      const was = api.profileBundleInfo
      const profile = await api.getProfile('client-a')
      const info = await was(profile.id)
      api.profileBundleInfo = async () => ({ ...info, diskLogicalBytes: info.maxDiskBytes + extra })
      try {
        renderUi(h(ExportProfileDialog, { open: true, profile: { ...profile, state: 'stopped' }, onOpenChange: () => {} }))
        await waitFor(() => assert.ok(screen.getByText(extra ? /Disk capacity exceeds 256 GiB/ : /on disk\./)))
        const fullRadio = screen.getByRole('radio', { name: /Full profile/ }) as HTMLButtonElement
        assert.equal(fullRadio.disabled, extra > 0)
        assert.equal(fullRadio.getAttribute('aria-checked'), extra > 0 ? 'false' : 'true')
      } finally {
        api.profileBundleInfo = was
      }
    })
  }

  for (const legacy of [false, true]) {
    it(legacy ? 'exports v1 on request and explains the old disk limit' : 'defaults to full profile v2 and warns about older readers', async () => {
      const getInfo = api.profileBundleInfo
      const exportBundle = api.exportProfileBundle
      const requests: boolean[] = []
      const profile = await api.getProfile('client-a')
      api.profileBundleInfo = async id => ({ ...await getInfo(id), diskLogicalBytes: 128 * 1024 ** 3 })
      api.exportProfileBundle = async (...args) => {
        const report = await exportBundle(...args)
        requests.push(report.manifest.formatVersion === 1)
        return report
      }
      try {
        renderUi(h(ExportProfileDialog, { open: true, profile: { ...profile, state: 'stopped' }, onOpenChange: () => {} }))
        await waitFor(() => assert.ok(screen.getByText(/on disk\./)))
        const choice = screen.getByRole('checkbox', { name: /Use v1/ })
        assert.equal(choice.getAttribute('aria-checked'), 'false')
        assert.ok(screen.getByText(/cannot open v2/))
        if (legacy) {
          await userClick(choice)
          assert.ok(screen.getByText(/still reject disks over 64 GiB/))
        }
        for (const input of document.querySelectorAll('input[type="password"]')) {
          fireEvent.change(input, { target: { value: 'strong-passphrase' } })
        }
        await userClick(screen.getByRole('button', { name: 'Choose location & export' }))
        await waitFor(() => assert.deepEqual(requests, [legacy]), { timeout: 4000 })
      } finally {
        api.profileBundleInfo = getInfo
        api.exportProfileBundle = exportBundle
      }
    })
  }

  it('switches cleanly to cross-OS user data mode and exports format v3', async () => {
    const exportBundle = api.exportProfileBundle
    const modes: (string | undefined)[] = []
    const profile = await api.getProfile('client-a')
    api.exportProfileBundle = async (...args) => {
      modes.push(args[6])
      return exportBundle(...args)
    }
    try {
      renderUi(h(ExportProfileDialog, { open: true, profile: { ...profile, state: 'stopped' }, onOpenChange: () => {} }))
      await waitFor(() => assert.ok(screen.getByText(/macOS ↔ Windows ↔ Linux/)))
      await userClick(screen.getByRole('radio', { name: /User data only/ }))
      assert.equal(screen.queryByText(/Use v1/), null)
      for (const input of document.querySelectorAll('input[type="password"]')) {
        fireEvent.change(input, { target: { value: 'strong-passphrase' } })
      }
      await userClick(screen.getByRole('button', { name: 'Choose location & export' }))
      await waitFor(() => assert.deepEqual(modes, ['user_data']), { timeout: 4000 })
    } finally {
      api.exportProfileBundle = exportBundle
    }
  })

  it('keeps dense disks on v1 without a format prompt', async () => {
    const getInfo = api.profileBundleInfo
    const profile = await api.getProfile('client-a')
    const info = await getInfo(profile.id)
    api.profileBundleInfo = async () => ({ ...info, diskAllocatedBytes: info.diskLogicalBytes })
    try {
      renderUi(h(ExportProfileDialog, { open: true, profile: { ...profile, state: 'stopped' }, onOpenChange: () => {} }))
      await waitFor(() => assert.ok(screen.getByText(/on disk\./)))
      const fullRadio = screen.getByRole('radio', { name: /Full profile/ })
      assert.equal(fullRadio.getAttribute('aria-checked'), 'true')
      assert.equal(screen.queryByText(/Use v1/), null)
    } finally {
      api.profileBundleInfo = getInfo
    }
  })

  it('requires approval for the previewed disk capacity even when Enter submits the form', async () => {
    const inspect = api.inspectProfileBundle
    const importBundle = api.importProfileBundle
    const bytes = 128 * 1024 ** 3
    const approvals: (number | undefined)[] = []
    api.inspectProfileBundle = async (...args) => ({
      ...await inspect(...args), includesDisk: true, requiresDiskConfirmation: true,
      diskLogicalBytes: bytes, diskAllocatedBytes: 1_000_000,
    })
    api.importProfileBundle = async (...args) => {
      approvals.push(args[3])
      return api.getProfile('client-a')
    }
    try {
      renderUi(h(ImportProfileDialog, { open: true, onOpenChange: () => {}, onImported: () => {} }))
      await userClick(screen.getByRole('button', { name: 'Choose file…' }))
      await waitFor(() => assert.ok(screen.getByText('client-a.anclav')))
      const pass = document.querySelector<HTMLInputElement>('input[type="password"]')
      assert.ok(pass)
      fireEvent.change(pass, { target: { value: 'strong-passphrase' } })
      await userClick(screen.getByRole('button', { name: 'Unlock package' }))
      await waitFor(() => assert.ok(screen.getByText('128 GB capacity · 1 MB on the source disk')))
      const submit = screen.getByRole('button', { name: 'Import profile' }) as HTMLButtonElement
      assert.equal(submit.disabled, true)
      fireEvent.keyDown(screen.getByRole('textbox'), { key: 'Enter' })
      assert.deepEqual(approvals, [])
      await userClick(screen.getByRole('checkbox', { name: /I trust this package/ }))
      assert.equal(submit.disabled, false)
      await userClick(submit)
      await waitFor(() => assert.deepEqual(approvals, [bytes]))
    } finally {
      api.inspectProfileBundle = inspect
      api.importProfileBundle = importBundle
    }
  })

  it('blocks mismatched-arch full disk import with a clear cross-OS hint and shows user-data packages', async () => {
    const inspect = api.inspectProfileBundle
    api.inspectProfileBundle = async (...args) => ({
      ...(await inspect(...args)),
      includesDisk: true,
      diskLogicalBytes: 16 * 1024 ** 3,
      diskAllocatedBytes: 2 * 1024 ** 3,
      diskArch: 'x86_64',
      hostArch: 'aarch64',
    })
    try {
      renderUi(h(ImportProfileDialog, { open: true, onOpenChange: () => {}, onImported: () => {} }))
      await userClick(screen.getByRole('button', { name: 'Choose file…' }))
      await waitFor(() => assert.ok(screen.getByText('client-a.anclav')))
      const pass = document.querySelector<HTMLInputElement>('input[type="password"]')
      assert.ok(pass)
      fireEvent.change(pass, { target: { value: 'strong-passphrase' } })
      await userClick(screen.getByRole('button', { name: 'Unlock package' }))
      await waitFor(() => assert.ok(screen.getByText(/exported on x86_64 and cannot boot on aarch64/)))
      const submit = screen.getByRole('button', { name: 'Import profile' }) as HTMLButtonElement
      assert.equal(submit.disabled, true)
    } finally {
      api.inspectProfileBundle = inspect
    }
  })

  it('unlocks a cross-OS user-data bundle and previews its restore hint', async () => {
    const inspect = api.inspectProfileBundle
    api.inspectProfileBundle = async (...args) => ({
      ...(await inspect(...args)),
      formatVersion: 3,
      includesUserData: true,
      userDataBytes: 50_000_000,
    })
    try {
      renderUi(h(ImportProfileDialog, { open: true, onOpenChange: () => {}, onImported: () => {} }))
      await userClick(screen.getByRole('button', { name: 'Choose file…' }))
      await waitFor(() => assert.ok(screen.getByText('client-a.anclav')))
      const pass = document.querySelector<HTMLInputElement>('input[type="password"]')
      assert.ok(pass)
      fireEvent.change(pass, { target: { value: 'strong-passphrase' } })
      await userClick(screen.getByRole('button', { name: 'Unlock package' }))
      await waitFor(() => assert.ok(screen.getByText(/restores on first start \(works on any OS\)/)))
      const submit = screen.getByRole('button', { name: 'Import profile' }) as HTMLButtonElement
      assert.equal(submit.disabled, false)
    } finally {
      api.inspectProfileBundle = inspect
    }
  })

  it('unlocks a bundle, previews its manifest, and imports a new profile', async () => {
    let importedId: string | null = null
    renderUi(h(ImportProfileDialog, {
      open: true,
      onOpenChange: () => {},
      onImported: id => { importedId = id },
    }))

    await userClick(screen.getByRole('button', { name: 'Choose file…' }))
    await waitFor(() => assert.ok(screen.getByText('client-a.anclav')))

    const passInput = document.querySelector<HTMLInputElement>('input[type="password"]')
    assert.ok(passInput)
    fireEvent.change(passInput, { target: { value: 'strong-passphrase' } })

    await userClick(screen.getByRole('button', { name: 'Unlock package' }))
    await waitFor(() => assert.ok(screen.getByText('Review the unlocked package before creating a new profile.')))
    assert.ok(screen.getByText('de-fra.proxy.example:1080'))
    assert.ok(screen.getByText('Included (2 items)'))

    await userClick(screen.getByRole('button', { name: 'Import profile' }))
    await waitFor(() => assert.ok(importedId !== null))
  })

  it('says an SSH exit’s server is picked again after the import', async () => {
    const was = api.inspectProfileBundle
    api.inspectProfileBundle = async (...args) => ({ ...(await was(...args)), exitKind: 'ssh', exitEndpoint: 'ssh://tunnel@box.example.net' })
    try {
      renderUi(h(ImportProfileDialog, { open: true, onOpenChange: () => {}, onImported: () => {} }))
      await userClick(screen.getByRole('button', { name: 'Choose file…' }))
      await waitFor(() => assert.ok(screen.getByText('client-a.anclav')))
      const passInput = document.querySelector<HTMLInputElement>('input[type="password"]')
      assert.ok(passInput)
      fireEvent.change(passInput, { target: { value: 'strong-passphrase' } })
      await userClick(screen.getByRole('button', { name: 'Unlock package' }))
      await waitFor(() => assert.ok(screen.getByText(/The SSH exit’s server stays with the computer it came from/)))
    } finally {
      api.inspectProfileBundle = was
    }
  })

  it('clears passphrase when picking a new file in import dialog', async () => {
    renderUi(h(ImportProfileDialog, {
      open: true,
      onOpenChange: () => {},
      onImported: () => {},
    }))

    await userClick(screen.getByRole('button', { name: 'Choose file…' }))
    await waitFor(() => assert.ok(screen.getByText('client-a.anclav')))
    const passInput = document.querySelector<HTMLInputElement>('input[type="password"]')
    assert.ok(passInput)
    fireEvent.change(passInput, { target: { value: 'sensitive-secret' } })
    assert.equal(passInput.value, 'sensitive-secret')

    await userClick(screen.getByRole('button', { name: 'Change…' }))
    await waitFor(() => assert.equal(passInput.value, ''))
  })

  it('words every structured bundle error reason', () => {
    assert.match(bundleErrorWords('insufficientDiskSpace', {}), /Not enough free space/)
    assert.match(bundleErrorWords('largeDiskConfirmationRequired', {}), /Reopen the package/)
    assert.match(bundleErrorWords('diskArchMismatch', { source: 'aarch64', target: 'x86_64' }), /aarch64.*x86_64/)
    assert.match(bundleErrorWords('browserRunning', {}), /Close the browser/)
    assert.match(bundleErrorWords('diskNeedsRecovery', {}), /not shut down cleanly/)
    assert.match(bundleErrorWords('startMachineForUserData', {}), /Start the machine first/)
    assert.match(bundleErrorWords('noUserData', {}), /no user data/)
    assert.equal(
      bundleErrorWords('passphraseTooShort', { min: '8' }),
      'Passphrase must be at least 8 characters.',
    )
    assert.equal(
      bundleErrorWords('invalidPassphraseOrCorrupt', {}),
      'Wrong passphrase or damaged profile package.',
    )
    assert.equal(
      bundleErrorWords('serverDiskUnsupported', {}),
      'Machine disk export is only available for profiles on this computer.',
    )
  })

  it('refreshes ExportProfileDialog bundle info when profile.state changes while open', async () => {
    const getInfo = api.profileBundleInfo
    const profile = await api.getProfile('client-a')
    let calls = 0
    api.profileBundleInfo = async id => {
      calls += 1
      const base = await getInfo(id)
      return { ...base, browserRunning: calls === 1 }
    }
    try {
      const view = renderUi(h(ExportProfileDialog, { open: true, profile: { ...profile, state: 'running' }, onOpenChange: () => {} }))
      await waitFor(() => assert.equal(calls, 1))
      view.rerender(h(ExportProfileDialog, { open: true, profile: { ...profile, state: 'stopped' }, onOpenChange: () => {} }))
      await waitFor(() => assert.equal(calls, 2))
    } finally {
      api.profileBundleInfo = getInfo
    }
  })

  it('resets diskConfirmed when ImportProfileDialog closes and reopens', async () => {
    const inspect = api.inspectProfileBundle
    const bytes = 128 * 1024 ** 3
    api.inspectProfileBundle = async (...args) => ({
      ...await inspect(...args), includesDisk: true, requiresDiskConfirmation: true,
      diskLogicalBytes: bytes, diskAllocatedBytes: 1_000_000,
    })
    try {
      const view = renderUi(h(ImportProfileDialog, { open: true, onOpenChange: () => {}, onImported: () => {} }))
      await userClick(screen.getByRole('button', { name: 'Choose file…' }))
      await waitFor(() => assert.ok(screen.getByText('client-a.anclav')))
      fireEvent.change(document.querySelector<HTMLInputElement>('input[type="password"]')!, { target: { value: 'strong-passphrase' } })
      await userClick(screen.getByRole('button', { name: 'Unlock package' }))
      const box = await screen.findByRole('checkbox', { name: /I trust this package/ })
      await userClick(box)
      assert.equal(box.getAttribute('aria-checked'), 'true')

      // Close and reopen: checkbox state must be cleared by reset().
      view.rerender(h(ImportProfileDialog, { open: false, onOpenChange: () => {}, onImported: () => {} }))
      view.rerender(h(ImportProfileDialog, { open: true, onOpenChange: () => {}, onImported: () => {} }))
      await userClick(screen.getByRole('button', { name: 'Choose file…' }))
      await waitFor(() => assert.ok(screen.getByText('client-a.anclav')))
      fireEvent.change(document.querySelector<HTMLInputElement>('input[type="password"]')!, { target: { value: 'strong-passphrase' } })
      await userClick(screen.getByRole('button', { name: 'Unlock package' }))
      const reopenedBox = await screen.findByRole('checkbox', { name: /I trust this package/ })
      assert.equal(reopenedBox.getAttribute('aria-checked'), 'false')
    } finally {
      api.inspectProfileBundle = inspect
    }
  })

  it('enforces approvedDiskBytes in previewBundleApi.importProfileBundle', async () => {
    const stub = (name: string) => ({ id: 'imp', name }) as ProfileSummary
    const largeBytes = 128 * 1024 ** 3
    const largeApi = previewBundleApi(v => Promise.resolve(v), stub, {
      includesDisk: true,
      requiresDiskConfirmation: true,
      diskLogicalBytes: largeBytes,
    })
    await assert.rejects(
      () => largeApi.importProfileBundle('tok', 'pass', null),
      err => err instanceof CoreError && err.code === 'bundle' && err.params.why === 'largeDiskConfirmationRequired',
    )
    await assert.rejects(
      () => largeApi.importProfileBundle('tok', 'pass', null, largeBytes - 1),
      err => err instanceof CoreError && err.code === 'bundle' && err.params.why === 'largeDiskConfirmationRequired',
    )
    const ok = await largeApi.importProfileBundle('tok', 'pass', 'Imported Large', largeBytes)
    assert.equal(ok.name, 'Imported Large')

    const hugeApi = previewBundleApi(v => Promise.resolve(v), stub, {
      includesDisk: true,
      requiresDiskConfirmation: true,
      diskLogicalBytes: 300 * 1024 ** 3,
    })
    await assert.rejects(
      () => hugeApi.importProfileBundle('tok', 'pass', null, 300 * 1024 ** 3),
      err => err instanceof CoreError && err.code === 'bundle' && err.params.why === 'tooLarge',
    )
  })
})
