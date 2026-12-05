// The few glyphs the chrome draws, as lines rather than a font: they take
// the colour of the text around them and stay sharp at any zoom.

const stroke = {
  fill: "none",
  stroke: "currentColor",
  "stroke-width": 1.2,
  "stroke-linecap": "round",
  "stroke-linejoin": "round",
} as const;

export const Plus = () => (
  <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
    <path d="M6 2v8M2 6h8" {...stroke} />
  </svg>
);

export const Minus = () => (
  <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
    <path d="M2 6h8" {...stroke} />
  </svg>
);

/** A floating pane's "back to the split": a frame divided down its middle. */
export const Dock = () => (
  <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
    <rect x="1.5" y="2.5" width="9" height="7" rx="1.4" {...stroke} />
    <path d="M6 2.5v7" {...stroke} />
  </svg>
);

export const Close = ({ size = 10 }: { size?: number }) => (
  <svg width={size} height={size} viewBox="0 0 10 10" aria-hidden="true">
    <path d="M2 2l6 6M8 2l-6 6" {...stroke} />
  </svg>
);

/** The sleep button's glyph: a small z beside a larger one. */
export const Zzz = ({ size = 10 }: { size?: number }) => (
  <svg width={size} height={size} viewBox="0 0 10 10" aria-hidden="true">
    <path d="M1.5 4.5h3L1.5 8.5h3M6 1.5h2.5L6 5h2.5" {...stroke} />
  </svg>
);

export const Chevron = ({ open }: { open: boolean }) => (
  <svg
    width="10"
    height="10"
    viewBox="0 0 10 10"
    aria-hidden="true"
    style={{ transform: open ? "rotate(90deg)" : "none", transition: "transform 150ms ease-out" }}
  >
    <path d="M3.5 2l3 3-3 3" {...stroke} />
  </svg>
);

export const Sidebar = () => (
  <svg width="15" height="15" viewBox="0 0 14 14" aria-hidden="true" class="icon-glyph">
    <rect x="1.5" y="2.5" width="11" height="9" rx="2" {...stroke} />
    <path d="M5.5 2.5v9" {...stroke} />
  </svg>
);

export const Hand = () => (
  <svg width="11" height="11" viewBox="0 0 12 12" aria-hidden="true">
    <path
      d="M4 6.5V2.8a.8.8 0 0 1 1.6 0V6M5.6 5.5V2a.8.8 0 0 1 1.6 0v3.5M7.2 5.5V2.6a.8.8 0 0 1 1.6 0v4.6M4 6.3l-.8-1a.8.8 0 0 0-1.3.9l1.6 2.6c.7 1.2 1.7 1.9 3 1.9h.5c1.4 0 2.6-1.2 2.6-2.6V5.3"
      fill="currentColor"
      stroke="currentColor"
      stroke-width="0.6"
      stroke-linejoin="round"
    />
  </svg>
);

/** Windows' own window buttons, drawn to its proportions. */
export const WinMinimize = () => (
  <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
    <path d="M0 5h10" stroke="currentColor" stroke-width="1" />
  </svg>
);

export const WinMaximize = () => (
  <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
    <rect x="0.5" y="0.5" width="9" height="9" rx="1" fill="none" stroke="currentColor" stroke-width="1" />
  </svg>
);

export const WinRestore = () => (
  <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
    <rect x="0.5" y="2.5" width="7" height="7" rx="1" fill="none" stroke="currentColor" stroke-width="1" />
    <path d="M2.5 2.5V1.5a1 1 0 0 1 1-1h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-1" fill="none" stroke="currentColor" stroke-width="1" />
  </svg>
);

export const WinClose = () => (
  <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
    <path d="M0.5 0.5l9 9M9.5 0.5l-9 9" stroke="currentColor" stroke-width="1" />
  </svg>
);

export const Up = () => (
  <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
    <path d="M3 7.5l3-3 3 3" {...stroke} />
  </svg>
);

export const Down = () => (
  <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
    <path d="M3 4.5l3 3 3-3" {...stroke} />
  </svg>
);

/** Delete an account from the Keep: a bin, in the arrows' size and stroke. */
export const Trash = () => (
  <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
    <path d="M2.5 3.5h7M4.8 3.5V2.4h2.4v1.1M3.5 3.5l.5 6.1h4l.5-6.1" {...stroke} />
  </svg>
);

/** The small chevron that opens a tab's menu of AI and account. */
export const ChevronDown = () => (
  <svg width="9" height="9" viewBox="0 0 10 10" aria-hidden="true">
    <path d="M2.5 3.8l2.5 2.5 2.5-2.5" {...stroke} stroke-width={1.4} />
  </svg>
);

/** Measure again: an arrow going round. */
export const Refresh = () => (
  <svg width="11" height="11" viewBox="0 0 12 12" aria-hidden="true">
    <path d="M9.6 4.2A4 4 0 1 0 10 7" {...stroke} stroke-width={1.3} />
    <path d="M9.9 1.8v2.6H7.3" {...stroke} stroke-width={1.3} />
  </svg>
);

/** Go to: the magnifying glass at the end of the row. */
export const Search = () => (
  <svg width="15" height="15" viewBox="0 0 14 14" aria-hidden="true" class="icon-glyph">
    <circle cx="6" cy="6" r="3.8" {...stroke} />
    <path d="M8.9 8.9l3 3" {...stroke} />
  </svg>
);

/** The fold arrow of a workspace, drawn pointing right and turned by its state. */
export const ChevronRight = () => (
  <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
    <path d="M3.5 2l3 3-3 3" {...stroke} />
  </svg>
);

/** The e-mail accounts for the AI: an envelope, in the round buttons' size. */
export const Mail = () => (
  <svg width="15" height="15" viewBox="0 0 14 14" aria-hidden="true" class="icon-glyph">
    <rect x="1.5" y="3" width="11" height="8" rx="1.3" {...stroke} />
    <path d="M2 3.8l5 3.7 5-3.7" {...stroke} />
  </svg>
);

/** The passwords for the AI: a key, in the round buttons' size. */
export const Key = () => (
  <svg width="15" height="15" viewBox="0 0 14 14" aria-hidden="true" class="icon-glyph">
    <circle cx="4.5" cy="9.5" r="2.6" {...stroke} />
    <path d="M6.4 7.6l5.1-5.1M9.6 4.4l1.4 1.4M10.9 3.1l1.2 1.2" {...stroke} />
  </svg>
);
