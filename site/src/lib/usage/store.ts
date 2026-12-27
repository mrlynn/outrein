import "server-only";
import { createHash } from "node:crypto";
import { attachDatabasePool } from "@vercel/functions";
import { MongoClient, type Collection, type Document } from "mongodb";
import type { Totals } from "./facts";
import type { ModelUse, Report, Tally } from "./report";

/** One report, under a fingerprint of the Mac's number. The number itself is never saved. */
interface DayDoc extends Omit<Report, "install"> {
  _id: string;
  mac: string;
  country: string;
  expires: Date;
}

interface MacDoc {
  _id: string;
  country: string;
  app: string;
  macos: string;
  chip: string;
  memoryGb: number;
  first: string;
  last: string;
  expires: Date;
}

const DAY_MS = 86_400_000;
/** docs/usage-sharing.md promises this: thirteen months. */
const KEEP_DAYS = 395;

export const isStoreReady = () => Boolean(process.env.MONGODB_URI);

interface Store {
  days: Collection<DayDoc>;
  macs: Collection<MacDoc>;
}

// Kept across reloads in development, and across requests on Vercel.
const held = globalThis as typeof globalThis & { usageStore?: Promise<Store> };

function store(): Promise<Store> {
  const uri = process.env.MONGODB_URI;
  if (!uri) return Promise.reject(new Error("MONGODB_URI isn't set"));
  held.usageStore ??= open(uri).catch((e) => {
    held.usageStore = undefined;
    throw e;
  });
  return held.usageStore;
}

async function open(uri: string): Promise<Store> {
  const client = new MongoClient(uri, { appName: "outrein-site", maxIdleTimeMS: 5000, serverSelectionTimeoutMS: 5000 });
  attachDatabasePool(client);
  const db = client.db(process.env.MONGODB_DB || "outrein");
  const days = db.collection<DayDoc>("usage_days");
  const macs = db.collection<MacDoc>("usage_macs");
  await Promise.all([
    days.createIndex({ day: 1, country: 1 }),
    days.createIndex({ mac: 1 }),
    days.createIndex({ expires: 1 }, { expireAfterSeconds: 0 }),
    macs.createIndex({ last: 1 }),
    macs.createIndex({ expires: 1 }, { expireAfterSeconds: 0 }),
  ]);
  return { days, macs };
}

const fingerprint = (install: string) => createHash("sha256").update(install).digest("hex");
export const dayOf = (date: Date) => date.toISOString().slice(0, 10);
const daysBefore = (now: Date, n: number) => dayOf(new Date(now.getTime() - n * DAY_MS));

/** Saves a report. A day that is sent again takes the place of what was there. */
export async function saveReport({ install, ...report }: Report, country: string) {
  const { days, macs } = await store();
  const mac = fingerprint(install);
  const expires = new Date(Date.parse(`${report.day}T00:00:00Z`) + KEEP_DAYS * DAY_MS);
  await days.replaceOne({ _id: `${mac}:${report.day}` }, { mac, country, ...report, expires }, { upsert: true });
  const { app, macos, chip, memoryGb, day } = report;
  await macs.updateOne({ _id: mac }, { $min: { first: day }, $max: { last: day, expires }, $set: { country, app, macos, chip, memoryGb } }, { upsert: true });
}

/** Deletes everything one Mac sent. */
export async function forgetInstall(install: string) {
  const { days, macs } = await store();
  const mac = fingerprint(install);
  await days.deleteMany({ mac });
  await macs.deleteOne({ _id: mac });
}

/** For each group, how many Macs are in it and the sums asked for. */
function byMacs(key: Document | string, sums: Record<string, Document | string> = {}): Document[] {
  const add = Object.fromEntries(Object.entries(sums).map(([k, v]) => [k, { $sum: v }]));
  const again = Object.fromEntries(Object.keys(sums).map((k) => [k, { $sum: `$${k}` }]));
  return [
    { $group: { _id: { key, mac: "$mac" }, ...add } },
    { $group: { _id: "$_id.key", macs: { $sum: 1 }, ...again } },
    { $sort: { macs: -1, _id: 1 } },
  ];
}

const spread = (field: string): Document[] => [{ $project: { mac: 1, part: { $objectToArray: `$${field}` } } }, { $unwind: "$part" }, ...byMacs("$part.k", { count: "$part.v" })];

export interface Row {
  name: string;
  macs: number;
  count: number;
}
const rows = (docs: Document[]): Row[] => docs.map((d) => ({ name: String(d._id), macs: d.macs, count: d.count ?? 0 }));

