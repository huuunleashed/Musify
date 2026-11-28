import os from 'node:os';
import fs from 'node:fs';
import fsp from 'node:fs/promises';
import path from 'node:path';
import {
  initPowerLogStore,
  recordPowerSample,
  getPowerSummary,
  updatePowerConfig,
  flushPowerLogSync,
} from './powerLogStore.js';

export { updatePowerConfig, getPowerSummary };

const MAX_HISTORY_POINTS = 30;
const SAMPLE_INTERVAL_MS = 10_000;

let prevCpuTimes = null;
let lastCpuPercent = 0;

let prevNetSample = null;
let lastNetRates = { rxBytesPerSec: null, txBytesPerSec: null, interfaceCount: 0 };

let prevRaplSamples = new Map();
let lastRaplReading = null; // { watts, source, domains: [{ name, watts }] }

let lastEventLoopLagMs = 0;
let history = [];
let samplerTimer = null;
let lagTimer = null;

function isHostSysMounted() {
  if (process.platform !== 'linux') return false;
  try {
    return fs.existsSync('/host/sys/class');
  } catch {
    return false;
  }
}

function resolveSysRoot() {
  return isHostSysMounted() ? '/host/sys' : '/sys';
}

function resolveProcRoot() {
  if (process.platform !== 'linux') return '/proc';
  try {
    if (fs.existsSync('/host/proc/meminfo')) return '/host/proc';
  } catch {
    // ignore
  }
  return '/proc';
}

function round1(n) {
  return Number.isFinite(n) ? Math.round(n * 10) / 10 : null;
}

function round2(n) {
  return Number.isFinite(n) ? Math.round(n * 100) / 100 : null;
}

function readCpuTotals() {
  const cpus = os.cpus() || [];
  let idle = 0;
  let total = 0;
  for (const cpu of cpus) {
    const t = cpu.times || {};
    idle += t.idle || 0;
    total += (t.user || 0) + (t.nice || 0) + (t.sys || 0) + (t.irq || 0) + (t.idle || 0);
  }
  return { idle, total, count: cpus.length, model: cpus[0]?.model || 'Unknown CPU', speedMhz: cpus[0]?.speed || 0 };
}

function computeCpuPercent() {
  const current = readCpuTotals();
  if (!prevCpuTimes) {
    prevCpuTimes = current;
    // Estimate initial load from 1-min loadavg if available (POSIX)
    const load1 = os.loadavg?.()[0] || 0;
    if (current.count > 0 && load1 > 0) {
      lastCpuPercent = Math.min(100, round1((load1 / current.count) * 100));
    }
    return { ...current, usagePercent: lastCpuPercent };
  }
  const idleDelta = current.idle - prevCpuTimes.idle;
  const totalDelta = current.total - prevCpuTimes.total;
  prevCpuTimes = current;
  if (totalDelta > 0) {
    const busy = Math.max(0, Math.min(100, ((totalDelta - idleDelta) / totalDelta) * 100));
    lastCpuPercent = round1(busy);
  }
  return { ...current, usagePercent: lastCpuPercent };
}

async function readTextSafe(filePath) {
  try {
    return (await fsp.readFile(filePath, 'utf8')).trim();
  } catch {
    return null;
  }
}

async function readMemoryInfo() {
  const totalBytes = os.totalmem();
  let availableBytes = os.freemem();

  if (process.platform === 'linux') {
    const procRoot = resolveProcRoot();
    const meminfo = await readTextSafe(path.join(procRoot, 'meminfo'));
    if (meminfo) {
      const matchAvail = meminfo.match(/^MemAvailable:\s+(\d+)\s+kB$/m);
      if (matchAvail) {
        const kb = Number(matchAvail[1]);
        if (Number.isFinite(kb) && kb >= 0) {
          availableBytes = kb * 1024;
        }
      }
    }
  }

  const usedBytes = Math.max(0, totalBytes - availableBytes);
  const usedPercent = totalBytes > 0 ? round1((usedBytes / totalBytes) * 100) : 0;

  return {
    totalBytes,
    usedBytes,
    availableBytes,
    usedPercent,
  };
}

