import fs from 'node:fs';
import fsp from 'node:fs/promises';
import path from 'node:path';

const TIMEZONE_OFFSET_MS = 7 * 60 * 60 * 1000; // Asia/Ho_Chi_Minh (UTC+7)
const MAX_DAYS_RETAINED = 90;
const MAX_DELTA_SEC = 120; // Ignore gaps > 2 min (sleep/downtime)
const FLUSH_INTERVAL_MS = 30_000;

const DEFAULT_CONFIG = {
  pricePerKwhVnd: 2500, // EVN blended residential rate (VND/kWh)
  systemOverheadWatts: 15, // Motherboard + RAM + SSD + fan + PSU loss
};

let storeFilePath = null;
let loaded = false;
let dirty = false;
let lastFlushAt = 0;
let lastSampleAt = 0;
let flushInFlight = null;

let storeData = {
  version: 1,
  config: { ...DEFAULT_CONFIG },
  days: {}, // { 'YYYY-MM-DD': { cpuWh, measuredSec, samples, minWatts, maxWatts, hourly: [{ cpuWh, measuredSec }] } }
};

function round1(n) {
  return Math.round(n * 10) / 10;
}

function round2(n) {
  return Math.round(n * 100) / 100;
}

function round3(n) {
  return Math.round(n * 1000) / 1000;
}

function getLocalDateParts(tsMs = Date.now()) {
  const shifted = new Date(tsMs + TIMEZONE_OFFSET_MS);
  const year = shifted.getUTCFullYear();
  const month = String(shifted.getUTCMonth() + 1).padStart(2, '0');
  const day = String(shifted.getUTCDate()).padStart(2, '0');
  const hour = shifted.getUTCHours();
  return {
    dateKey: `${year}-${month}-${day}`,
    monthPrefix: `${year}-${month}-`,
    hour,
  };
}

function resolveDataDir() {
  const configured = (process.env.ADMIN_DATA_DIR || '').trim();
  if (configured) return path.resolve(configured);
  return path.resolve(process.cwd(), 'data', 'admin');
}

function createEmptyDay() {
  return {
    cpuWh: 0,
    measuredSec: 0,
    samples: 0,
    minWatts: null,
    maxWatts: null,
    hourly: Array.from({ length: 24 }, () => ({ cpuWh: 0, measuredSec: 0 })),
  };
}

function normalizeDay(raw) {
  const base = createEmptyDay();
  if (!raw || typeof raw !== 'object') return base;
  base.cpuWh = Number.isFinite(raw.cpuWh) && raw.cpuWh >= 0 ? raw.cpuWh : 0;
  base.measuredSec =
    Number.isFinite(raw.measuredSec) && raw.measuredSec >= 0 ? raw.measuredSec : 0;
  base.samples = Number.isFinite(raw.samples) && raw.samples >= 0 ? Math.floor(raw.samples) : 0;
  base.minWatts = Number.isFinite(raw.minWatts) && raw.minWatts >= 0 ? raw.minWatts : null;
  base.maxWatts = Number.isFinite(raw.maxWatts) && raw.maxWatts >= 0 ? raw.maxWatts : null;
  if (Array.isArray(raw.hourly)) {
    for (let h = 0; h < 24; h += 1) {
      const slot = raw.hourly[h];
      if (slot && typeof slot === 'object') {
        base.hourly[h] = {
          cpuWh: Number.isFinite(slot.cpuWh) && slot.cpuWh >= 0 ? slot.cpuWh : 0,
          measuredSec:
            Number.isFinite(slot.measuredSec) && slot.measuredSec >= 0 ? slot.measuredSec : 0,
        };
      }
    }
  }
  return base;
}

function sanitizeConfig(raw) {
  const price = Number(raw?.pricePerKwhVnd);
  const overhead = Number(raw?.systemOverheadWatts);
  return {
    pricePerKwhVnd:
      Number.isFinite(price) && price >= 100 && price <= 50_000
        ? Math.round(price)
        : DEFAULT_CONFIG.pricePerKwhVnd,
    systemOverheadWatts:
      Number.isFinite(overhead) && overhead >= 0 && overhead <= 1000
        ? round1(overhead)
        : DEFAULT_CONFIG.systemOverheadWatts,
  };
}

