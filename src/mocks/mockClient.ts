import type {
  AppSettings,
  BinaryOverrides,
  ClipboardRequest,
  CoreError,
  DiscoveredService,
  NodeConfig,
  NodeInfo,
  NodeStats,
  SaveTunnelRequest,
  ScanResult,
  ServiceCheck,
  ServiceCheckResult,
  TransferProgressEvent,
  TransferRequest,
  TransferResult,
  TunnelStatus,
} from "../types/ipc";

type ProgressListener = (event: TransferProgressEvent) => void;

const progressListeners = new Set<ProgressListener>();

const delay = (ms: number) => new Promise((r) => setTimeout(r, ms));

let demoMode = true;
let binaryOverrides: BinaryOverrides = {
  tailscale: null,
  ssh: null,
  rsync: null,
  scp: null,
};

let nodesState: NodeInfo[] = [
  {
    peer: {
      id: "node-ubuntu",
      hostname: "ubuntu-pc",
      dnsName: "ubuntu-pc.tail8a21.ts.net",
      ipv4: "100.64.0.10",
      ipv6: "fd7a:115c:a1e0::10",
      os: "linux",
      online: true,
      isSelf: false,
      lastSeen: new Date().toISOString(),
      keyExpiry: "2027-06-01T12:00:00Z",
      relay: "sin",
      curAddr: "192.168.1.50:41641",
    },
    config: {
      nodeId: "node-ubuntu",
      alias: "Ubuntu AI Box",
      sshUser: "nam",
      sshPort: 22,
      remoteDir: "~/Downloads/TailBridge",
      diskMount: "/",
      enableGpu: true,
      pinned: true,
      isTermux: false,
    },
    displayName: "Ubuntu AI Box",
    latencyMs: 14,
    checks: [
      {
        id: "chk-ubuntu-web",
        nodeId: "node-ubuntu",
        label: "Web App",
        kind: "http",
        target: "http://100.64.0.10:3000/health",
        port: 3000,
        useHttps: false,
      },
      {
        id: "chk-ubuntu-pg",
        nodeId: "node-ubuntu",
        label: "Postgres",
        kind: "tcp",
        target: "100.64.0.10:5432",
        port: 5432,
        useHttps: false,
      },
    ],
    activeTunnelCount: 1,
  },
  {
    peer: {
      id: "node-termux",
      hostname: "home-termux",
      dnsName: "home-termux.tail8a21.ts.net",
      ipv4: "100.64.0.11",
      ipv6: "fd7a:115c:a1e0::11",
      os: "android",
      online: true,
      isSelf: false,
      lastSeen: new Date().toISOString(),
      keyExpiry: "2027-05-12T08:00:00Z",
      relay: "sin",
      curAddr: "192.168.1.68:41641",
    },
    config: {
      nodeId: "node-termux",
      alias: "Termux Edge",
      sshUser: "u0_a123",
      sshPort: 8022,
      remoteDir: "~/storage/downloads/TailBridge",
      diskMount: "/data",
      enableGpu: false,
      pinned: true,
      isTermux: true,
    },
    displayName: "Termux Edge",
    latencyMs: 28,
    checks: [
      {
        id: "chk-termux-llama",
        nodeId: "node-termux",
        label: "Llama API",
        kind: "http",
        target: "http://100.64.0.11:8080/health",
        port: 8080,
        useHttps: false,
      },
      {
        id: "chk-termux-rtsp",
        nodeId: "node-termux",
        label: "Camera RTSP",
        kind: "tcp",
        target: "100.64.0.11:8554",
        port: 8554,
        useHttps: false,
      },
    ],
    activeTunnelCount: 0,
  },
  {
    peer: {
      id: "node-mac",
      hostname: "macbook-pro",
      dnsName: "macbook-pro.tail8a21.ts.net",
      ipv4: "100.64.0.1",
      ipv6: "fd7a:115c:a1e0::1",
      os: "macOS",
      online: true,
      isSelf: true,
      lastSeen: new Date().toISOString(),
      keyExpiry: null,
      relay: "sin",
      curAddr: null,
    },
    config: {
      nodeId: "node-mac",
      alias: "MacBook Pro (máy này)",
      sshUser: "nam",
      sshPort: 22,
      remoteDir: "~/Downloads/TailBridge",
      diskMount: "/",
      enableGpu: false,
      pinned: false,
      isTermux: false,
    },
    displayName: "MacBook Pro (máy này)",
    latencyMs: 1,
    checks: [
      {
        id: "chk-mac-vite",
        nodeId: "node-mac",
        label: "Vite Dev",
        kind: "http",
        target: "http://100.64.0.1:5173",
        port: 5173,
        useHttps: false,
      },
    ],
    activeTunnelCount: 0,
  },
  {
    peer: {
      id: "node-win",
      hostname: "windows-pc",
      dnsName: "windows-pc.tail8a21.ts.net",
      ipv4: "100.64.0.20",
      ipv6: "fd7a:115c:a1e0::20",
      os: "windows",
      online: false,
      isSelf: false,
      lastSeen: new Date(Date.now() - 1000 * 60 * 95).toISOString(),
      keyExpiry: "2027-04-20T00:00:00Z",
      relay: "hkg",
      curAddr: null,
    },
    config: {
      nodeId: "node-win",
      alias: "Windows Workstation",
      sshUser: "nam",
      sshPort: 22,
      remoteDir: "C:/Users/nam/Downloads/TailBridge",
      diskMount: "C:/",
      enableGpu: true,
      pinned: false,
      isTermux: false,
    },
    displayName: "Windows Workstation",
    latencyMs: null,
    checks: [
      {
        id: "chk-win-ollama",
        nodeId: "node-win",
        label: "Ollama",
        kind: "http",
        target: "http://100.64.0.20:11434/api/tags",
        port: 11434,
        useHttps: false,
      },
    ],
    activeTunnelCount: 0,
  },
];

