import { useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  ExternalLink,
  Plus,
  Radar,
  ShieldCheck,
  X,
} from "lucide-react";
import type {
  DiscoveredService,
  NodeInfo,
  ScanResult,
} from "../types/ipc";

interface PortScanModalProps {
  node: NodeInfo;
  result: ScanResult | null;
  loading: boolean;
  error: string | null;
  hint?: string | null;
  onClose: () => void;
  onRescan: () => void;
  onCreateTunnel: (svc: DiscoveredService) => Promise<void>;
  onCreateCheck: (svc: DiscoveredService) => Promise<void>;
  onOpenUrl: (url: string) => void;
}

function diffBadge(status: DiscoveredService["diffStatus"]) {
  switch (status) {
    case "new":
      return (
        <span className="px-1.5 py-0.5 rounded text-[9px] font-medium bg-amber-500/20 text-amber-300 border border-amber-400/35">
          Mới
        </span>
      );
    case "configured":
      return (
        <span className="px-1.5 py-0.5 rounded text-[9px] font-medium bg-emerald-500/20 text-emerald-300 border border-emerald-400/35">
          Đã có Tunnel
        </span>
      );
    case "gone":
      return (
        <span className="px-1.5 py-0.5 rounded text-[9px] font-medium bg-rose-500/20 text-rose-300 border border-rose-400/35">
          Port đã tắt
        </span>
      );
    default:
      return null;
  }
}

function ServiceRow({
  svc,
  onCreateTunnel,
  onCreateCheck,
  onOpenUrl,
}: {
  svc: DiscoveredService;
  onCreateTunnel: (svc: DiscoveredService) => Promise<void>;
  onCreateCheck: (svc: DiscoveredService) => Promise<void>;
  onOpenUrl: (url: string) => void;
}) {
  const [busy, setBusy] = useState(false);

  async function addTunnel() {
    setBusy(true);
    try {
      await onCreateTunnel(svc);
    } finally {
      setBusy(false);
    }
  }

  return (
    <div
      className={`p-2.5 rounded-lg border transition ${
        svc.diffStatus === "gone"
          ? "bg-slate-900/30 border-rose-500/20 opacity-65"
          : "bg-slate-900/75 border-slate-700/50 hover:border-cyan-400/30"
      }`}
    >
      <div className="flex items-start justify-between gap-2">
        <div className="min-w-0">
          <div className="flex items-center gap-1.5 flex-wrap">
            <span className="text-xs font-semibold text-slate-100 truncate">{svc.label}</span>
            <span className="font-mono text-[11px] text-cyan-300 tabular-nums">:{svc.port}</span>
            {diffBadge(svc.diffStatus)}
            {svc.containerName && (
              <span className="px-1 py-0.2 rounded text-[9px] font-mono bg-sky-500/15 text-sky-300">
                docker
              </span>
            )}
            {svc.ipVersion === "v6" && (
              <span className="px-1 py-0.2 rounded text-[9px] font-mono bg-violet-500/15 text-violet-300">
                IPv6
              </span>
            )}
          </div>
          <div className="mt-0.5 text-[10px] font-mono text-slate-400 truncate tabular-nums">
            {svc.bindAddress}:{svc.port}
            {svc.processName ? ` • ${svc.processName}` : ""}
            {svc.containerImage ? ` • ${svc.containerImage}` : ""}
          </div>
          {svc.diffStatus !== "gone" && (
            <div className="mt-0.5 text-[10px] text-slate-500 font-mono tabular-nums">
              Gợi ý local: 127.0.0.1:{svc.suggestedLocalPort} → {svc.tunnelTargetHost}:{svc.port}
            </div>
          )}
        </div>
      </div>

      {svc.diffStatus !== "gone" && (
        <div className="mt-2 flex items-center gap-1.5 flex-wrap">
          <button
            type="button"
            disabled={busy || svc.diffStatus === "configured"}
            onClick={addTunnel}
            className="inline-flex items-center gap-1 px-2 py-1 rounded text-[10px] font-medium bg-cyan-500/20 text-cyan-200 border border-cyan-400/35 hover:bg-cyan-500/30 transition cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed"
          >
            {svc.diffStatus === "configured" ? (
              <>
                <CheckCircle2 className="w-3 h-3" /> Đã cấu hình
              </>
            ) : (
              <>
                <Plus className="w-3 h-3" /> Tunnel
              </>
            )}
          </button>
          <button
            type="button"
            onClick={() => onCreateCheck(svc)}
            className="inline-flex items-center gap-1 px-2 py-1 rounded text-[10px] bg-slate-800/80 text-slate-200 border border-slate-700/60 hover:border-emerald-400/40 hover:text-emerald-200 transition cursor-pointer"
          >
            <ShieldCheck className="w-3 h-3" /> Check
          </button>
          {svc.openUrl && svc.exposure === "direct" && (
            <button
              type="button"
              onClick={() => onOpenUrl(svc.openUrl!)}
              className="inline-flex items-center gap-1 px-2 py-1 rounded text-[10px] bg-slate-800/80 text-slate-200 border border-slate-700/60 hover:border-sky-400/40 hover:text-sky-200 transition cursor-pointer"
            >
              <ExternalLink className="w-3 h-3" /> Mở URL
            </button>
          )}
        </div>
      )}
    </div>
  );
}

