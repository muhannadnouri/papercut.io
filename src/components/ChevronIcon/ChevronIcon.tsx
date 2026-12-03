import './ChevronIcon.css'

export function ChevronIcon({ className, direction }: {
  className?: string
  direction?: 'end' | 'down' | 'up'
} = {}) {
  return (
    <svg
      className={className ? `chevron-icon ${className}` : 'chevron-icon'}
      data-direction={direction}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
    >
      <path d="m6 3 5 5-5 5" />
    </svg>
  )
}
