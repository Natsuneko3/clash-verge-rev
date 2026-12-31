import { expect, it, vi } from 'vitest'

import type { Phase } from '@/services/bindings'
import { tsubasa } from '@/services/cmds'
import { revalidateQueries } from '@/services/query-client'

import { useTsubasa } from './use-tsubasa'

const status = vi.hoisted(() => ({ phase: 'off' as Phase }))

vi.mock('react', () => ({ useState: () => [false, vi.fn()] }))
vi.mock('react-i18next', () => ({ useTranslation: () => ({ t: String }) }))
vi.mock('@/services/cmds', () => ({
  tsubasa: { toggle: vi.fn().mockResolvedValue(null) },
}))
vi.mock('@/services/notice-service', () => ({ showNotice: { error: vi.fn() } }))
vi.mock('@/services/query-client', () => ({
  useQuery: () => ({ data: status }),
  revalidateQueries: vi.fn(),
}))

it('tracks live state across remounts and allows cancelling startup', async () => {
  expect(useTsubasa().enabled).toBe(false)
  status.phase = 'starting'
  const restoring = useTsubasa()
  expect(restoring.enabled).toBe(true)
  await restoring.toggle()
  expect(tsubasa.toggle).toHaveBeenCalledWith(false)
  expect(revalidateQueries).toHaveBeenCalledWith([['tsubasaStatus']])
  status.phase = 'stopping'
  await useTsubasa().toggle()
  expect(tsubasa.toggle).toHaveBeenCalledTimes(1)
  status.phase = 'failed'
  expect(useTsubasa().enabled).toBe(false)
  await useTsubasa().toggle()
  expect(tsubasa.toggle).toHaveBeenLastCalledWith(true)
  status.phase = 'ready'
  expect(useTsubasa().enabled).toBe(true)
})
