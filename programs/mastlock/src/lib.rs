//! Mastlock: price-locked HODL vaults. Paper hands pay diamond hands.
//!
//! A `Cohort` is everyone locked on the same token at the same USD target.
//! A `Pledge` is one wallet's lock inside a cohort.
//!
//! Money flow:
//! - `pledge`            owner -> pledge vault
//! - `break_pledge`      pledge vault -> owner (principal - penalty), penalty -> cohort pool
//! - `attest_reached`    keeper marks the cohort reached and snapshots the pool
//! - `claim`             pledge vault -> owner, plus pool * amount / holding_at_reach
//! - `exit_hard_date`    pledge vault -> owner, no penalty, no pool share
//!
//! The attestation can only ever UNLOCK. Nothing on-chain reads a price. The keeper
//! submits the outcome and a hash of the observation window, never the price itself.

use anchor_lang::prelude::*;
use anchor_spl::token_interface::{self, Mint, TokenAccount, TokenInterface, TransferChecked};

declare_id!("Mast1ock11111111111111111111111111111111111");

pub const COHORT_SEED: &[u8] = b"cohort";
pub const PLEDGE_SEED: &[u8] = b"pledge";
pub const POOL_SEED: &[u8] = b"pool";
pub const VAULT_SEED: &[u8] = b"vault";

/// Flat part of the early-break penalty, in basis points.
pub const PENALTY_BASE_BPS: u64 = 1_000;
/// Sliding part of the penalty, scaled by time remaining to the hard date.
pub const PENALTY_SLIDE_BPS: u64 = 1_500;
pub const BPS_DENOM: u64 = 10_000;

pub const MIN_LOCK_SECONDS: i64 = 24 * 60 * 60;
pub const MAX_LOCK_SECONDS: i64 = 366 * 24 * 60 * 60;

#[program]
pub mod mastlock {
    use super::*;

    /// Create a cohort for (mint, target). Anyone can create one; the attestation
    /// authority is fixed at creation and shown on every pledge card.
    pub fn create_cohort(
        ctx: Context<CreateCohort>,
        target_price_e6: u64,
        attestation_authority: Pubkey,
        siren_authority: Pubkey,
    ) -> Result<()> {
        require!(target_price_e6 > 0, MastlockError::InvalidTarget);
        let cohort = &mut ctx.accounts.cohort;
        cohort.mint = ctx.accounts.mint.key();
        cohort.target_price_e6 = target_price_e6;
        cohort.attestation_authority = attestation_authority;
        cohort.siren_authority = siren_authority;
        cohort.pool = ctx.accounts.pool.key();
        cohort.total_holding = 0;
        cohort.pool_at_reach = 0;
        cohort.holding_at_reach = 0;
        cohort.status = CohortStatus::Open;
        cohort.reached_at = 0;
        cohort.observation_hash = [0u8; 32];
        cohort.bump = ctx.bumps.cohort;
        emit!(CohortCreated {
            cohort: cohort.key(),
            mint: cohort.mint,
            target_price_e6,
        });
        Ok(())
    }

    /// Lock `amount` until the cohort target is reached or `hard_date_ts` passes.
    pub fn pledge(ctx: Context<CreatePledge>, amount: u64, hard_date_ts: i64) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        let cohort = &mut ctx.accounts.cohort;
        require!(cohort.status == CohortStatus::Open, MastlockError::CohortClosed);
        require!(amount > 0, MastlockError::ZeroAmount);
        let duration = hard_date_ts.checked_sub(now).ok_or(MastlockError::MathOverflow)?;
        require!(duration >= MIN_LOCK_SECONDS, MastlockError::LockTooShort);
        require!(duration <= MAX_LOCK_SECONDS, MastlockError::LockTooLong);

        transfer_checked(
            &ctx.accounts.token_program,
            &ctx.accounts.owner_token,
            &ctx.accounts.mint,
            &ctx.accounts.vault,
            &ctx.accounts.owner,
            amount,
            None,
        )?;

        let p = &mut ctx.accounts.pledge;
        p.owner = ctx.accounts.owner.key();
        p.cohort = cohort.key();
        p.amount = amount;
        p.start_ts = now;
        p.hard_date_ts = hard_date_ts;
        p.siren_attempts = 0;
        p.siren_intensity = SirenIntensity::Normal;
        p.status = PledgeStatus::Active;
        p.bump = ctx.bumps.pledge;

        cohort.total_holding = cohort
            .total_holding
            .checked_add(amount)
            .ok_or(MastlockError::MathOverflow)?;

