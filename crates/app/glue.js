// Laklak's only JavaScript: WebRTC media, synthesized sounds, and the Tauri bridge.
// Everything else — state, UI, networking — is Rust (src/). Rust calls these through wasm-bindgen.

// ------------------------------------------------------------------ calls

let pc = null;
let dc = null;
let handler = null;
let me = 0;
// noise: "off" | "standard" (the browser's own filter) | "strong" (RNNoise, see `denoised`); v: the app version.
// echo, agc: the browser's echo cancellation and automatic gain control on the mic.
let opts = { muted: false, deafened: false, input: "", output: "", camera: "", ptt: false, noise: "strong", echo: true, agc: true, v: "" };
// Screen share: height 0 = the screen's own; kbps 0 = auto (from size and frame rate); motion = keep it smooth
// (drop resolution first) rather than sharp (drop frames first).
let stream = { height: 1080, fps: 30, kbps: 0, motion: false, audio: true };
// Camera: kbps 0 = the browser's own choice (under the server's limit either way).
let camq = { height: 720, fps: 30, kbps: 0 };
// Simulcast: cameras and screens go out as three layers, smallest first (rid, height; 0 = as set). The SFU
// forwards each viewer one of them: the one it picked, or what its connection carries.
const LAYERS = [["l", 360], ["m", 720], ["h", 0]];
// Quality picked per received stream ("<user>:<kind>" -> "auto" | "h" | "m" | "l"); sent again on reconnect.
let layerWants = {};
let pttDown = false;
const local = { mic: null, cam: null, screen: null, screenAudio: null };
const senders = {};
const remote = new Map(); // "uid:kind" -> { stream, track }
const audioEls = new Map(); // "uid:kind" -> <audio>, always muted: Chromium only feeds a remote stream to WebAudio while one plays it
const gainNodes = new Map(); // "uid:kind" -> { src, gain }: what you hear goes through these
// master 0..1 (your overall volume); gains "<user>:<kind>" -> 0..2 (missing = 1).
let volumes = { master: 1, gains: {} };
let actx = null;
let voiceDest = null; // every call gain feeds this; voiceOut plays it, so the output device works where AudioContext has no setSinkId
let voiceOut = null;
const meters = new Map(); // "uid:kind" or "local" -> { analyser, buf, speaking, lastLoud }
let meterTimer = null;

function emit(obj) {
  if (handler) handler(JSON.stringify(obj));
}

export function voiceSetHandler(cb) {
  handler = cb;
}

function micConstraints() {
  return {
    deviceId: opts.input ? { exact: opts.input } : undefined,
    echoCancellation: opts.echo !== false,
    // "strong" leaves the raw sound to RNNoise: it works best on audio no other filter has touched.
    noiseSuppression: opts.noise === "standard",
    autoGainControl: opts.agc !== false,
  };
}

// Every filter off (echo cancellation, gain control, noise suppression): someone playing music. Then the mic goes
// out at 128 kbit/s instead of the browser's ~32 kbit/s for speech.
function micMusic() {
  return opts.echo === false && opts.agc === false && opts.noise === "off";
}

async function applyMicBitrate() {
  const p = senders.mic?.sender.getParameters();
  if (!p?.encodings?.length) return;
  if (micMusic()) p.encodings[0].maxBitrate = 128000;
  else delete p.encodings[0].maxBitrate;
  try { await senders.mic.sender.setParameters(p); } catch (_) {}
}

async function getMic() {
  let raw = null;
  try {
    raw = (await navigator.mediaDevices.getUserMedia({ audio: micConstraints() })).getAudioTracks()[0];
  } catch (e) {
    if (opts.input) {
      // The saved device is gone (unplugged headset): fall back to the default one.
      opts.input = "";
      try {
        raw = (await navigator.mediaDevices.getUserMedia({ audio: micConstraints() })).getAudioTracks()[0];
      } catch (_) {}
    }
  }
  if (!raw) {
    emit({ type: "warn", code: "no_mic" });
    return null;
  }
  return opts.noise === "strong" ? denoised(raw) : raw;
}

// "Strong" noise suppression: the mic goes through RNNoise (denoise.js + laklak_denoise.wasm, next to the app,
// in their own 48 kHz audio context) and the cleaned track is what the call, the meters and mute use. Stopping
// it stops the mic too. If anything here fails, the call just gets the plain mic.
let dnWasm = null;
async function denoised(raw) {
  try {
    const v = "?v=" + opts.v; // a new release never pairs a cached worklet with a new module
    dnWasm = dnWasm || (await (await fetch("laklak_denoise.wasm" + v)).arrayBuffer());
    const ctx = new AudioContext({ sampleRate: 48000 });
    await ctx.audioWorklet.addModule("denoise.js" + v);
    const node = new AudioWorkletNode(ctx, "laklak-denoise", { processorOptions: { wasm: dnWasm }, outputChannelCount: [1] });
    const dest = ctx.createMediaStreamDestination();
    ctx.createMediaStreamSource(new MediaStream([raw])).connect(node).connect(dest);
    if (ctx.state === "suspended") await ctx.resume();
    const track = dest.stream.getAudioTracks()[0];
    const stop = track.stop.bind(track);
    track.stop = () => {
      stop();
      raw.stop();
      ctx.close();
    };
    return track;
  } catch (e) {
    console.warn("Noise suppression unavailable, using the plain microphone:", e);
    return raw;
  }
}

function applyMicEnabled() {
  if (!local.mic) return;
  const live = !opts.muted && !opts.deafened && (!opts.ptt || pttDown);
  local.mic.enabled = live;
}

function ensureAudioContext() {
  if (!actx) {
    actx = new AudioContext();
    if (opts.output && actx.setSinkId) actx.setSinkId(opts.output).catch(() => {});
    // Sleep/wake, an unplugged sink or WebKit "interrupted" suspend it mid-call: wake it again.
    const wake = () => {
      if (!pc) return;
      if (actx.state !== "running") actx.resume().catch(() => {});
      if (voiceOut?.paused) voiceOut.play().catch(() => {}); // autoplay may have blocked it
    };
    actx.onstatechange = wake;
    navigator.mediaDevices?.addEventListener("devicechange", wake);
    addEventListener("pointerdown", wake, true);
  }
  if (actx.state === "suspended") actx.resume();
  return actx;
}

