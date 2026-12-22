import { useState } from "react";
import { Plus, Trash2, RefreshCw, Globe, Plug } from "lucide-react";
import type { ServiceCheck, ServiceCheckKind, ServiceCheckResult } from "../types/ipc";

interface ServiceChecksBarProps {
  nodeId: string;
  nodeHost: string;
  checks: ServiceCheck[];
  results: Record<string, ServiceCheckResult>;
  checking: boolean;
  onRefresh: () => void;
  onSave: (check: ServiceCheck) => Promise<void>;
  onDelete: (checkId: string) => Promise<void>;
}

export function ServiceChecksBar({
  nodeId,
  nodeHost,
  checks,
  results,
  checking,
  onRefresh,
  onSave,
  onDelete,
}: ServiceChecksBarProps) {
  const [adding, setAdding] = useState(false);
  const [label, setLabel] = useState("");
  const [kind, setKind] = useState<ServiceCheckKind>("http");
  const [port, setPort] = useState("8080");
  const [path, setPath] = useState("/health");
  const [saving, setSaving] = useState(false);

  async function handleAdd(e: React.FormEvent) {
    e.preventDefault();
    const numericPort = Number(port);
    if (!label.trim() || !numericPort || numericPort < 1 || numericPort > 65535) return;
    setSaving(true);
    try {
      const target =
        kind === "http"
          ? `http://${nodeHost}:${numericPort}${path.startsWith("/") ? path : `/${path}`}`
          : `${nodeHost}:${numericPort}`;
      await onSave({
        id: "",
        nodeId,
        label: label.trim(),
        kind,
        target,
        port: numericPort,
        useHttps: false,
      });
      setLabel("");
      setAdding(false);
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="mt-2.5 pt-2.5 border-t border-slate-700/40">
      <div className="flex items-center justify-between gap-2 mb-1.5">
        <span className="text-[11px] font-medium uppercase tracking-wider text-slate-400">
          Health Checks
        </span>
        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={onRefresh}
            disabled={checking}
            className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded text-[11px] text-slate-300 hover:text-cyan-300 hover:bg-slate-800/70 transition cursor-pointer disabled:opacity-50"
            title="Kiểm tra lại HTTP/TCP"
          >
            <RefreshCw className={`w-3 h-3 ${checking ? "animate-spin" : ""}`} />
            Kiểm tra
          </button>
          <button
            type="button"
            onClick={() => setAdding((v) => !v)}
            className="inline-flex items-center gap-0.5 px-1.5 py-0.5 rounded text-[11px] text-cyan-300 hover:bg-cyan-500/15 transition cursor-pointer"
          >
            <Plus className="w-3 h-3" />
            Thêm
          </button>
        </div>
      </div>

      {checks.length === 0 && !adding ? (
        <p className="text-[11px] text-slate-500 italic">Chưa có health check nào.</p>
      ) : (
        <div className="flex flex-wrap gap-1.5">
          {checks.map((chk) => {
            const res = results[chk.id];
            const dotClass = !res
              ? "bg-slate-500"
              : res.ok
                ? "bg-emerald-400 shadow-[0_0_6px_rgba(52,211,153,0.7)]"
                : "bg-rose-400 shadow-[0_0_6px_rgba(251,113,133,0.6)]";
            return (
              <div
                key={chk.id}
                className="group inline-flex items-center gap-1.5 px-2 py-1 rounded-md bg-slate-900/70 border border-slate-700/50 text-[11px]"
                title={
                  res
                    ? `${chk.target} • ${res.ok ? `OK${res.statusCode ? ` ${res.statusCode}` : ""}` : res.error || "Fail"}${res.latencyMs !== null ? ` • ${res.latencyMs}ms` : ""}`
                    : chk.target
                }
              >
                <span className={`w-1.5 h-1.5 rounded-full shrink-0 ${dotClass}`} />
                {chk.kind === "http" ? (
                  <Globe className="w-3 h-3 text-slate-400 shrink-0" />
                ) : (
                  <Plug className="w-3 h-3 text-slate-400 shrink-0" />
                )}
                <span className="text-slate-200 max-w-[110px] truncate">{chk.label}</span>
                <span className="text-slate-400 tabular-nums font-mono">:{chk.port}</span>
                {res?.latencyMs !== null && res?.latencyMs !== undefined && (
                  <span
                    className={`text-[10px] tabular-nums ${
                      res.ok ? "text-emerald-300/90" : "text-rose-300/90"
                    }`}
                  >
                    {res.latencyMs}ms
                  </span>
                )}
                <button
                  type="button"
                  onClick={() => onDelete(chk.id)}
                  className="opacity-60 group-hover:opacity-100 text-slate-400 hover:text-rose-400 transition ml-0.5 cursor-pointer"
                  title="Xoá health check"
                >
                  <Trash2 className="w-3 h-3" />
                </button>
              </div>
            );
          })}
        </div>
      )}

      {adding && (
        <form onSubmit={handleAdd} className="mt-2 p-2 rounded-lg bg-slate-900/80 border border-slate-700/60 space-y-2">
          <div className="grid grid-cols-3 gap-1.5">
            <input
              type="text"
              placeholder="Tên (vd: API)"
              value={label}
              onChange={(e) => setLabel(e.target.value)}
              className="col-span-2 px-2 py-1 rounded bg-slate-950/70 border border-slate-700/70 text-xs text-slate-100 focus:outline-none focus:border-cyan-400/70"
            />
            <select
              value={kind}
              onChange={(e) => setKind(e.target.value as ServiceCheckKind)}
              className="px-2 py-1 rounded bg-slate-950/70 border border-slate-700/70 text-xs text-slate-100 focus:outline-none focus:border-cyan-400/70"
            >
              <option value="http">HTTP</option>
              <option value="tcp">TCP</option>
            </select>
          </div>
          <div className="grid grid-cols-3 gap-1.5">
            <input
              type="number"
              placeholder="Port"
              value={port}
              onChange={(e) => setPort(e.target.value)}
              min={1}
              max={65535}
              className="px-2 py-1 rounded bg-slate-950/70 border border-slate-700/70 text-xs text-slate-100 tabular-nums focus:outline-none focus:border-cyan-400/70"
            />
            {kind === "http" ? (
              <input
                type="text"
                placeholder="/health"
                value={path}
                onChange={(e) => setPath(e.target.value)}
                className="col-span-2 px-2 py-1 rounded bg-slate-950/70 border border-slate-700/70 text-xs text-slate-100 focus:outline-none focus:border-cyan-400/70"
              />
            ) : (
              <div className="col-span-2 flex items-center text-[11px] text-slate-400 px-1 truncate">
                {nodeHost}:{port || "?"}
              </div>
            )}
          </div>
          <div className="flex justify-end gap-1.5">
            <button
              type="button"
              onClick={() => setAdding(false)}
              className="px-2 py-1 rounded text-[11px] text-slate-300 hover:bg-slate-800 cursor-pointer"
            >
              Huỷ
            </button>
            <button
              type="submit"
              disabled={saving}
              className="px-2.5 py-1 rounded text-[11px] font-medium bg-cyan-500/20 text-cyan-200 border border-cyan-400/40 hover:bg-cyan-500/30 cursor-pointer disabled:opacity-50"
            >
              {saving ? "Đang lưu…" : "Lưu Check"}
            </button>
          </div>
        </form>
      )}
    </div>
  );
}