/** What the public page is made from: the last 30 days, in totals only. */
export async function publicTotals(now: Date): Promise<Totals> {
  const { days, macs } = await store();
  const since = { $match: { day: { $gt: daysBefore(now, 30) } } };
  const [all, countries, tools, features, models, memory, count] = await Promise.all([
    days.aggregate([since, { $group: { _id: null, messages: { $sum: "$messages" }, tokens: { $sum: "$tokens" } } }]).next(),
    macs.aggregate([{ $match: { last: { $gt: daysBefore(now, 30) } } }, { $group: { _id: "$country", macs: { $sum: 1 } } }]).toArray(),
    days.aggregate([since, ...spread("tools")]).toArray(),
    days.aggregate([since, ...spread("features")]).toArray(),
    // Without the size, which would split a model's people into small groups.
    days.aggregate([since, { $unwind: "$models" }, ...byMacs({ $first: { $split: ["$models.name", " "] } })]).toArray(),
    macs.aggregate([{ $match: { last: { $gt: daysBefore(now, 30) } } }, { $group: { _id: "$memoryGb", macs: { $sum: 1 } } }]).toArray(),
    macs.countDocuments({ last: { $gt: daysBefore(now, 30) } }),
  ]);
  const one = (list: Document[], name: string) => {
    const found = list.find((d) => d._id === name);
    return { macs: found?.macs ?? 0, count: found?.count ?? 0 };
  };
  return {
    macs: count,
    countries: countries.map((c) => ({ code: c._id, macs: c.macs })),
    messages: all?.messages ?? 0,
    tokens: all?.tokens ?? 0,
    nights: one(features, "sleep"),
    files: one(tools, "files"),
    models: rows(models),
    memory: memory.map((m) => ({ gb: m._id, macs: m.macs })),
  };
}

export interface Dashboard {
  /** Every Mac still on file. */
  known: number;
  active: { day: number; week: number; month: number };
  fresh: number;
  window: { macs: number; chats: number; messages: number; tokens: number; toolErrors: number; toolCalls: number };
  countries: { code: string; macs: number; messages: number; tokens: number }[];
  daily: { day: string; macs: number; messages: number; tokens: number }[];
  features: Row[];
  tools: Row[];
  servers: Row[];
  models: (Row & { speed: number | null })[];
  versions: Row[];
  macos: Row[];
  chips: (Row & { speed: number | null })[];
  memory: { gb: number; macs: number }[];
  /** Macs by the week they started, and how many were back each week after. */
  cohorts: { week: string; macs: number; back: number[] }[];
  recent: MacRow[];
}

export interface MacRow {
  id: string;
  country: string;
  chip: string;
  memoryGb: number;
  app: string;
  macos: string;
  first: string;
  last: string;
  days: number;
  messages: number;
  tokens: number;
  model: string | null;
}

const COHORT_WEEKS = 8;

/** Everything the admin page shows, for a window of days and perhaps one country. */
export async function dashboard(now: Date, window: number, country: string | null): Promise<Dashboard> {
  const { days, macs } = await store();
  const where = country ? { country } : {};
  const start = daysBefore(now, window);
  const inWindow = { $match: { day: { $gt: start }, ...where } };
  const nowActive = { last: { $gt: start }, ...where };
  const group = (field: string) => macs.aggregate([{ $match: nowActive }, { $group: { _id: `$${field}`, macs: { $sum: 1 } } }, { $sort: { macs: -1, _id: -1 } }]).toArray();
  const activeSince = async (n: number) => (await days.distinct("mac", { day: { $gt: daysBefore(now, n) }, ...where })).length;
  const speed = [
    { $unwind: "$models" },
    { $match: { "models.tokensPerSecond": { $gt: 0 } } },
    { $group: { _id: "$chip", n: { $sum: "$models.steps" }, sum: { $sum: { $multiply: ["$models.steps", "$models.tokensPerSecond"] } } } },
  ];

  const [known, day, week, month, fresh, sums, countries, daily, features, tools, servers, models, versions, macos, chips, chipSpeeds, memory, starts, recent] = await Promise.all([
    macs.countDocuments(where),
    activeSince(1),
    activeSince(7),
    activeSince(30),
    macs.countDocuments({ first: { $gt: start }, ...where }),
    days
      .aggregate([
        inWindow,
        { $group: { _id: null, macs: { $addToSet: "$mac" }, chats: { $sum: "$chats" }, messages: { $sum: "$messages" }, tokens: { $sum: "$tokens" }, toolErrors: { $sum: "$toolErrors" } } },
        { $set: { macs: { $size: "$macs" } } },
      ])
      .next(),
    // The map always shows the whole world, so another country can be picked.
    days.aggregate([{ $match: { day: { $gt: start } } }, ...byMacs("$country", { messages: "$messages", tokens: "$tokens" })]).toArray(),
    days.aggregate([inWindow, { $group: { _id: "$day", macs: { $sum: 1 }, messages: { $sum: "$messages" }, tokens: { $sum: "$tokens" } } }]).toArray(),
    days.aggregate([inWindow, ...spread("features")]).toArray(),
    days.aggregate([inWindow, ...spread("tools")]).toArray(),
    days.aggregate([inWindow, ...spread("servers")]).toArray(),
    days
      .aggregate([
        inWindow,
        { $unwind: "$models" },
        ...byMacs("$models.name", {
          count: "$models.steps",
          timed: { $cond: [{ $gt: ["$models.tokensPerSecond", 0] }, "$models.steps", 0] },
          sum: { $multiply: ["$models.steps", { $ifNull: ["$models.tokensPerSecond", 0] }] },
        }),
      ])
      .toArray(),
    group("app"),
    group("macos"),
    group("chip"),
    days.aggregate([inWindow, ...speed]).toArray(),
    group("memoryGb"),
    days
      .aggregate<{ first: string; active: string[] }>([
        { $match: { day: { $gt: daysBefore(now, COHORT_WEEKS * 7 + 7) }, ...where } },
        { $group: { _id: "$mac", active: { $addToSet: "$day" } } },
        { $lookup: { from: "usage_macs", localField: "_id", foreignField: "_id", as: "about" } },
        { $project: { active: 1, first: { $first: "$about.first" } } },
        { $match: { first: { $type: "string" } } },
      ])
      .toArray(),
    recentMacs(macs, nowActive, start),
  ]);

  const speeds = new Map(chipSpeeds.map((c) => [c._id, c.sum / c.n]));
  const perDay = new Map(daily.map((d) => [d._id, d]));
  return {
    known,
    active: { day, week, month },
    fresh,
    window: {
      macs: sums?.macs ?? 0,
      chats: sums?.chats ?? 0,
      messages: sums?.messages ?? 0,
      tokens: sums?.tokens ?? 0,
      toolErrors: sums?.toolErrors ?? 0,
      toolCalls: tools.reduce((n, t) => n + t.count, 0),
    },
    countries: countries.map((c) => ({ code: c._id, macs: c.macs, messages: c.messages, tokens: c.tokens })),
    // Days nobody used it are days too.
    daily: Array.from({ length: window }, (_, i) => {
      const name = daysBefore(now, window - 1 - i);
      const d = perDay.get(name);
      return { day: name, macs: d?.macs ?? 0, messages: d?.messages ?? 0, tokens: d?.tokens ?? 0 };
    }),
    features: rows(features),
    tools: rows(tools),
    servers: rows(servers),
    models: models.map((m) => ({ name: m._id, macs: m.macs, count: m.count, speed: m.timed ? m.sum / m.timed : null })),
    versions: rows(versions),
    macos: rows(macos),
    chips: rows(chips).map((c) => ({ ...c, speed: speeds.get(c.name) ?? null })),
    memory: memory.map((m) => ({ gb: m._id, macs: m.macs })).sort((a, b) => a.gb - b.gb),
    cohorts: cohorts(starts, now),
    recent,
  };
}