async function readDiskInfo(targetPaths = []) {
  const results = [];
  const seen = new Set();

  const candidates = [...new Set(targetPaths.filter(Boolean))];
  if (candidates.length === 0) {
    candidates.push(process.platform === 'win32' ? path.parse(process.cwd()).root : '/');
  }

  for (const rawPath of candidates) {
    try {
      const resolved = path.resolve(rawPath);
      if (!fs.existsSync(resolved)) continue;
      if (typeof fsp.statfs !== 'function') continue;
      const stats = await fsp.statfs(resolved);
      const blockSize = Number(stats.bsize || stats.frsize || 0);
      const totalBytes = blockSize * Number(stats.blocks || 0);
      const freeBytes = blockSize * Number(stats.bavail ?? stats.bfree ?? 0);
      const usedBytes = Math.max(0, totalBytes - freeBytes);
      const dedupeKey = `${totalBytes}:${Math.round(freeBytes / (1024 * 1024 * 10))}`;
      if (seen.has(dedupeKey)) continue;
      seen.add(dedupeKey);
      results.push({
        mount: resolved,
        totalBytes,
        usedBytes,
        freeBytes,
        usedPercent: totalBytes > 0 ? round1((usedBytes / totalBytes) * 100) : 0,
      });
    } catch {
      // ignore inaccessible mounts
    }
  }

  return results;
}

async function readLinuxThermals() {
  if (process.platform !== 'linux') return [];
  const sensors = [];
  const sysRoot = resolveSysRoot();
  const thermalDir = path.join(sysRoot, 'class', 'thermal');
  const hwmonRoot = path.join(sysRoot, 'class', 'hwmon');

  // 1. /sys/class/thermal/thermal_zone*
  try {
    const entries = await fsp.readdir(thermalDir);
    for (const entry of entries) {
      if (!entry.startsWith('thermal_zone')) continue;
      const base = path.join(thermalDir, entry);
      const rawTemp = await readTextSafe(path.join(base, 'temp'));
      if (!rawTemp) continue;
      const milliC = Number(rawTemp);
      if (!Number.isFinite(milliC) || milliC <= 0 || milliC > 150_000) continue;
      const tempC = round1(milliC > 1000 ? milliC / 1000 : milliC);
      const zoneType = (await readTextSafe(path.join(base, 'type'))) || entry;
      sensors.push({ label: zoneType, tempC });
    }
  } catch {
    // not accessible inside container
  }

  // 2. /sys/class/hwmon/hwmon* (fallback if thermal_zone empty)
  if (sensors.length === 0) {
    try {
      const hwmons = await fsp.readdir(hwmonRoot);
      for (const hw of hwmons) {
        const hwDir = path.join(hwmonRoot, hw);
        const hwName = (await readTextSafe(path.join(hwDir, 'name'))) || hw;
        const files = await fsp.readdir(hwDir).catch(() => []);
        for (const f of files) {
          if (!/^temp\d+_input$/.test(f)) continue;
          const rawTemp = await readTextSafe(path.join(hwDir, f));
          const milliC = Number(rawTemp);
          if (!Number.isFinite(milliC) || milliC <= 0 || milliC > 150_000) continue;
          const labelFile = f.replace('_input', '_label');
          const subLabel = await readTextSafe(path.join(hwDir, labelFile));
          sensors.push({
            label: subLabel ? `${hwName} · ${subLabel}` : hwName,
            tempC: round1(milliC > 1000 ? milliC / 1000 : milliC),
          });
        }
      }
    } catch {
      // ignore
    }
  }

  return sensors.slice(0, 8);
}

async function readTextWithCode(filePath) {
  try {
    return { text: (await fsp.readFile(filePath, 'utf8')).trim(), code: null };
  } catch (err) {
    return { text: null, code: err?.code || 'ERR' };
  }
}