export function PortScanModal({
  node,
  result,
  loading,
  error,
  hint,
  onClose,
  onRescan,
  onCreateTunnel,
  onCreateCheck,
  onOpenUrl,
}: PortScanModalProps) {
  const [showNoise, setShowNoise] = useState(false);
  const [modalNotice, setModalNotice] = useState<string | null>(null);

  async function handleAddTunnelWithNotice(svc: DiscoveredService) {
    await onCreateTunnel(svc);
    setModalNotice(`Đã thêm tunnel ${svc.label} (127.0.0.1:${svc.suggestedLocalPort}).`);
    window.setTimeout(() => setModalNotice(null), 2800);
  }

  const services = result?.services ?? [];
  const recommended = services.filter(
    (s) => s.exposure === "loopback" && (showNoise || !s.isNoise),
  );
  const direct = services.filter(
    (s) => s.exposure === "direct" && (showNoise || !s.isNoise),
  );
  const systemAndNoise = services.filter(
    (s) => s.exposure === "system" || (showNoise && s.isNoise),
  );
  const hiddenNoiseCount = services.filter((s) => s.isNoise).length;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/75 backdrop-blur-sm p-3"
      role="dialog"
      aria-modal="true"
      aria-label={`Port Scan ${node.displayName}`}
    >
      <div className="glass-panel w-full max-w-[440px] max-h-[86vh] rounded-2xl flex flex-col shadow-2xl overflow-hidden">
        <div className="px-4 py-3 border-b border-slate-700/50 flex items-center justify-between gap-2">
          <div className="min-w-0">
            <div className="flex items-center gap-1.5">
              <Radar className="w-4 h-4 text-cyan-300 shrink-0" />
              <h2 className="text-sm font-semibold text-slate-100 truncate">
                Port Scan • {node.displayName}
              </h2>
            </div>
            {result && (
              <p className="text-[10px] text-slate-400 font-mono mt-0.5 truncate">
                {result.detectedOs} • nguồn: {result.source}
              </p>
            )}
          </div>
          <div className="flex items-center gap-1 shrink-0">
            <button
              type="button"
              disabled={loading}
              onClick={onRescan}
              className="px-2 py-1 rounded-lg text-[11px] bg-slate-800/80 text-slate-200 border border-slate-700/60 hover:border-cyan-400/40 cursor-pointer disabled:opacity-50"
            >
              {loading ? "Đang quét…" : "Quét lại"}
            </button>
            <button
              type="button"
              onClick={onClose}
              aria-label="Đóng Port Scan"
              className="p-1.5 rounded-lg text-slate-400 hover:text-slate-100 hover:bg-slate-800 cursor-pointer"
            >
              <X className="w-4 h-4" />
            </button>
          </div>
        </div>

        <div className="p-4 overflow-y-auto custom-scroll space-y-4 flex-1">
          {modalNotice && (
            <div className="px-3 py-2 rounded-lg bg-emerald-500/15 border border-emerald-400/35 text-[11px] text-emerald-200">
              {modalNotice}
            </div>
          )}
          {loading && (
            <div className="py-12 text-center space-y-2">
              <Radar className="w-7 h-7 text-cyan-300 animate-spin mx-auto" />
              <p className="text-xs text-slate-300">
                Đang chạy lệnh SSH 1-shot để dò cổng đang listen…
              </p>
            </div>
          )}

          {!loading && error && (
            <div className="p-3 rounded-xl bg-rose-500/10 border border-rose-500/35 text-xs text-rose-200 space-y-1">
              <div className="flex items-center gap-1.5 font-semibold">
                <AlertTriangle className="w-4 h-4 shrink-0" />
                <span>Không quét được cổng</span>
              </div>
              <p>{error}</p>
              {hint && <p className="text-[11px] text-rose-300/85">{hint}</p>}
            </div>
          )}

          {!loading && !error && result && (
            <>
              {result.warnings.map((w, i) => (
                <div
                  key={i}
                  className="p-2.5 rounded-lg bg-amber-500/10 border border-amber-400/30 text-[11px] text-amber-200 flex items-start gap-2"
                >
                  <AlertTriangle className="w-3.5 h-3.5 mt-0.5 shrink-0" />
                  <span>{w}</span>
                </div>
              ))}

              <div className="flex items-center justify-between text-[11px]">
                <span className="text-slate-400 tabular-nums">
                  Tìm thấy {services.length} mục
                </span>
                <label className="inline-flex items-center gap-1.5 text-slate-300 cursor-pointer select-none">
                  <input
                    type="checkbox"
                    checked={showNoise}
                    onChange={(e) => setShowNoise(e.target.checked)}
                    className="accent-cyan-400"
                  />
                  Hiện cổng tạm {hiddenNoiseCount > 0 ? `(${hiddenNoiseCount})` : ""}
                </label>
              </div>

              {/* Group 1: Recommended Tunnel */}
              <section className="space-y-1.5">
                <h3 className="text-[11px] font-semibold uppercase tracking-wider text-cyan-300">
                  Nên tạo Tunnel ({recommended.length})
                </h3>
                {recommended.length === 0 ? (
                  <p className="text-[11px] text-slate-500 italic">Không có cổng loopback nào.</p>
                ) : (
                  recommended.map((svc) => (
                    <ServiceRow
                      key={svc.key}
                      svc={svc}
                      onCreateTunnel={handleAddTunnelWithNotice}
                      onCreateCheck={onCreateCheck}
                      onOpenUrl={onOpenUrl}
                    />
                  ))
                )}
              </section>

              {/* Group 2: Directly reachable */}
              <section className="space-y-1.5">
                <h3 className="text-[11px] font-semibold uppercase tracking-wider text-emerald-300">
                  Đang mở trên mạng ({direct.length})
                </h3>
                {direct.length === 0 ? (
                  <p className="text-[11px] text-slate-500 italic">Không có cổng public nào.</p>
                ) : (
                  direct.map((svc) => (
                    <ServiceRow
                      key={svc.key}
                      svc={svc}
                      onCreateTunnel={handleAddTunnelWithNotice}
                      onCreateCheck={onCreateCheck}
                      onOpenUrl={onOpenUrl}
                    />
                  ))
                )}
              </section>

              {/* Group 3: System / Ephemeral */}
              <section className="space-y-1.5">
                <h3 className="text-[11px] font-semibold uppercase tracking-wider text-slate-400">
                  Hệ thống / Cổng tạm ({systemAndNoise.length})
                </h3>
                {systemAndNoise.length === 0 ? (
                  <p className="text-[11px] text-slate-500 italic">Không có mục nào.</p>
                ) : (
                  systemAndNoise.map((svc) => (
                    <ServiceRow
                      key={svc.key}
                      svc={svc}
                      onCreateTunnel={handleAddTunnelWithNotice}
                      onCreateCheck={onCreateCheck}
                      onOpenUrl={onOpenUrl}
                    />
                  ))
                )}
              </section>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
