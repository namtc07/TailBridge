import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { mockClient } from "../mocks/mockClient";
import type {
  AppSettings,
  BinaryOverrides,
  ClipboardRequest,
  CoreError,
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

const DEMO_STORAGE_KEY = "tailbridge.demoMode";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function isDemoModeActive(): boolean {
  if (!isTauriRuntime()) return true;
  try {
    return window.localStorage.getItem(DEMO_STORAGE_KEY) === "1";
  } catch {
    return false;
  }
}

export function setDemoModeFlag(enabled: boolean): void {
  try {
    window.localStorage.setItem(DEMO_STORAGE_KEY, enabled ? "1" : "0");
  } catch {
    // ignore storage errors
  }
}

export function normalizeError(err: unknown): CoreError {
  if (typeof err === "object" && err !== null && "message" in err && "code" in err) {
    return err as CoreError;
  }
  if (err instanceof Error) {
    return { code: "UNKNOWN", message: err.message, hint: null };
  }
  return {
    code: "UNKNOWN",
    message: typeof err === "string" ? err : "Đã xảy ra lỗi không xác định.",
    hint: null,
  };
}

function useMock(): boolean {
  return isDemoModeActive();
}

export const ipc = {
  async listNodes(): Promise<NodeInfo[]> {
    if (useMock()) return mockClient.list_nodes();
    return invoke<NodeInfo[]>("list_nodes");
  },

  async saveNodeConfig(config: NodeConfig): Promise<NodeConfig> {
    if (useMock()) return mockClient.save_node_config(config);
    return invoke<NodeConfig>("save_node_config", { config });
  },

  async getNodeStats(nodeId: string): Promise<NodeStats> {
    if (useMock()) return mockClient.get_node_stats(nodeId);
    return invoke<NodeStats>("get_node_stats", { nodeId });
  },

  async checkServices(nodeId?: string | null): Promise<ServiceCheckResult[]> {
    if (useMock()) return mockClient.check_services(nodeId);
    return invoke<ServiceCheckResult[]>("check_services", { nodeId: nodeId ?? null });
  },

  async saveServiceCheck(check: ServiceCheck): Promise<ServiceCheck> {
    if (useMock()) return mockClient.save_service_check(check);
    return invoke<ServiceCheck>("save_service_check", { check });
  },

  async deleteServiceCheck(checkId: string): Promise<void> {
    if (useMock()) return mockClient.delete_service_check(checkId);
    return invoke<void>("delete_service_check", { checkId });
  },

  async scanPorts(nodeId: string): Promise<ScanResult> {
    if (useMock()) return mockClient.scan_ports(nodeId);
    return invoke<ScanResult>("scan_ports", { nodeId });
  },

  async listTunnels(): Promise<TunnelStatus[]> {
    if (useMock()) return mockClient.list_tunnels();
    return invoke<TunnelStatus[]>("list_tunnels");
  },

  async saveTunnel(request: SaveTunnelRequest): Promise<TunnelStatus> {
    if (useMock()) return mockClient.save_tunnel(request);
    return invoke<TunnelStatus>("save_tunnel", { request });
  },

  async deleteTunnel(tunnelId: string): Promise<void> {
    if (useMock()) return mockClient.delete_tunnel(tunnelId);
    return invoke<void>("delete_tunnel", { tunnelId });
  },

  async startTunnel(tunnelId: string): Promise<TunnelStatus> {
    if (useMock()) return mockClient.start_tunnel(tunnelId);
    return invoke<TunnelStatus>("start_tunnel", { tunnelId });
  },

  async stopTunnel(tunnelId: string): Promise<TunnelStatus> {
    if (useMock()) return mockClient.stop_tunnel(tunnelId);
    return invoke<TunnelStatus>("stop_tunnel", { tunnelId });
  },

  async sendFiles(request: TransferRequest): Promise<TransferResult> {
    if (useMock()) return mockClient.send_files(request);
    return invoke<TransferResult>("send_files", { request });
  },

  async sendClipboard(request: ClipboardRequest): Promise<TransferResult> {
    if (useMock()) return mockClient.send_clipboard(request);
    return invoke<TransferResult>("send_clipboard", { request });
  },

  async openExternalUrl(url: string): Promise<void> {
    if (useMock()) return mockClient.open_external_url(url);
    return invoke<void>("open_external_url", { url });
  },

  async getAppSettings(): Promise<AppSettings> {
    if (useMock()) return mockClient.get_app_settings();
    return invoke<AppSettings>("get_app_settings");
  },

  async saveAppSettings(
    binaryOverrides: BinaryOverrides,
    demoMode: boolean,
  ): Promise<AppSettings> {
    setDemoModeFlag(demoMode);
    if (!isTauriRuntime()) {
      return mockClient.save_app_settings(binaryOverrides, demoMode);
    }
    return invoke<AppSettings>("save_app_settings", { binaryOverrides, demoMode });
  },

  async onTransferProgress(
    callback: (event: TransferProgressEvent) => void,
  ): Promise<() => void> {
    if (useMock()) {
      return mockClient.onTransferProgress(callback);
    }
    return listen<TransferProgressEvent>("transfer-progress", (e) => callback(e.payload));
  },

  toggleMockNodeOnline(nodeId: string) {
    return mockClient.toggleNodeOnline(nodeId);
  },
};
