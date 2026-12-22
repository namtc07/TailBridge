import { useCallback, useEffect, useState } from "react";
import {
  AlertTriangle,
  FlaskConical,
  RefreshCw,
  Server,
  Settings,
  Waypoints,
} from "lucide-react";
import { ipc, isDemoModeActive, isTauriRuntime, normalizeError } from "./services/ipc";
import type {
  AppSettings,
  BinaryOverrides,
  DiscoveredService,
  NodeConfig,
  NodeInfo,
  NodeStats,
  SaveTunnelRequest,
  ScanResult,
  ServiceCheck,
  ServiceCheckResult,
  TunnelStatus,
} from "./types/ipc";
import { NodeCard } from "./components/NodeCard";
import { PortScanModal } from "./components/PortScanModal";
import { TunnelList } from "./components/TunnelList";
import { SettingsPanel } from "./components/SettingsPanel";

type TabKey = "nodes" | "tunnels" | "settings";

interface Toast {
  message: string;
  tone: "ok" | "err";
}

export function App() {
  const isTauri = isTauriRuntime();
  const [tab, setTab] = useState<TabKey>("nodes");
  const [nodes, setNodes] = useState<NodeInfo[]>([]);
  const [tunnels, setTunnels] = useState<TunnelStatus[]>([]);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [statsMap, setStatsMap] = useState<Record<string, NodeStats>>({});
  const [statsLoadingId, setStatsLoadingId] = useState<string | null>(null);
  const [checkResults, setCheckResults] = useState<Record<string, ServiceCheckResult>>({});
  const [checkingServices, setCheckingServices] = useState(false);
  const [loading, setLoading] = useState(true);
  const [topError, setTopError] = useState<{ message: string; hint?: string | null } | null>(null);
  const [toast, setToast] = useState<Toast | null>(null);

  // Port Scan modal state
  const [scanNode, setScanNode] = useState<NodeInfo | null>(null);
  const [scanResult, setScanResult] = useState<ScanResult | null>(null);
  const [scanLoading, setScanLoading] = useState(false);
  const [scanError, setScanError] = useState<{ message: string; hint?: string | null } | null>(
    null,
  );

  const demoActive = !isTauri || (settings?.demoMode ?? isDemoModeActive());

  const notify = useCallback((message: string, tone: "ok" | "err" = "ok") => {
    setToast({ message, tone });
    window.setTimeout(() => {
      setToast((prev) => (prev?.message === message ? null : prev));
    }, 3600);
  }, []);

  const refreshAll = useCallback(async () => {
    setLoading(true);
    setTopError(null);
    try {
      const [nodeList, tunnelList, appSettings] = await Promise.all([
        ipc.listNodes(),
        ipc.listTunnels(),
        ipc.getAppSettings(),
      ]);
      setNodes(nodeList);
      setTunnels(tunnelList);
      setSettings(appSettings);
      // Run health checks in background
      ipc
        .checkServices(null)
        .then((results) => {
          const map: Record<string, ServiceCheckResult> = {};
          results.forEach((r) => {
            map[r.id] = r;
          });
          setCheckResults(map);
        })
        .catch(() => {});
    } catch (e) {
      const err = normalizeError(e);
      setTopError({ message: err.message, hint: err.hint });
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    refreshAll();
  }, [refreshAll]);

  async function handleFetchStats(nodeId: string) {
    setStatsLoadingId(nodeId);
    try {
      const stats = await ipc.getNodeStats(nodeId);
      setStatsMap((prev) => ({ ...prev, [nodeId]: stats }));
    } catch (e) {
      const err = normalizeError(e);
      notify(err.hint ? `${err.message} (${err.hint})` : err.message, "err");
    } finally {
      setStatsLoadingId(null);
    }
  }

  async function handleCheckServices(nodeId?: string) {
    setCheckingServices(true);
    try {
      const results = await ipc.checkServices(nodeId ?? null);
      setCheckResults((prev) => {
        const next = { ...prev };
        results.forEach((r) => {
          next[r.id] = r;
        });
        return next;
      });
    } catch (e) {
      notify(normalizeError(e).message, "err");
    } finally {
      setCheckingServices(false);
    }
  }

  async function handleSaveCheck(check: ServiceCheck) {
    try {
      await ipc.saveServiceCheck(check);
      await refreshAll();
      notify(`Đã lưu health check ${check.label}.`, "ok");
    } catch (e) {
      notify(normalizeError(e).message, "err");
    }
  }

  async function handleDeleteCheck(checkId: string) {
    try {
      await ipc.deleteServiceCheck(checkId);
      await refreshAll();
      notify("Đã xoá health check.", "ok");
    } catch (e) {
      notify(normalizeError(e).message, "err");
    }
  }

  async function runPortScan(node: NodeInfo) {
    setScanNode(node);
    setScanLoading(true);
    setScanError(null);
    try {
      const res = await ipc.scanPorts(node.peer.id);
      setScanResult(res);
    } catch (e) {
      const err = normalizeError(e);
      setScanError({ message: err.message, hint: err.hint });
      setScanResult(null);
    } finally {
      setScanLoading(false);
    }
  }

  async function handleCreateTunnelFromScan(svc: DiscoveredService) {
    if (!scanNode) return;
    try {
      await ipc.saveTunnel({
        nodeId: scanNode.peer.id,
        label: svc.label,
        localPort: svc.suggestedLocalPort,
        remoteHost: svc.tunnelTargetHost,
        remotePort: svc.port,
        category: svc.category,
        autoStart: false,
      });
      const updated = await ipc.listTunnels();
      setTunnels(updated);
      setScanResult((prev) =>
        prev
          ? {
              ...prev,
              services: prev.services.map((s) =>
                s.key === svc.key ? { ...s, diffStatus: "configured" } : s,
              ),
            }
          : prev,
      );
      notify(`Đã thêm tunnel ${svc.label} (127.0.0.1:${svc.suggestedLocalPort}).`, "ok");
    } catch (e) {
      notify(normalizeError(e).message, "err");
    }
  }

  async function handleCreateCheckFromScan(svc: DiscoveredService) {
    if (!scanNode) return;
    const host = scanNode.peer.ipv4 || scanNode.peer.dnsName || scanNode.peer.hostname;
    const isHttp = svc.category === "http";
    await handleSaveCheck({
      id: "",
      nodeId: scanNode.peer.id,
      label: svc.label,
      kind: isHttp ? "http" : "tcp",
      target: isHttp ? `http://${host}:${svc.port}` : `${host}:${svc.port}`,
      port: svc.port,
      useHttps: false,
    });
  }

  async function handleToggleTunnel(t: TunnelStatus) {
    try {
      const updated = t.active
        ? await ipc.stopTunnel(t.config.id)
        : await ipc.startTunnel(t.config.id);
      setTunnels((prev) => prev.map((x) => (x.config.id === t.config.id ? updated : x)));
      const nextNodes = await ipc.listNodes();
      setNodes(nextNodes);
      notify(
        updated.active
          ? `Đã bật tunnel ${updated.config.label} (:${updated.config.localPort}).`
          : `Đã tắt tunnel ${updated.config.label}.`,
        "ok",
      );
    } catch (e) {
      const err = normalizeError(e);
      notify(err.hint ? `${err.message} — ${err.hint}` : err.message, "err");
    }
  }

  async function handleSaveTunnel(req: SaveTunnelRequest) {
    try {
      await ipc.saveTunnel(req);
      setTunnels(await ipc.listTunnels());
      notify(`Đã lưu tunnel ${req.label}.`, "ok");
    } catch (e) {
      notify(normalizeError(e).message, "err");
    }
  }

  async function handleDeleteTunnel(tunnelId: string) {
    try {
      await ipc.deleteTunnel(tunnelId);
      setTunnels(await ipc.listTunnels());
      setNodes(await ipc.listNodes());
      notify("Đã xoá tunnel.", "ok");
    } catch (e) {
      notify(normalizeError(e).message, "err");
    }
  }

  async function handleSaveNodeConfig(cfg: NodeConfig) {
    try {
      await ipc.saveNodeConfig(cfg);
      await refreshAll();
      notify(`Đã lưu cấu hình node ${cfg.alias || cfg.nodeId}.`, "ok");
    } catch (e) {
      notify(normalizeError(e).message, "err");
    }
  }

  async function handleSaveSettings(overrides: BinaryOverrides, demoMode: boolean) {
    try {
      const next = await ipc.saveAppSettings(overrides, demoMode);
      setSettings(next);
      await refreshAll();
      notify("Đã lưu cài đặt hệ thống.", "ok");
    } catch (e) {
      notify(normalizeError(e).message, "err");
    }
  }

  function handleToggleMockOnline(nodeId: string) {
    ipc.toggleMockNodeOnline(nodeId);
    refreshAll();
  }

  function handleOpenUrl(url: string) {
    ipc.openExternalUrl(url).catch((e) => notify(normalizeError(e).message, "err"));
  }

  const activeTunnelCount = tunnels.filter((t) => t.active).length;
  const onlineNodeCount = nodes.filter((n) => n.peer.online).length;

  return (
    <div
      className={`h-[100dvh] flex justify-center overflow-hidden ${
        isTauri ? "items-stretch" : "items-start sm:items-center sm:p-5"
      }`}
    >
      <div
        className={`w-full flex flex-col overflow-hidden ${
          isTauri
            ? "h-full"
            : "h-full sm:w-[460px] sm:h-[680px] glass-panel sm:rounded-2xl sm:shadow-[0_24px_80px_rgba(0,0,0,0.65)]"
        }`}
      >
        {/* Header */}
        <header className="px-4 py-3 border-b border-slate-700/45 flex items-center justify-between gap-2 shrink-0 bg-slate-950/35">
          <div className="flex items-center gap-2.5 min-w-0">
            <div className="w-7 h-7 rounded-lg bg-gradient-to-br from-cyan-400/25 to-emerald-400/25 border border-cyan-400/40 flex items-center justify-center shrink-0">
              <Waypoints className="w-4 h-4 text-cyan-300" />
            </div>
            <div className="min-w-0">
              <div className="flex items-center gap-1.5">
                <h1 className="text-sm font-bold tracking-tight text-slate-100">TailBridge</h1>
                {demoActive && (
                  <span className="inline-flex items-center gap-0.5 px-1.5 py-0.5 rounded text-[9px] font-medium bg-amber-500/15 text-amber-300 border border-amber-400/35">
                    <FlaskConical className="w-2.5 h-2.5" />
                    Demo
                  </span>
                )}
              </div>
              <p className="text-[10px] text-slate-400 font-mono tabular-nums">
                {onlineNodeCount}/{nodes.length} online • {activeTunnelCount} tunnel
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={refreshAll}
            disabled={loading}
            className="p-1.5 rounded-lg text-slate-400 hover:text-cyan-300 hover:bg-slate-800/70 transition cursor-pointer disabled:opacity-40"
            title="Làm mới danh sách node & tunnel"
          >
            <RefreshCw className={`w-4 h-4 ${loading ? "animate-spin" : ""}`} />
          </button>
        </header>

        {/* Main content */}
        <main className="flex-1 overflow-y-auto custom-scroll p-3 space-y-2.5">
          {toast && (
            <div
              className={`px-3 py-2 rounded-lg text-[11px] border ${
                toast.tone === "err"
                  ? "bg-rose-500/15 border-rose-500/35 text-rose-200"
                  : "bg-emerald-500/15 border-emerald-500/35 text-emerald-200"
              }`}
            >
              {toast.message}
            </div>
          )}

          {topError && (
            <div className="p-3 rounded-xl bg-rose-500/10 border border-rose-500/35 text-xs text-rose-200 space-y-1">
              <div className="flex items-center gap-1.5 font-semibold">
                <AlertTriangle className="w-4 h-4 shrink-0" />
                <span>Lỗi kết nối</span>
              </div>
              <p>{topError.message}</p>
              {topError.hint && <p className="text-[11px] text-rose-300/80">{topError.hint}</p>}
            </div>
          )}

          {tab === "nodes" && (
            <div className="space-y-2.5">
              {loading && nodes.length === 0 ? (
                <div className="py-12 text-center text-xs text-slate-400">
                  Đang tải danh sách node Tailscale…
                </div>
              ) : nodes.length === 0 ? (
                <div className="glass-card rounded-xl p-6 text-center text-xs text-slate-400">
                  Chưa phát hiện node Tailscale nào.
                </div>
              ) : (
                nodes.map((node) => (
                  <NodeCard
                    key={node.peer.id}
                    node={node}
                    stats={statsMap[node.peer.id]}
                    statsLoading={statsLoadingId === node.peer.id}
                    checkResults={checkResults}
                    checkingServices={checkingServices}
                    demoMode={demoActive}
                    onScan={runPortScan}
                    onFetchStats={handleFetchStats}
                    onCheckServices={handleCheckServices}
                    onSaveCheck={handleSaveCheck}
                    onDeleteCheck={handleDeleteCheck}
                    onToggleMockOnline={handleToggleMockOnline}
                    onNotify={notify}
                  />
                ))
              )}
            </div>
          )}

          {tab === "tunnels" && (
            <TunnelList
              tunnels={tunnels}
              nodes={nodes}
              onToggle={handleToggleTunnel}
              onSave={handleSaveTunnel}
              onDelete={handleDeleteTunnel}
              onOpenUrl={handleOpenUrl}
              onNotify={notify}
            />
          )}

          {tab === "settings" && (
            <SettingsPanel
              nodes={nodes}
              settings={settings}
              isTauri={isTauri}
              onSaveNode={handleSaveNodeConfig}
              onSaveSettings={handleSaveSettings}
            />
          )}
        </main>

        {/* Bottom Navigation */}
        <nav className="px-3 py-2 border-t border-slate-700/45 grid grid-cols-3 gap-1.5 shrink-0 bg-slate-950/50">
          {(
            [
              { key: "nodes", label: "Nodes", icon: Server },
              {
                key: "tunnels",
                label: activeTunnelCount > 0 ? `Tunnels (${activeTunnelCount})` : "Tunnels",
                icon: Waypoints,
              },
              { key: "settings", label: "Settings", icon: Settings },
            ] as const
          ).map(({ key, label, icon: Icon }) => {
            const active = tab === key;
            return (
              <button
                key={key}
                type="button"
                onClick={() => setTab(key)}
                className={`flex items-center justify-center gap-1.5 py-2 rounded-lg text-[11px] font-medium transition cursor-pointer ${
                  active
                    ? "bg-cyan-500/20 text-cyan-200 border border-cyan-400/35"
                    : "text-slate-400 hover:text-slate-200 hover:bg-slate-800/50 border border-transparent"
                }`}
              >
                <Icon className="w-3.5 h-3.5" />
                {label}
              </button>
            );
          })}
        </nav>
      </div>

      {scanNode && (
        <PortScanModal
          node={scanNode}
          result={scanResult}
          loading={scanLoading}
          error={scanError?.message ?? null}
          hint={scanError?.hint}
          onClose={() => setScanNode(null)}
          onRescan={() => runPortScan(scanNode)}
          onCreateTunnel={handleCreateTunnelFromScan}
          onCreateCheck={handleCreateCheckFromScan}
          onOpenUrl={handleOpenUrl}
        />
      )}
    </div>
  );
}

export default App;
