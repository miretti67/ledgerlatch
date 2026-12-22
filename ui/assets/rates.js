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
for (const code of currencies)
  localSelect?.add(new Option(code === "NGN" ? "+ Currency" : code, code));
if (localSelect && currencies.includes(params.get("currency")))
  localSelect.value = params.get("currency");
function quoteTime() {
  return (
    (historical ? "Saved rate" : "Market rate") +
    " · " +
    new Date(rates.last_updated_at * 1000).toISOString().slice(0, 16).replace("T", " ") +
    " UTC"
  );
}
function equivalents(value) {
  const codes = ["USD", "NGN"];
  if (localSelect && localSelect.value !== "NGN") codes.push(localSelect.value);
  return codes
    .map((code) => {
      const amount = Number(value) * rates[code.toLowerCase()];
      const price = new Intl.NumberFormat("en-NG", {
        style: "currency",
        currency: code,
        currencyDisplay: "narrowSymbol",
        minimumFractionDigits: 2,
        maximumFractionDigits: 2,
      }).format(amount > 0 && amount < 0.01 ? 0.01 : amount);
      return (amount > 0 && amount < 0.01 ? "< " : "") + price + " " + code;
    })
    .join("  ·  ");
}
function showEstimate() {
  document.querySelectorAll("[data-xlm]").forEach((el) => {
    el.textContent = "Est. " + equivalents(el.dataset.xlm);
    el.title = "CoinGecko · " + quoteTime() + ". Test XLM has no cash value.";
  });
  document.querySelectorAll("[data-rate]").forEach((el) => (el.textContent = quoteTime()));
  if (!localSelect) return;
  const amount = document.getElementById("estimate-amount");
  const number = amount
    ? amount.value
    : document.getElementById("c-total").textContent.split(" ")[0];
  const valid = /^\d{1,12}(?:\.\d{1,7})?$/.test(number) && Number(number) > 0;
  document.getElementById("estimate").textContent = valid
    ? "Est. " + equivalents(number)
    : "Use a positive amount with up to 12 digits and 7 decimals";
  document.getElementById("quote-time").textContent = quoteTime();
  if (amount) {
    const cta = document.getElementById("continue");
    cta.disabled = !valid;
    cta.onclick = () => {
      if (valid)
        location.href =
          "app/?amount=" +
          encodeURIComponent(number) +
          "&currency=" +
          localSelect.value +
          "#create";
    };
  }
}
localSelect?.addEventListener("change", showEstimate);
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