        emit!(Pledged {
            pledge: p.key(),
            cohort: cohort.key(),
            owner: p.owner,
            amount,
            hard_date_ts,
        });
        Ok(())
    }

    /// Paper hands. Principal minus penalty back to the owner; penalty to the pool.
    pub fn break_pledge(ctx: Context<BreakPledge>) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        let cohort = &mut ctx.accounts.cohort;
        let p = &mut ctx.accounts.pledge;
        require!(p.status == PledgeStatus::Active, MastlockError::PledgeNotActive);
        require!(cohort.status == CohortStatus::Open, MastlockError::CohortClosed);
        require!(now < p.hard_date_ts, MastlockError::UseHardDateExit);

        let penalty = penalty_amount(p.amount, p.start_ts, p.hard_date_ts, now)?;
        let refund = p.amount.checked_sub(penalty).ok_or(MastlockError::MathOverflow)?;

        let pledge_key = p.key();
        let signer_seeds: &[&[&[u8]]] = &[&[VAULT_SEED, pledge_key.as_ref(), &[ctx.bumps.vault]]];
        transfer_checked(
            &ctx.accounts.token_program,
            &ctx.accounts.vault,
            &ctx.accounts.mint,
            &ctx.accounts.owner_token,
            &ctx.accounts.vault,
            refund,
            Some(signer_seeds),
        )?;
        transfer_checked(
            &ctx.accounts.token_program,
            &ctx.accounts.vault,
            &ctx.accounts.mint,
            &ctx.accounts.pool,
            &ctx.accounts.vault,
            penalty,
            Some(signer_seeds),
        )?;

        cohort.total_holding = cohort
            .total_holding
            .checked_sub(p.amount)
            .ok_or(MastlockError::MathOverflow)?;
        p.status = PledgeStatus::Broken;

        emit!(Broken {
            pledge: p.key(),
            cohort: cohort.key(),
            owner: p.owner,
            refund,
            penalty,
            siren_attempts: p.siren_attempts,
        });
        Ok(())
    }

    /// Keeper attests the Coingecko price has held at or above target.
    /// Snapshots the pool and the holding set. Can only move Open -> Reached.
    pub fn attest_reached(ctx: Context<AttestReached>, observation_hash: [u8; 32]) -> Result<()> {
        let cohort = &mut ctx.accounts.cohort;
        require!(cohort.status == CohortStatus::Open, MastlockError::CohortClosed);
        cohort.status = CohortStatus::Reached;
        cohort.reached_at = Clock::get()?.unix_timestamp;
        cohort.observation_hash = observation_hash;
        cohort.pool_at_reach = ctx.accounts.pool.amount;
        cohort.holding_at_reach = cohort.total_holding;
        emit!(Reached {
            cohort: cohort.key(),
            reached_at: cohort.reached_at,
            pool_at_reach: cohort.pool_at_reach,
            holding_at_reach: cohort.holding_at_reach,
            observation_hash,
        });
        Ok(())
    }

    /// Diamond hands. Principal plus pro-rata pool share.
    pub fn claim(ctx: Context<Claim>) -> Result<()> {
        let cohort = &ctx.accounts.cohort;
        let p = &mut ctx.accounts.pledge;
        require!(cohort.status == CohortStatus::Reached, MastlockError::CohortNotReached);
        require!(p.status == PledgeStatus::Active, MastlockError::PledgeNotActive);
        // A pledge whose hard date passed BEFORE the target was reached is not a holder.
        require!(p.hard_date_ts > cohort.reached_at, MastlockError::UseHardDateExit);

        let share = pool_share(cohort.pool_at_reach, p.amount, cohort.holding_at_reach)?;

        let pledge_key = p.key();
        let vault_seeds: &[&[&[u8]]] = &[&[VAULT_SEED, pledge_key.as_ref(), &[ctx.bumps.vault]]];
        transfer_checked(
            &ctx.accounts.token_program,
            &ctx.accounts.vault,
            &ctx.accounts.mint,
            &ctx.accounts.owner_token,
            &ctx.accounts.vault,
            p.amount,
            Some(vault_seeds),
        )?;
        if share > 0 {
            let cohort_key = cohort.key();
            let pool_seeds: &[&[&[u8]]] = &[&[POOL_SEED, cohort_key.as_ref(), &[ctx.bumps.pool]]];
            transfer_checked(
                &ctx.accounts.token_program,
                &ctx.accounts.pool,
                &ctx.accounts.mint,
                &ctx.accounts.owner_token,
                &ctx.accounts.pool,
                share,
                Some(pool_seeds),
            )?;
        }
        p.status = PledgeStatus::Claimed;
        emit!(Claimed {
            pledge: p.key(),
            cohort: cohort.key(),
            owner: p.owner,
            principal: p.amount,
            pool_share: share,
            siren_attempts: p.siren_attempts,
        });
        Ok(())
    }

    /// Hard date passed before the target. Principal back, no penalty, no pool share.
    pub fn exit_hard_date(ctx: Context<ExitHardDate>) -> Result<()> {
        let now = Clock::get()?.unix_timestamp;
        let cohort = &mut ctx.accounts.cohort;
        let p = &mut ctx.accounts.pledge;
        require!(p.status == PledgeStatus::Active, MastlockError::PledgeNotActive);
        require!(now >= p.hard_date_ts, MastlockError::HardDateNotReached);
        if cohort.status == CohortStatus::Reached {
            require!(p.hard_date_ts <= cohort.reached_at, MastlockError::UseClaim);
        }

        let pledge_key = p.key();
        let vault_seeds: &[&[&[u8]]] = &[&[VAULT_SEED, pledge_key.as_ref(), &[ctx.bumps.vault]]];
        transfer_checked(
            &ctx.accounts.token_program,
            &ctx.accounts.vault,
            &ctx.accounts.mint,
            &ctx.accounts.owner_token,
            &ctx.accounts.vault,
            p.amount,
            Some(vault_seeds),
        )?;
        if cohort.status == CohortStatus::Open {
            cohort.total_holding = cohort
                .total_holding
                .checked_sub(p.amount)
                .ok_or(MastlockError::MathOverflow)?;
        }
        p.status = PledgeStatus::Expired;
        emit!(Expired { pledge: p.key(), cohort: cohort.key(), owner: p.owner, principal: p.amount });
        Ok(())
    }

    /// The Siren sang and the holder did not sell. Counter only; the Siren has no other power.
    pub fn record_siren_attempt(ctx: Context<RecordSirenAttempt>) -> Result<()> {
        let p = &mut ctx.accounts.pledge;
        require!(p.status == PledgeStatus::Active, MastlockError::PledgeNotActive);
        require!(p.siren_intensity != SirenIntensity::Beeswax, MastlockError::SirenMuted);
        p.siren_attempts = p.siren_attempts.checked_add(1).ok_or(MastlockError::MathOverflow)?;
        Ok(())
    }

    /// Owner sets how hard the Siren is allowed to try. Beeswax = silence.
    pub fn set_siren_intensity(ctx: Context<SetSirenIntensity>, intensity: SirenIntensity) -> Result<()> {
        ctx.accounts.pledge.siren_intensity = intensity;
        Ok(())
    }
}

