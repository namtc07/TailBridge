import { useState } from "react";
import {
  Activity,
  ChevronDown,
  ChevronUp,
  Cpu,
  HardDrive,
  Laptop,
  Monitor,
  Power,
  Radar,
  Server,
  Smartphone,
  Upload,
} from "lucide-react";
import type { NodeInfo, NodeStats, ServiceCheck, ServiceCheckResult } from "../types/ipc";
import { DropZone } from "./DropZone";
import { ServiceChecksBar } from "./ServiceChecksBar";

interface NodeCardProps {
  node: NodeInfo;
  stats?: NodeStats;
  statsLoading: boolean;
  checkResults: Record<string, ServiceCheckResult>;
  checkingServices: boolean;
  demoMode: boolean;
  onScan: (node: NodeInfo) => void;
  onFetchStats: (nodeId: string) => void;
  onCheckServices: (nodeId: string) => void;
  onSaveCheck: (check: ServiceCheck) => Promise<void>;
  onDeleteCheck: (checkId: string) => Promise<void>;
  onToggleMockOnline: (nodeId: string) => void;
  onNotify: (msg: string, tone?: "ok" | "err") => void;
}

function OsIcon({ os, isTermux }: { os: string; isTermux: boolean }) {
  const lower = os.toLowerCase();
  if (isTermux || lower.includes("android")) return <Smartphone className="w-4 h-4 text-emerald-300" />;
  if (lower.includes("mac") || lower.includes("darwin")) return <Laptop className="w-4 h-4 text-sky-300" />;
  if (lower.includes("win")) return <Monitor className="w-4 h-4 text-indigo-300" />;
  return <Server className="w-4 h-4 text-cyan-300" />;
}

