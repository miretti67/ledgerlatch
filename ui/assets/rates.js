// Quotes never enter a transaction. Only public currency codes are sent to CoinGecko.
const quoteURL =
  "https://api.coingecko.com/api/v3/simple/price?ids=stellar&vs_currencies=usd,ngn,gbp,eur,kes,ghs,inr&include_last_updated_at=true";
const currencies = ["NGN", "GBP", "EUR", "KES", "GHS", "INR"];
// Recorded CoinGecko response for slow networks and offline previews.
let rates = {
  usd: 0.110668,
  ngn: 154.72,
  gbp: 0.086419,
  eur: 0.103397,
  kes: 14.42,
  ghs: 1.33,
  inr: 10.27,
  last_updated_at: 1797946497,
};
let historical = true;
const params = new URLSearchParams(location.search);
const localSelect = document.getElementById("local");
for (const code of currencies) localSelect.add(new Option(code, code));
if (currencies.includes(params.get("currency"))) localSelect.value = params.get("currency");
function showEstimate() {
  const amount = document.getElementById("estimate-amount");
  const number = amount ? amount.value : document.getElementById("c-total").textContent.split(" ")[0];
  const valid = /^\d{1,12}(?:\.\d{1,7})?$/.test(number) && Number(number) > 0;
  const label = document.getElementById("estimate");
  const fmtFiat = (code) =>
    new Intl.NumberFormat("en-NG", {
      style: "currency",
      currency: code,
      currencyDisplay: "narrowSymbol",
      minimumFractionDigits: 2,
      maximumFractionDigits: 2,
    }).format(Number(number) * rates[code.toLowerCase()]);
  label.textContent = valid
    ? "≈ " + fmtFiat("USD") + " USD  ·  " + fmtFiat(localSelect.value)
    : "Use a positive amount with up to 12 digits and 7 decimals";
  const date = new Date(rates.last_updated_at * 1000);
  document.getElementById("quote-time").textContent =
    (historical ? "Saved rate" : "Market rate") +
    " · " +
    date.toISOString().slice(0, 16).replace("T", " ") +
    " UTC";
  if (amount) {
    const cta = document.getElementById("continue");
    cta.disabled = !valid;
    cta.onclick = () => {
      if (valid)
        location.href = "app/?amount=" + encodeURIComponent(number) + "&currency=" + localSelect.value;
    };
  }
}
localSelect.onchange = showEstimate;
document.getElementById("estimate-amount")?.addEventListener("input", showEstimate);
showEstimate();
async function updateQuote() {
  try {
    const response = await fetch(quoteURL, {
      referrerPolicy: "no-referrer",
      signal: AbortSignal.timeout(6500),
    });
    if (!response.ok) return;
    const quote = (await response.json()).stellar;
    if (
      !["usd", ...currencies.map((c) => c.toLowerCase())].every(
        (c) => Number.isFinite(quote[c]) && quote[c] > 0,
      )
    )
      return;
    if (
      !Number.isSafeInteger(quote.last_updated_at) ||
      quote.last_updated_at < rates.last_updated_at ||
      quote.last_updated_at * 1000 > Date.now() + 300000
    )
      return;
    rates = quote;
    historical = Date.now() - quote.last_updated_at * 1000 > 3600000;
    showEstimate();
  } catch {
    /* Keep the explicitly dated estimate available. */
  }
}
updateQuote();