function gainFor(key) {
  return opts.deafened ? 0 : volumes.master * (volumes.gains[key] ?? (key.endsWith(":screen_audio") ? 0 : 1));
}

function applyGains() {
  for (const [key, n] of gainNodes) n.gain.gain.value = gainFor(key);
}

function callOut(ctx) {
  if (!voiceDest) {
    voiceDest = ctx.createMediaStreamDestination();
    voiceOut = document.createElement("audio");
    voiceOut.autoplay = true;
    voiceOut.srcObject = voiceDest.stream;
    voiceOut.style.display = "none";
    document.body.appendChild(voiceOut);
    setOutSink();
    voiceOut.play().catch(() => {}); // retried by wake on the next click if blocked
  }
  return voiceDest;
}

function setOutSink() {
  if (voiceOut?.setSinkId) voiceOut.setSinkId(opts.output || "").catch(() => {});
}

function dropAudio(key) {
  audioEls.get(key)?.remove();
  audioEls.delete(key);
  const n = gainNodes.get(key);
  if (n) {
    n.src.disconnect();
    n.gain.disconnect();
  }
  gainNodes.delete(key);
}

export function voiceSetVolumes(json) {
  volumes = JSON.parse(json);
  applyGains();
}

function addMeter(key, track) {
  try {
    const ctx = ensureAudioContext();
    const src = ctx.createMediaStreamSource(new MediaStream([track]));
    const analyser = ctx.createAnalyser();
    analyser.fftSize = 512;
    src.connect(analyser);
    meters.set(key, { analyser, src, buf: new Float32Array(analyser.fftSize), speaking: false, lastLoud: 0 });
  } catch (_) {}
}

export function voiceMicLevel() {
  const m = meters.get("local");
  return m && m.rms || 0;
}

function startMeters() {
  if (meterTimer) return;
  meterTimer = setInterval(() => {
    const now = performance.now();
    for (const [key, m] of meters) {
      m.analyser.getFloatTimeDomainData(m.buf);
      let sum = 0;
      for (let i = 0; i < m.buf.length; i++) sum += m.buf[i] * m.buf[i];
      const rms = Math.sqrt(sum / m.buf.length);
      m.rms = rms;
      const enabled = key !== "local" || (local.mic && local.mic.enabled);
      if (rms > 0.015 && enabled) m.lastLoud = now;
      const speaking = now - m.lastLoud < 300;
      if (speaking !== m.speaking) {
        m.speaking = speaking;
        const user = key === "local" ? me : Number(key.split(":")[0]);
        emit({ type: "speaking", user, on: speaking });
      }
    }
  }, 80);
}

function onRemoteTrack(e) {
  const stream = e.streams[0];
  // The SFU names streams "<user>-<kind>"; we key them "<user>:<kind>".
  const m = stream && stream.id.match(/^(\d+)[-:]?(mic|cam|screen_audio|screen)$/);
  const key = m ? m[1] + ":" + m[2] : stream ? stream.id : e.track.id;
  const track = e.track;
  // Streams play 150 ms late, so a short capture or network hiccup is smoothed out instead of freezing the picture.
  // Sound and picture get the same delay to stay in sync; voice and cameras stay as quick as they can be.
  // The SFU may reuse a receiver for another kind, so it is set every time (null = the browser's own).
  if (e.receiver && "jitterBufferTarget" in e.receiver) {
    e.receiver.jitterBufferTarget = m && m[2].startsWith("screen") ? 150 : null;
  }
  remote.set(key, { stream: new MediaStream([track]), track });
  if (track.kind === "audio") {
    const el = document.createElement("audio");
    el.autoplay = true;
    el.srcObject = new MediaStream([track]);
    el.muted = true;
    el.style.display = "none";
    document.body.appendChild(el);
    dropAudio(key);
    audioEls.set(key, el);
    const ctx = ensureAudioContext();
    const gain = ctx.createGain();
    gain.gain.value = gainFor(key);
    const src = ctx.createMediaStreamSource(new MediaStream([track]));
    src.connect(gain).connect(callOut(ctx));
    gainNodes.set(key, { src, gain });
    if (key.endsWith(":mic")) addMeter(key, track);
  }
  const changed = () => emit({ type: "tracks" });
  track.onmute = changed;
  track.onunmute = changed;
  track.onended = () => {
    if (remote.get(key)?.track !== track) return; // a newer track took this key
    remote.delete(key);
    dropAudio(key);
    meters.delete(key);
    changed();
  };
  changed();
}

async function onSignal(ev) {
  const msg = JSON.parse(ev.data);
  if (msg.type === "offer") {
    await pc.setRemoteDescription(msg);
    const answer = await pc.createAnswer();
    await pc.setLocalDescription(answer);
    dc.send(JSON.stringify({ type: "answer", sdp: answer.sdp }));
  } else if (msg.type === "answer") {
    await pc.setRemoteDescription(msg);
  }
}

