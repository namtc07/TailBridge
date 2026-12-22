import { useEffect, useState } from "react";
import { UploadCloud, ClipboardPaste, CheckCircle2, Copy, AlertTriangle } from "lucide-react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { ipc, isTauriRuntime, normalizeError } from "../services/ipc";
import type { TransferProgressEvent } from "../types/ipc";

interface DropZoneProps {
  nodeId: string;
  nodeName: string;
  remoteDir: string;
  online: boolean;
  onNotify: (msg: string, tone?: "ok" | "err") => void;
}

export function DropZone({ nodeId, nodeName, remoteDir, online, onNotify }: DropZoneProps) {
  const [dragging, setDragging] = useState(false);
  const [progress, setProgress] = useState<TransferProgressEvent | null>(null);
  const [lastRemotePath, setLastRemotePath] = useState<string | null>(null);
  const [clipText, setClipText] = useState("");
  const [showClipBox, setShowClipBox] = useState(false);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let active = true;

    ipc.onTransferProgress((evt) => {
      if (!active || evt.nodeId !== nodeId) return;
      setProgress(evt);
      if (evt.status === "done" && evt.remotePath) {
        setLastRemotePath(evt.remotePath);
      }
    }).then((fn) => {
      unlisten = fn;
    });

    return () => {
      active = false;
      if (unlisten) unlisten();
    };
  }, [nodeId]);

  useEffect(() => {
    if (!isTauriRuntime() || !online) return;
    let unlistenDrop: (() => void) | undefined;

    getCurrentWebview()
      .onDragDropEvent(async (event) => {
        if (event.payload.type === "over") {
          setDragging(true);
        } else if (event.payload.type === "leave") {
          setDragging(false);
        } else if (event.payload.type === "drop") {
          setDragging(false);
          const paths = event.payload.paths;
          if (paths && paths.length > 0) {
            await triggerFileSend(paths);
          }
        }
      })
      .then((fn) => {
        unlistenDrop = fn;
      })
      .catch(() => {
        // ignore outside native webview
      });

    return () => {
      if (unlistenDrop) unlistenDrop();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [nodeId, remoteDir, online]);

  async function triggerFileSend(paths: string[]) {
    if (!online) {
      onNotify(`Node ${nodeName} đang offline.`, "err");
      return;
    }
    setBusy(true);
    setProgress(null);
    try {
      const res = await ipc.sendFiles({ nodeId, paths, remoteDir });
      if (res.remotePaths[0]) {
        setLastRemotePath(res.remotePaths[0]);
      }
      onNotify(`Đã gửi ${paths.length} mục tới ${nodeName} (${res.method}).`, "ok");
    } catch (e) {
      const err = normalizeError(e);
      onNotify(err.hint ? `${err.message} — ${err.hint}` : err.message, "err");
    } finally {
      setBusy(false);
    }
  }

  async function handleHtmlDrop(e: React.DragEvent<HTMLDivElement>) {
    e.preventDefault();
    setDragging(false);
    const files = Array.from(e.dataTransfer.files);
    if (files.length === 0) return;
    // In Tauri native, onDragDropEvent handles full OS paths; in browser/mock mode we use filenames.
    const names = files.map((f) => f.name);
    await triggerFileSend(names);
  }

  async function handleFileInput(e: React.ChangeEvent<HTMLInputElement>) {
    const files = Array.from(e.target.files ?? []);
    if (files.length === 0) return;
    await triggerFileSend(files.map((f) => f.name));
    e.target.value = "";
  }

  async function handleSendClipboard(customText?: string) {
    if (!online) {
      onNotify(`Node ${nodeName} đang offline.`, "err");
      return;
    }
    setBusy(true);
    try {
      let text = customText ?? "";
      if (!text && typeof navigator !== "undefined" && navigator.clipboard?.readText) {
        try {
          text = await Promise.race<string>([
            navigator.clipboard.readText(),
            new Promise<string>((_, reject) =>
              window.setTimeout(() => reject(new Error("CLIPBOARD_TIMEOUT")), 400),
            ),
          ]);
        } catch {
          // Browser may block or hang readText without explicit paste box
        }
      }
      if (!text.trim()) {
        setShowClipBox(true);
        return;
      }
      const res = await ipc.sendClipboard({
        nodeId,
        text,
        remoteDir,
      });
      if (res.remotePaths[0]) setLastRemotePath(res.remotePaths[0]);
      setClipText("");
      setShowClipBox(false);
      onNotify(`Đã đẩy clipboard tới ${nodeName}.`, "ok");
    } catch (e) {
      const err = normalizeError(e);
      onNotify(err.message, "err");
    } finally {
      setBusy(false);
    }
  }

  async function copyRemotePath() {
    if (!lastRemotePath) return;
    try {
      await navigator.clipboard.writeText(lastRemotePath);
      onNotify("Đã copy đường dẫn đích.", "ok");
    } catch {
      onNotify("Không truy cập được clipboard.", "err");
    }
  }

  return (
    <div className="mt-2.5 space-y-2">
      <div
        onDragOver={(e) => {
          e.preventDefault();
          if (online) setDragging(true);
        }}
        onDragLeave={() => setDragging(false)}
        onDrop={handleHtmlDrop}
        className={`relative rounded-lg border border-dashed px-3 py-2.5 flex items-center justify-between gap-2 transition ${
          !online
            ? "border-slate-700/40 bg-slate-900/30 opacity-55"
            : dragging
              ? "border-cyan-400 bg-cyan-500/15"
              : "border-slate-700/70 bg-slate-900/45 hover:border-slate-500"
        }`}
      >
        <label className="flex items-center gap-2 min-w-0 cursor-pointer flex-1">
          <UploadCloud className={`w-4 h-4 shrink-0 ${dragging ? "text-cyan-300" : "text-slate-400"}`} />
          <div className="min-w-0">
            <div className="text-[11px] font-medium text-slate-200 truncate">
              {dragging ? "Thả file để gửi ngay" : "Kéo-thả hoặc chọn file / thư mục"}
            </div>
            <div className="text-[10px] text-slate-400 font-mono truncate">{remoteDir}</div>
          </div>
          <input
            type="file"
            multiple
            disabled={!online || busy}
            onChange={handleFileInput}
            className="hidden"
          />
        </label>
        <button
          type="button"
          disabled={!online || busy}
          onClick={() => handleSendClipboard()}
          className="inline-flex items-center gap-1 px-2 py-1 rounded-md text-[11px] bg-slate-800/80 border border-slate-700/60 text-slate-200 hover:border-cyan-400/50 hover:text-cyan-200 transition shrink-0 cursor-pointer disabled:opacity-40"
          title="Đẩy nhanh Clipboard thành file trên node"
        >
          <ClipboardPaste className="w-3.5 h-3.5" />
          Clip
        </button>
      </div>

      {showClipBox && (
        <div className="p-2 rounded-lg bg-slate-900/85 border border-slate-700/60 space-y-1.5">
          <textarea
            rows={2}
            value={clipText}
            onChange={(e) => setClipText(e.target.value)}
            placeholder="Dán nội dung text cần gửi nhanh tới node…"
            className="w-full px-2 py-1.5 rounded bg-slate-950/80 border border-slate-700/70 text-xs text-slate-100 focus:outline-none focus:border-cyan-400/70 resize-none"
          />
          <div className="flex justify-end gap-1.5">
            <button
              type="button"
              onClick={() => setShowClipBox(false)}
              className="px-2 py-1 text-[11px] text-slate-400 hover:text-slate-200 cursor-pointer"
            >
              Đóng
            </button>
            <button
              type="button"
              disabled={!clipText.trim() || busy}
              onClick={() => handleSendClipboard(clipText)}
              className="px-2.5 py-1 rounded text-[11px] font-medium bg-cyan-500/20 text-cyan-200 border border-cyan-400/40 hover:bg-cyan-500/30 cursor-pointer disabled:opacity-40"
            >
              Gửi text
            </button>
          </div>
        </div>
      )}

      {progress && (
        <div className="px-2.5 py-1.5 rounded-lg bg-slate-900/80 border border-slate-700/50 space-y-1">
          <div className="flex items-center justify-between text-[11px] gap-2">
            <span className="truncate text-slate-200 flex items-center gap-1">
              {progress.status === "done" ? (
                <CheckCircle2 className="w-3.5 h-3.5 text-emerald-400 shrink-0" />
              ) : progress.status === "error" ? (
                <AlertTriangle className="w-3.5 h-3.5 text-rose-400 shrink-0" />
              ) : null}
              <span className="truncate">{progress.fileName}</span>
              <span className="text-[10px] text-slate-500 uppercase">{progress.method}</span>
            </span>
            <span className="tabular-nums font-mono text-cyan-300 shrink-0">
              {progress.percent}%
            </span>
          </div>
          <div className="h-1 rounded-full bg-slate-800 overflow-hidden">
            <div
              className={`h-full transition-all duration-200 ${
                progress.status === "error"
                  ? "bg-rose-400"
                  : progress.status === "done"
                    ? "bg-emerald-400"
                    : "bg-cyan-400"
              }`}
              style={{ width: `${progress.percent}%` }}
            />
          </div>
          {lastRemotePath && progress.status === "done" && (
            <button
              type="button"
              onClick={copyRemotePath}
              className="inline-flex items-center gap-1 text-[10px] text-slate-400 hover:text-cyan-300 cursor-pointer truncate max-w-full"
            >
              <Copy className="w-3 h-3 shrink-0" />
              <span className="truncate font-mono">{lastRemotePath}</span>
            </button>
          )}
        </div>
      )}
    </div>
  );
}
