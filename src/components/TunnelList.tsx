import { useState } from "react";
import {
  ArrowRight,
  Copy,
  ExternalLink,
  Plus,
  Trash2,
  Waypoints,
} from "lucide-react";
import type {
  NodeInfo,
  SaveTunnelRequest,
  ServiceCategory,
  TunnelStatus,
} from "../types/ipc";

interface TunnelListProps {
  tunnels: TunnelStatus[];
  nodes: NodeInfo[];
  onToggle: (tunnel: TunnelStatus) => Promise<void>;
  onSave: (req: SaveTunnelRequest) => Promise<void>;
  onDelete: (tunnelId: string) => Promise<void>;
  onOpenUrl: (url: string) => void;
  onNotify: (msg: string, tone?: "ok" | "err") => void;
}

export function TunnelList({
  tunnels,
  nodes,
  onToggle,
  onSave,
  onDelete,
  onOpenUrl,
  onNotify,
}: TunnelListProps) {
  const [adding, setAdding] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [nodeId, setNodeId] = useState(nodes[0]?.peer.id ?? "");
  const [label, setLabel] = useState("");
  const [remoteHost, setRemoteHost] = useState("127.0.0.1");
  const [remotePort, setRemotePort] = useState("5432");
  const [localPort, setLocalPort] = useState("");
  const [category, setCategory] = useState<ServiceCategory>("tcp_db");

  const nodeName = (id: string) =>
    nodes.find((n) => n.peer.id === id)?.displayName ?? id;

  async function handleToggle(t: TunnelStatus) {
    setBusyId(t.config.id);
    try {
      await onToggle(t);
    } finally {
      setBusyId(null);
    }
  }

  async function handleCreate(e: React.FormEvent) {
    e.preventDefault();
    const rPort = Number(remotePort);
    const lPort = localPort.trim() ? Number(localPort) : null;
    if (!nodeId || !label.trim() || !rPort || rPort < 1 || rPort > 65535) return;
    await onSave({
      nodeId,
      label: label.trim(),
      remoteHost: remoteHost.trim() || "127.0.0.1",
      remotePort: rPort,
      localPort: lPort,
      category,
      autoStart: false,
    });
    setLabel("");
    setLocalPort("");
    setAdding(false);
  }

  async function copyUrl(url: string) {
    try {
      await navigator.clipboard.writeText(url);
      onNotify(`Đã copy ${url}`, "ok");
    } catch {
      onNotify("Không copy được clipboard.", "err");
    }
  }

  return (
    <div className="space-y-2.5">
      <div className="flex items-center justify-between">
        <div className="text-xs text-slate-400 tabular-nums">
          {tunnels.filter((t) => t.active).length}/{tunnels.length} tunnel đang hoạt động
        </div>
        <button
          type="button"
          onClick={() => {
            if (!nodeId && nodes[0]) setNodeId(nodes[0].peer.id);
            setAdding((v) => !v);
          }}
          className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11px] font-medium bg-cyan-500/15 text-cyan-200 border border-cyan-400/35 hover:bg-cyan-500/25 cursor-pointer"
        >
          <Plus className="w-3.5 h-3.5" />
          Thêm Tunnel
        </button>
      </div>

      {adding && (
        <form
          onSubmit={handleCreate}
          className="glass-card rounded-xl p-3 space-y-2 border-cyan-400/30"
        >
          <div className="grid grid-cols-2 gap-2">
            <select
              value={nodeId}
              onChange={(e) => setNodeId(e.target.value)}
              className="px-2 py-1.5 rounded-lg bg-slate-950/80 border border-slate-700/70 text-xs text-slate-100 focus:outline-none focus:border-cyan-400/70"
            >
              {nodes.map((n) => (
                <option key={n.peer.id} value={n.peer.id}>
                  {n.displayName}
                </option>
              ))}
            </select>
            <select
              value={category}
              onChange={(e) => setCategory(e.target.value as ServiceCategory)}
              className="px-2 py-1.5 rounded-lg bg-slate-950/80 border border-slate-700/70 text-xs text-slate-100 focus:outline-none focus:border-cyan-400/70"
            >
              <option value="tcp_db">Database (TCP)</option>
              <option value="http">Web / HTTP</option>
              <option value="tcp_stream">TCP / RTSP</option>
            </select>
          </div>
          <input
            type="text"
            placeholder="Nhãn tunnel (vd: Postgres Prod)"
            value={label}
            onChange={(e) => setLabel(e.target.value)}
            className="w-full px-2.5 py-1.5 rounded-lg bg-slate-950/80 border border-slate-700/70 text-xs text-slate-100 focus:outline-none focus:border-cyan-400/70"
          />
          <div className="grid grid-cols-3 gap-2">
            <input
              type="text"
              placeholder="Remote host"
              value={remoteHost}
              onChange={(e) => setRemoteHost(e.target.value)}
              className="px-2 py-1.5 rounded-lg bg-slate-950/80 border border-slate-700/70 text-xs font-mono text-slate-100 focus:outline-none focus:border-cyan-400/70"
            />
            <input
              type="number"
              placeholder="Remote port"
              value={remotePort}
              onChange={(e) => setRemotePort(e.target.value)}
              className="px-2 py-1.5 rounded-lg bg-slate-950/80 border border-slate-700/70 text-xs font-mono tabular-nums text-slate-100 focus:outline-none focus:border-cyan-400/70"
            />
            <input
              type="number"
              placeholder="Local (tự chọn)"
              value={localPort}
              onChange={(e) => setLocalPort(e.target.value)}
              className="px-2 py-1.5 rounded-lg bg-slate-950/80 border border-slate-700/70 text-xs font-mono tabular-nums text-slate-100 focus:outline-none focus:border-cyan-400/70"
            />
          </div>
          <div className="flex justify-end gap-1.5">
            <button
              type="button"
              onClick={() => setAdding(false)}
              className="px-2.5 py-1 rounded text-[11px] text-slate-300 hover:bg-slate-800 cursor-pointer"
            >
              Huỷ
            </button>
            <button
              type="submit"
              className="px-3 py-1 rounded text-[11px] font-medium bg-cyan-500/25 text-cyan-100 border border-cyan-400/40 hover:bg-cyan-500/35 cursor-pointer"
            >
              Lưu Tunnel
            </button>
          </div>
        </form>
      )}

      {tunnels.length === 0 ? (
        <div className="glass-card rounded-xl p-6 text-center space-y-2">
          <Waypoints className="w-6 h-6 text-slate-500 mx-auto" />
          <p className="text-xs text-slate-300">Chưa có SSH tunnel nào.</p>
          <p className="text-[11px] text-slate-500">
            Mở tab Nodes và bấm <span className="text-cyan-300 font-medium">Scan</span> để thêm tunnel 1 chạm.
          </p>
        </div>
      ) : (
        tunnels.map((t) => (
          <div key={t.config.id} className="glass-card rounded-xl p-3 space-y-2">
            <div className="flex items-start justify-between gap-2">
              <div className="min-w-0">
                <div className="flex items-center gap-1.5">
                  <span
                    className={`w-2 h-2 rounded-full shrink-0 ${
                      t.active
                        ? "bg-emerald-400 shadow-[0_0_8px_rgba(52,211,153,0.7)]"
                        : "bg-slate-600"
                    }`}
                  />
                  <h4 className="text-xs font-semibold text-slate-100 truncate">
                    {t.config.label}
                  </h4>
                  <span className="text-[10px] text-slate-400 truncate">
                    • {nodeName(t.config.nodeId)}
                  </span>
                </div>
                <div className="mt-1 flex items-center gap-1.5 text-[11px] font-mono tabular-nums text-slate-300">
                  <span className="text-cyan-300">127.0.0.1:{t.config.localPort}</span>
                  <ArrowRight className="w-3 h-3 text-slate-500" />
                  <span>
                    {t.config.remoteHost}:{t.config.remotePort}
                  </span>
                  {t.pid && (
                    <span className="text-[10px] text-slate-500 ml-1">PID {t.pid}</span>
                  )}
                </div>
              </div>

              <button
                type="button"
                disabled={busyId === t.config.id}
                onClick={() => handleToggle(t)}
                className={`relative w-10 h-5 rounded-full transition shrink-0 cursor-pointer disabled:opacity-50 ${
                  t.active
                    ? "bg-emerald-500/80 border border-emerald-400/70"
                    : "bg-slate-800 border border-slate-600/80"
                }`}
                title={t.active ? "Tắt tunnel" : "Bật tunnel"}
              >
                <span
                  className={`absolute top-0.5 w-3.5 h-3.5 rounded-full bg-white shadow transition-transform ${
                    t.active ? "left-[21px]" : "left-0.5"
                  }`}
                />
              </button>
            </div>

            <div className="flex items-center justify-between gap-2 pt-1.5 border-t border-slate-700/40">
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => copyUrl(t.localUrl)}
                  className="inline-flex items-center gap-1 px-2 py-1 rounded text-[10px] bg-slate-800/80 text-slate-300 hover:text-cyan-200 cursor-pointer"
                >
                  <Copy className="w-3 h-3" />
                  Copy URL
                </button>
                {t.config.category === "http" && (
                  <button
                    type="button"
                    disabled={!t.active}
                    onClick={() => onOpenUrl(t.localUrl)}
                    className="inline-flex items-center gap-1 px-2 py-1 rounded text-[10px] bg-slate-800/80 text-slate-300 hover:text-sky-200 cursor-pointer disabled:opacity-40"
                  >
                    <ExternalLink className="w-3 h-3" />
                    Mở localhost
                  </button>
                )}
              </div>
              <button
                type="button"
                onClick={() => onDelete(t.config.id)}
                className="p-1 rounded text-slate-500 hover:text-rose-400 hover:bg-rose-500/10 cursor-pointer"
                title="Xoá tunnel"
              >
                <Trash2 className="w-3.5 h-3.5" />
              </button>
            </div>
          </div>
        ))
      )}
    </div>
  );
}