// Join a call. Resolves when the SFU answered; media flows once ICE connects.
export async function voiceJoin(base, token, channel, myId, optsJson) {
  voiceLeave();
  me = myId;
  const o = JSON.parse(optsJson);
  if (o.stream) stream = Object.assign(stream, o.stream);
  if (o.cam) camq = Object.assign(camq, o.cam);
  layerWants = o.layers || {};
  const watching = o.watching;
  delete o.stream;
  delete o.cam;
  delete o.layers;
  delete o.watching;
  if (o.volumes) volumes = o.volumes;
  delete o.volumes;
  opts = Object.assign(opts, o);
  ensureAudioContext();
  local.mic = await getMic();
  // Relay (TURN) servers for networks that block the call server's UDP port, if it has them (older servers: 404).
  let iceServers = [];
  try {
    const r = await fetch(base + "/api/voice/ice", { headers: { Authorization: "Bearer " + token } });
    if (r.ok) iceServers = (await r.json()).ice_servers || [];
  } catch (_) {}
  pc = new RTCPeerConnection({ bundlePolicy: "max-bundle", iceServers });
  const micStream = new MediaStream(local.mic ? [local.mic] : []);
  const order = [
    ["mic", "audio"],
    ["cam", "video"],
    ["screen", "video"],
    ["screen_audio", "audio"],
  ];
  for (const [name, kind] of order) {
    const track = name === "mic" ? local.mic : null;
    const init = { direction: "sendonly", streams: [micStream] };
    if (kind === "video") init.sendEncodings = LAYERS.map(([rid]) => ({ rid }));
    senders[name] = pc.addTransceiver(track || kind, init);
  }
  await preferHardwareH264(senders.screen);
  await applyMicBitrate();
  dc = pc.createDataChannel("signal");
  dc.onmessage = (ev) => onSignal(ev).catch((e) => emit({ type: "warn", code: "reneg", detail: String(e) }));
  dc.onopen = () => Object.keys(layerWants).forEach(sendLayer);
  pc.ontrack = onRemoteTrack;
  pc.onconnectionstatechange = () => emit({ type: "state", state: pc ? pc.connectionState : "closed" });
  applyMicEnabled();
  if (local.mic) addMeter("local", local.mic);
  startMeters();
  const offer = await pc.createOffer();
  await pc.setLocalDescription(offer);
  const tracks = {};
  for (const [name] of order) tracks[senders[name].mid] = name;
  const res = await fetch(base + "/api/channels/" + channel + "/voice", {
    method: "POST",
    headers: { "Content-Type": "application/json", Authorization: "Bearer " + token },
    body: JSON.stringify({ sdp: offer.sdp, tracks, muted: opts.muted, deafened: opts.deafened, watching }),
  });
  if (!res.ok) {
    let body = null;
    try {
      body = await res.json();
    } catch (_) {}
    voiceLeave();
    throw new Error(JSON.stringify({ status: res.status, body })); // Rust translates it
  }
  const answer = await res.json();
  await pc.setRemoteDescription({ type: "answer", sdp: answer.sdp });
}

export function voiceLeave() {
  stopSounds();
  voicePopIn();
  if (meterTimer) clearInterval(meterTimer);
  meterTimer = null;
  meters.clear();
  for (const k of Object.keys(local)) {
    if (local[k]) local[k].stop();
    local[k] = null;
  }
  stopNativeSound();
  for (const key of [...audioEls.keys()]) dropAudio(key);
  if (voiceOut) voiceOut.srcObject = null;
  voiceOut?.remove();
  voiceOut = voiceDest = null;
  remote.clear();
  if (dc) dc.close();
  if (pc) pc.close();
  pc = null;
  dc = null;
  lastConn = null;
}

export function voiceSetMuted(m) {
  opts.muted = m;
  applyMicEnabled();
}

export function voiceSetDeafened(d) {
  opts.deafened = d;
  if (d) stopSounds();
  applyGains();
  applyMicEnabled();
}

export function voiceSetPtt(enabled) {
  opts.ptt = enabled;
  applyMicEnabled();
}

export function voicePtt(down) {
  pttDown = down;
  applyMicEnabled();
}

export async function voiceSetCamera(on) {
  if (!pc) return false;
  if (local.cam) {
    local.cam.stop();
    local.cam = null;
  }
  if (on) local.cam = await openCamera();
  await senders.cam.sender.replaceTrack(local.cam);
  await applyCamLayers();
  emit({ type: "tracks" });
  return !!local.cam;
}

// The camera's layers: the top one is what the camera gives (its size is set on the capture).
async function applyCamLayers() {
  if (!local.cam) return;
  const h = local.cam.getSettings().height || camq.height || 720;
  await setLayers(senders.cam.sender, h, 0, 0, camq.kbps);
}

function cameraConstraints(id) {
  const h = camq.height || 720;
  return { deviceId: id ? { exact: id } : undefined, width: { ideal: Math.round((h * 16) / 9) }, height: { ideal: h }, frameRate: { ideal: camq.fps || 30 } };
}

// Spread one sender's settings over its layers, live (no renegotiation). `srcH` = the capture's height, `h` = the
// top layer's (0 = the capture's own), `fps` 0 = leave it, `kbps` = the top layer's bitrate (0 = the browser's own
// choice); smaller layers get the same bits per pixel. A layer as big as the one above is a duplicate: off.
// An engine without simulcast has one encoding without a rid: it gets the top layer.
async function setLayers(sender, srcH, h, fps, kbps, degradation) {
  const p = sender.getParameters();
  if (!p.encodings || !p.encodings.length) return;
  const top = h && srcH > h ? h : srcH;
  for (const e of p.encodings) {
    const want = (LAYERS.find(([rid]) => rid === e.rid) || [])[1] || 0;
    const lh = want && want < top ? want : top;
    e.active = !e.rid || e.rid === "h" || lh < top;
    e.scaleResolutionDownBy = srcH / lh;
    if (fps) e.maxFramerate = fps;
    if (kbps) e.maxBitrate = Math.round(Math.max(150, kbps * (lh / top) ** 2) * 1000);
    else delete e.maxBitrate;
  }
  if (degradation) p.degradationPreference = degradation;
  try {
    await sender.setParameters(p);
  } catch (_) {
    // Older engines refuse degradationPreference; the rest still applies.
    delete p.degradationPreference;
    try { await sender.setParameters(p); } catch (_) {}
  }
}

// Screen shares go out as H.264 when this computer encodes it in hardware: software VP8 at 1440p60 (three layers)
// takes so much CPU that the game drops frames along with the stream. Without a hardware encoder (or an engine that
// can't tell) nothing changes. The call server forwards H.264 as is.
async function preferHardwareH264(transceiver) {
  try {
    const info = await navigator.mediaCapabilities.encodingInfo({
      type: "webrtc",
      video: { contentType: "video/H264;profile-level-id=42e01f;packetization-mode=1", width: 1920, height: 1080, bitrate: 6e6, framerate: 60 },
    });
    if (!info.supported || !info.powerEfficient) return;
    const codecs = RTCRtpSender.getCapabilities("video").codecs;
    const h264 = codecs.filter((c) => c.mimeType === "video/H264" && /packetization-mode=1/.test(c.sdpFmtpLine || ""));
    if (!h264.length) return;
    // Only H.264 (plus resend / error correction), so the server's answer can't pick another codec first.
    transceiver.setCodecPreferences([...h264, ...codecs.filter((c) => /\/(rtx|red|ulpfec)$/i.test(c.mimeType))]);
  } catch (_) {}
}