async function discoverRaplCandidates(sysRoot) {
  const candidates = [];
  const seen = new Set();
  const addCandidate = (dir, nameHint) => {
    const key = String(nameHint || dir || '').toLowerCase();
    if (!dir || !key || seen.has(key)) return;
    seen.add(key);
    candidates.push({ dir, nameHint });
  };

  // Scan /sys/class/powercap (and /host/sys/class/powercap)
  const powercapRoot = path.join(sysRoot, 'class', 'powercap');
  try {
    const entries = await fsp.readdir(powercapRoot);
    // Prioritize top-level package domains (intel-rapl:0, intel-rapl-mmio:0, amd-rapl:0)
    const sorted = entries
      .filter((e) => /(?:intel|amd)-rapl(?:-mmio)?:\d+(?::\d+)?$/i.test(e))
      .sort((a, b) => {
        const depthA = a.split(':').length;
        const depthB = b.split(':').length;
        if (depthA !== depthB) return depthA - depthB;
        const mmioA = a.includes('mmio') ? 1 : 0;
        const mmioB = b.includes('mmio') ? 1 : 0;
        if (mmioA !== mmioB) return mmioA - mmioB;
        return a.localeCompare(b);
      });
    for (const entry of sorted) {
      addCandidate(path.join(powercapRoot, entry), entry);
    }
  } catch {
    // fallback to direct virtual device paths below
  }

  // Direct device paths (works even if symlinks in class/powercap are masked)
  const directRoots = [
    path.join(sysRoot, 'devices', 'virtual', 'powercap', 'intel-rapl'),
    path.join(sysRoot, 'devices', 'virtual', 'powercap', 'intel-rapl-mmio'),
  ];
  for (const root of directRoots) {
    try {
      const entries = await fsp.readdir(root);
      for (const entry of entries) {
        if (!/^(?:intel|amd)-rapl(?:-mmio)?:\d+$/i.test(entry)) continue;
        addCandidate(path.join(root, entry), entry);
      }
    } catch {
      // ignore
    }
  }

  return candidates;
}

async function sampleRaplOnce(sysRoot) {
  const candidates = await discoverRaplCandidates(sysRoot);
  if (candidates.length === 0) {
    return { status: 'not-found', domains: [] };
  }

  let permissionDenied = false;
  let anyReadable = false;
  const now = Date.now();
  const computedDomains = [];

  for (const cand of candidates) {
    const energyRes = await readTextWithCode(path.join(cand.dir, 'energy_uj'));
    if (energyRes.code === 'EACCES' || energyRes.code === 'EPERM') {
      permissionDenied = true;
      continue;
    }
    if (!energyRes.text) continue;

    const energyUj = Number(energyRes.text);
    if (!Number.isFinite(energyUj) || energyUj < 0) continue;
    anyReadable = true;

    const maxRangeRaw = await readTextSafe(path.join(cand.dir, 'max_energy_range_uj'));
    const maxRangeUj = maxRangeRaw && Number.isFinite(Number(maxRangeRaw)) ? Number(maxRangeRaw) : 0;
    const rawName = (await readTextSafe(path.join(cand.dir, 'name'))) || cand.nameHint;
    const isTopPackage =
      /^package/i.test(rawName) || cand.nameHint.split(':').length === 2;

    const prev = prevRaplSamples.get(cand.dir);
    prevRaplSamples.set(cand.dir, { energyUj, at: now, maxRangeUj, name: rawName });

    if (prev && now > prev.at) {
      const deltaSec = (now - prev.at) / 1000;
      if (deltaSec >= 0.2) {
        let deltaUj = energyUj - prev.energyUj;
        if (deltaUj < 0 && maxRangeUj > 0) {
          deltaUj = maxRangeUj - prev.energyUj + energyUj;
        }
        if (deltaUj >= 0) {
          const watts = deltaUj / 1_000_000 / deltaSec;
          if (Number.isFinite(watts) && watts >= 0 && watts < 1500) {
            computedDomains.push({
              id: cand.nameHint,
              name: rawName,
              watts: round2(watts),
              isTopPackage,
            });
          }
        }
      }
    }
  }

  if (!anyReadable) {
    return {
      status: permissionDenied ? 'permission-denied' : 'not-found',
      domains: [],
    };
  }
  if (computedDomains.length === 0) {
    return { status: 'warming-up', domains: [] };
  }
  return { status: 'ok', domains: computedDomains };
}

