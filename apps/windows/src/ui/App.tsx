import { Frame } from "@keep/ui/app";
import { gui, isMac, isWindows } from "../store";
import { ContextMenu } from "./common";
import { FilesPanel } from "./FilesPanel";
import { Overlays } from "./Overlays";
import { Sidebar } from "./Sidebar";
import { TerminalArea } from "./TerminalArea";
import { TitleBar } from "./TitleBar";

/** The window: the sidebar the full height, the strip and the terminals beside it, the files panel at their right. */
export function App() {
  return (
    <Frame
      class={isMac.value ? "mac" : isWindows.value ? "windows" : undefined}
      sidebar={gui.value.sidebar.visible && <Sidebar />}
      header={<TitleBar />}
      terminal={<TerminalArea />}
      files={<FilesPanel />}
      overlays={<><Overlays /><ContextMenu /></>}
    />
  );
}