// ---------- math ----------

/// penalty_bps = PENALTY_BASE_BPS + PENALTY_SLIDE_BPS * remaining / duration
pub fn penalty_bps(start_ts: i64, hard_date_ts: i64, now: i64) -> Result<u64> {
    let duration = hard_date_ts.checked_sub(start_ts).ok_or(MastlockError::MathOverflow)?;
    require!(duration > 0, MastlockError::MathOverflow);
    let remaining = hard_date_ts.checked_sub(now).ok_or(MastlockError::MathOverflow)?.clamp(0, duration);
    let slide = (PENALTY_SLIDE_BPS as u128)
        .checked_mul(remaining as u128)
        .ok_or(MastlockError::MathOverflow)?
        / duration as u128;
    Ok(PENALTY_BASE_BPS + slide as u64)
}

pub fn penalty_amount(amount: u64, start_ts: i64, hard_date_ts: i64, now: i64) -> Result<u64> {
    let bps = penalty_bps(start_ts, hard_date_ts, now)? as u128;
    Ok(((amount as u128).checked_mul(bps).ok_or(MastlockError::MathOverflow)? / BPS_DENOM as u128) as u64)
}

/// share = pool * amount / holding, floor. Dust stays in the pool.
pub fn pool_share(pool: u64, amount: u64, holding: u64) -> Result<u64> {
    if holding == 0 {
        return Ok(0);
    }
    Ok(((pool as u128).checked_mul(amount as u128).ok_or(MastlockError::MathOverflow)? / holding as u128) as u64)
}