let tunnelsState: TunnelStatus[] = [
  {
    config: {
      id: "tun-ubuntu-pg",
      nodeId: "node-ubuntu",
      label: "postgres (Docker)",
      localPort: 15432,
      remoteHost: "127.0.0.1",
      remotePort: 5432,
      category: "tcp_db",
      autoStart: true,
    },
    active: true,
    pid: 48210,
    localUrl: "http://127.0.0.1:15432",
    error: null,
    startedAt: new Date(Date.now() - 1000 * 60 * 42).toISOString(),
  },
  {
    config: {
      id: "tun-termux-llama",
      nodeId: "node-termux",
      label: "llama-server",
      localPort: 18080,
      remoteHost: "127.0.0.1",
      remotePort: 8080,
      category: "http",
      autoStart: false,
    },
    active: false,
    pid: null,
    localUrl: "http://127.0.0.1:18080",
    error: null,
    startedAt: null,
  },
];

function buildMockScan(nodeId: string): ScanResult {
  const configuredPorts = new Set(
    tunnelsState.filter((t) => t.config.nodeId === nodeId).map((t) => t.config.remotePort),
  );
  const diffFor = (port: number, def: "new" | "unchanged" | "gone") =>
    configuredPorts.has(port) ? "configured" : def;

  let services: DiscoveredService[] = [];
  let detectedOs = "Linux";
  let isTermux = false;
  let source = "ss+docker";
  const warnings: string[] = [];

  if (nodeId === "node-ubuntu") {
    services = [
      {
        key: "127.0.0.1:5432",
        port: 5432,
        bindAddress: "127.0.0.1",
        ipVersion: "v4",
        tunnelTargetHost: "127.0.0.1",
        processName: "docker",
        containerName: "postgres",
        containerImage: "postgres:16-alpine",
        label: "postgres",
        category: "tcp_db",
        exposure: "loopback",
        isNoise: false,
        diffStatus: diffFor(5432, "unchanged"),
        suggestedLocalPort: 15432,
        openUrl: null,
      },
      {
        key: "::1:6379",
        port: 6379,
        bindAddress: "::1",
        ipVersion: "v6",
        tunnelTargetHost: "[::1]",
        processName: "redis-server",
        containerName: null,
        containerImage: null,
        label: "Redis",
        category: "tcp_db",
        exposure: "loopback",
        isNoise: false,
        diffStatus: diffFor(6379, "new"),
        suggestedLocalPort: 16379,
        openUrl: null,
      },
      {
        key: "127.0.0.1:11434",
        port: 11434,
        bindAddress: "127.0.0.1",
        ipVersion: "v4",
        tunnelTargetHost: "127.0.0.1",
        processName: "ollama",
        containerName: null,
        containerImage: null,
        label: "Ollama LLM API",
        category: "http",
        exposure: "loopback",
        isNoise: false,
        diffStatus: diffFor(11434, "new"),
        suggestedLocalPort: 11434,
        openUrl: "http://127.0.0.1:11434",
      },
      {
        key: "0.0.0.0:3000",
        port: 3000,
        bindAddress: "0.0.0.0",
        ipVersion: "v4",
        tunnelTargetHost: "127.0.0.1",
        processName: "docker",
        containerName: "web-app",
        containerImage: "ghcr.io/namtc07/web:latest",
        label: "web-app",
        category: "http",
        exposure: "direct",
        isNoise: false,
        diffStatus: diffFor(3000, "unchanged"),
        suggestedLocalPort: 13000,
        openUrl: "http://100.64.0.10:3000",
      },
      {
        key: "127.0.0.1:9000",
        port: 9000,
        bindAddress: "127.0.0.1",
        ipVersion: "v4",
        tunnelTargetHost: "127.0.0.1",
        processName: "portainer",
        containerName: null,
        containerImage: null,
        label: "Admin / Portainer",
        category: "http",
        exposure: "loopback",
        isNoise: false,
        diffStatus: "gone",
        suggestedLocalPort: 19000,
        openUrl: "http://127.0.0.1:19000",
      },
      {
        key: "0.0.0.0:22",
        port: 22,
        bindAddress: "0.0.0.0",
        ipVersion: "v4",
        tunnelTargetHost: "127.0.0.1",
        processName: "sshd",
        containerName: null,
        containerImage: null,
        label: "SSH Server",
        category: "system",
        exposure: "system",
        isNoise: false,
        diffStatus: "unchanged",
        suggestedLocalPort: 10022,
        openUrl: null,
      },
      {
        key: "127.0.0.1:49152",
        port: 49152,
        bindAddress: "127.0.0.1",
        ipVersion: "v4",
        tunnelTargetHost: "127.0.0.1",
        processName: "code-server-tmp",
        containerName: null,
        containerImage: null,
        label: "code-server-tmp",
        category: "http",
        exposure: "loopback",
        isNoise: true,
        diffStatus: "unchanged",
        suggestedLocalPort: 49152,
        openUrl: null,
      },
    ];
  } else if (nodeId === "node-termux") {
    detectedOs = "Android (Termux)";
    isTermux = true;
    source = "termux-ps-probe";
    warnings.push(
      "Termux hạn chế `ss`/`netstat` (SELinux). Đã chuyển sang fallback đọc `ps -ef` và probe TCP cục bộ.",
    );
    services = [
      {
        key: "127.0.0.1:8080",
        port: 8080,
        bindAddress: "127.0.0.1",
        ipVersion: "v4",
        tunnelTargetHost: "127.0.0.1",
        processName: "llama-server",
        containerName: null,
        containerImage: null,
        label: "Llama Server",
        category: "http",
        exposure: "loopback",
        isNoise: false,
        diffStatus: diffFor(8080, "unchanged"),
        suggestedLocalPort: 18080,
        openUrl: "http://127.0.0.1:18080",
      },
      {
        key: "0.0.0.0:8554",
        port: 8554,
        bindAddress: "0.0.0.0",
        ipVersion: "v4",
        tunnelTargetHost: "127.0.0.1",
        processName: "ffmpeg",
        containerName: null,
        containerImage: null,
        label: "RTSP Stream",
        category: "tcp_stream",
        exposure: "direct",
        isNoise: false,
        diffStatus: diffFor(8554, "new"),
        suggestedLocalPort: 18554,
        openUrl: null,
      },
      {
        key: "127.0.0.1:8022",
        port: 8022,
        bindAddress: "127.0.0.1",
        ipVersion: "v4",
        tunnelTargetHost: "127.0.0.1",
        processName: "sshd",
        containerName: null,
        containerImage: null,
        label: "SSH Server",
        category: "system",
        exposure: "system",
        isNoise: false,
        diffStatus: "unchanged",
        suggestedLocalPort: 18022,
        openUrl: null,
      },
    ];
  } else if (nodeId === "node-mac") {
    detectedOs = "Darwin";
    source = "lsof";
    services = [
      {
        key: "::1:5173",
        port: 5173,
        bindAddress: "::1",
        ipVersion: "v6",
        tunnelTargetHost: "[::1]",
        processName: "node",
        containerName: null,
        containerImage: null,
        label: "Vite Dev Server",
        category: "http",
        exposure: "loopback",
        isNoise: false,
        diffStatus: diffFor(5173, "new"),
        suggestedLocalPort: 15173,
        openUrl: "http://127.0.0.1:15173",
      },
      {
        key: "*:5000",
        port: 5000,
        bindAddress: "*",
        ipVersion: "v4",
        tunnelTargetHost: "127.0.0.1",
        processName: "ControlCenter",
        containerName: null,
        containerImage: null,
        label: "ControlCenter",
        category: "http",
        exposure: "direct",
        isNoise: false,
        diffStatus: "unchanged",
        suggestedLocalPort: 15000,
        openUrl: "http://100.64.0.1:5000",
      },
      {
        key: "127.0.0.1:5353",
        port: 5353,
        bindAddress: "127.0.0.1",
        ipVersion: "v4",
        tunnelTargetHost: "127.0.0.1",
        processName: "mDNSResponder",
        containerName: null,
        containerImage: null,
        label: "mDNS",
        category: "system",
        exposure: "system",
        isNoise: false,
        diffStatus: "unchanged",
        suggestedLocalPort: 15353,
        openUrl: null,
      },
    ];
  } else {
    detectedOs = "Windows";
    source = "netstat";
    services = [
      {
        key: "127.0.0.1:11434",
        port: 11434,
        bindAddress: "127.0.0.1",
        ipVersion: "v4",
        tunnelTargetHost: "127.0.0.1",
        processName: "pid:4420",
        containerName: null,
        containerImage: null,
        label: "Ollama LLM API",
        category: "http",
        exposure: "loopback",
        isNoise: false,
        diffStatus: diffFor(11434, "new"),
        suggestedLocalPort: 11434,
        openUrl: "http://127.0.0.1:11434",
      },
      {
        key: "0.0.0.0:3001",
        port: 3001,
        bindAddress: "0.0.0.0",
        ipVersion: "v4",
        tunnelTargetHost: "127.0.0.1",
        processName: "pid:9812",
        containerName: null,
        containerImage: null,
        label: "Dashboard / Uptime",
        category: "http",
        exposure: "direct",
        isNoise: false,
        diffStatus: "unchanged",
        suggestedLocalPort: 13001,
        openUrl: "http://100.64.0.20:3001",
      },
      {
        key: "0.0.0.0:53",
        port: 53,
        bindAddress: "0.0.0.0",
        ipVersion: "v4",
        tunnelTargetHost: "127.0.0.1",
        processName: "pid:1024",
        containerName: null,
        containerImage: null,
        label: "DNS",
        category: "system",
        exposure: "system",
        isNoise: false,
        diffStatus: "unchanged",
        suggestedLocalPort: 10053,
        openUrl: null,
      },
    ];
  }

  return {
    nodeId,
    detectedOs,
    isTermux,
    scannedAt: new Date().toISOString(),
    services,
    warnings,
    source,
  };
}