async function readLinuxPower({ allowWarmupDelay = false } = {}) {
  if (process.platform !== 'linux') {
    return {
      available: false,
      watts: null,
      source: null,
      battery: null,
      domains: [],
      unavailableReason: 'unsupported-os',
    };
  }

  const sysRoot = resolveSysRoot();
  const powerSupplyRoot = path.join(sysRoot, 'class', 'power_supply');
  const hwmonRoot = path.join(sysRoot, 'class', 'hwmon');
  let battery = null;

  // 1. Laptop / UPS battery power supply (/sys/class/power_supply/BAT*)
  try {
    const supplies = await fsp.readdir(powerSupplyRoot);
    for (const sup of supplies) {
      const supDir = path.join(powerSupplyRoot, sup);
      const supType = await readTextSafe(path.join(supDir, 'type'));
      if (supType !== 'Battery' && !sup.startsWith('BAT')) continue;

      const status = (await readTextSafe(path.join(supDir, 'status'))) || 'Unknown';
      const capRaw = await readTextSafe(path.join(supDir, 'capacity'));
      const capacity = capRaw !== null && Number.isFinite(Number(capRaw)) ? Number(capRaw) : null;

      let watts = null;
      const powerNowRaw = await readTextSafe(path.join(supDir, 'power_now'));
      if (powerNowRaw && Number.isFinite(Number(powerNowRaw)) && Number(powerNowRaw) > 0) {
        watts = round2(Number(powerNowRaw) / 1_000_000);
      } else {
        const curRaw = await readTextSafe(path.join(supDir, 'current_now'));
        const voltRaw = await readTextSafe(path.join(supDir, 'voltage_now'));
        if (curRaw && voltRaw) {
          const calc = (Number(curRaw) * Number(voltRaw)) / 1e12;
          if (Number.isFinite(calc) && calc > 0) watts = round2(calc);
        }
      }

      battery = { name: sup, status, capacity, watts };
      if (watts !== null) {
        return {
          available: true,
          watts,
          source: `Pin (${sup})`,
          battery,
          domains: [],
          unavailableReason: null,
        };
      }
      break;
    }
  } catch {
    // ignore
  }

  // 2. Intel / AMD RAPL energy counters (MSR + MMIO, package + core/dram domains)
  let rapl = await sampleRaplOnce(sysRoot);
  if (rapl.status === 'warming-up' && allowWarmupDelay) {
    await new Promise((r) => setTimeout(r, 350));
    rapl = await sampleRaplOnce(sysRoot);
  }
  if (rapl.status === 'ok' && rapl.domains.length > 0) {
    // Prefer MSR RAPL over MMIO when both drivers expose the same CPU sockets
    const hasMsr = rapl.domains.some((d) => !d.id.includes('mmio'));
    const activeDomains = hasMsr
      ? rapl.domains.filter((d) => !d.id.includes('mmio'))
      : rapl.domains;

    const seenPkgNames = new Set();
    const pkgDomains = activeDomains.filter((d) => {
      if (!d.isTopPackage) return false;
      const key = String(d.name || d.id).toLowerCase();
      if (seenPkgNames.has(key)) return false;
      seenPkgNames.add(key);
      return true;
    });
    const primaryList = pkgDomains.length > 0 ? pkgDomains : [activeDomains[0]];
    const totalPackageWatts = round2(
      primaryList.reduce((acc, d) => acc + (d.watts || 0), 0)
    );
    lastRaplReading = {
      watts: totalPackageWatts,
      source: `CPU RAPL (${primaryList.map((d) => d.name).join(' + ')})`,
      domains: activeDomains.slice(0, 6),
    };
    return {
      available: true,
      watts: lastRaplReading.watts,
      source: lastRaplReading.source,
      battery,
      domains: lastRaplReading.domains,
      unavailableReason: null,
    };
  }
  if (rapl.status === 'warming-up' && lastRaplReading) {
    return {
      available: true,
      watts: lastRaplReading.watts,
      source: lastRaplReading.source,
      battery,
      domains: lastRaplReading.domains,
      unavailableReason: null,
    };
  }

  // 3. Direct hwmon power sensors (AMD/Intel/UPS/board power*_average or power*_input)
  try {
    const hwmons = await fsp.readdir(hwmonRoot);
    for (const hw of hwmons) {
      const hwDir = path.join(hwmonRoot, hw);
      const hwName = (await readTextSafe(path.join(hwDir, 'name'))) || hw;
      const files = await fsp.readdir(hwDir).catch(() => []);
      for (const f of files) {
        if (!/^power\d+_(average|input)$/.test(f)) continue;
        const rawUw = await readTextSafe(path.join(hwDir, f));
        const uw = Number(rawUw);
        if (Number.isFinite(uw) && uw > 0 && uw < 2_000_000_000) {
          return {
            available: true,
            watts: round2(uw / 1_000_000),
            source: `Cảm biến ${hwName}`,
            battery,
            domains: [],
            unavailableReason: null,
          };
        }
      }
    }
  } catch {
    // ignore
  }

  let unavailableReason = 'rapl-not-found';
  if (rapl.status === 'permission-denied') {
    unavailableReason = 'rapl-permission-denied';
  } else if (rapl.status === 'warming-up') {
    unavailableReason = 'warming-up';
  } else if (isRunningInContainer() && !isHostSysMounted()) {
    unavailableReason = 'host-sys-not-mounted';
  }

  return {
    available: false,
    watts: null,
    source: null,
    battery,
    domains: [],
    unavailableReason,
  };
}

