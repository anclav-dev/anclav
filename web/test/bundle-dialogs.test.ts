/* Encrypted `.anclav` profile export & import dialogs rendered over the preview core. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api } from '../src/shared/api.ts'
import { bundleErrorWords } from '../src/shared/bundle-words.ts'
import { ExportProfileDialog, ImportProfileDialog } from '../src/features/bundle/index.ts'

describe('profile bundle dialogs', () => {
  it('explains why disk export is disabled while running and validates passphrase length', async () => {
    const running = await api.getProfile('client-a')
    renderUi(h(ExportProfileDialog, { open: true, profile: running, onOpenChange: () => {} }))

    await waitFor(() => assert.ok(screen.getByText('Stop the machine first to include its disk safely.')))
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
    it(extra ? 'rejects a sparse disk one byte over the limit' : 'allows a disk exactly at the limit', async () => {
      const was = api.profileBundleInfo
      const profile = await api.getProfile('client-a')
      const info = await was(profile.id)
      api.profileBundleInfo = async () => ({ ...info, diskLogicalBytes: info.maxDiskBytes + extra })
      try {
        renderUi(h(ExportProfileDialog, { open: true, profile: { ...profile, state: 'stopped' }, onOpenChange: () => {} }))
        await waitFor(() => assert.ok(screen.getByText(extra ? /Disk capacity exceeds 256 GiB/ : /on disk .*compressed/)))
        const disk = screen.getByRole('checkbox', { name: /Include machine disk/ })
        assert.equal(disk.matches(':disabled, [aria-disabled="true"], [data-disabled]'), extra > 0)
      } finally {
        api.profileBundleInfo = was
      }
    })
  }

  for (const legacy of [false, true]) {
    it(legacy ? 'exports v1 on request and explains the old disk limit' : 'defaults to v2 and warns about older readers', async () => {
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
        await waitFor(() => assert.ok(screen.getByText(/on disk .*compressed/)))
        assert.equal(screen.queryByText(/Use v1/), null)
        await userClick(screen.getByRole('checkbox', { name: /Include machine disk/ }))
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

  it('keeps dense disks on v1 without a format prompt', async () => {
    const getInfo = api.profileBundleInfo
    const profile = await api.getProfile('client-a')
    const info = await getInfo(profile.id)
    api.profileBundleInfo = async () => ({ ...info, diskAllocatedBytes: info.diskLogicalBytes })
    try {
      renderUi(h(ExportProfileDialog, { open: true, profile: { ...profile, state: 'stopped' }, onOpenChange: () => {} }))
      await waitFor(() => assert.ok(screen.getByText(/on disk .*compressed/)))
      const disk = screen.getByRole('checkbox', { name: /Include machine disk/ })
      await userClick(disk)
      assert.equal(disk.getAttribute('aria-checked'), 'true')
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
})
