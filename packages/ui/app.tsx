import type { ComponentChildren, Ref } from "preact";
import type { sidebarMode } from "./layout";
import "./app.css";

export function Frame(props: {
  class?: string;
  sidebar?: ComponentChildren;
  header: ComponentChildren;
  terminal: ComponentChildren;
  files?: ComponentChildren;
  overlays?: ComponentChildren;
  sidebarMode?: ReturnType<typeof sidebarMode>;
  drawer?: boolean;
}) {
  return (
    <div class={`app ${props.class ?? ""}`} data-sidebar={props.sidebarMode}>
      {props.sidebar}
      <div class="main" inert={props.drawer || undefined}>
        {props.header}
        <div class="work">
          <main class="terminal-area">{props.terminal}</main>
          {props.files}
        </div>
      </div>
      {props.overlays}
    </div>
  );
}

export function SidebarFrame(props: {
  header: ComponentChildren;
  children: ComponentChildren;
  footer?: ComponentChildren;
  resize?: ComponentChildren;
  width?: number;
  card?: Ref<HTMLDivElement>;
  inset?: boolean;
  moving?: boolean;
  desktop?: boolean;
  id?: string;
  /** Out of reach of the keyboard and the screen reader, while something modal is over it. */
  inert?: boolean;
}) {
  const drag = props.desktop || undefined;
  return (
    <aside class="sidebar" id={props.id} aria-label="Workspaces" style={{ width: props.width }} data-tauri-drag-region={drag}
      inert={props.inert || undefined}>
      <div class="sidebar-card" ref={props.card}>
        <div class={`sidebar-head ${props.inset ? "inset" : ""}`} data-tauri-drag-region={drag}>
          {props.header}
        </div>
        <div class={`sidebar-list ${props.moving ? "moving" : ""}`}>{props.children}</div>
        {props.footer}
      </div>
      {props.resize}
    </aside>
  );
}

export function SidebarIcon() {
  return (
    <svg width="15" height="15" viewBox="0 0 14 14" aria-hidden="true" class="icon-glyph"
      fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round">
      <rect x="1.5" y="2.5" width="11" height="9" rx="2" />
      <path d="M5.5 2.5v9" />
    </svg>
  );
}

export function SidebarDisclosure(props: {
  class: string;
  expanded: boolean;
  controls?: string;
  label: string;
  current?: boolean;
  onToggle: () => void;
  children?: ComponentChildren;
}) {
  return (
    <button type="button" class={props.class} title={props.label} aria-label={props.label}
      aria-expanded={props.expanded} aria-controls={props.controls} aria-current={props.current ? "true" : undefined}
      onClick={(e) => { e.stopPropagation(); props.onToggle(); }}>
      {props.children}
      <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true" fill="none"
        stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">
        <path d="m4 2.5 3.5 3.5L4 9.5" />
      </svg>
    </button>
  );
}