// What "auto" means for a screen share: 0.1 bit per pixel per frame, 1–15 Mbit/s (1080p30 ≈ 6 Mbit/s). Less and
// the encoder shrinks the picture on busy screens; encoders still go lower when the network asks.
function autoKbps(w, h, fps) {
  return Math.round(Math.min(15000, Math.max(1000, (w * h * fps * 0.1) / 1000)));
}

// Apply `stream` to the screen being shared, live: frame rate on the capture, size / frame rate / bitrate on the
// encoder, and what to give up first when the network or the computer can't keep up.
async function applyStream() {
  const t = local.screen;
  if (!t || !pc) return;
  try { await t.applyConstraints({ frameRate: { ideal: stream.fps, max: stream.fps } }); } catch (_) {}
  t.contentHint = stream.motion ? "motion" : "detail";
  const src = t.getSettings();
  const srcH = src.height || 1080;
  const srcW = src.width || Math.round((srcH * 16) / 9);
  const top = stream.height && srcH > stream.height ? stream.height : srcH;
  const kbps = stream.kbps || autoKbps((srcW * top) / srcH, top, stream.fps);
  await setLayers(senders.screen.sender, srcH, top, stream.fps, kbps, stream.motion ? "maintain-framerate" : "maintain-resolution");
}

export async function voiceSetStream(json) {
  stream = Object.assign(stream, JSON.parse(json));
  if (local.screenAudio) local.screenAudio.enabled = stream.audio;
  await applyStream();
}

// Camera quality from Settings; a camera that's on changes in place.
export async function voiceSetCameraQuality(json) {
  camq = Object.assign(camq, JSON.parse(json));
  if (pc && local.cam) {
    const c = cameraConstraints(opts.camera);
    try { await local.cam.applyConstraints({ width: c.width, height: c.height, frameRate: c.frameRate }); } catch (_) {}
    await applyCamLayers();
  }
}

// Which layer to receive of someone's camera or screen ("<user>:<kind>"): "auto", "h" (as sent), "m" (720p) or
// "l" (360p). The SFU switches on the next keyframe.
function sendLayer(key) {
  const [user, kind] = key.split(":");
  if (dc && dc.readyState === "open") dc.send(JSON.stringify({ type: "layer", user: Number(user), kind, want: layerWants[key] }));
}

export function voiceSetLayer(key, want) {
  layerWants[key] = want;
  sendLayer(key);
}

// What a video stream is doing right now: "local:screen" / "local:cam" (what you send) or "<user>:screen" /
// "<user>:cam" (what you receive). Bitrate is measured between two calls.
const lastBytes = new Map();
export async function voiceStats(key) {
  if (!pc) return "null";
  let obj = null;
  if (key.startsWith("local:")) obj = senders[key.slice(6)]?.sender;
  else {
    const r = remote.get(key);
    obj = r ? pc.getReceivers().find((x) => x.track === r.track) : null;
  }
  if (!obj) return "null";
  let rtp = null;
  let bytes = 0;
  let report;
  try { report = await obj.getStats(); } catch (_) { return "null"; }
  // Sending simulcast there's one entry per layer: show the biggest, and the upload of all of them.
  report.forEach((x) => {
    if ((x.type === "outbound-rtp" || x.type === "inbound-rtp") && x.kind === "video") {
      bytes += x.bytesSent ?? x.bytesReceived ?? 0;
      if (!rtp || (x.frameHeight || 0) > (rtp.frameHeight || 0)) rtp = x;
    }
  });
  if (!rtp) return "null";
  const codec = rtp.codecId ? report.get(rtp.codecId) : null;
  const prev = lastBytes.get(key);
  lastBytes.set(key, { bytes, ts: rtp.timestamp });
  const kbps = prev && rtp.timestamp > prev.ts ? Math.round(((bytes - prev.bytes) * 8) / (rtp.timestamp - prev.ts)) : 0;
  return JSON.stringify({
    width: rtp.frameWidth || 0,
    height: rtp.frameHeight || 0,
    fps: Math.round(rtp.framesPerSecond || 0),
    kbps: Math.max(0, kbps),
    codec: codec && codec.mimeType ? codec.mimeType.split("/")[1] : "",
    limit: rtp.qualityLimitationReason || "none",
  });
}

// Connection quality for the voice card: ping, loss, jitter and what flows each way, measured between two calls.
let lastConn = null;
export async function voiceConn() {
  if (!pc) return "null";
  let report;
  try { report = await pc.getStats(); } catch (_) { return "null"; }
  const ids = {}; // receiver track id -> "<user>:mic"
  remote.forEach((r, k) => { if (k.endsWith(":mic")) ids[r.track.id] = k.slice(0, -4); });
  let pair = null, up = 0, rtp = {};
  const n = { out: 0, outVoice: 0, in: 0, lost: 0, got: 0, jitter: 0, streams: 0, mic: {} };
  report.forEach((x) => {
    if (x.type === "candidate-pair" && x.state === "succeeded" && (x.selected || x.nominated) && x.currentRoundTripTime != null) pair = x;
    else if (x.type === "remote-inbound-rtp" && x.kind === "audio") up = Math.max(up, (x.fractionLost || 0) * 100);
    else if (x.type === "outbound-rtp") {
      n.out += x.bytesSent || 0;
      if (x.kind === "audio") n.outVoice += x.bytesSent || 0;
    } else if (x.type === "inbound-rtp") {
      n.in += x.bytesReceived || 0;
      rtp[x.id] = x.bytesReceived || 0;
      if (x.kind === "audio") {
        n.lost += x.packetsLost || 0;
        n.got += x.packetsReceived || 0;
        n.jitter = Math.max(n.jitter, (x.jitter || 0) * 1000);
        if (ids[x.trackIdentifier]) n.mic[ids[x.trackIdentifier]] = [x.packetsLost || 0, x.packetsReceived || 0];
      }
    }
  });
  const ts = performance.now();
  const p = lastConn;
  lastConn = { ts, n, rtp };
  report.forEach((x) => { if (x.type === "inbound-rtp" && x.kind === "video" && p && (rtp[x.id] || 0) > (p.rtp[x.id] || 0)) n.streams++; });
  const dt = p ? ts - p.ts : 0;
  const kbps = (a, b) => (dt > 0 ? Math.max(0, Math.round(((a - b) * 8) / dt)) : 0);
  const pct = (l, g, pl, pg) => (l - pl) + (g - pg) > 0 ? (Math.max(0, l - pl) * 100) / ((l - pl) + (g - pg)) : 0;
  const mic_loss = {};
  if (p) for (const u in n.mic) if (p.n.mic[u]) mic_loss[u] = pct(n.mic[u][0], n.mic[u][1], p.n.mic[u][0], p.n.mic[u][1]);
  return JSON.stringify({
    rtt_ms: pair ? pair.currentRoundTripTime * 1000 : 0,
    loss_pct: Math.max(up, p ? pct(n.lost, n.got, p.n.lost, p.n.got) : 0),
    jitter_ms: n.jitter,
    voice_kbps: p ? kbps(n.outVoice, p.n.outVoice) : 0,
    send_kbps: p ? kbps(n.out, p.n.out) : 0,
    recv_kbps: p ? kbps(n.in, p.n.in) : 0,
    recv_streams: n.streams,
    mic_loss,
  });
}

