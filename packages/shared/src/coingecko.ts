/**
 * Thin Coingecko API client. Every response is returned with the request that
 * produced it so the Siren can cite the call behind each number.
 */
export interface CgCall<T> {
  endpoint: string;
  url: string;
  fetchedAt: string;
  data: T;
}

export interface CgClientOptions {
  apiKey: string;
  baseUrl?: string;
  fetchImpl?: typeof fetch;
}

export class CoingeckoClient {
  private readonly baseUrl: string;
  private readonly apiKey: string;
  private readonly fetchImpl: typeof fetch;

  constructor(opts: CgClientOptions) {
    if (!opts.apiKey) throw new Error("COINGECKO_API_KEY is required");
    this.apiKey = opts.apiKey;
    this.baseUrl = (opts.baseUrl ?? "https://pro-api.coingecko.com/api/v3").replace(/\/$/, "");
    this.fetchImpl = opts.fetchImpl ?? fetch;
  }

  async get<T>(endpoint: string, params: Record<string, string | number | boolean> = {}): Promise<CgCall<T>> {
    const url = new URL(this.baseUrl + endpoint);
    for (const [k, v] of Object.entries(params)) url.searchParams.set(k, String(v));
    const res = await this.fetchImpl(url, {
      headers: { "x-cg-pro-api-key": this.apiKey, accept: "application/json" },
    });
    if (!res.ok) throw new Error(`coingecko ${endpoint} -> ${res.status}`);
    return { endpoint, url: url.toString(), fetchedAt: new Date().toISOString(), data: (await res.json()) as T };
  }

  /** USD price for a listed coin id. */
  simplePrice(coinId: string) {
    return this.get<Record<string, { usd: number }>>("/simple/price", { ids: coinId, vs_currencies: "usd" });
  }

  /** USD price for a Solana onchain token by mint address. */
  solanaTokenPrice(mint: string) {
    return this.get<{ data: { attributes: { price_usd: string } } }>(`/onchain/networks/solana/tokens/${mint}`);
  }

  marketChartRange(coinId: string, fromTs: number, toTs: number) {
    return this.get<{ prices: [number, number][] }>(`/coins/${coinId}/market_chart/range`, {
      vs_currency: "usd",
      from: fromTs,
      to: toTs,
    });
  }

  topGainersLosers(duration: "1h" | "24h" | "7d" = "24h") {
    return this.get<unknown>("/coins/top_gainers_losers", { vs_currency: "usd", duration });
  }

  trending() {
    return this.get<unknown>("/search/trending");
  }

  categories() {
    return this.get<unknown>("/coins/categories");
  }

  solanaTokenPools(mint: string) {
    return this.get<unknown>(`/onchain/networks/solana/tokens/${mint}/pools`);
  }
}