function recalcTunnelCounts() {
  nodesState = nodesState.map((n) => ({
    ...n,
    activeTunnelCount: tunnelsState.filter((t) => t.config.nodeId === n.peer.id && t.active).length,
  }));
}

export const mockClient = {
  onTransferProgress(listener: ProgressListener) {
    progressListeners.add(listener);
    return () => {
      progressListeners.delete(listener);
    };
  },

  toggleNodeOnline(nodeId: string) {
    nodesState = nodesState.map((n) =>
      n.peer.id === nodeId
        ? {
            ...n,
            peer: { ...n.peer, online: !n.peer.online },
            latencyMs: !n.peer.online ? 32 : null,
          }
        : n,
    );
    return nodesState.find((n) => n.peer.id === nodeId) ?? null;
  },

  async list_nodes(): Promise<NodeInfo[]> {
    await delay(140);
    recalcTunnelCounts();
    return JSON.parse(JSON.stringify(nodesState));
  },

  async save_node_config(config: NodeConfig): Promise<NodeConfig> {
    await delay(120);
    nodesState = nodesState.map((n) =>
      n.peer.id === config.nodeId
        ? {
            ...n,
            config: { ...config },
            displayName: config.alias?.trim() || n.peer.hostname,
          }
        : n,
    );
    return { ...config };
  },

  async get_node_stats(nodeId: string): Promise<NodeStats> {
    await delay(260);
    const node = nodesState.find((n) => n.peer.id === nodeId);
    if (!node || !node.peer.online) {
      const err: CoreError = {
        code: "NODE_OFFLINE",
        message: `Node \`${node?.peer.hostname ?? nodeId}\` hiện đang offline.`,
        hint: "Trong Demo Mode, bạn có thể bấm nút chuyển Online/Offline trên thẻ node để thử.",
      };
      throw err;
    }

    if (nodeId === "node-ubuntu") {
      return {
        nodeId,
        uptime: "up 14 days, 6:18",
        loadAvg: "0.42 0.39 0.31",
        ramUsedMb: 12480,
        ramTotalMb: 32768,
        diskUsedGb: 184.2,
        diskTotalGb: 476.9,
        diskMount: node.config.diskMount,
        gpuName: node.config.enableGpu ? "NVIDIA RTX 4070" : null,
        gpuUtilPct: node.config.enableGpu ? 34 : null,
        gpuMemUsedMb: node.config.enableGpu ? 3840 : null,
        gpuMemTotalMb: node.config.enableGpu ? 12282 : null,
        isTermux: false,
        fetchedAt: new Date().toISOString(),
      };
    }

    if (nodeId === "node-termux") {
      return {
        nodeId,
        uptime: "up 5 days, 2:05",
        loadAvg: "1.18 0.94 0.87",
        ramUsedMb: 3120,
        ramTotalMb: 7680,
        diskUsedGb: 62.4,
        diskTotalGb: 118.0,
        diskMount: node.config.diskMount,
        gpuName: null,
        gpuUtilPct: null,
        gpuMemUsedMb: null,
        gpuMemTotalMb: null,
        isTermux: true,
        fetchedAt: new Date().toISOString(),
      };
    }

    return {
      nodeId,
      uptime: "up 2 days, 11:40",
      loadAvg: "0.88 0.72 0.65",
      ramUsedMb: 9420,
      ramTotalMb: 16384,
      diskUsedGb: 210.5,
      diskTotalGb: 494.4,
      diskMount: node.config.diskMount,
      gpuName: node.config.enableGpu ? "RTX 3080 Mobile" : null,
      gpuUtilPct: node.config.enableGpu ? 18 : null,
      gpuMemUsedMb: node.config.enableGpu ? 2048 : null,
      gpuMemTotalMb: node.config.enableGpu ? 8192 : null,
      isTermux: false,
      fetchedAt: new Date().toISOString(),
    };
  },

  async check_services(nodeId?: string | null): Promise<ServiceCheckResult[]> {
    await delay(220);
    const checks = nodesState.flatMap((n) =>
      !nodeId || n.peer.id === nodeId ? n.checks.map((c) => ({ c, online: n.peer.online })) : [],
    );
    return checks.map(({ c, online }) => {
      const ok = online && c.port !== 8554;
      return {
        id: c.id,
        nodeId: c.nodeId,
        label: c.label,
        ok,
        statusCode: ok && c.kind === "http" ? 200 : null,
        latencyMs: ok ? (c.port === 5432 ? 12 : c.port === 8080 ? 31 : 19) : null,
        error: !online ? "Node offline" : c.port === 8554 ? "TCP timeout (2s)" : null,
        checkedAt: new Date().toISOString(),
      };
    });
  },

  async save_service_check(check: ServiceCheck): Promise<ServiceCheck> {
    await delay(100);
    const saved: ServiceCheck = {
      ...check,
      id: check.id || `chk-${Date.now()}`,
    };
    nodesState = nodesState.map((n) => {
      if (n.peer.id !== saved.nodeId) return n;
      const idx = n.checks.findIndex((c) => c.id === saved.id);
      const next = [...n.checks];
      if (idx >= 0) next[idx] = saved;
      else next.push(saved);
      return { ...n, checks: next };
    });
    return saved;
  },

  async delete_service_check(checkId: string): Promise<void> {
    await delay(80);
    nodesState = nodesState.map((n) => ({
      ...n,
      checks: n.checks.filter((c) => c.id !== checkId),
    }));
  },

  async scan_ports(nodeId: string): Promise<ScanResult> {
    await delay(480);
    const node = nodesState.find((n) => n.peer.id === nodeId);
    if (!node || !node.peer.online) {
      const err: CoreError = {
        code: "NODE_OFFLINE",
        message: `Node \`${node?.peer.hostname ?? nodeId}\` hiện đang offline.`,
        hint: "Hãy bật node trước khi quét cổng SSH.",
      };
      throw err;
    }
    return buildMockScan(nodeId);
  },

  async list_tunnels(): Promise<TunnelStatus[]> {
    await delay(100);
    return JSON.parse(JSON.stringify(tunnelsState));
  },

  async save_tunnel(request: SaveTunnelRequest): Promise<TunnelStatus> {
    await delay(120);
    const id = request.id || `tun-${Date.now()}`;
    const localPort = request.localPort || request.remotePort + 10000;
    const config = {
      id,
      nodeId: request.nodeId,
      label: request.label,
      localPort,
      remoteHost: request.remoteHost,
      remotePort: request.remotePort,
      category: request.category,
      autoStart: request.autoStart,
    };
    const existing = tunnelsState.find((t) => t.config.id === id);
    const next: TunnelStatus = {
      config,
      active: existing?.active ?? false,
      pid: existing?.pid ?? null,
      localUrl: `http://127.0.0.1:${localPort}`,
      error: null,
      startedAt: existing?.startedAt ?? null,
    };
    if (existing) {
      tunnelsState = tunnelsState.map((t) => (t.config.id === id ? next : t));
    } else {
      tunnelsState = [...tunnelsState, next];
    }
    recalcTunnelCounts();
    return JSON.parse(JSON.stringify(next));
  },

  async delete_tunnel(tunnelId: string): Promise<void> {
    await delay(80);
    tunnelsState = tunnelsState.filter((t) => t.config.id !== tunnelId);
    recalcTunnelCounts();
  },

  async start_tunnel(tunnelId: string): Promise<TunnelStatus> {
    await delay(320);
    const found = tunnelsState.find((t) => t.config.id === tunnelId);
    if (!found) {
      throw { code: "NOT_FOUND", message: "Không tìm thấy tunnel." } as CoreError;
    }
    const node = nodesState.find((n) => n.peer.id === found.config.nodeId);
    if (node && !node.peer.online) {
      throw {
        code: "NODE_OFFLINE",
        message: `Node \`${node.peer.hostname}\` hiện đang offline.`,
        hint: "Không thể mở SSH port-forward tới node offline.",
      } as CoreError;
    }
    const updated: TunnelStatus = {
      ...found,
      active: true,
      pid: Math.floor(30000 + Math.random() * 25000),
      startedAt: new Date().toISOString(),
      error: null,
    };
    tunnelsState = tunnelsState.map((t) => (t.config.id === tunnelId ? updated : t));
    recalcTunnelCounts();
    return JSON.parse(JSON.stringify(updated));
  },

  async stop_tunnel(tunnelId: string): Promise<TunnelStatus> {
    await delay(200);
    const found = tunnelsState.find((t) => t.config.id === tunnelId);
    if (!found) {
      throw { code: "NOT_FOUND", message: "Không tìm thấy tunnel." } as CoreError;
    }
    const updated: TunnelStatus = {
      ...found,
      active: false,
      pid: null,
      startedAt: null,
      error: null,
    };
    tunnelsState = tunnelsState.map((t) => (t.config.id === tunnelId ? updated : t));
    recalcTunnelCounts();
    return JSON.parse(JSON.stringify(updated));
  },

  async send_files(request: TransferRequest): Promise<TransferResult> {
    const node = nodesState.find((n) => n.peer.id === request.nodeId);
    if (!node || !node.peer.online) {
      throw {
        code: "NODE_OFFLINE",
        message: `Node \`${node?.peer.hostname ?? request.nodeId}\` hiện đang offline.`,
      } as CoreError;
    }
    const transferId = `tr-${Date.now()}`;
    const fileName = request.paths[0]?.split(/[\\/]/).pop() || "bundle";
    const remoteDir = (request.remoteDir || node.config.remoteDir).replace(/\/$/, "");
    const remotePaths = request.paths.map((p) => `${remoteDir}/${p.split(/[\\/]/).pop()}`);
    const method: "rsync" | "scp" = node.peer.os === "windows" ? "scp" : "rsync";

    for (const pct of [18, 46, 78, 100]) {
      await delay(220);
      const evt: TransferProgressEvent = {
        transferId,
        nodeId: request.nodeId,
        fileName: request.paths.length > 1 ? `${request.paths.length} mục` : fileName,
        percent: pct,
        status: pct === 100 ? "done" : "running",
        method,
        remotePath: pct === 100 ? remotePaths[0] : null,
        message: pct === 100 ? `Đã gửi xong qua ${method} (mô phỏng).` : `Đang đồng bộ (${method})…`,
      };
      progressListeners.forEach((cb) => cb(evt));
    }

    return {
      transferId,
      nodeId: request.nodeId,
      method,
      remotePaths,
      bytesHint: null,
    };
  },

  async send_clipboard(request: ClipboardRequest): Promise<TransferResult> {
    const hint =
      request.filenameHint ||
      (request.imageBase64 ? "clipboard-image.png" : "clipboard-note.txt");
    return this.send_files({
      nodeId: request.nodeId,
      paths: [hint],
      remoteDir: request.remoteDir,
    });
  },

  async open_external_url(url: string): Promise<void> {
    if (typeof window !== "undefined") {
      window.open(url, "_blank", "noopener,noreferrer");
    }
  },

  async get_app_settings(): Promise<AppSettings> {
    return {
      binaryOverrides: { ...binaryOverrides },
      detectedBinaries: {
        tailscale: "/usr/local/bin/tailscale (mock)",
        ssh: "/usr/bin/ssh (mock)",
        rsync: "/usr/bin/rsync (mock)",
        scp: "/usr/bin/scp (mock)",
      },
      demoMode,
      configDir: "~/.config/TailBridge (Demo Mode)",
      tailscaleAvailable: true,
    };
  },

  async save_app_settings(overrides: BinaryOverrides, nextDemo: boolean): Promise<AppSettings> {
    binaryOverrides = { ...overrides };
    demoMode = nextDemo;
    return this.get_app_settings();
  },
};