// The chosen camera, or the default one if it was unplugged.
async function openCamera() {
  try {
    return (await navigator.mediaDevices.getUserMedia({ video: cameraConstraints(opts.camera) })).getVideoTracks()[0];
  } catch (e) {
    if (!opts.camera) throw e;
    return (await navigator.mediaDevices.getUserMedia({ video: cameraConstraints("") })).getVideoTracks()[0];
  }
}

// Pick another camera; if it's on in a call, swap it in place (no renegotiation).
export async function voiceSetCameraDevice(id) {
  if (id === opts.camera) return;
  opts.camera = id;
  if (pc && local.cam) {
    const old = local.cam;
    local.cam = await openCamera();
    await senders.cam.sender.replaceTrack(local.cam);
    old.stop();
    emit({ type: "tracks" });
  }
}

// Settings preview, independent of any call.
let preview = null;
export async function cameraPreview(el, id) {
  cameraPreviewStop();
  preview = await navigator.mediaDevices.getUserMedia({ video: cameraConstraints(id) });
  el.srcObject = preview;
}

export function cameraPreviewStop() {
  if (preview) preview.getTracks().forEach((t) => t.stop());
  preview = null;
}

// `noSound`: this once, share without sound whatever Share sound says (after the system refused the sound).
export async function voiceSetScreen(on, noSound) {
  if (!pc) return false;
  // Pick first: a cancelled picker throws here and leaves the current share running.
  // Windows desktop app: the sound is captured natively (nativeSound below), so the picker asks for the picture only.
  const native = stream.audio && !noSound && nativeSoundSupported();
  const audio = stream.audio && !noSound && !native;
  let s = null;
  if (on) {
    try {
      s = await navigator.mediaDevices.getDisplayMedia({
        video: { frameRate: { ideal: stream.fps, max: stream.fps } },
        audio,
        surfaceSwitching: "include",
      });
    } catch (e) {
      // Anything but a cancel while sound was asked for is the system refusing to capture the computer's sound
      // (Windows: NotReadableError / AbortError): the whole share fails with it, so say so.
      if (audio && e.name !== "NotAllowedError") throw new Error("screen_audio");
      throw e;
    }
  }
  for (const k of ["screen", "screenAudio"]) {
    if (local[k]) {
      local[k].onended = null;
      local[k].stop();
      local[k] = null;
    }
  }
  stopNativeSound();
  if (s) {
    // Windows desktop app: hide WebView2's own "… is sharing your screen" bar; the call bar has the stop button.
    if (isTauri()) window.__TAURI__.core.invoke("hide_share_bar").catch(() => {});
    local.screen = s.getVideoTracks()[0];
    // Native sound failing only means a share without sound (the share panel says so).
    local.screenAudio = native ? await nativeSound(local.screen) : s.getAudioTracks()[0] || null;
    local.screen.contentHint = stream.motion ? "motion" : "detail";
    // The browser's own "Stop sharing" button.
    local.screen.onended = () => emit({ type: "screen_ended" });
  }
  await senders.screen.sender.replaceTrack(local.screen);
  await senders.screen_audio.sender.replaceTrack(local.screenAudio);
  await applyStream();
  emit({ type: "tracks" });
  return !!local.screen;
}

// Share sound on Windows, captured by the desktop app (crates/desktop/src/share_audio.rs): a shared window's own
// sound, or for a whole screen everything but Laklak (no call echo). WebView2's share sound often fails and can't
// leave Laklak out. 48 kHz stereo 16-bit PCM arrives in ~10 ms chunks and becomes the share's sound track.
let nativeSoundOn = false;

function stopNativeSound() {
  if (!nativeSoundOn) return;
  nativeSoundOn = false;
  window.__TAURI__.core.invoke("share_audio_stop").catch(() => {});
}

function nativeSoundSupported() {
  return isTauri() && /Windows/.test(navigator.userAgent) && typeof MediaStreamTrackGenerator === "function";
}

async function nativeSound(video) {
  const set = video.getSettings();
  // Chromium names a shared window "window:<handle>:0"; failing that, its title is the track's label.
  const id = `${set.deviceId || ""} ${video.label}`.match(/window:(\d+)/);
  const args = set.displaySurface === "window" ? (id ? { hwnd: Number(id[1]) } : { title: video.label }) : {};
  const gen = new MediaStreamTrackGenerator({ kind: "audio" });
  const writer = gen.writable.getWriter();
  let t = 0;
  const ch = new window.__TAURI__.core.Channel();
  ch.onmessage = (m) => {
    const buf = m instanceof ArrayBuffer ? m : new Uint8Array(m).buffer;
    const frames = buf.byteLength / 4;
    const data = new AudioData({ format: "s16", sampleRate: 48000, numberOfChannels: 2, numberOfFrames: frames, timestamp: t, data: buf });
    t += (frames * 1e6) / 48000;
    writer.write(data).catch(() => {});
  };
  try {
    await window.__TAURI__.core.invoke("share_audio_start", { ...args, onData: ch });
  } catch (e) {
    console.warn("laklak share sound:", e, set.displaySurface, set.deviceId, video.label);
    gen.stop();
    return null;
  }
  console.info("laklak share sound: native", set.displaySurface, args);
  nativeSoundOn = true;
  return gen;
}

