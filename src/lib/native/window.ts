import { getCurrentWindow } from "@tauri-apps/api/window";

export function connectWindowChrome(
  setMaximized: (maximized: boolean) => void,
  reportFailure: () => void
) {
  let currentWindow;
  try {
    currentWindow = getCurrentWindow();
  } catch {
    return null;
  }

  let connected = true;
  const refresh = async () => {
    const maximized = await currentWindow.isMaximized();
    if (connected) {
      setMaximized(maximized);
    }
  };
  const onChange = () => {
    void refresh().catch(reportFailure);
  };
  const listeners = [
    currentWindow.listen("tauri://resize", onChange),
    currentWindow.listen("tauri://focus", onChange)
  ].map((listen) => listen.catch(() => {
    reportFailure();
    return undefined;
  }));
  onChange();

  return {
    close: () => currentWindow.close().catch(reportFailure),
    minimize: () => currentWindow.minimize().catch(reportFailure),
    startDragging: () => currentWindow.startDragging().catch(reportFailure),
    async toggleMaximize() {
      try {
        await currentWindow.toggleMaximize();
        await refresh();
      } catch {
        reportFailure();
      }
    },
    disconnect() {
      connected = false;
      for (const listener of listeners) {
        void listener.then((unlisten) => unlisten?.()).catch(reportFailure);
      }
    }
  };
}
