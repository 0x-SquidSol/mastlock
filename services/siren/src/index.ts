/**
 * The Siren. For each active pledge: fetch -> argue -> verify every number -> deliver -> count.
 *
 * Rules that are not negotiable:
 * - Every figure in a message must appear in a fetched Coingecko payload. Otherwise the
 *   message is dropped. See grounding.ts.
 * - The Siren has no transaction path except record_siren_attempt. It argues; it never acts.
 * - Beeswax intensity means silence.
 */
import "dotenv/config";
import { CoingeckoClient, type CgCall } from "@mastlock/shared";
import { groundMessage } from "./grounding.js";

export type Intensity = "beeswax" | "calm" | "normal" | "ruthless";

export type PriceSource = { kind: "coin"; id: string } | { kind: "solana"; mint: string };

export interface SirenContext {
  pledge: string;
  owner: string;
  source: PriceSource;
  amount: bigint;
  startTs: number;
  hardDateTs: number;
  targetPriceE6: bigint;
  intensity: Intensity;
}

export interface SirenAttempt {
  pledge: string;
  text: string;
  /** Every Coingecko call used, so the UI can render "the call behind this number". */
  citations: { endpoint: string; url: string; fetchedAt: string }[];
}

export async function gather(cg: CoingeckoClient, ctx: SirenContext): Promise<CgCall<unknown>[]> {
  const now = Math.floor(Date.now() / 1000);
  const positional =
    ctx.source.kind === "coin"
      ? cg.marketChartRange(ctx.source.id, ctx.startTs, now)
      : cg.solanaTokenPools(ctx.source.mint);
  return Promise.all([positional, cg.topGainersLosers("24h"), cg.trending(), cg.categories()]);
}

export async function sing(cg: CoingeckoClient, ctx: SirenContext): Promise<SirenAttempt | null> {
  if (ctx.intensity === "beeswax") return null;
  const calls = await gather(cg, ctx);
  // TODO: provider-agnostic model call producing a draft from `calls` only.
  const draft = "";
  const grounded = groundMessage(draft, calls);
  if (!grounded.ok) return null;
  return {
    pledge: ctx.pledge,
    text: grounded.text,
    citations: calls.map((c) => ({ endpoint: c.endpoint, url: c.url, fetchedAt: c.fetchedAt })),
  };
}

async function main() {
  const cg = new CoingeckoClient({ apiKey: process.env.COINGECKO_API_KEY ?? "", baseUrl: process.env.COINGECKO_BASE_URL });
  // TODO: load active pledges, schedule by intensity, sing() -> deliver (Telegram / in-app) -> record_siren_attempt.
  console.log(`[siren] default intensity=${process.env.SIREN_DEFAULT_INTENSITY ?? "normal"}`);
  void cg;
}

const entry = process.argv[1] ?? "";
if (entry.endsWith("index.ts") || entry.endsWith("index.js")) {
  main().catch((e) => {
    console.error(e);
    process.exit(1);
  });
}
