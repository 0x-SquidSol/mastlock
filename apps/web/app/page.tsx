import { COINGECKO_ATTRIBUTION_TEXT, COINGECKO_ATTRIBUTION_URL } from "@mastlock/shared";

export default function Home() {
  return (
    <main style={{ maxWidth: 720, margin: "0 auto", padding: "64px 16px" }}>
      <h1>Mastlock</h1>
      <p>Tie yourself to the mast. Price-locked HODL vaults on Solana, and an AI Siren paid to make you let go.</p>
      <p>
        <strong>Paper hands pay diamond hands.</strong>
      </p>
      <footer style={{ marginTop: 48, fontSize: 14, opacity: 0.7 }}>
        <a href={COINGECKO_ATTRIBUTION_URL} target="_blank" rel="noreferrer">
          {COINGECKO_ATTRIBUTION_TEXT}
        </a>
      </footer>
    </main>
  );
}
