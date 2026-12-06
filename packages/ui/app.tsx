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
}) {
  const drag = props.desktop ? "" : undefined;
  return (
    <aside class="sidebar" id={props.id} aria-label="Workspaces" style={{ width: props.width }} data-tauri-drag-region={drag}>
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