async function readLinuxNetworkRates() {
  if (process.platform !== 'linux') {
    return { rxBytesPerSec: null, txBytesPerSec: null, interfaceCount: 0 };
  }
  const procRoot = resolveProcRoot();
  const content = await readTextSafe(path.join(procRoot, 'net', 'dev'));
  if (!content) return lastNetRates;

  let totalRx = 0;
  let totalTx = 0;
  let count = 0;
  const lines = content.split('\n').slice(2);
  for (const line of lines) {
    const parts = line.trim().split(/[:\s]+/).filter(Boolean);
    if (parts.length < 10) continue;
    const iface = parts[0];
    if (iface === 'lo') continue;
    const rx = Number(parts[1]);
    const tx = Number(parts[9]);
    if (Number.isFinite(rx) && Number.isFinite(tx)) {
      totalRx += rx;
      totalTx += tx;
      count += 1;
    }
  }

  const now = Date.now();
  if (prevNetSample && now > prevNetSample.at) {
    const deltaSec = (now - prevNetSample.at) / 1000;
    if (deltaSec >= 0.25) {
      const rxRate = Math.max(0, (totalRx - prevNetSample.rx) / deltaSec);
      const txRate = Math.max(0, (totalTx - prevNetSample.tx) / deltaSec);
      lastNetRates = {
        rxBytesPerSec: Math.round(rxRate),
        txBytesPerSec: Math.round(txRate),
        interfaceCount: count,
      };
    }
  }
  prevNetSample = { rx: totalRx, tx: totalTx, at: now };
  return lastNetRates;
}

function isRunningInContainer() {
  if (process.platform !== 'linux') return false;
  try {
    return fs.existsSync('/.dockerenv');
  } catch {
    return false;
  }
}

function pickPrimaryTemp(thermals = []) {
  if (!thermals.length) return null;
  // Prefer actual CPU package sensor over PCH/motherboard sensors
  const preferred = thermals.find((t) =>
    /x86_pkg_temp|coretemp|k10temp|cpu[-_ ]?thermal|package/i.test(t.label || '')
  );
  if (preferred && Number.isFinite(preferred.tempC)) return preferred.tempC;
  const nums = thermals.map((t) => t.tempC).filter(Number.isFinite);
  return nums.length ? Math.max(...nums) : null;
}

async function sampleOnce(diskPaths = [], { allowWarmupDelay = false } = {}) {
  const cpu = computeCpuPercent();
  const [memory, disks, thermals, power, network] = await Promise.all([
    readMemoryInfo(),
    readDiskInfo(diskPaths),
    readLinuxThermals(),
    readLinuxPower({ allowWarmupDelay }),
    readLinuxNetworkRates(),
  ]);

  const primaryTempC = pickPrimaryTemp(thermals);
  const sampledAt = Date.now();

  if (power.available && Number.isFinite(power.watts)) {
    recordPowerSample(power.watts, sampledAt);
  }

  const point = {
    at: sampledAt,
    cpuPercent: cpu.usagePercent,
    ramPercent: memory.usedPercent,
    tempC: primaryTempC,
    watts: power.watts,
    rxBytesPerSec: network.rxBytesPerSec,
    txBytesPerSec: network.txBytesPerSec,
  };
  history.push(point);
  if (history.length > MAX_HISTORY_POINTS) {
    history = history.slice(-MAX_HISTORY_POINTS);
  }

  return { cpu, memory, disks, thermals, primaryTempC, power, network };
}