function pruneOldDays() {
  const keys = Object.keys(storeData.days).sort();
  if (keys.length <= MAX_DAYS_RETAINED) return;
  const toDelete = keys.slice(0, keys.length - MAX_DAYS_RETAINED);
  for (const k of toDelete) {
    delete storeData.days[k];
  }
}

export function initPowerLogStore(customFilePath = null) {
  if (loaded) return;
  storeFilePath =
    customFilePath || path.join(resolveDataDir(), 'power-energy-log.json');

  try {
    if (fs.existsSync(storeFilePath)) {
      const raw = fs.readFileSync(storeFilePath, 'utf8');
      const parsed = JSON.parse(raw);
      if (parsed && typeof parsed === 'object') {
        storeData.config = sanitizeConfig(parsed.config);
        const rawDays = parsed.days && typeof parsed.days === 'object' ? parsed.days : {};
        const cleanDays = {};
        for (const [key, value] of Object.entries(rawDays)) {
          if (/^\d{4}-\d{2}-\d{2}$/.test(key)) {
            cleanDays[key] = normalizeDay(value);
          }
        }
        storeData.days = cleanDays;
        pruneOldDays();
      }
    }
  } catch {
    // Keep clean defaults if file is missing or unreadable
  }
  loaded = true;
}

async function flushToDisk(force = false) {
  if (!storeFilePath) initPowerLogStore();
  if (!dirty && !force) return;
  const now = Date.now();
  if (!force && now - lastFlushAt < FLUSH_INTERVAL_MS) return;
  if (flushInFlight) return flushInFlight;

  dirty = false;
  lastFlushAt = now;

  const payload = JSON.stringify(storeData);
  const dir = path.dirname(storeFilePath);
  const tmpPath = `${storeFilePath}.${process.pid}.tmp`;

  flushInFlight = (async () => {
    try {
      await fsp.mkdir(dir, { recursive: true });
      await fsp.writeFile(tmpPath, payload, 'utf8');
      await fsp.rename(tmpPath, storeFilePath);
    } catch {
      dirty = true;
      try {
        await fsp.unlink(tmpPath);
      } catch {
        // ignore
      }
    } finally {
      flushInFlight = null;
    }
  })();

  return flushInFlight;
}

export function flushPowerLogSync() {
  if (!dirty || !storeFilePath) return;
  try {
    fs.mkdirSync(path.dirname(storeFilePath), { recursive: true });
    const tmpPath = `${storeFilePath}.${process.pid}.tmp`;
    fs.writeFileSync(tmpPath, JSON.stringify(storeData), 'utf8');
    fs.renameSync(tmpPath, storeFilePath);
    dirty = false;
    lastFlushAt = Date.now();
  } catch {
    // ignore shutdown disk errors
  }
}

export function recordPowerSample(watts, nowMs = Date.now()) {
  if (!loaded) initPowerLogStore();
  if (!Number.isFinite(watts) || watts < 0 || watts > 2000) return;

  const { dateKey, hour } = getLocalDateParts(nowMs);
  if (!storeData.days[dateKey]) {
    storeData.days[dateKey] = createEmptyDay();
    pruneOldDays();
  }

  const day = storeData.days[dateKey];
  let dtSec = 0;
  if (lastSampleAt > 0 && nowMs > lastSampleAt) {
    const rawDt = (nowMs - lastSampleAt) / 1000;
    if (rawDt > 0 && rawDt <= MAX_DELTA_SEC) {
      dtSec = rawDt;
    }
  }
  lastSampleAt = nowMs;

  day.samples += 1;
  day.minWatts = day.minWatts === null ? round2(watts) : round2(Math.min(day.minWatts, watts));
  day.maxWatts = day.maxWatts === null ? round2(watts) : round2(Math.max(day.maxWatts, watts));

  if (dtSec > 0) {
    const deltaCpuWh = (watts * dtSec) / 3600;
    day.cpuWh += deltaCpuWh;
    day.measuredSec += dtSec;

    if (day.hourly[hour]) {
      day.hourly[hour].cpuWh += deltaCpuWh;
      day.hourly[hour].measuredSec += dtSec;
    }
  }

  dirty = true;
  flushToDisk(false).catch(() => {});
}