/** Monday of the week a day is in. */
function weekOf(day: string): number {
  const t = Date.parse(`${day}T00:00:00Z`);
  return t - ((new Date(t).getUTCDay() + 6) % 7) * DAY_MS;
}

function cohorts(macs: { first: string; active: string[] }[], now: Date): Dashboard["cohorts"] {
  const thisWeek = weekOf(dayOf(now));
  return Array.from({ length: COHORT_WEEKS }, (_, i) => {
    const week = thisWeek - (COHORT_WEEKS - 1 - i) * 7 * DAY_MS;
    const group = macs.filter((m) => weekOf(m.first) === week).map((m) => new Set(m.active.map(weekOf)));
    // The week that is still going would look like people leaving, so it isn't shown.
    const after = Math.max(0, COHORT_WEEKS - 2 - i);
    const back = Array.from({ length: after }, (_, k) => group.filter((g) => g.has(week + (k + 1) * 7 * DAY_MS)).length);
    return { week: dayOf(new Date(week)), macs: group.length, back };
  }).filter((c) => c.macs > 0);
}

async function recentMacs(macs: Collection<MacDoc>, match: Document, start: string): Promise<MacRow[]> {
  type Found = MacDoc & { use: { messages: number; tokens: number; models: ModelUse[] }[] };
  const found = await macs
    .aggregate<Found>([
      { $match: match },
      { $sort: { last: -1, first: -1 } },
      { $limit: 50 },
      {
        $lookup: {
          from: "usage_days",
          localField: "_id",
          foreignField: "mac",
          pipeline: [{ $match: { day: { $gt: start } } }, { $project: { messages: 1, tokens: 1, models: 1 } }],
          as: "use",
        },
      },
    ])
    .toArray();
  return found.map(({ use, ...m }) => {
    const steps: Tally = {};
    for (const x of use.flatMap((u) => u.models)) steps[x.name] = (steps[x.name] ?? 0) + x.steps;
    return {
      id: m._id.slice(0, 6),
      country: m.country,
      chip: m.chip,
      memoryGb: m.memoryGb,
      app: m.app,
      macos: m.macos,
      first: m.first,
      last: m.last,
      days: use.length,
      messages: use.reduce((n, u) => n + u.messages, 0),
      tokens: use.reduce((n, u) => n + u.tokens, 0),
      model: Object.entries(steps).sort((a, b) => b[1] - a[1])[0]?.[0] ?? null,
    };
  });
}
