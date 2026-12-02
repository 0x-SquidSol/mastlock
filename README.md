# Mastlock

**Tie yourself to the mast.** Price-locked HODL vaults on Solana, and an AI Siren paid to make you let go.

Paper hands pay diamond hands.

> Built for the [Long Tail hackathon](https://superteam.fun/earn/hackathon/long-tail) by Coingecko API and Superteam, 1–15 December 2026. Track: **AI Agents**. Everything in this repo was built from 1 December 2026.
>
> Data by Coingecko API.

---

## The idea in one paragraph

You lock a bag until a price target. From that moment an AI agent, the Siren, is assigned against you. It watches live market data for your position and sends you the most persuasive, fully sourced case to break your lock: the drawdown you are sitting in, the category rotating away from you, the competitor that just went 5x, the volume drying up. If you break early, your penalty is paid to everyone in your cohort who held. If you hold to the target, you collect from the ones who didn't. No emissions, no protocol token. The yield is other people's weakness.

Every argument the Siren makes cites the Coingecko API call behind it. It can argue. It can never act.

## How it works

**1. Pledge.** Connect a Solana wallet, pick a token, an amount, a target price in USD, and a hard date. Your pledge joins a *cohort*: everyone locked on the same token and target. The pledge card is public and shareable, with the live distance to target.

**2. The Siren sings.** An autonomous agent polls Coingecko data on a schedule and writes you a grounded argument to sell. You pick the intensity: Calm, Normal, Ruthless, or Beeswax (the sailors plugged their ears with it; the Siren stays silent and you simply hold). Every attempt is counted. "Siren attempts resisted" is the number you share.

**3. Break, or hold.**
- **Break early:** you get your principal back minus a penalty. The penalty goes into the cohort pool.
- **Target reached:** a keeper attests on-chain that the Coingecko price has held at or above target. Every pledge in the cohort unlocks, and the pool is split among the holders pro rata by amount.
- **Hard date reached first:** you get your principal back with no penalty, and no share of the pool. Only diamond hands get paid.

### Penalty and payout math

Penalty on an early break:

```
penalty_bps = 1000 + 1500 * (seconds_remaining_to_hard_date / lock_duration_seconds)
```

So a break on day one of a 90-day lock costs 25%; a break on the last day costs just over 10%. The whole penalty goes to the cohort pool.

Worked example, cohort "SOL to $400":

| Pledger | Amount | Action | Outcome |
|---|---|---|---|
| A | 10 SOL | breaks on day 9 of 90 | gets back 7.65 SOL, 2.35 SOL to pool |
| B | 10 SOL | breaks on day 45 of 90 | gets back 8.25 SOL, 1.75 SOL to pool |
| C | 20 SOL | holds to target | 20 SOL + 2.73 SOL from pool |
| D | 10 SOL | holds to target | 10 SOL + 1.37 SOL from pool |

Pool is 4.10 SOL, split 2:1 between C and D by amount. C and D earned 13.7% for doing nothing except ignoring the Siren.

### What the keeper puts on-chain

Only the outcome, never the price. The attestation is `target_reached(cohort)` plus a hash of the observation window, submitted after the Coingecko price has held at or above target for three consecutive observations over at least ten minutes, so a single wick cannot trigger it. Prices are displayed in the app with attribution and are never republished on-chain.

### Guardrails

The obvious question is whether an AI built to make you sell is a dark pattern. The design answers it:

- **Opt-in and adjustable.** You choose the Siren's intensity, including off.
- **Grounded or silent.** Every number in a Siren message is checked against the fetched Coingecko payload before sending. If a claim cannot be sourced, the message is dropped. Fabrication is a disqualifying failure, not a feature.
- **Argue, never act.** The Siren has no keys and no transaction path. Breaking a lock is a wallet signature from you, on a screen that shows the exact penalty and who receives it.
- **Attestation can only unlock.** A bad or missing attestation can never trap funds. The hard date is enforced by the program with no oracle involved.
- **No house edge.** The protocol takes nothing from penalties. Pools go entirely to holders.

## How Coingecko API is used

Coingecko data is the product's core in two places:

**The unlock trigger.** The keeper reads `/simple/price` for listed coins and `/onchain/networks/solana/tokens/{address}` for Solana tokens, applies the three-observation rule, and attests the outcome on-chain. Any of the 21,000+ coins or Solana onchain tokens with Coingecko coverage can be a target, which is what puts the long tail in reach: you can lock to a target on a token that has no oracle anywhere else.

**The Siren's arguments.** Each attempt is built from live calls, and each figure in the message links to the call that produced it:

| Siren tactic | Endpoint |
|---|---|
| "You are 31% underwater since you locked" | `/coins/{id}/market_chart/range` |
| "Your category is bleeding, this one is running" | `/coins/categories`, `/coins/top_gainers_losers` |
| "Everyone is talking about something else" | `/search/trending` |
| "Here is what the news says" | `/news`, `/insights` |
| "Liquidity is leaving your token" | `/onchain/networks/solana/tokens/{address}/pools`, `/onchain/.../trades` |
| "Smart money already left" | `/onchain/networks/solana/tokens/{address}/top_traders` |

The app shows **Data by Coingecko API** on every screen where the data appears.

## How Solana is used

- **Mastlock program** (Anchor): pledge, break, attest, claim. Cohort PDAs hold pooled penalties. Hard-date unlock is enforced by the program clock with no external input.
- **Wallets and signatures:** pledging and breaking are user-signed transactions. The Siren has no signing path.
- **Attestation:** a keeper account submits `attest_target_reached` with the observation hash. Attestation authority is set per cohort at creation.
- **Blinks:** pledge straight from a post on X, and share cards render the live cohort state.
- **Attempt counter:** each Siren attempt increments an on-chain counter on the pledge, so "attempts resisted" is verifiable, not a screenshot.

## Architecture

```
apps/web          Next.js app: pledge, cohort pages, share cards, Blink actions
programs/mastlock Anchor program: pledge / break / attest / claim
services/keeper   Coingecko poller + attestation submitter (outcome only, never price)
services/siren    Agent loop: fetch -> argue -> verify every number -> deliver -> count
packages/shared   IDL, cohort math, Coingecko client with attribution helpers
```

The Siren's model provider is pluggable. The grounding check is model-independent: numbers in the draft are extracted and matched against the raw API payload before anything is sent.

## Run it locally

Prerequisites: Node 20+, pnpm, Rust, Solana CLI 2.x, Anchor 0.31+.

```bash
git clone https://github.com/0x-SquidSol/mastlock
cd mastlock
pnpm install
cp .env.example .env        # add your Coingecko API key and a devnet keypair, never commit .env

# program
anchor build && anchor deploy --provider.cluster devnet

# services
pnpm --filter keeper dev    # starts polling and attesting
pnpm --filter siren dev     # starts the Siren loop

# app
pnpm --filter web dev       # http://localhost:3000
```

`.env.example` lists every variable. Never commit a real key.

## Screenshots

_Two to four screenshots or GIFs go here before submission: the pledge screen, a Siren message with its citations expanded, a cohort page after unlock, and a share card._

## Status

- [x] Anchor program skeleton: create_cohort, pledge, break_pledge, attest_reached, claim, exit_hard_date, record_siren_attempt, set_siren_intensity
- [x] Cohort math pinned to the worked example above by tests (`pnpm test`)
- [ ] Program integration tests on a local validator
- [x] Keeper: three-observation rule and outcome-only observation hash
- [ ] Keeper: cohort discovery and attestation submission
- [x] Siren: per-number grounding check (a draft with an unsourced figure is dropped)
- [ ] Siren: model call, scheduling by intensity, delivery
- [ ] Web app: pledge flow, cohort pages, share cards
- [ ] Blinks: pledge and share actions
- [ ] Telegram delivery for Siren messages
- [ ] Devnet deployment and demo video

## Hackathon notes

- **Track:** AI Agents.
- **New work:** the entire repo was built from 1 December 2026. No prior project is extended.
- **Team:** _X handles here_.
- **Demo video:** _link here, under 3 minutes_.

## License

Apache-2.0
