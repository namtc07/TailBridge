import { useEffect, useState } from "react";
import { Save, Terminal, FlaskConical } from "lucide-react";
import type {
  AppSettings,
  BinaryOverrides,
  NodeConfig,
  NodeInfo,
} from "../types/ipc";

interface SettingsPanelProps {
  nodes: NodeInfo[];
  settings: AppSettings | null;
  isTauri: boolean;
  onSaveNode: (cfg: NodeConfig) => Promise<void>;
  onSaveSettings: (overrides: BinaryOverrides, demoMode: boolean) => Promise<void>;
}

export function SettingsPanel({
  nodes,
  settings,
  isTauri,
  onSaveNode,
  onSaveSettings,
}: SettingsPanelProps) {
  const [selectedNodeId, setSelectedNodeId] = useState(nodes[0]?.peer.id ?? "");
  const [nodeForm, setNodeForm] = useState<NodeConfig | null>(
    nodes[0]?.config ?? null,
  );
  const [overrides, setOverrides] = useState<BinaryOverrides>(
    settings?.binaryOverrides ?? {
      tailscale: null,
      ssh: null,
      rsync: null,
      scp: null,
    },
  );
  const [demoMode, setDemoMode] = useState(settings?.demoMode ?? true);
  const [savingNode, setSavingNode] = useState(false);
  const [savingGlobal, setSavingGlobal] = useState(false);

  useEffect(() => {
    const found = nodes.find((n) => n.peer.id === selectedNodeId) ?? nodes[0];
    if (found) {
      setSelectedNodeId(found.peer.id);
      setNodeForm({ ...found.config });
    }
  }, [selectedNodeId, nodes]);

  useEffect(() => {
    if (settings) {
      setOverrides({ ...settings.binaryOverrides });
      setDemoMode(settings.demoMode);
    }
  }, [settings]);

  async function handleSaveNode(e: React.FormEvent) {
    e.preventDefault();
    if (!nodeForm) return;
    setSavingNode(true);
    try {
      await onSaveNode(nodeForm);
    } finally {
      setSavingNode(false);
    }
  }

  async function handleSaveGlobal(e: React.FormEvent) {
    e.preventDefault();
    setSavingGlobal(true);
    try {
      await onSaveSettings(overrides, demoMode);
    } finally {
      setSavingGlobal(false);
    }
  }

  return (
    <div className="space-y-3">
      {/* Node configuration */}
      <form onSubmit={handleSaveNode} className="glass-card rounded-xl p-3 space-y-2.5">
        <div className="flex items-center justify-between gap-2">
          <h3 className="text-xs font-semibold text-slate-100">Cấu hình Node SSH</h3>
          <select
            aria-label="Chọn node SSH cần cấu hình"
            value={selectedNodeId}
            onChange={(e) => setSelectedNodeId(e.target.value)}
            className="px-2 py-1 rounded bg-slate-950/80 border border-slate-700/70 text-[11px] text-slate-100 focus:outline-none focus:border-cyan-400/70 max-w-[190px]"
          >
            {nodes.map((n) => (
              <option key={n.peer.id} value={n.peer.id}>
                {n.displayName}
              </option>
            ))}
          </select>
        </div>

        {nodeForm && (
          <>
            <div className="grid grid-cols-2 gap-2">
              <label className="space-y-1 text-[10px] text-slate-400">
                Alias hiển thị
                <input
                  type="text"
                  value={nodeForm.alias ?? ""}
                  onChange={(e) =>
                    setNodeForm({ ...nodeForm, alias: e.target.value || null })
                  }
                  placeholder="Tên gợi nhớ"
                  className="w-full px-2 py-1.5 rounded-lg bg-slate-950/80 border border-slate-700/70 text-xs text-slate-100 focus:outline-none focus:border-cyan-400/70"
                />
              </label>
              <label className="space-y-1 text-[10px] text-slate-400">
                SSH User
                <input
                  type="text"
                  value={nodeForm.sshUser}
                  onChange={(e) =>
                    setNodeForm({ ...nodeForm, sshUser: e.target.value })
                  }
                  className="w-full px-2 py-1.5 rounded-lg bg-slate-950/80 border border-slate-700/70 text-xs font-mono text-slate-100 focus:outline-none focus:border-cyan-400/70"
                />
              </label>
            </div>

            <div className="grid grid-cols-3 gap-2">
              <label className="space-y-1 text-[10px] text-slate-400">
                SSH Port
                <input
                  type="number"
                  value={nodeForm.sshPort}
                  onChange={(e) =>
                    setNodeForm({ ...nodeForm, sshPort: Number(e.target.value) || 22 })
                  }
                  className="w-full px-2 py-1.5 rounded-lg bg-slate-950/80 border border-slate-700/70 text-xs font-mono tabular-nums text-slate-100 focus:outline-none focus:border-cyan-400/70"
                />
              </label>
              <label className="col-span-2 space-y-1 text-[10px] text-slate-400">
                Disk Mount theo dõi
                <input
                  type="text"
                  value={nodeForm.diskMount}
                  onChange={(e) =>
                    setNodeForm({ ...nodeForm, diskMount: e.target.value })
                  }
                  className="w-full px-2 py-1.5 rounded-lg bg-slate-950/80 border border-slate-700/70 text-xs font-mono text-slate-100 focus:outline-none focus:border-cyan-400/70"
                />
              </label>
            </div>

            <label className="block space-y-1 text-[10px] text-slate-400">
              Thư mục ghim nhận file (Drop to Node)
              <input
                type="text"
                value={nodeForm.remoteDir}
                onChange={(e) =>
                  setNodeForm({ ...nodeForm, remoteDir: e.target.value })
                }
                className="w-full px-2 py-1.5 rounded-lg bg-slate-950/80 border border-slate-700/70 text-xs font-mono text-slate-100 focus:outline-none focus:border-cyan-400/70"
              />
            </label>

            <div className="flex items-center justify-between pt-1">
              <div className="flex items-center gap-3 text-[11px] text-slate-300">
                <label className="inline-flex items-center gap-1.5 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={nodeForm.enableGpu}
                    onChange={(e) =>
                      setNodeForm({ ...nodeForm, enableGpu: e.target.checked })
                    }
                    className="accent-cyan-400"
                  />
                  NVIDIA GPU
                </label>
                <label className="inline-flex items-center gap-1.5 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={nodeForm.pinned}
                    onChange={(e) =>
                      setNodeForm({ ...nodeForm, pinned: e.target.checked })
                    }
                    className="accent-cyan-400"
                  />
                  Mở sẵn thẻ
                </label>
              </div>
              <button
                type="submit"
                disabled={savingNode}
                className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11px] font-medium bg-cyan-500/20 text-cyan-200 border border-cyan-400/35 hover:bg-cyan-500/30 cursor-pointer disabled:opacity-50"
              >
                <Save className="w-3 h-3" />
                {savingNode ? "Đang lưu…" : "Lưu Node"}
              </button>
            </div>
          </>
        )}
      </form>

      {/* Binary overrides & Demo mode */}
      <form onSubmit={handleSaveGlobal} className="glass-card rounded-xl p-3 space-y-2.5">
        <div className="space-y-0.5">
          <h3 className="text-xs font-semibold text-slate-100 inline-flex items-center gap-1.5">
            <Terminal className="w-3.5 h-3.5 text-cyan-300" />
            Binary Overrides
          </h3>
          <p className="text-[10px] text-slate-500 font-mono break-all">
            {settings?.configDir}
          </p>
        </div>

        {(["tailscale", "ssh", "rsync", "scp"] as const).map((key) => (
          <label key={key} className="block space-y-0.5 text-[10px] text-slate-400">
            <div className="flex justify-between">
              <span className="uppercase font-mono">{key}</span>
              <span className="text-slate-500 truncate max-w-[230px]">
                {settings?.detectedBinaries[key] || "chưa tìm thấy"}
              </span>
            </div>
            <input
              type="text"
              placeholder={`Tự dò (${key})`}
              value={overrides[key] ?? ""}
              onChange={(e) =>
                setOverrides({ ...overrides, [key]: e.target.value || null })
              }
              className="w-full px-2 py-1 rounded-lg bg-slate-950/80 border border-slate-700/70 text-[11px] font-mono text-slate-100 focus:outline-none focus:border-cyan-400/70"
            />
          </label>
        ))}

        <div className="pt-2 border-t border-slate-700/40 flex items-center justify-between gap-2">
          <label className="inline-flex items-center gap-2 text-xs text-slate-200 cursor-pointer">
            <input
              type="checkbox"
              checked={!isTauri ? true : demoMode}
              disabled={!isTauri}
              onChange={(e) => setDemoMode(e.target.checked)}
              className="accent-amber-400"
            />
            <FlaskConical className="w-3.5 h-3.5 text-amber-300" />
            <span>Demo Mode {!isTauri ? "(tự bật trên trình duyệt)" : ""}</span>
          </label>
          <button
            type="submit"
            disabled={savingGlobal}
            className="inline-flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11px] font-medium bg-emerald-500/20 text-emerald-200 border border-emerald-400/35 hover:bg-emerald-500/30 cursor-pointer disabled:opacity-50"
          >
            <Save className="w-3 h-3" />
            Lưu cài đặt
          </button>
        </div>
      </form>

      <div className="px-3 py-2 rounded-xl bg-slate-900/50 border border-slate-800/70 text-[10px] text-slate-400 leading-relaxed">
        TailBridge hoạt động theo nguyên tắc <strong className="text-slate-200">Zero-Agent</strong>:
        không cài daemon lên máy đích, không lưu mật khẩu SSH plain text và luôn giữ nguyên kiểm tra{" "}
        <code className="font-mono text-slate-300">StrictHostKeyChecking</code>.
      </div>
    </div>
  );
}
