/**
 * Mirror of the on-chain math in programs/mastlock/src/lib.rs.
 * Keep the two in lockstep; tests/ pins both to the README's worked example.
 */
export const PENALTY_BASE_BPS = 1_000n;
export const PENALTY_SLIDE_BPS = 1_500n;
export const BPS_DENOM = 10_000n;

/** penalty_bps = base + slide * remaining / duration, remaining clamped to [0, duration]. */
export function penaltyBps(startTs: bigint, hardDateTs: bigint, now: bigint): bigint {
  const duration = hardDateTs - startTs;
  if (duration <= 0n) throw new Error("duration must be > 0");
  let remaining = hardDateTs - now;
  if (remaining < 0n) remaining = 0n;
  if (remaining > duration) remaining = duration;
  return PENALTY_BASE_BPS + (PENALTY_SLIDE_BPS * remaining) / duration;
}

export function penaltyAmount(amount: bigint, startTs: bigint, hardDateTs: bigint, now: bigint): bigint {
  return (amount * penaltyBps(startTs, hardDateTs, now)) / BPS_DENOM;
}

/** share = pool * amount / holding, floored. Dust stays in the pool. */
export function poolShare(pool: bigint, amount: bigint, holding: bigint): bigint {
  if (holding === 0n) return 0n;
  return (pool * amount) / holding;
}

export interface CohortSnapshot {
  poolAtReach: bigint;
  holdingAtReach: bigint;
}

/** What a holder receives at claim: principal plus pool share. */
export function claimAmount(amount: bigint, snap: CohortSnapshot): bigint {
  return amount + poolShare(snap.poolAtReach, amount, snap.holdingAtReach);
}
