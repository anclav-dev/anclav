/* The expanded profile settings' navigation as the person chose it (D1): a
   list of sections on the left inside the panel, icons and labels only, the
   chosen one marked; no «Profile settings · <name>» title (the name is in the
   top bar), only «⤡» and «✕» over the content; the old strip of tabs is gone.
   ↑/↓/Home/End move along the list. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'
import { useState } from 'react'

import { act, fireEvent, h, renderUi, screen, userClick, within } from './render.ts'
import { ProfileSettingsView } from '../src/features/profile/ProfileSettingsView.tsx'
import type { ProfileView } from '../src/features/profile/profile-view.ts'
import type { ProfileDetail } from '../src/shared/api.ts'

const profile = {
  id: 'p-nav', name: 'Nav Box', location: 'local', runtimeMode: 'vm', components: ['browser'],
  agentsEnabled: true, vaultEnabled: true, personaEnabled: false, projects: 1, hostBuildMode: 'off', browserCap: 'ready',
} as unknown as ProfileDetail

function Harness({ picked, start = 'network' as ProfileView }: { picked: ProfileView[]; start?: ProfileView }) {
  const [view, setView] = useState<ProfileView>(start)
  return h(ProfileSettingsView, {
    profile, view, expanded: true,
    onSelect: (next: ProfileView) => { picked.push(next); setView(next) },
    onClose: () => {}, children: h('p', null, `body ${view}`),
  })
}

const items = () => [...document.querySelectorAll<HTMLElement>('[data-profile-settings-nav-item]')]
const press = (key: string) => act(async () => {
  fireEvent.keyDown(document.activeElement ?? document.body, { key })
})

describe('Profile settings navigation (D1)', () => {
  it('lists the sections on the left with labels only and marks the chosen one', async () => {
    const picked: ProfileView[] = []
    const { container } = renderUi(h(Harness, { picked }))
    const nav = container.querySelector('[data-profile-settings-nav]') as HTMLElement
    assert.ok(nav, 'the list of sections is there')
    assert.equal(nav.getAttribute('aria-label'), 'Profile settings')
    const main = container.querySelector('[data-profile-settings-main]') as HTMLElement
    assert.ok(nav.compareDocumentPosition(main) & Node.DOCUMENT_POSITION_FOLLOWING, 'the list sits before (left of) the content')
    assert.ok(!container.querySelector('[data-profile-settings-tabs]'), 'the old strip of tabs is gone')

    assert.deepEqual(items().map(el => el.getAttribute('data-profile-settings-nav-item')),
      ['network', 'system', 'ports', 'host-build', 'providers', 'browser', 'vault', 'modules'])
    const icons = items().map(el => [...(el.querySelector('svg')?.classList ?? [])].find(c => c.startsWith('lucide-')))
    assert.deepEqual(icons, ['lucide-route', 'lucide-gauge', 'lucide-cable', 'lucide-hammer', 'lucide-bot', 'lucide-compass',
      'lucide-key-round', 'lucide-blocks'], 'each section keeps the icon it has elsewhere in the app')
    for (const el of items()) {
      assert.ok(el.querySelector('svg')?.classList.contains('size-3.5'), 'icons the size of the Explorer tree\'s')
      assert.equal(el.querySelectorAll('span').length, 1, 'nothing on the right of a row: no number, no state')
    }
    assert.deepEqual(items().map(el => el.textContent),
      ['Network', 'System', 'Ports', 'Computer bridge', 'AI Agents', 'Browser', 'Vault', 'Modules'])
    assert.equal(items().filter(el => el.getAttribute('aria-current') === 'page').map(el => el.textContent).join(), 'Network')

    await userClick(within(nav).getByRole('button', { name: 'Vault' }))
    assert.deepEqual(picked, ['vault'])
    assert.equal(items().find(el => el.getAttribute('aria-current') === 'page')?.textContent, 'Vault')
    assert.ok(screen.getByText('body vault'))
  })

  it('has no duplicate «Profile settings · name» title, only «⤡» and «✕» over the content', () => {
    const { container } = renderUi(h(Harness, { picked: [] }))
    const header = container.querySelector('[data-profile-settings-header]') as HTMLElement
    assert.equal(header.textContent, '')
    assert.equal(container.textContent?.includes('Nav Box'), false, 'the profile name is in the top bar, not here')
    assert.deepEqual([...header.querySelectorAll('[data-header-control]')].map(el => el.getAttribute('data-header-control')),
      ['collapse', 'close'])
  })

  it('moves along the list with ↑/↓/Home/End and opens a section with the focused row', async () => {
    const picked: ProfileView[] = []
    renderUi(h(Harness, { picked }))
    items()[0].focus()
    await press('ArrowDown')
    assert.equal(document.activeElement?.textContent, 'System')
    await press('ArrowDown')
    assert.equal(document.activeElement?.textContent, 'Ports')
    await press('ArrowUp')
    assert.equal(document.activeElement?.textContent, 'System')
    await press('End')
    assert.equal(document.activeElement?.textContent, 'Modules')
    await press('ArrowDown')
    assert.equal(document.activeElement?.textContent, 'Network', 'wraps around')
    await press('ArrowUp')
    assert.equal(document.activeElement?.textContent, 'Modules', 'wraps around backwards')
    await press('Home')
    assert.equal(document.activeElement?.textContent, 'Network')
    await press('ArrowDown')
    await userClick(document.activeElement as HTMLElement)
    assert.deepEqual(picked, ['system'])
    assert.equal(items().find(el => el.getAttribute('aria-current') === 'page')?.textContent, 'System')
  })

  it('keeps the docked drawer as it was: a menu of sections, no list on the left', () => {
    const { container } = renderUi(h(ProfileSettingsView, {
      profile, view: 'network', expanded: false, onSelect: () => {}, onClose: () => {}, children: h('p', null, 'x'),
    }))
    assert.ok(!container.querySelector('[data-profile-settings-nav]'))
    assert.ok(container.querySelector('[data-profile-settings-switcher]'))
  })
})