// Show a stream in a <video>: "local:cam", "local:screen" or "<user>:cam" / "<user>:screen".
export function voiceAttach(el, key) {
  let stream = null;
  if (key === "local:cam" && local.cam) stream = new MediaStream([local.cam]);
  else if (key === "local:screen" && local.screen) stream = new MediaStream([local.screen]);
  else if (remote.has(key)) stream = remote.get(key).stream;
  if (el.srcObject !== stream) el.srcObject = stream;
}

export function voiceHas(key) {
  if (key === "local:cam") return !!local.cam;
  if (key === "local:screen") return !!local.screen;
  if (key === "local:screen_audio") return !!local.screenAudio;
  const r = remote.get(key);
  return !!r && r.track.readyState === "live" && !r.track.muted;
}

export async function voiceDevices() {
  try {
    const list = await navigator.mediaDevices.enumerateDevices();
    return JSON.stringify(list.map((d) => ({ kind: d.kind, id: d.deviceId, label: d.label || d.kind })));
  } catch (_) {
    return "[]";
  }
}

export async function voiceSetDevices(input, output, noise, echo, agc) {
  const changed = input !== opts.input || noise !== opts.noise || echo !== opts.echo || agc !== opts.agc;
  opts.input = input;
  opts.output = output;
  opts.noise = noise;
  opts.echo = echo;
  opts.agc = agc;
  // UI sounds play through `actx` (calls through voiceOut); "" is the system default. WebKit has no AudioContext.setSinkId: they stay on the default.
  if (actx && actx.setSinkId) actx.setSinkId(output).catch(() => {});
  setOutSink();
  if (pc && changed) {
    const old = local.mic;
    local.mic = await getMic();
    await senders.mic.sender.replaceTrack(local.mic);
    if (old) old.stop();
    // The new meter starts quiet and only reports changes: turn the old one's speaking ring off first.
    if (meters.get("local")?.speaking) emit({ type: "speaking", user: me, on: false });
    meters.delete("local");
    if (local.mic) addMeter("local", local.mic);
    applyMicEnabled();
    await applyMicBitrate();
  }
}

// ------------------------------------------------------------------ sounds (synthesized, no assets)

function tone(freqs, dur = 0.12, gap = 0.08, vol = 0.12, type = "sine") {
  try {
    const ctx = ensureAudioContext();
    let t = ctx.currentTime + 0.01;
    for (const f of freqs) {
      const o = ctx.createOscillator();
      const g = ctx.createGain();
      o.type = type;
      o.frequency.value = f;
      g.gain.setValueAtTime(0, t);
      g.gain.linearRampToValueAtTime(vol, t + 0.01);
      g.gain.exponentialRampToValueAtTime(0.0001, t + dur);
      o.connect(g).connect(ctx.destination);
      o.start(t);
      o.stop(t + dur + 0.02);
      t += gap;
    }
  } catch (_) {}
}

function sweep(f0, f1, dur, vol) {
  try {
    const ctx = ensureAudioContext();
    const t = ctx.currentTime + 0.01;
    const o = ctx.createOscillator();
    const g = ctx.createGain();
    o.frequency.setValueAtTime(f0, t);
    o.frequency.exponentialRampToValueAtTime(f1, t + dur);
    g.gain.setValueAtTime(0, t);
    g.gain.linearRampToValueAtTime(vol, t + 0.005);
    g.gain.exponentialRampToValueAtTime(0.0001, t + dur);
    o.connect(g).connect(ctx.destination);
    o.start(t);
    o.stop(t + dur + 0.02);
  } catch (_) {}
}

// Audio starts suspended until the first click or key press (browser autoplay rules); wake it then, so the
// first notification sound isn't swallowed. The desktop app also lifts the rule for its webview.
for (const ev of ["pointerdown", "keydown"]) {
  addEventListener(ev, () => { try { ensureAudioContext(); } catch (_) {} }, { once: true, capture: true });
}

const SOUNDS = {
  "message-chime": () => tone([880, 1320], 0.14, 0.07, 0.08),
  "message-pop": () => sweep(520, 1100, 0.09, 0.14),
  "message-soft": () => tone([523, 659], 0.22, 0.1, 0.07, "triangle"),
  "message-ping": () => tone([1568], 0.25, 0, 0.06),
  join: () => tone([523, 784], 0.16, 0.09),
  leave: () => tone([784, 523], 0.16, 0.09),
  mute: () => tone([440], 0.08, 0, 0.08),
  unmute: () => tone([660], 0.08, 0, 0.08),
  connect: () => tone([523, 659, 784], 0.14, 0.08),
  disconnect: () => tone([784, 659, 523], 0.14, 0.08),
  preset: () => tone([659, 988], 0.1, 0.07, 0.07),
  "stream-start": () => tone([587, 880, 1175], 0.1, 0.06, 0.07),
  "stream-stop": () => tone([1175, 880, 587], 0.1, 0.06, 0.07),
  watching: () => tone([988, 1319], 0.1, 0.06, 0.06),
};

export function playSound(name) {
  SOUNDS[name]?.();
}

// ------------------------------------------------------------------ soundboard (clips from the server)

// ponytail: decoded clips stay cached for the session (≤ 24 per Space, ≤ 5 s each); evict if Spaces grow many sounds.
const clips = new Map(); // url -> Promise<AudioBuffer>
const liveSounds = new Set(); // sources playing now
let soundGen = 0; // bumped by stopSounds: a clip still loading then doesn't start

function stopSounds() {
  soundGen++;
  for (const src of liveSounds) {
    try { src.stop(); } catch (_) {}
  }
  liveSounds.clear();
}

// Plays a soundboard clip at `gain`, at most `maxMs` (the length the uploader's app measured), into the call's
// output while in a call (so it follows the chosen output device), else the default output.
export async function soundPlay(url, gain, maxMs) {
  try {
    const gen = soundGen;
    const ctx = ensureAudioContext();
    let clip = clips.get(url);
    if (!clip) {
      clip = fetch(url)
        .then((r) => { if (!r.ok) throw new Error(`HTTP ${r.status}`); return r.arrayBuffer(); })
        .then((b) => ctx.decodeAudioData(b));
      clips.set(url, clip);
      clip.catch(() => clips.delete(url)); // a later play retries
    }
    const buffer = await clip;
    if (gen !== soundGen) return; // deafened or left the call while it loaded
    const src = ctx.createBufferSource();
    src.buffer = buffer;
    const g = ctx.createGain();
    g.gain.value = gain;
    src.connect(g).connect(voiceDest || ctx.destination);
    src.onended = () => liveSounds.delete(src);
    liveSounds.add(src);
    src.start(0, 0, maxMs / 1000);
  } catch (e) {
    console.warn("soundboard:", e);
  }
}

