# TailBridge (MVP v0.1)

**TailBridge** là ứng dụng tiện ích desktop đa nền tảng siêu nhẹ (**macOS, Ubuntu Linux, Windows**) xây dựng bằng **Tauri v2 + React + TypeScript + Tailwind CSS + Rust**, hoạt động theo nguyên tắc **Zero-Agent**: chỉ bọc các công cụ hệ thống có sẵn (`tailscale`, `ssh`, `rsync` / `scp`), **không** cần cài daemon hay agent lên máy đích.

## 3 Trụ cột cốt lõi

1. **Drop to Node:** Kéo-thả file/thư mục (hỗ trợ native `onDragDropEvent` của Tauri v2 và fallback HTML drag-drop) hoặc đẩy nhanh Clipboard thành file vào đúng thư mục ghim trên node đích qua `rsync` (tự fallback `scp`).
2. **Tunnel Switchboard + Auto Port Scan:** Một nút `Scan` chạy lệnh SSH 1-shot dò cổng đang listen trên Ubuntu/Linux (`ss` + `docker ps`), Termux/Android (fallback `ps -ef` + TCP probe), macOS (`lsof`) và Windows (`netstat`), phân loại thông minh, gắn nhãn diff (`Mới`, `Đã có Tunnel`, `Port đã tắt`), gợi ý local port trống và bật/tắt SSH port-forward 1 chạm.
3. **Silent Pulse:** Xem nhanh trạng thái online, latency, load/RAM/Disk mount cấu hình sẵn (**không** chạy `du -sh` định kỳ để tránh đánh thức HDD ngoài), thông số GPU NVIDIA tùy chọn (`nvidia-smi`), và đèn kiểm tra HTTP/TCP song song cho từng node.

## Kiến trúc thư mục

```text
TailBridge/
├── Cargo.toml                  # Cargo workspace (tailbridge-core + src-tauri)
├── package.json                # React 19 + Vite 6 + TypeScript + Tailwind v4 + Tauri v2
├── scripts/generate_icons.py   # Sinh bộ icon PNG RGBA, ICO (7 size) và ICNS hợp lệ
├── crates/tailbridge-core/     # Pure Rust (0 phụ thuộc GTK/Tauri) — chạy test headless
│   └── src/
│       ├── models.rs           # Struct khớp 1-1 với src/types/ipc.ts (camelCase serde)
│       ├── platform.rs         # Dò binary theo OS + CREATE_NO_WINDOW trên Windows
│       ├── config.rs           # Ghi atomic config.json, tunnels.json, scan_cache.json
│       ├── tailscale.rs        # Parse `tailscale status --json`
│       ├── ssh.rs              # Async runner, BatchMode, ControlMaster (non-Windows), stats
│       ├── scanner.rs          # Script 1-shot đa OS, parser, classifier, diff, port picker
│       ├── tunnel.rs           # `ssh -N -L 127.0.0.1:...`, PID tracking, cleanup
│       ├── transfer.rs         # `rsync` fallback `scp`, callback tiến trình, clipboard
│       └── health.rs           # HTTP GET/HEAD & TCP connect song song (timeout ~2s)
├── src-tauri/                  # Lớp vỏ Tauri v2 mỏng (IPC, System Tray, ẩn khi đóng)
├── src/                        # Giao diện dark-glass ~460x680 + Mock Mode tự động
└── .github/workflows/          # ci.yml & release.yml đa nền tảng
```

## Bảo mật & Giả định kỹ thuật

