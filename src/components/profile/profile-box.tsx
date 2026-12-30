import { alpha, Box, styled } from '@mui/material'

export const ProfileBox = styled(Box)(({ theme, 'aria-pressed': selected }) => {
  const { primary, text, action, background } = theme.palette
  return {
    position: 'relative',
    display: 'block',
    cursor: 'pointer',
    textAlign: 'left',
    padding: 'var(--row-gap) 16px',
    boxSizing: 'border-box',
    borderRadius: selected === undefined ? 'var(--group-radius)' : 0,
    color: text.secondary,
    backgroundColor: selected ? alpha(primary.main, 0.07) : background.paper,
    boxShadow: selected ? `inset 3px 0 ${primary.main}` : undefined,
    '& h2': { color: selected ? 'var(--ink)' : text.primary },
    '&:hover': {
      backgroundColor: selected ? alpha(primary.main, 0.11) : action.hover,
    },
    '&:active': { backgroundColor: action.selected },
    '&[aria-disabled="true"]': { cursor: 'progress' },
  }
})