fn transfer_checked<'info>(
    token_program: &Interface<'info, TokenInterface>,
    from: &InterfaceAccount<'info, TokenAccount>,
    mint: &InterfaceAccount<'info, Mint>,
    to: &InterfaceAccount<'info, TokenAccount>,
    authority: &dyn ToAccountInfo<'info>,
    amount: u64,
    signer_seeds: Option<&[&[&[u8]]]>,
) -> Result<()> {
    let accounts = TransferChecked {
        from: from.to_account_info(),
        mint: mint.to_account_info(),
        to: to.to_account_info(),
        authority: authority.to_account_info(),
    };
    let ctx = match signer_seeds {
        Some(seeds) => CpiContext::new_with_signer(token_program.to_account_info(), accounts, seeds),
        None => CpiContext::new(token_program.to_account_info(), accounts),
    };
    token_interface::transfer_checked(ctx, amount, mint.decimals)
}

// ---------- state ----------

#[account]
#[derive(InitSpace)]
pub struct Cohort {
    pub mint: Pubkey,
    pub target_price_e6: u64,
    pub attestation_authority: Pubkey,
    pub siren_authority: Pubkey,
    pub pool: Pubkey,
    /// Sum of Active pledge amounts while Open.
    pub total_holding: u64,
    /// Snapshots taken at attestation. Claims are computed from these, so late
    /// hard-date exits cannot change anyone's share.
    pub pool_at_reach: u64,
    pub holding_at_reach: u64,
    pub status: CohortStatus,
    pub reached_at: i64,
    pub observation_hash: [u8; 32],
    pub bump: u8,
}

#[account]
#[derive(InitSpace)]
pub struct Pledge {
    pub owner: Pubkey,
    pub cohort: Pubkey,
    pub amount: u64,
    pub start_ts: i64,
    pub hard_date_ts: i64,
    pub siren_attempts: u32,
    pub siren_intensity: SirenIntensity,
    pub status: PledgeStatus,
    pub bump: u8,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, PartialEq, Eq, InitSpace)]
pub enum CohortStatus {
    Open,
    Reached,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, PartialEq, Eq, InitSpace)]
pub enum PledgeStatus {
    Active,
    Broken,
    Claimed,
    Expired,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, PartialEq, Eq, InitSpace)]
pub enum SirenIntensity {
    Beeswax,
    Calm,
    Normal,
    Ruthless,
}

// ---------- accounts ----------

#[derive(Accounts)]
#[instruction(target_price_e6: u64)]
pub struct CreateCohort<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    pub mint: InterfaceAccount<'info, Mint>,
    #[account(
        init,
        payer = payer,
        space = 8 + Cohort::INIT_SPACE,
        seeds = [COHORT_SEED, mint.key().as_ref(), &target_price_e6.to_le_bytes()],
        bump
    )]
    pub cohort: Account<'info, Cohort>,
    #[account(
        init,
        payer = payer,
        seeds = [POOL_SEED, cohort.key().as_ref()],
        bump,
        token::mint = mint,
        token::authority = pool,
        token::token_program = token_program
    )]
    pub pool: InterfaceAccount<'info, TokenAccount>,
    pub token_program: Interface<'info, TokenInterface>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct CreatePledge<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,
    #[account(mut, has_one = mint)]
    pub cohort: Account<'info, Cohort>,
    pub mint: InterfaceAccount<'info, Mint>,
    #[account(
        init,
        payer = owner,
        space = 8 + Pledge::INIT_SPACE,
        seeds = [PLEDGE_SEED, cohort.key().as_ref(), owner.key().as_ref()],
        bump
    )]
    pub pledge: Account<'info, Pledge>,
    #[account(
        init,
        payer = owner,
        seeds = [VAULT_SEED, pledge.key().as_ref()],
        bump,
        token::mint = mint,
        token::authority = vault,
        token::token_program = token_program
    )]
    pub vault: InterfaceAccount<'info, TokenAccount>,
    #[account(mut, token::mint = mint, token::authority = owner)]
    pub owner_token: InterfaceAccount<'info, TokenAccount>,
    pub token_program: Interface<'info, TokenInterface>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct BreakPledge<'info> {
    pub owner: Signer<'info>,
    #[account(mut, has_one = mint, has_one = pool)]
    pub cohort: Account<'info, Cohort>,
    pub mint: InterfaceAccount<'info, Mint>,
    #[account(mut, has_one = owner, has_one = cohort)]
    pub pledge: Account<'info, Pledge>,
    #[account(mut, seeds = [VAULT_SEED, pledge.key().as_ref()], bump)]
    pub vault: InterfaceAccount<'info, TokenAccount>,
    #[account(mut)]
    pub pool: InterfaceAccount<'info, TokenAccount>,
    #[account(mut, token::mint = mint, token::authority = owner)]
    pub owner_token: InterfaceAccount<'info, TokenAccount>,
    pub token_program: Interface<'info, TokenInterface>,
}

