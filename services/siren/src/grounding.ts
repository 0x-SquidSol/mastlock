/**
 * Grounding check: every number in the draft must be present (within a rounding
 * tolerance) in the raw payloads it was built from, or in the explicit list of
 * derived figures the caller computed from those payloads. Model-independent.
 */
import type { CgCall } from "@mastlock/shared";

export interface GroundingResult {
  ok: boolean;
  text: string;
  unsupported: string[];
}

const NUMBER_RE = /-?\d{1,3}(?:,\d{3})+(?:\.\d+)?|-?\d+(?:\.\d+)?/g;

export function collectNumbers(value: unknown, out: Set<number> = new Set()): Set<number> {
  if (typeof value === "number" && Number.isFinite(value)) out.add(value);
  else if (typeof value === "string") {
    const n = Number(value);
    if (value.trim() !== "" && Number.isFinite(n)) out.add(n);
  } else if (Array.isArray(value)) value.forEach((v) => collectNumbers(v, out));
  else if (value && typeof value === "object") Object.values(value).forEach((v) => collectNumbers(v, out));
  return out;
}

/** Accept a stated figure if a payload value matches it to the precision the text used. */
function supported(stated: number, pool: Set<number>): boolean {
  const decimals = (String(stated).split(".")[1] ?? "").length;
  const tol = decimals === 0 ? 0.5 : 0.5 * 10 ** -decimals;
  for (const v of pool) if (Math.abs(v - stated) <= tol) return true;
  return false;
}

export function groundMessage(draft: string, calls: CgCall<unknown>[], derived: number[] = []): GroundingResult {
  const pool = new Set<number>(derived);
  for (const c of calls) collectNumbers(c.data, pool);
  const unsupported: string[] = [];
  for (const m of draft.matchAll(NUMBER_RE)) {
    const raw = m[0];
    const n = Number(raw.replace(/,/g, ""));
    if (!Number.isFinite(n)) continue;
    if (!supported(n, pool)) unsupported.push(raw);
  }
  return { ok: draft.trim().length > 0 && unsupported.length === 0, text: draft, unsupported };
}