- **Không tắt kiểm tra Host Key:** TailBridge **không** dùng `StrictHostKeyChecking=no`. Nếu gặp lỗi host key chưa tin cậy, app trả về mã lỗi `HOST_KEY_UNTRUSTED` kèm hướng dẫn người dùng chạy `ssh` trong Terminal để xác nhận fingerprint.
- **Không lưu mật khẩu SSH plain text:** Dựa vào `ssh-agent`, khóa Ed25519 hoặc Tailscale SSH (`BatchMode=yes`).
- **Truyền args dạng mảng:** Tất cả lời gọi `tailscale`, `ssh`, `rsync`, `scp` đều dùng `Command::args` — an toàn với tên file tiếng Việt có dấu và khoảng trắng.
- **Tunnel chỉ bind loopback:** Mọi tunnel luôn mở ở `127.0.0.1:<local_port>`, không lộ ra LAN. Dịch vụ chỉ listen trên `::1` được forward đúng đích `[::1]:<remote_port>`.
- **ControlMaster:** Chỉ bật trên macOS/Linux (`#[cfg(not(target_os = "windows"))]`); Windows bỏ qua cờ này và dùng `taskkill` theo PID khi dừng tunnel.
- **HTTP Health Check với TLS nội bộ:** `reqwest` (rustls) chấp nhận self-signed cert (`danger_accept_invalid_certs(true)`) vì nhiều dịch vụ homelab trên Tailscale dùng chứng chỉ tự ký.
- **Phiên bản stack:** Chọn ổn định Tauri v2 (`tauri = "2"`), React 19, Vite 6, TypeScript 5.8, Tailwind CSS v4.
- **IPC bổ sung:** Ngoài 15 lệnh cốt lõi (`list_nodes`, `save_node_config`, `get_node_stats`, `check_services`, `save_service_check`, `delete_service_check`, `scan_ports`, `list_tunnels`, `save_tunnel`, `delete_tunnel`, `start_tunnel`, `stop_tunnel`, `send_files`, `send_clipboard`, `open_external_url`), có thêm `get_app_settings` và `save_app_settings` để phục vụ override binary và Demo Mode trong Settings.

## Chạy thử & Kiểm thử cục bộ

### 1. Chế độ trình duyệt (Mock Mode tự động)
Khi không chạy trong Tauri (`__TAURI_INTERNALS__` vắng mặt), UI tự chuyển sang **Demo Mode** với 4 node mô phỏng (`ubuntu-pc`, `home-termux`, `macbook-pro`, `windows-pc`), đầy đủ Port Scan diff, bật/tắt tunnel, thêm/xoá health check, Drop Zone có tiến trình `%` và Clipboard upload:

```bash
npm install
npm run typecheck
npm run build
npm run dev
```

### 2. Unit test Rust thuần (`tailbridge-core`)
```bash
cargo test -p tailbridge-core
```

### 3. Sinh lại icon Tauri (tùy chọn)
```bash
python3 scripts/generate_icons.py
```

### 4. Build ứng dụng desktop Tauri v2
```bash
npm run tauri dev
npm run tauri build
```

> Trên Ubuntu Linux cần cài trước `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev` (xem `.github/workflows/release.yml`).

## GitHub Actions CI/CD

- **`ci.yml`:** Chạy tự động khi push/PR vào `main` (`npm ci`, `npx tsc --noEmit`, `npm run build`, `cargo test -p tailbridge-core`).
- **`release.yml` (Build & Release Multi-OS):** Ma trận 4 bản build:
  - **macOS Apple Silicon (arm64):** `aarch64-apple-darwin` (`.dmg`, `.app`)
  - **macOS Intel (x64):** `x86_64-apple-darwin` (`.dmg`, `.app`)
  - **Ubuntu Linux (x64):** `ubuntu-22.04` (`.deb`, `.rpm`, `.AppImage`)
  - **Windows (x64):** `windows-latest` (`.msi`, `-setup.exe`)
  - **Cách chạy:**
    - Vào tab **Actions → Build & Release (Multi-OS) → Run workflow**: để `create_release` tắt để chỉ build & tải file cài đặt trong mục **Artifacts**, hoặc bật để tạo **Draft Release**.
    - Hoặc đẩy tag phiên bản (vd: `git tag v0.1.0 && git push origin v0.1.0`) để tự động tạo **Draft Release** kèm đủ file cài đặt.