#[derive(Accounts)]
pub struct AttestReached<'info> {
    #[account(address = cohort.attestation_authority @ MastlockError::Unauthorized)]
    pub attestation_authority: Signer<'info>,
    #[account(mut, has_one = pool)]
    pub cohort: Account<'info, Cohort>,
    pub pool: InterfaceAccount<'info, TokenAccount>,
}

#[derive(Accounts)]
pub struct Claim<'info> {
    pub owner: Signer<'info>,
    #[account(has_one = mint, has_one = pool)]
    pub cohort: Account<'info, Cohort>,
    pub mint: InterfaceAccount<'info, Mint>,
    #[account(mut, has_one = owner, has_one = cohort)]
    pub pledge: Account<'info, Pledge>,
    #[account(mut, seeds = [VAULT_SEED, pledge.key().as_ref()], bump)]
    pub vault: InterfaceAccount<'info, TokenAccount>,
    #[account(mut, seeds = [POOL_SEED, cohort.key().as_ref()], bump)]
    pub pool: InterfaceAccount<'info, TokenAccount>,
    #[account(mut, token::mint = mint, token::authority = owner)]
    pub owner_token: InterfaceAccount<'info, TokenAccount>,
    pub token_program: Interface<'info, TokenInterface>,
}

#[derive(Accounts)]
pub struct ExitHardDate<'info> {
    pub owner: Signer<'info>,
    #[account(mut, has_one = mint)]
    pub cohort: Account<'info, Cohort>,
    pub mint: InterfaceAccount<'info, Mint>,
    #[account(mut, has_one = owner, has_one = cohort)]
    pub pledge: Account<'info, Pledge>,
    #[account(mut, seeds = [VAULT_SEED, pledge.key().as_ref()], bump)]
    pub vault: InterfaceAccount<'info, TokenAccount>,
    #[account(mut, token::mint = mint, token::authority = owner)]
    pub owner_token: InterfaceAccount<'info, TokenAccount>,
    pub token_program: Interface<'info, TokenInterface>,
}

#[derive(Accounts)]
pub struct RecordSirenAttempt<'info> {
    #[account(address = cohort.siren_authority @ MastlockError::Unauthorized)]
    pub siren_authority: Signer<'info>,
    pub cohort: Account<'info, Cohort>,
    #[account(mut, has_one = cohort)]
    pub pledge: Account<'info, Pledge>,
}

#[derive(Accounts)]
pub struct SetSirenIntensity<'info> {
    pub owner: Signer<'info>,
    #[account(mut, has_one = owner)]
    pub pledge: Account<'info, Pledge>,
}

// ---------- events ----------

#[event]
pub struct CohortCreated { pub cohort: Pubkey, pub mint: Pubkey, pub target_price_e6: u64 }
#[event]
pub struct Pledged { pub pledge: Pubkey, pub cohort: Pubkey, pub owner: Pubkey, pub amount: u64, pub hard_date_ts: i64 }
#[event]
pub struct Broken { pub pledge: Pubkey, pub cohort: Pubkey, pub owner: Pubkey, pub refund: u64, pub penalty: u64, pub siren_attempts: u32 }
#[event]
pub struct Reached { pub cohort: Pubkey, pub reached_at: i64, pub pool_at_reach: u64, pub holding_at_reach: u64, pub observation_hash: [u8; 32] }
#[event]
pub struct Claimed { pub pledge: Pubkey, pub cohort: Pubkey, pub owner: Pubkey, pub principal: u64, pub pool_share: u64, pub siren_attempts: u32 }
#[event]
pub struct Expired { pub pledge: Pubkey, pub cohort: Pubkey, pub owner: Pubkey, pub principal: u64 }

// ---------- errors ----------

#[error_code]
pub enum MastlockError {
    #[msg("target price must be > 0")]
    InvalidTarget,
    #[msg("amount must be > 0")]
    ZeroAmount,
    #[msg("lock shorter than the minimum")]
    LockTooShort,
    #[msg("lock longer than the maximum")]
    LockTooLong,
    #[msg("cohort is not open")]
    CohortClosed,
    #[msg("cohort target has not been reached")]
    CohortNotReached,
    #[msg("pledge is not active")]
    PledgeNotActive,
    #[msg("hard date has passed; use exit_hard_date")]
    UseHardDateExit,
    #[msg("target was reached before your hard date; use claim")]
    UseClaim,
    #[msg("hard date not reached")]
    HardDateNotReached,
    #[msg("siren is muted on this pledge")]
    SirenMuted,
    #[msg("unauthorized")]
    Unauthorized,
    #[msg("math overflow")]
    MathOverflow,
}