export function startHealthSampler({ diskPaths = [] } = {}) {
  if (samplerTimer) return;

  initPowerLogStore();
  process.once('SIGINT', flushPowerLogSync);
  process.once('SIGTERM', flushPowerLogSync);

  // Prime baseline counters immediately
  readCpuTotals();
  sampleOnce(diskPaths).catch(() => {});

  samplerTimer = setInterval(() => {
    sampleOnce(diskPaths).catch(() => {});
  }, SAMPLE_INTERVAL_MS);
  if (typeof samplerTimer.unref === 'function') {
    samplerTimer.unref();
  }

  // Lightweight event-loop lag probe (measures scheduling delay every 2s)
  let expected = Date.now() + 2000;
  lagTimer = setInterval(() => {
    const now = Date.now();
    const lag = Math.max(0, now - expected);
    lastEventLoopLagMs = round1(lag);
    expected = now + 2000;
  }, 2000);
  if (typeof lagTimer.unref === 'function') {
    lagTimer.unref();
  }
}

export async function collectServerHealth({ diagnostics = null, diskPaths = [] } = {}) {
  const snap = await sampleOnce(diskPaths, { allowWarmupDelay: true });
  const procMem = process.memoryUsage();
  const loadAvg = Array.isArray(os.loadavg?.()) ? os.loadavg().map((v) => round2(v)) : [0, 0, 0];

  const primaryDisk = snap.disks[0] || null;

  // Determine honest health level based on real thresholds
  let status = 'healthy';
  const warnings = [];
  if (snap.cpu.usagePercent >= 90) {
    status = 'critical';
    warnings.push(`CPU đang tải cao (${snap.cpu.usagePercent}%)`);
  } else if (snap.cpu.usagePercent >= 75) {
    status = 'warning';
    warnings.push(`CPU đang tăng cao (${snap.cpu.usagePercent}%)`);
  }

  if (snap.memory.usedPercent >= 92) {
    status = 'critical';
    warnings.push(`RAM sắp đầy (${snap.memory.usedPercent}%)`);
  } else if (snap.memory.usedPercent >= 82) {
    if (status === 'healthy') status = 'warning';
    warnings.push(`RAM đang dùng cao (${snap.memory.usedPercent}%)`);
  }

  if (primaryDisk && primaryDisk.usedPercent >= 92) {
    status = 'critical';
    warnings.push(`Ổ cứng sắp đầy (${primaryDisk.usedPercent}%)`);
  } else if (primaryDisk && primaryDisk.usedPercent >= 85) {
    if (status === 'healthy') status = 'warning';
    warnings.push(`Ổ cứng còn ít dung lượng trống (${primaryDisk.usedPercent}%)`);
  }

  if (snap.primaryTempC !== null && snap.primaryTempC >= 85) {
    status = 'critical';
    warnings.push(`Nhiệt độ thiết bị cao (${snap.primaryTempC}°C)`);
  } else if (snap.primaryTempC !== null && snap.primaryTempC >= 75) {
    if (status === 'healthy') status = 'warning';
    warnings.push(`Nhiệt độ đang ấm (${snap.primaryTempC}°C)`);
  }

  return {
    ok: true,
    collectedAt: new Date().toISOString(),
    status, // 'healthy' | 'warning' | 'critical'
    warnings,
    host: {
      platform: process.platform,
      arch: process.arch,
      release: os.release(),
      nodeVersion: process.version,
      inContainer: isRunningInContainer(),
      uptimeSec: Math.floor(os.uptime()),
    },
    cpu: {
      model: snap.cpu.model,
      cores: snap.cpu.count,
      speedMhz: snap.cpu.speedMhz,
      usagePercent: snap.cpu.usagePercent,
      loadAvg,
    },
    memory: snap.memory,
    disks: snap.disks,
    thermals: {
      available: snap.thermals.length > 0,
      primaryTempC: snap.primaryTempC,
      sensors: snap.thermals,
    },
    power: snap.power,
    energySummary: getPowerSummary({
      currentWatts: snap.power.available ? snap.power.watts : null,
    }),
    network: snap.network,
    process: {
      uptimeSec: Math.floor(process.uptime()),
      rssBytes: procMem.rss,
      heapUsedBytes: procMem.heapUsed,
      heapTotalBytes: procMem.heapTotal,
      externalBytes: procMem.external || 0,
      eventLoopLagMs: lastEventLoopLagMs,
    },
    history: history.slice(-MAX_HISTORY_POINTS),
    services: diagnostics,
  };
}
