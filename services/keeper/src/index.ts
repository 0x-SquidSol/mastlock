/**
 * Keeper: watches open cohorts, reads Coingecko, and attests `attest_reached`
 * once the price has held at or above target for N consecutive observations.
 *
 * It submits the OUTCOME and a hash of the observation window. It never writes
 * a price on-chain.
 */
import "dotenv/config";
import { createHash } from "node:crypto";
import { CoingeckoClient } from "@mastlock/shared";

export interface Observation {
  fetchedAt: string;
  url: string;
  priceUsd: number;
}

export type PriceSource = { kind: "coin"; id: string } | { kind: "solana"; mint: string };

export interface CohortWatch {
  cohort: string;
  source: PriceSource;
  targetPriceE6: bigint;
  window: Observation[];
}

export const CONFIRMATIONS_REQUIRED = Number(process.env.KEEPER_CONFIRMATIONS_REQUIRED ?? 3);
export const POLL_INTERVAL_MS = Number(process.env.KEEPER_POLL_INTERVAL_MS ?? 200_000);

export function observationHash(window: Observation[]): Uint8Array {
  const h = createHash("sha256");
  for (const o of window) h.update(`${o.fetchedAt}|${o.url}|${o.priceUsd}\n`);
  return new Uint8Array(h.digest());
}

export function targetHeld(window: Observation[], targetPriceE6: bigint, required = CONFIRMATIONS_REQUIRED): boolean {
  if (window.length < required) return false;
  const tail = window.slice(-required);
  return tail.every((o) => BigInt(Math.round(o.priceUsd * 1e6)) >= targetPriceE6);
}

export async function observe(cg: CoingeckoClient, source: PriceSource): Promise<Observation> {
  if (source.kind === "coin") {
    const call = await cg.simplePrice(source.id);
    const row = call.data[source.id];
    if (!row) throw new Error(`no price for ${source.id}`);
    return { fetchedAt: call.fetchedAt, url: call.url, priceUsd: row.usd };
  }
  const call = await cg.solanaTokenPrice(source.mint);
  return { fetchedAt: call.fetchedAt, url: call.url, priceUsd: Number(call.data.data.attributes.price_usd) };
}

async function main() {
  const cg = new CoingeckoClient({ apiKey: process.env.COINGECKO_API_KEY ?? "", baseUrl: process.env.COINGECKO_BASE_URL });
  // TODO: load open cohorts from the program; loop observe() -> targetHeld() -> attest_reached(observationHash).
  console.log(`[keeper] confirmations=${CONFIRMATIONS_REQUIRED} interval=${POLL_INTERVAL_MS}ms`);
  void cg;
}

const entry = process.argv[1] ?? "";
if (entry.endsWith("index.ts") || entry.endsWith("index.js")) {
  main().catch((e) => {
    console.error(e);
    process.exit(1);
  });
}