// A clip's length in ms as this browser decodes it, -1 if it can't.
export async function soundDuration(blob) {
  try {
    const buffer = await ensureAudioContext().decodeAudioData(await blob.arrayBuffer());
    return buffer.duration * 1000;
  } catch (_) {
    return -1;
  }
}

let ringTimer = null;
export function ring(on) {
  if (ringTimer) clearInterval(ringTimer);
  ringTimer = null;
  if (on) {
    const r = () => tone([660, 880, 660, 880], 0.18, 0.2, 0.1);
    r();
    ringTimer = setInterval(r, 2500);
  }
}

// ------------------------------------------------------------------ desktop (Tauri) bridge

export function isTauri() {
  return !!(window.__TAURI__ && window.__TAURI__.core);
}

export async function tauriInvoke(cmd, argsJson) {
  if (!isTauri()) return null;
  try {
    return await window.__TAURI__.core.invoke(cmd, JSON.parse(argsJson));
  } catch (e) {
    console.warn("laklak desktop:", cmd, e);
    return null;
  }
}

// "main" or "overlay" (the in-game overlay window loads this same app); empty outside the desktop app.
export function windowLabel() {
  return isTauri() && window.__TAURI__.window ? window.__TAURI__.window.getCurrentWindow().label : "";
}

export function tauriListen(event, cb) {
  return isTauri() ? window.__TAURI__.event.listen(event, (e) => cb(JSON.stringify(e.payload))) : Promise.resolve();
}

// Our own title bar (the window has no native frame): "min", "max" (toggle) or "close" (tray rules apply).
export function windowAction(action) {
  const w = isTauri() && window.__TAURI__.window && window.__TAURI__.window.getCurrentWindow();
  if (!w) return;
  (action === "min" ? w.minimize() : action === "max" ? w.toggleMaximize() : w.close()).catch((e) => console.warn("laklak window:", e));
}

export function isAndroid() {
  return /Android/i.test(navigator.userAgent);
}

// The Android app's installer (MainActivity.kt): "com.android.vending" when it came from Google Play.
export function androidInstaller() {
  try {
    return (window.LaklakAndroid && window.LaklakAndroid.installer()) || "";
  } catch (e) {
    return "";
  }
}

// ------------------------------------------------------------------ app icon + unread badge
// Drawn here because a canvas has fonts: the tray and taskbar badges carry a real number.

// Tile gradient stops (spread evenly, corner to corner) and the L's colour per icon variant; names match
// `APP_ICONS` in settings.rs. Classic (fg null) is the brand icon: the gradient L on indigo, as assets/logo.svg.
const APP_ICONS = {
  classic: [["#1f2040", "#1a1b34", "#13142b"], null],
  midnight: [["#3a3c44", "#1b1c20", "#000000"], "#ffffff"],
  snow: [["#ffffff", "#eef0f4", "#d5d9e0"], "#c04d7e"],
  sunset: [["#ffb35c", "#f0617a", "#8e3fa8"], "#ffffff"],
  ocean: [["#5ee0d0", "#2b8cff", "#1f3fa8"], "#ffffff"],
  forest: [["#8be09b", "#2f9e5b", "#17543a"], "#ffffff"],
  candy: [["#ffa3d7", "#c86cf0", "#6c5ce7"], "#ffffff"],
  gold: [["#ffe08a", "#f0a030", "#a8541a"], "#ffffff"],
  crimson: [["#ff7a7a", "#da373c", "#7a161b"], "#ffffff"],
  mint: [["#d6fbe9", "#86e0c4", "#3fb39a"], "#0f3d33"],
  // The logo inverted: dark L on the brand gradient (board TrayIcon).
  inverted: [["#9e00ad", "#30d5c8"], "#0c0c22"],
};

// The boom L, centred on the 512 tile at 62% of its height. Same geometry as assets/logo.svg and `LOGO_L`
// in ui/icons.rs. fg null = the brand gradient, purple to turquoise.
const LOGO_L = (fg) =>
  `<defs><linearGradient id="lk" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="1" y2="0" gradientTransform="matrix(43.942506 150.684736 -150.684736 43.942506 244.909138 445.353444)">` +
  `<stop offset="0" stop-color="#9e00ad"/><stop offset="1" stop-color="#30d5c8"/></linearGradient></defs>` +
  `<g transform="translate(256 256) scale(1.3) translate(-350.5 -487.5)">` +
  `<path transform="matrix(.999935 -.011392 .011392 .999935 75.072378 16.933639)" d="M344.281,596.038C325.183,595.901 336.857,595.692 317.013,595C312.123,594.83 232.362,591.306 228.941,589.46C225.519,587.615 222.722,585.049 220.55,581.762C218.378,578.475 216.782,574.265 215.764,569.132C214.745,564 193.01,470.683 193.01,463.225L173.169,368.598C172.806,365.466 172.674,362.838 173.231,360.223C173.788,357.609 175.288,355.466 177.729,353.793C180.17,352.121 184.178,351.285 189.753,351.285C195.366,351.285 199.364,352.111 201.747,353.765C204.131,355.418 205.611,357.571 206.188,360.223C206.765,362.876 207.375,365.5 207.827,368.598L227.668,461.437C227.668,464.013 249.018,553.13 249.268,554.744C249.518,556.359 249.989,557.618 250.681,558.522C251.373,559.425 299.979,561.995 301.238,562.014C309.748,562.147 315.64,545.771 322.991,545.985C329.813,546.183 343.417,546.921 351.967,547.418C367.884,548.344 365.413,553.419 365.654,570.796C365.893,588.083 357.279,596.131 344.281,596.038Z" fill="${fg || "url(#lk)"}"/></g>`;

