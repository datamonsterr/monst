const remote = globalThis.__TAURI__?.core;
export const preview = () => !remote;

const sample = {
  project_id: "sample", project_label: "Release readiness", confirmed_at: 1795881600,
  tasks: [{id: "E8.TS3.T1", label: "Verify handset navigation", status: "Ready"}],
  sessions: [
    {id: "run-checkout", label: "Confirm checkout recovery", status: "running", checkpoint: "Network retry recorded"},
    {id: "run-release", label: "Prepare the release notes", status: "paused", checkpoint: "Draft saved"},
    {id: "run-evidence", label: "Collect restart evidence", status: "queued", checkpoint: null},
  ],
  reviews: [{id: "review-restart", label: "Review restart behavior", status: "Needs review"}],
  edges: [{from: "run-checkout", to: "run-evidence"}],
};
const infrastructure = {
  project_id:"infra", project_label:"Infrastructure follow-up", confirmed_at:1795881600,
  tasks:[], reviews:[], edges:[],
  sessions:[{id:"run-capacity", label:"Check build capacity", status:"running", checkpoint:"Capacity measured"}],
};
const projects = [sample, infrastructure].map(item => ({id:item.project_id, label:item.project_label}));
const viewer = {id:"demo-device", label:"Sample handset", role:"viewer", status:"active", last_seen:sample.confirmed_at};
let paired = false;
let cached = null;
let pending = null;
let notifications = false;
const scenario = new URLSearchParams(globalThis.location.search).get("fixture");
let interrupt = scenario === "interrupt";
let projectReads = 0;
const receipts = new Map();
let devices = [{id:"sample-desktop", label:"This sample client", role:"admin", status:"active", last_seen:sample.confirmed_at}, viewer];
const historyNotes = new Map([
  ["run-checkout", [
    "Session started on sample-daemon with worktree isolation.",
    "Checkpoint recorded: Network retry recorded after transient transport drop.",
    "Health probe passed; awaiting final evidence rollup.",
  ]],
  ["run-release", [
    "Session started on sample-daemon for release notes preparation.",
    "Checkpoint recorded: Draft saved for M8 release verification.",
    "Paused by operator pending review sign-off.",
  ]],
  ["run-evidence", [
    "Queued behind Confirm checkout recovery (run-checkout).",
  ]],
  ["review-restart", [
    "Submitted for human review from restart recovery verification.",
    "Observed outcome: pending intent reconciled with original request ID on reconnect.",
  ]],
  ["E8.TS3.T1", [
    "Approved task E8.TS3.T1 ready for remote session dispatch.",
  ]],
]);

const ok = data => ({status:"ok", data});
const error = (code, message) => ({status:"error", code, message});
const previewState = () => ({
  daemon_id: paired ? "sample-daemon" : null, device_id: paired ? "sample-desktop" : null,
  role: paired ? "admin" : null, locked:false, biometric_available:false, snapshot:cached, pending,
});

function fixture(name, args) {
  if (name === "remote_state") return previewState();
  if (name === "remote_take_link") return null;
  if (name === "remote_inspect_invitation") {
    if (args.code === "monst-preview-expired") return {daemon_id:"sample-daemon", expires_at:1};
    if (args.code === "monst-preview-sample") return {daemon_id:"sample-daemon", expires_at:4102444800};
    throw error("invalid_invitation", "Use the sample or expired code in this preview.");
  }
  if (name === "remote_pair") {
    if (args.code === "monst-preview-expired") return error("invitation_expired", "Ask a trusted device for a new invitation.");
    if (args.code !== "monst-preview-sample" || args.expectedDaemon !== "sample-daemon") return error("invalid_invitation", "Check the sample invitation.");
    paired = true;
    return ok({daemon_id:"sample-daemon", device:devices[0]});
  }
  if (name === "remote_notify") throw error("notifications_unavailable", "OS notifications require the installed app.");
  if (name === "remote_set_unlock" || name === "remote_unlock") throw error("biometric_unavailable", "Unlock requires a supported handset.");
  if (name !== "remote_request" || !paired) return error("unauthorized", "Pair a device to continue.");
  const request = args.request;
  const workspace = [sample, infrastructure].find(item => item.project_id === request.project_id);
  if (["snapshot", "detail", "intent", "outcome"].includes(request.op) && !workspace)
    return error("not_found", "This project is unavailable.");
  switch (request.op) {
    case "projects": {
      if (scenario === "revoked" && projectReads++ > 0) {
        paired = false;
        cached = null;
        pending = null;
        return error("revoked", "The sample daemon revoked this device.");
      }
      return ok(projects);
    }
    case "snapshot": cached = structuredClone(workspace); return ok(cached);
    case "detail": {
      const item = [...workspace.sessions, ...workspace.reviews, ...workspace.tasks].find(item => item.id === request.target.id);
      if (!item) return error("not_found", "This sample item is unavailable.");
      const lines = historyNotes.get(item.id) ?? [item.checkpoint ?? "Sample project evidence is ready for inspection."];
      return ok({target:request.target, title:item.label, status:item.status, lines:[...lines]});
    }
    case "intent": {
      const receipt = {request_id:request.request_id, state:"applied", message:"The sample runtime confirmed the action."};
      const session = workspace.sessions.find(item => item.id === request.target?.id);
      const review = workspace.reviews.find(item => item.id === request.target?.id);
      if (session && request.action === "pause") {
        session.status = "paused";
        historyNotes.set(session.id, [...(historyNotes.get(session.id) ?? []), "Operator paused the session."]);
      }
      if (session && request.action === "resume") {
        session.status = "running";
        historyNotes.set(session.id, [...(historyNotes.get(session.id) ?? []), "Operator resumed the session."]);
      }
      if (review && request.action === "approve") {
        review.status = "Approved";
        historyNotes.set(review.id, [...(historyNotes.get(review.id) ?? []), "Operator approved the review."]);
      }
      if (review && request.action === "request_changes") {
        review.status = "Changes requested";
        const note = request.reason ? `Changes requested: ${request.reason}` : "Changes requested.";
        historyNotes.set(review.id, [...(historyNotes.get(review.id) ?? []), note]);
      }
      receipts.set(request.request_id, receipt);
      pending = null;
      if (interrupt) {
        interrupt = false;
        pending = structuredClone(request);
        throw error("transport", "The sample connection ended during submission.");
      }
      return ok(receipt);
    }
    case "outcome": {
      const receipt = receipts.get(request.request_id);
      if (receipt) pending = null;
      return ok(receipt ?? {request_id:request.request_id, state:"unknown"});
    }
    case "preferences": return ok({enabled:notifications});
    case "set_preferences": notifications = request.enabled; return ok({enabled:notifications});
    case "issue_invitation": return ok({code:"monst-preview-expired", expires_at:1});
    case "devices": return ok(devices);
    case "rename_device":
    case "revoke_device": {
      const item = devices.find(item => item.id === request.device_id);
      if (!item) return error("not_found","This sample device is unavailable.");
      if (request.op === "rename_device") item.label = request.label;
      else item.status = "revoked";
      return ok(item);
    }
    default: return error("invalid_request", "Unknown preview operation.");
  }
}