export async function updatePowerConfig({ pricePerKwhVnd, systemOverheadWatts } = {}) {
  if (!loaded) initPowerLogStore();
  const next = { ...storeData.config };

  if (pricePerKwhVnd !== undefined) {
    const p = Number(pricePerKwhVnd);
    if (!Number.isFinite(p) || p < 100 || p > 50_000) {
      const err = new Error('Giá điện phải nằm trong khoảng 100 – 50.000 đ/kWh.');
      err.status = 400;
      throw err;
    }
    next.pricePerKwhVnd = Math.round(p);
  }

  if (systemOverheadWatts !== undefined) {
    const o = Number(systemOverheadWatts);
    if (!Number.isFinite(o) || o < 0 || o > 1000) {
      const err = new Error('Phụ tải hệ thống phải nằm trong khoảng 0 – 1.000 W.');
      err.status = 400;
      throw err;
    }
    next.systemOverheadWatts = round1(o);
  }

  storeData.config = next;
  dirty = true;
  await flushToDisk(true);
  return getPowerSummary();
}

export function getPowerSummary({ currentWatts = null } = {}) {
  if (!loaded) initPowerLogStore();

  const { dateKey: todayKey, monthPrefix } = getLocalDateParts();
  const { pricePerKwhVnd, systemOverheadWatts } = storeData.config;
  const todayRaw = storeData.days[todayKey] || createEmptyDay();

  const todayMeasuredHours = todayRaw.measuredSec / 3600;
  const todayHasLiveOrLogged =
    todayRaw.measuredSec > 0 || (Number.isFinite(currentWatts) && currentWatts >= 0);

  const todayAvgCpuWatts =
    todayRaw.measuredSec > 0
      ? todayRaw.cpuWh / todayMeasuredHours
      : Number.isFinite(currentWatts)
        ? currentWatts
        : null;

  const todayAvgTotalWatts =
    todayAvgCpuWatts !== null ? todayAvgCpuWatts + systemOverheadWatts : null;

  // Measured so far today
  const todayMeasuredCpuWh = todayRaw.cpuWh;
  const todayMeasuredTotalWh = todayRaw.cpuWh + systemOverheadWatts * todayMeasuredHours;
  const todayMeasuredCostVnd = Math.round((todayMeasuredTotalWh / 1000) * pricePerKwhVnd);

  // Projected full 24h day
  const projectedDailyCpuWh = todayAvgCpuWatts !== null ? todayAvgCpuWatts * 24 : null;
  const projectedDailyTotalWh = todayAvgTotalWatts !== null ? todayAvgTotalWatts * 24 : null;
  const projectedDailyCostVnd =
    projectedDailyTotalWh !== null
      ? Math.round((projectedDailyTotalWh / 1000) * pricePerKwhVnd)
      : null;

  // Rolling 30-day average & current calendar month actuals
  const sortedKeys = Object.keys(storeData.days).sort();
  const last30Keys = sortedKeys.slice(-30);
  let rollingCpuWh = 0;
  let rollingMeasuredSec = 0;

  let monthCpuWh = 0;
  let monthMeasuredSec = 0;
  let monthDaysCount = 0;

  for (const key of last30Keys) {
    const d = storeData.days[key];
    if (!d || d.measuredSec <= 0) continue;
    rollingCpuWh += d.cpuWh;
    rollingMeasuredSec += d.measuredSec;
  }

  for (const key of sortedKeys) {
    if (!key.startsWith(monthPrefix)) continue;
    const d = storeData.days[key];
    if (!d || d.measuredSec <= 0) continue;
    monthCpuWh += d.cpuWh;
    monthMeasuredSec += d.measuredSec;
    monthDaysCount += 1;
  }

  const rollingMeasuredHours = rollingMeasuredSec / 3600;
  const rollingAvgCpuWatts =
    rollingMeasuredHours > 0
      ? rollingCpuWh / rollingMeasuredHours
      : todayAvgCpuWatts;
  const rollingAvgTotalWatts =
    rollingAvgCpuWatts !== null ? rollingAvgCpuWatts + systemOverheadWatts : null;

  const monthMeasuredHours = monthMeasuredSec / 3600;
  const monthMeasuredTotalKwh =
    (monthCpuWh + systemOverheadWatts * monthMeasuredHours) / 1000;
  const monthMeasuredCostVnd = Math.round(monthMeasuredTotalKwh * pricePerKwhVnd);

  // Projected 30-day month (24/7)
  const projectedMonthlyCpuKwh =
    rollingAvgCpuWatts !== null ? (rollingAvgCpuWatts * 24 * 30) / 1000 : null;
  const projectedMonthlyTotalKwh =
    rollingAvgTotalWatts !== null ? (rollingAvgTotalWatts * 24 * 30) / 1000 : null;
  const projectedMonthlyCostVnd =
    projectedMonthlyTotalKwh !== null
      ? Math.round(projectedMonthlyTotalKwh * pricePerKwhVnd)
      : null;

  // Hourly breakdown for today (0..23)
  const hourlyToday = todayRaw.hourly.map((slot, hour) => {
    const hrs = slot.measuredSec / 3600;
    const avgCpuW = hrs > 0 ? slot.cpuWh / hrs : null;
    const avgTotalW = avgCpuW !== null ? avgCpuW + systemOverheadWatts : null;
    return {
      hour,
      measuredSec: Math.round(slot.measuredSec),
      avgCpuWatts: avgCpuW !== null ? round2(avgCpuW) : null,
      avgTotalWatts: avgTotalW !== null ? round2(avgTotalW) : null,
      totalWh: hrs > 0 ? round2(slot.cpuWh + systemOverheadWatts * hrs) : 0,
    };
  });

  // Recent 14 days history (newest first)
  const recentDays = sortedKeys
    .slice(-14)
    .reverse()
    .map((key) => {
      const d = storeData.days[key];
      const hrs = d.measuredSec / 3600;
      const avgCpuW = hrs > 0 ? d.cpuWh / hrs : null;
      const avgTotalW = avgCpuW !== null ? avgCpuW + systemOverheadWatts : null;
      const totalWh = d.cpuWh + systemOverheadWatts * hrs;
      const totalKwh = totalWh / 1000;
      return {
        date: key,
        samples: d.samples,
        measuredSec: Math.round(d.measuredSec),
        avgCpuWatts: avgCpuW !== null ? round2(avgCpuW) : null,
        avgTotalWatts: avgTotalW !== null ? round2(avgTotalW) : null,
        minCpuWatts: d.minWatts,
        maxCpuWatts: d.maxWatts,
        cpuKwh: round3(d.cpuWh / 1000),
        totalKwh: round3(totalKwh),
        costVnd: Math.round(totalKwh * pricePerKwhVnd),
      };
    });

  return {
    hasData: todayHasLiveOrLogged || rollingMeasuredSec > 0,
    timezone: 'Asia/Ho_Chi_Minh',
    todayKey,
    config: {
      pricePerKwhVnd,
      systemOverheadWatts,
    },
    today: {
      samples: todayRaw.samples,
      measuredSec: Math.round(todayRaw.measuredSec),
      avgCpuWatts: todayAvgCpuWatts !== null ? round2(todayAvgCpuWatts) : null,
      avgTotalWatts: todayAvgTotalWatts !== null ? round2(todayAvgTotalWatts) : null,
      minCpuWatts: todayRaw.minWatts,
      maxCpuWatts: todayRaw.maxWatts,
      measuredCpuWh: round2(todayMeasuredCpuWh),
      measuredTotalWh: round2(todayMeasuredTotalWh),
      measuredTotalKwh: round3(todayMeasuredTotalWh / 1000),
      measuredCostVnd: todayMeasuredCostVnd,
      projectedDailyCpuKwh:
        projectedDailyCpuWh !== null ? round3(projectedDailyCpuWh / 1000) : null,
      projectedDailyTotalKwh:
        projectedDailyTotalWh !== null ? round3(projectedDailyTotalWh / 1000) : null,
      projectedDailyCostVnd,
    },
    month: {
      monthKey: monthPrefix.slice(0, 7),
      measuredDays: monthDaysCount,
      measuredSec: Math.round(monthMeasuredSec),
      measuredCpuKwh: round3(monthCpuWh / 1000),
      measuredTotalKwh: round3(monthMeasuredTotalKwh),
      measuredCostVnd: monthMeasuredCostVnd,
      rollingAvgCpuWatts:
        rollingAvgCpuWatts !== null ? round2(rollingAvgCpuWatts) : null,
      rollingAvgTotalWatts:
        rollingAvgTotalWatts !== null ? round2(rollingAvgTotalWatts) : null,
      projectedMonthlyCpuKwh:
        projectedMonthlyCpuKwh !== null ? round2(projectedMonthlyCpuKwh) : null,
      projectedMonthlyTotalKwh:
        projectedMonthlyTotalKwh !== null ? round2(projectedMonthlyTotalKwh) : null,
      projectedMonthlyCostVnd,
    },
    hourlyToday,
    recentDays,
  };
}