export function NodeCard({
  node,
  stats,
  statsLoading,
  checkResults,
  checkingServices,
  demoMode,
  onScan,
  onFetchStats,
  onCheckServices,
  onSaveCheck,
  onDeleteCheck,
  onToggleMockOnline,
  onNotify,
}: NodeCardProps) {
  const [expanded, setExpanded] = useState(node.config.pinned);
  const { peer, config } = node;
  const host = peer.ipv4 || peer.dnsName || peer.hostname;

  const ramPct =
    stats?.ramUsedMb && stats?.ramTotalMb
      ? Math.round((stats.ramUsedMb / stats.ramTotalMb) * 100)
      : null;
  const diskPct =
    stats?.diskUsedGb !== null &&
    stats?.diskUsedGb !== undefined &&
    stats?.diskTotalGb
      ? Math.round((stats.diskUsedGb / stats.diskTotalGb) * 100)
      : null;

  const okCount = node.checks.filter((c) => checkResults[c.id]?.ok).length;
  const checkedCount = node.checks.filter((c) => Boolean(checkResults[c.id])).length;

  return (
    <div className="glass-card rounded-xl p-3">
      <div className="flex items-start justify-between gap-2">
        <div className="flex items-start gap-2.5 min-w-0">
          <div className="mt-0.5 w-8 h-8 rounded-lg bg-slate-900/90 border border-slate-700/60 flex items-center justify-center shrink-0">
            <OsIcon os={peer.os} isTermux={config.isTermux} />
          </div>
          <div className="min-w-0">
            <div className="flex items-center gap-1.5 flex-wrap">
              <span
                className={`w-2 h-2 rounded-full shrink-0 ${
                  peer.online
                    ? "bg-emerald-400 shadow-[0_0_8px_rgba(52,211,153,0.75)]"
                    : "bg-slate-600"
                }`}
              />
              <h3 className="text-sm font-semibold text-slate-100 truncate">{node.displayName}</h3>
              {config.isTermux && (
                <span className="px-1.5 py-0.2 rounded text-[9px] font-mono bg-emerald-500/15 text-emerald-300 border border-emerald-500/30">
                  TERMUX
                </span>
              )}
              {node.activeTunnelCount > 0 && (
                <span className="px-1.5 py-0.2 rounded text-[9px] font-mono bg-cyan-500/15 text-cyan-300 border border-cyan-500/30 tabular-nums">
                  {node.activeTunnelCount} tunnel
                </span>
              )}
            </div>
            <div className="mt-0.5 flex items-center gap-2 text-[11px] text-slate-400 font-mono tabular-nums flex-wrap">
              <span>{peer.ipv4 || peer.ipv6 || "no-ip"}</span>
              {peer.online && node.latencyMs !== null && (
                <span className="text-emerald-300/90">{node.latencyMs}ms</span>
              )}
              {!peer.online && <span className="text-rose-300/80">offline</span>}
              {config.sshPort !== 22 && <span className="text-amber-300/90">:{config.sshPort}</span>}
              {checkedCount > 0 && (
                <span className="text-slate-300">
                  {okCount}/{node.checks.length} OK
                </span>
              )}
            </div>
          </div>
        </div>

        <div className="flex items-center gap-1 shrink-0">
          {demoMode && (
            <button
              type="button"
              onClick={() => onToggleMockOnline(peer.id)}
              className="p-1.5 rounded-lg text-slate-400 hover:text-amber-300 hover:bg-slate-800/80 transition cursor-pointer"
              title="Chuyển Online/Offline (Demo Mode)"
            >
              <Power className="w-3.5 h-3.5" />
            </button>
          )}
          <button
            type="button"
            disabled={!peer.online}
            onClick={() => onScan(node)}
            className="inline-flex items-center gap-1 px-2 py-1 rounded-lg text-[11px] font-medium bg-cyan-500/15 text-cyan-200 border border-cyan-400/35 hover:bg-cyan-500/25 transition cursor-pointer disabled:opacity-35 disabled:cursor-not-allowed"
            title="Quét cổng đang listen trên node"
          >
            <Radar className="w-3.5 h-3.5" />
            Scan
          </button>
        </div>
      </div>

      {/* Quick mini health dots even when collapsed */}
      {!expanded && node.checks.length > 0 && (
        <div className="mt-2 flex items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 flex-wrap">
            {node.checks.map((chk) => {
              const res = checkResults[chk.id];
              return (
                <span
                  key={chk.id}
                  className="inline-flex items-center gap-1 text-[10px] text-slate-400"
                  title={`${chk.label} (:${chk.port})`}
                >
                  <span
                    className={`w-1.5 h-1.5 rounded-full ${
                      !res ? "bg-slate-500" : res.ok ? "bg-emerald-400" : "bg-rose-400"
                    }`}
                  />
                  {chk.label}
                </span>
              );
            })}
          </div>
          <button
            type="button"
            onClick={() => setExpanded(true)}
            className="inline-flex items-center gap-0.5 text-[10px] text-slate-400 hover:text-cyan-300 cursor-pointer"
          >
            Mở
            <ChevronDown className="w-3 h-3" />
          </button>
        </div>
      )}

      {/* Action row */}
      <div className="mt-2.5 flex items-center justify-between gap-1.5">
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            disabled={!peer.online || statsLoading}
            onClick={() => {
              setExpanded(true);
              onFetchStats(peer.id);
            }}
            className="inline-flex items-center gap-1 px-2 py-1 rounded-md text-[11px] bg-slate-800/70 text-slate-300 hover:text-slate-100 hover:bg-slate-700/70 transition cursor-pointer disabled:opacity-40"
          >
            <Activity className={`w-3 h-3 ${statsLoading ? "animate-pulse text-cyan-300" : ""}`} />
            Stats
          </button>
          <button
            type="button"
            onClick={() => setExpanded((v) => !v)}
            className="inline-flex items-center gap-1 px-2 py-1 rounded-md text-[11px] bg-slate-800/70 text-slate-300 hover:text-slate-100 hover:bg-slate-700/70 transition cursor-pointer"
          >
            <Upload className="w-3 h-3" />
            Drop
          </button>
        </div>

        <button
          type="button"
          onClick={() => setExpanded((v) => !v)}
          className="p-1 rounded text-slate-400 hover:text-slate-200 hover:bg-slate-800/70 transition cursor-pointer"
          title={expanded ? "Thu gọn" : "Mở rộng"}
        >
          {expanded ? <ChevronUp className="w-3.5 h-3.5" /> : <ChevronDown className="w-3.5 h-3.5" />}
        </button>
      </div>

      {expanded && (
        <div className="mt-2.5">
          {stats && (
            <div className="mb-2.5 p-2.5 rounded-lg bg-slate-900/75 border border-slate-700/45 space-y-1.5 text-[11px]">
              <div className="flex items-center justify-between text-slate-400">
                <span className="truncate">{stats.uptime || "Đã lấy thông số"}</span>
                {stats.loadAvg && (
                  <span className="font-mono tabular-nums text-slate-300 shrink-0">
                    load {stats.loadAvg}
                  </span>
                )}
              </div>
              <div className="grid grid-cols-2 gap-2">
                <div>
                  <div className="flex items-center justify-between text-[10px] text-slate-400 mb-0.5">
                    <span className="inline-flex items-center gap-1">
                      <Cpu className="w-3 h-3" /> RAM
                    </span>
                    <span className="tabular-nums font-mono text-slate-200">
                      {stats.ramUsedMb && stats.ramTotalMb
                        ? `${(stats.ramUsedMb / 1024).toFixed(1)}/${(stats.ramTotalMb / 1024).toFixed(0)}G`
                        : "—"}
                    </span>
                  </div>
                  <div className="h-1.5 rounded-full bg-slate-800 overflow-hidden">
                    <div
                      className="h-full bg-cyan-400/90"
                      style={{ width: `${ramPct ?? 0}%` }}
                    />
                  </div>
                </div>
                <div>
                  <div className="flex items-center justify-between text-[10px] text-slate-400 mb-0.5">
                    <span className="inline-flex items-center gap-1 truncate">
                      <HardDrive className="w-3 h-3 shrink-0" /> {stats.diskMount}
                    </span>
                    <span className="tabular-nums font-mono text-slate-200">
                      {stats.diskUsedGb !== null && stats.diskTotalGb !== null
                        ? `${stats.diskUsedGb}/${stats.diskTotalGb}G`
                        : "—"}
                    </span>
                  </div>
                  <div className="h-1.5 rounded-full bg-slate-800 overflow-hidden">
                    <div
                      className="h-full bg-emerald-400/90"
                      style={{ width: `${diskPct ?? 0}%` }}
                    />
                  </div>
                </div>
              </div>
              {stats.gpuName && (
                <div className="pt-1 border-t border-slate-800 flex items-center justify-between text-[10px]">
                  <span className="text-violet-300 truncate">{stats.gpuName}</span>
                  <span className="font-mono tabular-nums text-slate-200 shrink-0">
                    {stats.gpuUtilPct ?? 0}% • {stats.gpuMemUsedMb ?? 0}/{stats.gpuMemTotalMb ?? 0}MB
                  </span>
                </div>
              )}
            </div>
          )}

          <DropZone
            nodeId={peer.id}
            nodeName={node.displayName}
            remoteDir={config.remoteDir}
            online={peer.online}
            onNotify={onNotify}
          />

          <ServiceChecksBar
            nodeId={peer.id}
            nodeHost={host}
            checks={node.checks}
            results={checkResults}
            checking={checkingServices}
            onRefresh={() => onCheckServices(peer.id)}
            onSave={onSaveCheck}
            onDelete={onDeleteCheck}
          />
        </div>
      )}
    </div>
  );
}