export async function invoke(name, args) {
  if (remote) return remote.invoke(name, args);
  return fixture(name, args ?? {});
}

export function id() { return globalThis.crypto.randomUUID(); }
export function rememberScroll() { return globalThis.scrollY; }
export function restoreScroll(y, focus) {
  requestAnimationFrame(() => requestAnimationFrame(() => {
    document.getElementById(focus)?.focus({preventScroll:true});
    globalThis.scrollTo(0, y);
  }));
}

export async function qrPixels() {
  const file = document.getElementById("qr-file")?.files?.[0];
  if (!file || file.size > 8 * 1024 * 1024) throw new Error("Choose a QR image smaller than 8 MB.");
  const url = URL.createObjectURL(file);
  try {
    const image = new Image();
    image.src = url;
    await image.decode();
    const scale = Math.min(1, 1200 / Math.max(image.naturalWidth, image.naturalHeight));
    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, Math.round(image.naturalWidth * scale));
    canvas.height = Math.max(1, Math.round(image.naturalHeight * scale));
    const context = canvas.getContext("2d");
    context.drawImage(image, 0, 0, canvas.width, canvas.height);
    const rgba = context.getImageData(0, 0, canvas.width, canvas.height).data;
    const data = [];
    for (let pixel = 0; pixel < rgba.length; pixel += 4) {
      data.push(Math.round((rgba[pixel] + rgba[pixel+1] + rgba[pixel+2]) / 3));
    }
    return { width:canvas.width, height:canvas.height, data };
  } finally {
    URL.revokeObjectURL(url);
  }
}

export function onRemoteLink(callback) {
  if (!remote) return;
  globalThis.__TAURI__.event.listen("remote-link-ready", () => callback()).catch(() => {});
}

export function displayTime(seconds) {
  return new Date(seconds * 1000).toLocaleString(undefined, {dateStyle:"medium",timeStyle:"short"});
}

export function isWideViewport() {
  return globalThis.matchMedia?.("(min-width: 1200px)")?.matches ?? true;
}

export function onDesktopViewport(callback) {
  globalThis.matchMedia?.("(max-width: 1023px)").addEventListener("change", event => {
    if (!event.matches) callback();
  });
}

if (typeof document !== "undefined") {
  document.addEventListener("keydown", event => {
    const drawer = document.getElementById("session-drawer");
    if (!drawer) return;
    if (event.key === "Escape") {
      event.preventDefault();
      document.getElementById("session-drawer-close").click();
      return;
    }
    if (event.key !== "Tab") return;
    const selector = 'a[href], button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), summary, [tabindex]:not([tabindex="-1"])';
    const focusables = [...drawer.querySelectorAll(selector)].filter(el => el.offsetParent !== null);
    if (focusables.length === 0) return;
    const first = focusables[0];
    const last = focusables[focusables.length - 1];
    if (event.shiftKey && (document.activeElement === first || !drawer.contains(document.activeElement))) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && (document.activeElement === last || !drawer.contains(document.activeElement))) {
      event.preventDefault();
      first.focus();
    }
  });
}
