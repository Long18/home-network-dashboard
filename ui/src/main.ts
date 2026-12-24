import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";

type Cap = "available" | "unsupported" | "unknown";
type Page =
  | "overview"
  | "map"
  | "devices"
  | "blocked"
  | "traffic"
  | "qos"
  | "wireless"
  | "dhcp"
  | "firewall"
  | "log"
  | "settings";

interface Snapshot {
  authenticated: boolean;
  username?: string | null;
  provider: string;
  demo: boolean;
  router: { reachable: boolean; provider: string; model?: string | null; version?: string | null; url: string };
  lock?: { lockLeft: number; lockAfter: number } | null;
  capabilities: Record<string, Cap>;
  localMacs: string[];
  protected: string[];
  theme: string;
}

interface Device {
  ip: string;
  mac: string;
  name: string;
  hostname: string;
  portType: string;
  online: boolean;
  blocked: boolean;
  protected: boolean;
}

const app = document.querySelector("#app")!;
let page: Page = "overview";
let snap: Snapshot | null = null;
let devices: Device[] = [];
let error = "";
let search = "";
let trafficTimer: number | undefined;
let updateBanner = "";

function applyTheme(theme: string) {
  const dark = theme === "dark" || (theme === "auto" && window.matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
}

function parseErr(e: unknown): string {
  const raw = String(e);
  try {
    const parsed = JSON.parse(raw);
    return parsed.message || raw;
  } catch {
    return raw;
  }
}

async function refreshSnap() {
  snap = await invoke<Snapshot>("get_snapshot");
  applyTheme(snap.theme || "auto");
}

async function loadDevices() {
  if (!snap?.authenticated) {
    devices = [];
    return;
  }
  devices = await invoke<Device[]>("list_devices");
}

function cap(name: string): Cap {
  return (snap?.capabilities?.[name] as Cap) || "unknown";
}

function capLabel(name: string) {
  const value = cap(name);
  if (value === "available") return "Có";
  if (value === "unsupported") return "Unsupported";
  return "Chưa rõ";
}

function navItems(): { id: Page; label: string; show: boolean }[] {
  return [
    { id: "overview", label: "Tổng quan", show: true },
    { id: "map", label: "Network Map", show: true },
    { id: "devices", label: "Thiết bị", show: true },
    { id: "blocked", label: "Đã chặn", show: cap("macFilter") !== "unsupported" },
    { id: "traffic", label: "Traffic", show: true },
    { id: "qos", label: "QoS", show: cap("qosDscp") !== "unsupported" || cap("qosSqm") === "available" },
    { id: "wireless", label: "Wireless", show: cap("wireless") === "available" },
    { id: "dhcp", label: "DHCP", show: cap("dhcp") === "available" },
    { id: "firewall", label: "Firewall", show: cap("firewall") === "available" || cap("portForward") === "available" },
    { id: "log", label: "Nhật ký", show: true },
    { id: "settings", label: "Cài đặt", show: true },
  ];
}

function confirmAction(message: string): boolean {
  return window.confirm(message);
}

async function boot() {
  await refreshSnap();
  try {
    await invoke("detect_router", { demo: null });
    await refreshSnap();
  } catch (e) {
    error = parseErr(e);
  }
  try {
    const update = await invoke<{ newer: boolean; latest?: string; htmlUrl?: string }>("check_update");
    if (update.newer) updateBanner = `Có bản ${update.latest}. Mở Releases để tải.`;
  } catch {
    /* offline is fine */
  }
  render();
}

function render() {
  if (!snap) {
    app.innerHTML = `<p class="muted" style="padding:24px">Đang tải…</p>`;
    return;
  }
  if (!snap.authenticated) {
    app.innerHTML = loginView();
    bindLogin();
    return;
  }
  app.innerHTML = `
    <div class="shell">
      <aside class="sidebar">
        <div class="brand">Home Network</div>
        <nav class="nav">
          ${navItems()
            .filter((i) => i.show)
            .map((i) => `<button data-page="${i.id}" class="${page === i.id ? "active" : ""}">${i.label}</button>`)
            .join("")}
        </nav>
      </aside>
      <main class="main">
        ${updateBanner ? `<div class="banner" id="update-banner">${updateBanner}</div>` : ""}
        <div class="top">
          <div>
            <strong>${pageTitle()}</strong>
            <div class="muted">${snap.router.model || snap.provider} · ${snap.demo ? "Demo" : snap.router.url}</div>
          </div>
          <div class="row">
            <button class="help" id="help" title="Trợ giúp">?</button>
            <button class="btn" id="logout">Đăng xuất</button>
          </div>
        </div>
        ${error ? `<p class="bad">${error}</p>` : ""}
        <div id="page"></div>
      </main>
    </div>
    <dialog id="help-dialog">
      <h3>Trợ giúp</h3>
      <p>DSCP không phải giới hạn Mbps. Kick là ngắt tạm thời, không phải chặn MAC. Máy đang chạy app được bảo vệ khỏi kick/block. Destinations chỉ hiện khi modem/router lộ conntrack, DNS hoặc bảng phiên.</p>
      <form method="dialog"><button class="btn">Đóng</button></form>
    </dialog>
  `;
  document.querySelectorAll<HTMLButtonElement>("[data-page]").forEach((btn) => {
    btn.onclick = async () => {
      page = btn.dataset.page as Page;
      error = "";
      await renderPage();
    };
  });
  document.querySelector("#logout")!.addEventListener("click", async () => {
    await invoke("logout");
    await refreshSnap();
    render();
  });
  document.querySelector("#help")!.addEventListener("click", () => {
    (document.querySelector("#help-dialog") as HTMLDialogElement).showModal();
  });
  document.querySelector("#update-banner")?.addEventListener("click", async () => {
    await openUrl("https://github.com/Long18/home-network-dashboard/releases");
  });
}

function pageTitle() {
  return navItems().find((i) => i.id === page)?.label || "";
}

async function renderPage() {
  render();
  const root = document.querySelector("#page");
  if (!root) return;
  try {
    if (page === "overview") await overview(root);
    else if (page === "map") await mapView(root);
    else if (page === "devices") await devicesView(root, false);
    else if (page === "blocked") await devicesView(root, true);
    else if (page === "traffic") await trafficView(root);
    else if (page === "qos") await qosView(root);
    else if (page === "wireless") await simpleList(root, "get_wireless", ["id", "ssid", "enabled", "channel"]);
    else if (page === "dhcp") await simpleList(root, "get_dhcp", ["hostname", "ip", "mac"]);
    else if (page === "firewall") await firewallView(root);
    else if (page === "log") await logView(root);
    else await settingsView(root);
  } catch (e) {
    root.innerHTML = `<div class="card bad">${parseErr(e)}</div>`;
  }
}

function loginView() {
  const lock = snap?.lock?.lockLeft ? `<p class="warn">Modem đang khóa, còn ${snap.lock.lockLeft}s.</p>` : "";
  const unsupported = snap?.router.provider === "unsupported" || (!snap?.router.reachable && error);
  return `
    <div class="card login">
      <h1>Home Network Dashboard</h1>
      <p class="muted">Phiên chỉ nằm trong bộ nhớ. Mật khẩu không ghi ra đĩa.</p>
      ${lock}
      ${error ? `<p class="bad">${error}</p>` : ""}
      ${unsupported ? `<p class="warn">Thiết bị không nhận diện được: hiện Unsupported, không giả số liệu. Dùng Demo để xem UI.</p>` : `<p class="muted">${snap?.router.model || "Chưa nhận diện"} · ${snap?.router.url || ""}</p>`}
      <form id="login-form" class="grid">
        <label>Tài khoản<input name="username" autocomplete="username" value="admin" /></label>
        <label>Mật khẩu<input name="password" type="password" autocomplete="current-password" /></label>
        <button class="btn primary" type="submit">Đăng nhập</button>
      </form>
      <div class="row" style="margin-top:12px">
        <button class="btn" id="demo-huawei">Demo Huawei</button>
        <button class="btn" id="demo-openwrt">Demo OpenWrt</button>
        <button class="btn" id="redetect">Nhận diện lại</button>
      </div>
    </div>
  `;
}

function bindLogin() {
  document.querySelector("#login-form")?.addEventListener("submit", async (ev) => {
    ev.preventDefault();
    const form = ev.target as HTMLFormElement;
    const data = new FormData(form);
    try {
      error = "";
      if (!snap?.router.reachable && snap?.provider !== "mock-huawei") {
        await invoke("detect_router", { demo: null });
        await refreshSnap();
      }
      await invoke("login", { username: data.get("username"), password: data.get("password") });
      await refreshSnap();
      await loadDevices();
      page = "overview";
      await renderPage();
    } catch (e) {
      error = parseErr(e);
      await refreshSnap();
      render();
    }
  });
  document.querySelector("#demo-huawei")?.addEventListener("click", () => startDemo("huawei"));
  document.querySelector("#demo-openwrt")?.addEventListener("click", () => startDemo("openwrt"));
  document.querySelector("#redetect")?.addEventListener("click", async () => {
    try {
      error = "";
      await invoke("detect_router", { demo: null });
    } catch (e) {
      error = parseErr(e);
    }
    await refreshSnap();
    render();
  });
}

async function startDemo(kind: string) {
  error = "";
  await invoke("detect_router", { demo: kind });
  await invoke("login", { username: "demo", password: "demo" });
  await refreshSnap();
  await loadDevices();
  page = "overview";
  await renderPage();
}

async function overview(root: Element) {
  await loadDevices();
  let traffic = { warmup: true, uploadMbps: null as number | null, downloadMbps: null as number | null, kind: "" };
  try {
    traffic = await invoke("get_traffic");
  } catch (e) {
    error = parseErr(e);
  }
  const online = devices.filter((d) => d.online).length;
  root.innerHTML = `
    <div class="grid">
      <div class="card"><div class="muted">Internet</div><div class="metric">${snap?.router.reachable ? "LAN OK" : "Mất kết nối"}</div></div>
      <div class="card"><div class="muted">Clients online</div><div class="metric">${online}/${devices.length}</div></div>
      <div class="card"><div class="muted">WAN download</div><div class="metric">${fmtMbps(traffic.downloadMbps, traffic.warmup)}</div></div>
      <div class="card"><div class="muted">WAN upload</div><div class="metric">${fmtMbps(traffic.uploadMbps, traffic.warmup)}</div></div>
    </div>
    <div class="card">
      <div class="row">
        <button class="btn primary" id="check-inet">Check Internet</button>
        <span class="muted">${traffic.kind || capLabel("wanTraffic")}</span>
      </div>
      <p class="muted">Tốc độ lấy từ bộ đếm WAN, lần đầu là warmup. Per-device rate không hiện nếu firmware không cung cấp.</p>
    </div>
  `;
  document.querySelector("#check-inet")?.addEventListener("click", async () => {
    await invoke("check_internet");
    await overview(root);
  });
}

function fmtMbps(value: number | null, warmup: boolean) {
  if (warmup) return "Warmup";
  if (value == null) return "Unsupported";
  return `${value.toFixed(2)} Mbps`;
}

async function mapView(root: Element) {
  await loadDevices();
  root.innerHTML = `
    <div class="card map">
      <div class="card node">Internet</div>
      <div>│</div>
      <div class="card node">${snap?.router.model || "Gateway"}<div class="muted">${snap?.router.url}</div></div>
      <div>│</div>
      <div class="grid" style="width:100%">
        ${devices.map((d) => `<div class="card node">${d.name}<div class="muted">${d.ip} · ${d.online ? "online" : "offline"}</div></div>`).join("")}
      </div>
    </div>
  `;
}

async function devicesView(root: Element, blockedOnly: boolean) {
  await loadDevices();
  const rows = devices.filter((d) => {
    if (blockedOnly && !d.blocked) return false;
    const q = search.toLowerCase();
    return !q || d.name.toLowerCase().includes(q) || d.mac.includes(q) || d.ip.includes(q);
  });
  root.innerHTML = `
    <div class="card">
      <div class="row">
        <input id="search" placeholder="Tìm tên, MAC, IP" value="${search}" />
        <span class="muted">${rows.length} thiết bị</span>
      </div>
      <table>
        <thead><tr><th>Tên</th><th>IP</th><th>MAC</th><th>Trạng thái</th><th></th></tr></thead>
        <tbody>
          ${rows
            .map(
              (d) => `<tr>
              <td>${d.name}${d.protected ? ' <span class="pill">bảo vệ</span>' : ""}</td>
              <td>${d.ip}</td>
              <td>${d.mac}</td>
              <td>${d.online ? '<span class="ok">Online</span>' : '<span class="muted">Offline</span>'}${d.blocked ? ' · <span class="bad">Blocked</span>' : ""}</td>
              <td class="row">
                <button class="btn" data-rename="${d.mac}">Đổi tên</button>
                ${d.protected ? "" : `<button class="btn" data-kick="${d.mac}">Kick</button>`}
                ${cap("macFilter") === "unsupported" || d.protected ? "" : `<button class="btn ${d.blocked ? "" : "danger"}" data-block="${d.mac}" data-on="${d.blocked ? "0" : "1"}">${d.blocked ? "Bỏ chặn" : "Chặn"}</button>`}
              </td>
            </tr>`,
            )
            .join("")}
        </tbody>
      </table>
    </div>
  `;
  document.querySelector("#search")?.addEventListener("input", (ev) => {
    search = (ev.target as HTMLInputElement).value;
    void devicesView(root, blockedOnly);
  });
  root.querySelectorAll<HTMLButtonElement>("[data-rename]").forEach((btn) => {
    btn.onclick = async () => {
      const name = window.prompt("Tên local", devices.find((d) => d.mac === btn.dataset.rename)?.name || "");
      if (!name) return;
      await invoke("set_nickname", { mac: btn.dataset.rename, name });
      await devicesView(root, blockedOnly);
    };
  });
  root.querySelectorAll<HTMLButtonElement>("[data-kick]").forEach((btn) => {
    btn.onclick = async () => {
      if (!confirmAction("Ngắt tạm thời thiết bị này? Thiết bị có thể tự kết nối lại.")) return;
      try {
        await invoke("kick_device", { mac: btn.dataset.kick });
      } catch (e) {
        error = parseErr(e);
      }
      await devicesView(root, blockedOnly);
    };
  });
  root.querySelectorAll<HTMLButtonElement>("[data-block]").forEach((btn) => {
    btn.onclick = async () => {
      const on = btn.dataset.on === "1";
      if (!confirmAction(on ? "Chặn MAC này khỏi mạng?" : "Bỏ chặn MAC này?")) return;
      try {
        await invoke("set_block", { mac: btn.dataset.block, block: on });
      } catch (e) {
        error = parseErr(e);
      }
      await devicesView(root, blockedOnly);
    };
  });
}

async function trafficView(root: Element) {
  const draw = async () => {
    let wan = "Unsupported";
    try {
      const t = await invoke<{ warmup: boolean; downloadMbps: number | null; uploadMbps: number | null; kind: string }>("get_traffic");
      wan = `${t.kind}: ↓ ${fmtMbps(t.downloadMbps, t.warmup)} · ↑ ${fmtMbps(t.uploadMbps, t.warmup)}`;
    } catch (e) {
      wan = parseErr(e);
    }
    const dest = await invoke<{ capability: Cap; items: { host: string; ip: string; device?: string; proto?: string }[]; message?: string }>("get_destinations");
    root.innerHTML = `
      <div class="card"><div class="muted">WAN live</div><div class="metric">${wan}</div></div>
      <div class="card">
        <div class="row"><strong>Destinations</strong><span class="pill">${dest.capability}</span></div>
        ${
          dest.capability !== "available"
            ? `<p class="warn">${dest.message || "Unsupported"}</p>`
            : `<table><thead><tr><th>Host</th><th>IP</th><th>Client</th><th>Proto</th></tr></thead><tbody>
                ${dest.items.map((i) => `<tr><td>${i.host}</td><td>${i.ip}</td><td>${i.device || ""}</td><td>${i.proto || ""}</td></tr>`).join("")}
              </tbody></table>`
        }
      </div>
    `;
  };
  await draw();
  window.clearInterval(trafficTimer);
  trafficTimer = window.setInterval(() => {
    if (page === "traffic") void draw();
  }, 2500);
}

async function qosView(root: Element) {
  if (cap("qosDscp") === "unsupported") {
    root.innerHTML = `<div class="card"><p>QoS SQM: ${capLabel("qosSqm")}</p><p class="muted">OpenWrt SQM chỉ hiện trạng thái đọc được. Không giả Mbps cap.</p></div>`;
    return;
  }
  await loadDevices();
  const qos = await invoke<{ enabled: boolean; rules: { name: string; sourceIp: string; destIp: string; dscp: string }[]; deviceRateLimit: boolean }>("get_qos");
  root.innerHTML = `
    <div class="card">
      <p>QoS ${qos.enabled ? "đang bật" : "đang tắt"}. Per-device Mbps limit: ${qos.deviceRateLimit ? "có" : "Unsupported"}.</p>
      <p class="muted">DSCP chỉ đánh dấu ưu tiên, không đảm bảo băng thông.</p>
      <table>
        <thead><tr><th>Thiết bị</th><th>IP</th><th></th></tr></thead>
        <tbody>
          ${devices
            .map(
              (d) => `<tr><td>${d.name}</td><td>${d.ip}</td><td class="row">
                <button class="btn" data-qos="${d.mac}" data-dscp="46">DSCP 46</button>
                <button class="btn" data-qos="${d.mac}" data-dscp="34">DSCP 34</button>
                <button class="btn" data-qos-off="${d.mac}">Gỡ rule phiên này</button>
              </td></tr>`,
            )
            .join("")}
        </tbody>
      </table>
    </div>
  `;
  root.querySelectorAll<HTMLButtonElement>("[data-qos]").forEach((btn) => {
    btn.onclick = async () => {
      if (!confirmAction("Ghi rule DSCP cho IP hiện tại của thiết bị? DHCP có thể đổi IP.")) return;
      await invoke("set_qos", { mac: btn.dataset.qos, dscp: Number(btn.dataset.dscp), enabled: true });
      await qosView(root);
    };
  });
  root.querySelectorAll<HTMLButtonElement>("[data-qos-off]").forEach((btn) => {
    btn.onclick = async () => {
      if (!confirmAction("Xóa rule QoS do phiên này tạo?")) return;
      await invoke("set_qos", { mac: btn.dataset.qosOff, dscp: 46, enabled: false });
      await qosView(root);
    };
  });
}

async function simpleList(root: Element, cmd: string, keys: string[]) {
  const rows = await invoke<Record<string, unknown>[]>(cmd);
  root.innerHTML = `<div class="card"><table><thead><tr>${keys.map((k) => `<th>${k}</th>`).join("")}</tr></thead><tbody>
    ${rows.map((r) => `<tr>${keys.map((k) => `<td>${String(r[k] ?? "")}</td>`).join("")}</tr>`).join("")}
  </tbody></table></div>`;
}

async function firewallView(root: Element) {
  const rules = cap("firewall") === "available" ? await invoke<Record<string, unknown>[]>("get_firewall") : [];
  const forwards = cap("portForward") === "available" ? await invoke<Record<string, unknown>[]>("get_port_forwards") : [];
  root.innerHTML = `
    <div class="card"><strong>Firewall</strong>
      ${cap("firewall") !== "available" ? `<p class="warn">Unsupported</p>` : `<pre>${JSON.stringify(rules, null, 2)}</pre>`}
    </div>
    <div class="card"><strong>Port forward</strong>
      ${cap("portForward") !== "available" ? `<p class="warn">Unsupported</p>` : `<pre>${JSON.stringify(forwards, null, 2)}</pre>`}
    </div>
  `;
}

async function logView(root: Element) {
  const rows = await invoke<{ at: string; action: string; target: string; ok: boolean; detail: string }[]>("get_log");
  const sys = cap("systemLog") === "available" ? await invoke<string[]>("get_system_log") : [];
  root.innerHTML = `
    <div class="card"><strong>Nhật ký app</strong>
      <table><tbody>${rows.map((r) => `<tr><td>${r.at}</td><td>${r.action}</td><td>${r.target}</td><td>${r.ok ? "ok" : "fail"}</td><td>${r.detail}</td></tr>`).join("")}</tbody></table>
    </div>
    <div class="card"><strong>System log</strong>
      ${cap("systemLog") === "available" ? `<pre>${sys.join("\n")}</pre>` : `<p class="warn">Unsupported trên firmware này.</p>`}
    </div>
  `;
}

async function settingsView(root: Element) {
  const update = await invoke<{ current: string; latest?: string; newer: boolean; htmlUrl?: string; notes?: string }>("check_update").catch(() => null);
  root.innerHTML = `
    <div class="card grid">
      <label>Địa chỉ modem/router<input id="url" value="${snap?.router.url.startsWith("demo:") ? "https://192.168.1.1" : snap?.router.url || "https://192.168.1.1"}" /></label>
      <label>Provider
        <select id="provider">
          <option value="auto">Tự nhận diện</option>
          <option value="huawei">Huawei</option>
          <option value="openwrt">OpenWrt</option>
        </select>
      </label>
      <label>Giao diện
        <select id="theme">
          <option value="auto">Auto</option>
          <option value="light">Light</option>
          <option value="dark">Dark</option>
        </select>
      </label>
      <button class="btn primary" id="save">Lưu</button>
    </div>
    <div class="card">
      <strong>Cập nhật</strong>
      <p>Đang dùng ${update?.current || "?"}. ${update?.newer ? `Có bản ${update.latest}.` : "Chưa có bản mới hơn."}</p>
      <button class="btn" id="open-rel">Mở GitHub Releases</button>
    </div>
    <div class="card">
      <strong>MAC máy này</strong>
      <p class="muted">${(snap?.localMacs || []).join(", ") || "Không đọc được"}</p>
      <p>Các MAC này luôn được bảo vệ khỏi kick/block.</p>
    </div>
  `;
  (document.querySelector("#theme") as HTMLSelectElement).value = snap?.theme || "auto";
  document.querySelector("#save")?.addEventListener("click", async () => {
    await invoke("save_settings", {
      routerUrl: (document.querySelector("#url") as HTMLInputElement).value,
      provider: (document.querySelector("#provider") as HTMLSelectElement).value,
      theme: (document.querySelector("#theme") as HTMLSelectElement).value,
    });
    await refreshSnap();
    render();
  });
  document.querySelector("#open-rel")?.addEventListener("click", () => openUrl("https://github.com/Long18/home-network-dashboard/releases"));
}

void boot();
