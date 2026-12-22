export interface CoreError {
  code: string;
  message: string;
  hint?: string | null;
}

export interface BinaryOverrides {
  tailscale: string | null;
  ssh: string | null;
  rsync: string | null;
  scp: string | null;
}

export interface DetectedBinaries {
  tailscale: string | null;
  ssh: string | null;
  rsync: string | null;
  scp: string | null;
}

export interface AppSettings {
  binaryOverrides: BinaryOverrides;
  detectedBinaries: DetectedBinaries;
  demoMode: boolean;
  configDir: string;
  tailscaleAvailable: boolean;
}

export interface NodeConfig {
  nodeId: string;
  alias: string | null;
  sshUser: string;
  sshPort: number;
  remoteDir: string;
  diskMount: string;
  enableGpu: boolean;
  pinned: boolean;
  isTermux: boolean;
}

export interface TailscalePeer {
  id: string;
  hostname: string;
  dnsName: string | null;
  ipv4: string | null;
  ipv6: string | null;
  os: string;
  online: boolean;
  isSelf: boolean;
  lastSeen: string | null;
  keyExpiry: string | null;
  relay: string | null;
  curAddr: string | null;
}

export type ServiceCheckKind = "http" | "tcp";

export interface ServiceCheck {
  id: string;
  nodeId: string;
  label: string;
  kind: ServiceCheckKind;
  target: string;
  port: number;
  useHttps: boolean;
}

export interface ServiceCheckResult {
  id: string;
  nodeId: string;
  label: string;
  ok: boolean;
  statusCode: number | null;
  latencyMs: number | null;
  error: string | null;
  checkedAt: string;
}

export interface NodeInfo {
  peer: TailscalePeer;
  config: NodeConfig;
  displayName: string;
  latencyMs: number | null;
  checks: ServiceCheck[];
  activeTunnelCount: number;
}

export interface NodeStats {
  nodeId: string;
  uptime: string | null;
  loadAvg: string | null;
  ramUsedMb: number | null;
  ramTotalMb: number | null;
  diskUsedGb: number | null;
  diskTotalGb: number | null;
  diskMount: string;
  gpuName: string | null;
  gpuUtilPct: number | null;
  gpuMemUsedMb: number | null;
  gpuMemTotalMb: number | null;
  isTermux: boolean;
  fetchedAt: string;
}

export type ServiceExposure = "loopback" | "direct" | "system";
export type ServiceCategory = "tcp_db" | "http" | "tcp_stream" | "system";
export type DiffStatus = "new" | "unchanged" | "configured" | "gone";
export type IpVersion = "v4" | "v6";

export interface DiscoveredService {
  key: string;
  port: number;
  bindAddress: string;
  ipVersion: IpVersion;
  tunnelTargetHost: string;
  processName: string | null;
  containerName: string | null;
  containerImage: string | null;
  label: string;
  category: ServiceCategory;
  exposure: ServiceExposure;
  isNoise: boolean;
  diffStatus: DiffStatus;
  suggestedLocalPort: number;
  openUrl: string | null;
}

export interface ScanResult {
  nodeId: string;
  detectedOs: string;
  isTermux: boolean;
  scannedAt: string;
  services: DiscoveredService[];
  warnings: string[];
  source: string;
}

export interface TunnelConfig {
  id: string;
  nodeId: string;
  label: string;
  localPort: number;
  remoteHost: string;
  remotePort: number;
  category: ServiceCategory;
  autoStart: boolean;
}

export interface TunnelStatus {
  config: TunnelConfig;
  active: boolean;
  pid: number | null;
  localUrl: string;
  error: string | null;
  startedAt: string | null;
}

export interface SaveTunnelRequest {
  id?: string | null;
  nodeId: string;
  label: string;
  localPort?: number | null;
  remoteHost: string;
  remotePort: number;
  category: ServiceCategory;
  autoStart: boolean;
}

export interface TransferRequest {
  nodeId: string;
  paths: string[];
  remoteDir?: string | null;
}

export interface TransferProgressEvent {
  transferId: string;
  nodeId: string;
  fileName: string;
  percent: number;
  status: "running" | "done" | "error";
  method: "rsync" | "scp";
  remotePath: string | null;
  message: string | null;
}

export interface TransferResult {
  transferId: string;
  nodeId: string;
  method: "rsync" | "scp";
  remotePaths: string[];
  bytesHint: number | null;
}

export interface ClipboardRequest {
  nodeId: string;
  text?: string | null;
  imageBase64?: string | null;
  remoteDir?: string | null;
  filenameHint?: string | null;
}