export function appIconUrl(name) {
  const [stops, fg] = APP_ICONS[name] || APP_ICONS.classic;
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512"><defs>` +
    `<linearGradient id="bg" x1="0" y1="0" x2="512" y2="512" gradientUnits="userSpaceOnUse">` +
    stops.map((c, i) => `<stop offset="${i / (stops.length - 1)}" stop-color="${c}"/>`).join("") +
    `</linearGradient></defs><rect width="512" height="512" rx="116" fill="url(#bg)"/>${LOGO_L(fg)}</svg>`;
  return "data:image/svg+xml;charset=utf-8," + encodeURIComponent(svg);
}

const iconImages = new Map();
function iconImage(name) {
  if (!iconImages.has(name)) {
    const img = new Image();
    img.src = appIconUrl(name);
    iconImages.set(name, img.decode().then(() => img));
  }
  return iconImages.get(name);
}

// Red disc at (cx, cy), with the count in it (9+ past nine) or plain when count is 0.
function badge(g, cx, cy, r, count) {
  g.beginPath();
  g.arc(cx, cy, r, 0, Math.PI * 2);
  g.fillStyle = "#e5383d";
  g.fill();
  if (count > 0) {
    const text = count > 9 ? "9+" : String(count);
    g.fillStyle = "#fff";
    g.textAlign = "center";
    g.textBaseline = "middle";
    g.font = `700 ${Math.round(r * (text.length > 1 ? 1.2 : 1.5))}px "Segoe UI", Inter, system-ui, sans-serif`;
    g.fillText(text, cx, cy + r * 0.08);
  }
}

async function renderIcon(name, size, count, dot) {
  const c = document.createElement("canvas");
  c.width = c.height = size;
  const g = c.getContext("2d");
  g.drawImage(await iconImage(name), 0, 0, size, size);
  if (count > 0 || dot) {
    const r = size * (count > 0 ? 0.3 : 0.2);
    // Cut a ring around the badge so it reads on any icon colour.
    g.save();
    g.globalCompositeOperation = "destination-out";
    g.beginPath();
    g.arc(size - r, size - r, r + size * 0.06, 0, Math.PI * 2);
    g.fill();
    g.restore();
    badge(g, size - r, size - r, r, count);
  }
  return c;
}

// The Windows taskbar overlay: just the badge, full size (Windows shrinks it onto the icon's corner).
function overlay(count) {
  const c = document.createElement("canvas");
  c.width = c.height = 32;
  badge(c.getContext("2d"), 16, 16, count > 0 ? 16 : 10, count);
  return c;
}

const pixels = (c) => Array.from(c.getContext("2d").getImageData(0, 0, c.width, c.height).data);

function setFavicon(url) {
  let l = document.querySelector('link[rel~="icon"]');
  if (!l) {
    l = document.createElement("link");
    l.rel = "icon";
    document.head.append(l);
  }
  l.href = url;
}

// Unread badge: on the tray icon and taskbar (desktop app), or on the tab icon (browser).
// `count` = mentions + unread DMs; `dot` = something else is unread.
export async function showBadge(name, count, dot) {
  try {
    if (isTauri()) {
      const tray = await renderIcon(name, 32, count, dot);
      const over = count > 0 || dot ? { rgba: pixels(overlay(count)), size: 32 } : null;
      await window.__TAURI__.core.invoke("set_badge", { count, tray: { rgba: pixels(tray), size: 32 }, overlay: over });
    } else {
      setFavicon((await renderIcon(name, 64, count, dot)).toDataURL());
    }
  } catch (e) {
    console.warn("laklak badge:", e);
  }
}

// Window / taskbar icon in the desktop app.
export async function showAppIcon(name) {
  try {
    if (isTauri()) {
      const c = await renderIcon(name, 128, 0, false);
      await window.__TAURI__.core.invoke("set_app_icon", { icon: { rgba: pixels(c), size: 128 } });
    }
  } catch (e) {
    console.warn("laklak icon:", e);
  }
}

// ------------------------------------------------------------------ pop out a stream (picture-in-picture)
export function voiceCanPopOut() {
  return !!document.pictureInPictureEnabled;
}

export async function voicePopOut(el) {
  try {
    await el.requestPictureInPicture();
    el.addEventListener("leavepictureinpicture", () => emit({ type: "pip", on: false }), { once: true });
    return true;
  } catch (e) {
    return false;
  }
}

export function voicePopIn() {
  if (document.pictureInPictureElement) document.exitPictureInPicture().catch(() => {});
}

// Tells the Android activity a watched stream is focused, so leaving the app opens the system's small window.
export function androidSetWatching(on) {
  try {
    if (window.LaklakAndroid && window.LaklakAndroid.setWatching) window.LaklakAndroid.setWatching(on);
  } catch (e) {}
}

// Search: mark the words you looked for inside `root` (CSS Custom Highlight API, so the DOM Leptos
// owns is untouched). No words = clear.
export function highlightWords(root, words) {
  if (!window.CSS?.highlights) return;
  if (!root || !words.length) return CSS.highlights.delete("search");
  const re = new RegExp(words.map((w) => w.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("|"), "giu");
  const ranges = [];
  const walk = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let n; (n = walk.nextNode()); ) {
    for (const m of n.data.matchAll(re)) {
      const r = new Range();
      r.setStart(n, m.index);
      r.setEnd(n, m.index + m[0].length);
      ranges.push(r);
    }
  }
  CSS.highlights.set("search", new Highlight(...ranges));
}

// Profile photos: copy an image to the clipboard as PNG (a GIF's first frame). The PNG goes in as a promise, so
// the click's user activation still counts when it resolves. true = copied.
export async function copyImage(url) {
  try {
    const png = fetch(url)
      .then((r) => r.blob())
      .then(async (blob) => {
        if (blob.type === "image/png") return blob;
        const bmp = await createImageBitmap(blob);
        const c = document.createElement("canvas");
        c.width = bmp.width;
        c.height = bmp.height;
        c.getContext("2d").drawImage(bmp, 0, 0);
        return new Promise((ok, fail) => c.toBlob((b) => (b ? ok(b) : fail()), "image/png"));
      });
    await navigator.clipboard.write([new ClipboardItem({ "image/png": png })]);
    return true;
  } catch {
    return false;
  }
}
