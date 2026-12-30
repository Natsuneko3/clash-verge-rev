import { ArrowDownwardRounded, ArrowUpwardRounded } from '@mui/icons-material'
import { Box, Typography } from '@mui/material'
import { useTranslation } from 'react-i18next'

import ProxyControlSwitches from '@/components/shared/proxy-control-switches'
import { useTrafficData } from '@/hooks/use-traffic-data'
import { useVisibility } from '@/hooks/use-visibility'
import { showNotice } from '@/services/notice-service'
import parseTraffic from '@/utils/parse-traffic'

const Rates = () => {
  const { t } = useTranslation()
  const {
    response: { data },
  } = useTrafficData({ enabled: useVisibility() })
  return (
    <Box
      sx={{
        display: 'flex',
        gap: 2,
        flexWrap: 'wrap',
        pt: 1.5,
        borderTop: '1px solid var(--divider-color)',
      }}
    >
      {(['down', 'up'] as const).map((direction) => {
        const download = direction === 'down'
        const Arrow = download ? ArrowDownwardRounded : ArrowUpwardRounded
        const label = t(
          download
            ? 'home.components.traffic.metrics.downloadSpeed'
            : 'home.components.traffic.metrics.uploadSpeed',
        )
        return (
          <Typography
            key={direction}
            variant="body2"
            title={label}
            sx={{
              display: 'flex',
              gap: 0.5,
              alignItems: 'center',
              fontWeight: 550,
            }}
          >
            <Arrow
              titleAccess={label}
              sx={{
                fontSize: 18,
                color: download ? 'primary.main' : 'secondary.main',
              }}
            />
            {data ? parseTraffic(data[direction]).join(' ') + '/s' : '—'}
          </Typography>
        )
      })}
    </Box>
  )
}

export const ProxyTunCard = () => (
  <>
    <ProxyControlSwitches onError={(error) => showNotice.error(error)} />
    <Rates />
  </>
)
