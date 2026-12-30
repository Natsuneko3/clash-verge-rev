import { useState } from 'react'
import { useTranslation } from 'react-i18next'

import { tsubasa } from '@/services/cmds'
import { mutate } from '@/services/mutate'
import { showNotice } from '@/services/notice-service'
import { useQuery } from '@/services/query-client'

export const useTsubasa = () => {
  const { t } = useTranslation()
  const [busy, setBusy] = useState(false)
  const { data, error } = useQuery({
    queryKey: ['tsubasaStatus'],
    queryFn: tsubasa.status,
    refetchInterval: 2500,
    refetchOnWindowFocus: true,
  })
  const configured = !!data?.client && !!data.config
  const phase = data?.phase
  const enabled = phase === 'ready' || phase === 'starting'
  const locked = busy || phase === 'stopping' || !data
  const description = error
    ? t('layout.focus.unavailable')
    : !data
      ? '…'
      : !configured
        ? t('layout.focus.missing')
        : t(`layout.focus.${data.phase === 'off' ? 'standby' : data.phase}`)
  const update = async (action: () => Promise<null>) => {
    if (locked) return
    setBusy(true)
    try {
      await mutate(action, {
        id: 'tsubasa',
        revalidate: [['tsubasaStatus']],
        errorNotice: false,
      })
    } catch {
      showNotice.error(t('layout.focus.fileError'))
    } finally {
      setBusy(false)
    }
  }
  return {
    data,
    description,
    configured,
    enabled,
    locked,
    choose: (client: boolean) => update(() => tsubasa.choose(client)),
    toggle: () => update(() => tsubasa.toggle(!enabled)),
  }
}
