const $ = (id) => document.getElementById(id);
const CONTRACT = "CDLFVIZ2VNPSH4RTAEFPITA3XJWSPPEGEJVSZ2MFEZBUWLMN6YUIFBBC";
const NATIVE_SAC = "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC";
const RPC = "https://soroban-testnet.stellar.org";
const READ_SOURCE = "GDZBBNC765LJB5CFVP2MED2IZTL4XLHGYRD2J2PVLECIHREWELGGT2EH";
const server = new StellarSdk.rpc.Server(RPC);
const esc = (v) =>
  String(v).replace(
    /[&<>\"']/g,
    (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c],
  );
const hex = (b) => [...new Uint8Array(b)].map((x) => x.toString(16).padStart(2, "0")).join("");
const fmt = (raw) => {
  const v = BigInt(raw);
  return `${v / 10000000n}.${String(v % 10000000n).padStart(7, "0")}`;
};
const norm = (v) =>
  Array.isArray(v) ? v[0] : v && typeof v === "object" && "tag" in v ? v.tag : v;

let wallet = null;
let busy = false;
let agreement = null;
const f = window.freighterApi;
const network = StellarSdk.Networks.TESTNET;
const initial = "Preview transactions here or connect Freighter to sign on Stellar testnet.";
function status(message, error = false) {
  $("status").className = error ? "bad" : "";
  $("status").textContent = message;
}
function resetOutput() {
  $("c-out").replaceChildren();
  $("a-out").replaceChildren();
}
function walletUI() {
  $("connect").textContent = wallet ? "Disconnect" : "Connect Freighter";
  $("wallet-action").textContent = wallet ? "Disconnect wallet" : "Connect Freighter";
  $("wallet-state").textContent = wallet
    ? wallet.slice(0, 6) + "…" + wallet.slice(-4)
    : "Disconnected";
  $("wallet-state").title = wallet || "";
  $("review-connect").hidden = !!wallet;
  $("c-submit").className = wallet ? "cta" : "inline";
  $("c-submit").textContent = wallet
    ? "Secure payment in Freighter"
    : "Preview unsigned transaction";
  $("a-submit").textContent = wallet ? "Review in Freighter" : "Preview transaction";
  resetOutput();
}
async function checkNetwork() {
  const result = await f.getNetwork();
  if (result.error || result.networkPassphrase !== network)
    throw Error("Switch Freighter to Stellar Testnet and reconnect.");
}
function lock(locked) {
  busy = locked;
  for (const control of document.querySelectorAll(
    "#connect,#wallet-action,.workspace input,.workspace textarea,.workspace select,.workspace button:not(#refresh)",
  ))
    control.disabled = locked;
}
$("review-connect").onclick =
  $("wallet-action").onclick =
  $("connect").onclick =
    async () => {
      if (busy) return;
      if (wallet) {
        wallet = null;
        walletUI();
        status(initial);
        return;
      }
      try {
        lock(true);
        status("Checking for Freighter…");
        if (!f || !(await f.isConnected()).isConnected)
          throw Error(
            "Install the Freighter extension, select Testnet and try again. Unsigned previews are still available.",
          );
        const result = await f.requestAccess();
        if (result.error || !StellarSdk.StrKey.isValidEd25519PublicKey(result.address))
          throw Error(result.error?.message || "Wallet access was declined.");
        await checkNetwork();
        wallet = result.address;
        walletUI();
        status("Connected to Stellar testnet. Check each transaction in Freighter before signing.");
      } catch (error) {
        status(error.message, true);
        $("status").scrollIntoView({ block: "nearest" });
      } finally {
        lock(false);
      }
    };
walletUI();
const actions = {
  proof: ["Worker · Submit the fingerprint of the agreed file or text.", "Deliverable text"],
  checkpoint: ["Worker · Record progress without releasing funds.", "Checkpoint text"],
  release: ["Anyone can trigger payment of every proven milestone to the worker."],
  refund: ["Anyone can return expired, open payments to the payer."],
  dispute: ["Payer or worker · Dispute an open milestone with a named referee.", "Evidence text"],
  timeout: [
    "Anyone · Split a disputed payment equally seven days after the dispute opened. An odd stroop goes to the payer.",
  ],
  resolve: ["Referee · Divide the disputed milestone between the worker and payer.", "Ruling text"],
};
function operation() {
  const key = $("operation").value;
  const [desc, label] = actions[key];
  $("role").textContent = desc;
  $("text-label").textContent = label || "";
  $("a-text").value = "";
  $("a-file").value = "";
  $("proof-file").hidden = key !== "proof";
  $("a-text").placeholder = label || "";
  $("text-wrap").hidden = !label;
  $("ms-wrap").hidden = !["proof", "dispute", "resolve", "timeout"].includes(key);
  $("share").hidden = key !== "resolve";
  $("a-out").replaceChildren();
}
$("operation").onchange = operation;
operation();
function tab(focus = true) {
  if (location.hash === "#review" && !agreement) history.replaceState(null, "", "#create");
  const route =
    location.hash.slice(1) ||
    (new URLSearchParams(location.search).has("amount") ? "create" : "start");
  const reviewing = route === "review" && agreement !== null;
  const selected =
    route === "review"
      ? "create"
      : route === "receive"
        ? "manage"
        : ["create", "manage", "activity", "explore"].includes(route)
          ? route
          : "start";
  const intro = selected === "start" || selected === "explore";
  $("start").hidden = selected !== "start";
  $("explore").hidden = selected !== "explore";
  $("workspace").hidden = intro;
  $("restart").hidden = selected !== "explore";
  $("agreement").hidden = !reviewing;
  $("connect").hidden = !reviewing && selected !== "manage";
  $("wallet-tools").hidden = !reviewing && selected !== "manage";
  $("setup-help").hidden = reviewing || selected !== "create";
  if (route === "receive" && $("operation").value !== "proof") {
    $("operation").value = "proof";
    operation();
  }
  $("task").textContent =
    selected === "activity"
      ? "Payment activity"
      : selected === "manage"
        ? "Manage a payment"
        : reviewing
          ? "Review your agreement"
          : "Let’s set up the agreement.";
  document.querySelectorAll("[data-tab]").forEach((b) => {
    const active = b.dataset.tab === selected;
    b.setAttribute("aria-pressed", String(active));
    $(b.dataset.tab).hidden = !active || reviewing;
  });
  if (selected === "activity" && !$("explorer").hasChildNodes()) refresh();
  if (focus) {
    (intro ? $(selected).querySelector("h1") : $("task")).focus({ preventScroll: true });
    window.scrollTo({ top: 0, behavior: "instant" });
  }
}
document.querySelectorAll("[data-tab]").forEach(
  (b) =>
    (b.onclick = () => {
      location.hash = b.dataset.tab;
    }),
);
window.addEventListener("hashchange", () => tab());
$("create").oninput = () => {
  agreement = null;
  $("form-error").replaceChildren();
  $("c-out").replaceChildren();
};
$("manage").oninput = () => {
  $("a-out").replaceChildren();
};
async function digest(bytes) {
  return new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
}
function sha256(text) {
  return digest(new TextEncoder().encode(text));
}
async function buildTx(source, method, args) {
  const account = await server.getAccount(source);
  return new StellarSdk.TransactionBuilder(account, {
    fee: "100000",
    networkPassphrase: StellarSdk.Networks.TESTNET,
  })
    .addOperation(new StellarSdk.Contract(CONTRACT).call(method, ...args))
    .setTimeout(300)
    .build();
}
async function submit(out, method, args) {
  try {
    if (!wallet) {
      // unsigned preview fallback, source = read account placeholder labelled clearly
      const tx = new StellarSdk.TransactionBuilder(new StellarSdk.Account(READ_SOURCE, "0"), {
        fee: "100000",
        networkPassphrase: network,
      })
        .addOperation(new StellarSdk.Contract(CONTRACT).call(method, ...args))
        .setTimeout(300)
        .build();
      out.innerHTML = `<div class="banner warn"><strong>Unsigned preview — nothing signed or sent.</strong> Connect Freighter to submit. Placeholder source and sequence for review only.</div><pre>${esc(tx.toXDR())}</pre>`;
      return;
    }
    out.innerHTML = "<div class='banner'>Simulating…</div>";
    await checkNetwork();
    const current = await f.getAddress();
    if (current.error || current.address !== wallet)
      throw Error("The wallet account changed. Disconnect and reconnect.");
    if (!["create_milestone_latch", "create_with_terms"].includes(method)) {
      const id = StellarSdk.scValToNative(
        args[["release", "refund", "timeout_dispute"].includes(method) ? 0 : 1],
      );
      const target = await readContract(
        server,
        CONTRACT,
        await server.getAccount(READ_SOURCE),
        "get_latch",
        u64(id),
      );
      if (!target || String(target.token) !== NATIVE_SAC)
        throw Error("Select a funded native XLM escrow on this testnet contract.");
    }
    let tx = await buildTx(wallet, method, args);
    tx = await server.prepareTransaction(tx);
    out.innerHTML =
      "<div class='banner warn'><strong>Review in Freighter</strong> — testnet only. Waiting for your signature…</div>";
    await checkNetwork();
    const signed = await f.signTransaction(tx.toXDR(), {
      networkPassphrase: StellarSdk.Networks.TESTNET,
      address: wallet,
    });
    if (signed.error || !signed.signedTxXdr)
      throw Error(signed.error?.message || "Signing cancelled.");
    const signedXdr = signed.signedTxXdr;
    const reviewed = StellarSdk.TransactionBuilder.fromXDR(signedXdr, network);
    if (hex(reviewed.hash()) !== hex(tx.hash()) || !reviewed.signatures.length)
      throw Error("Expected a signed copy of the reviewed transaction.");
    const send = await server.sendTransaction(reviewed);
    if (!["PENDING", "DUPLICATE"].includes(send.status))
      throw new Error("RPC rejected: " + JSON.stringify(send.errorResult || send));
    out.innerHTML =
      "<div class='banner'>Submitted <span class='mono'>" +
      esc(send.hash) +
      "</span> — waiting for confirmation…</div>";
    for (let i = 0; i < 30; i++) {
      await new Promise((r) => setTimeout(r, 2000));
      const got = await server.getTransaction(send.hash);
      if (got.status === "SUCCESS") {
        const message = {
          create_with_terms: "Payment secured",
          create_milestone_latch: "Payment secured",
          submit_proof: "Proof matches agreement",
          submit_checkpoint: "Progress recorded",
          release: "Payment released",
          refund: "Payment returned",
          raise_dispute: "Dispute opened",
          resolve_dispute: "Dispute settled",
          timeout_dispute: "Default split applied",
        }[method];
        out.innerHTML = `<div class="banner ok"><strong>${esc(message)} on testnet.</strong> Transaction <a href="https://stellar.expert/explorer/testnet/tx/${esc(send.hash)}">${esc(send.hash.slice(0, 12))}…</a></div>`;
        refresh();
        return;
      }
      if (got.status === "FAILED") throw new Error("Transaction failed on-chain: " + send.hash);
    }
    out.innerHTML =
      "<div class='banner warn'>Submitted but not confirmed yet: <span class='mono'>" +
      esc(send.hash) +
      "</span></div>";
  } catch (e) {
    out.innerHTML =
      "<div class='banner bad'><strong>Couldn’t confirm this transaction.</strong> " +
      esc(e.message) +
      "</div>";
  }
}
const addr = (a) => StellarSdk.nativeToScVal(a, { type: "address" });
const u64 = (n) => StellarSdk.nativeToScVal(BigInt(n), { type: "u64" });
const u32 = (n) => StellarSdk.nativeToScVal(Number(n), { type: "u32" });
const parseXlm = (s) => {
  const m = /^(\d+)(?:\.(\d{1,7}))?$/.exec(String(s).trim());
  if (!m) throw new Error("Enter an XLM amount with up to seven decimal places.");
  return BigInt(m[1]) * 10000000n + BigInt((m[2] || "").padEnd(7, "0"));
};

function total() {
  agreement = null;
  try {
    const sum = Array.from(document.querySelectorAll(".ms-amt")).reduce(
      (t, x) => t + parseXlm(x.value),
      0n,
    );
    $("c-total").textContent = fmt(sum).replace(/0+$/, "").replace(/\.$/, "") + " XLM";
  } catch {
    $("c-total").textContent = "—";
  }
  for (const el of document.querySelectorAll(".amt-label")) {
    const note = el.querySelector(".estimate-note");
    const value = el.querySelector("input").value.trim();
    if (/^\d{1,12}(?:\.\d{1,7})?$/.test(value)) note.dataset.xlm = value;
    else {
      delete note.dataset.xlm;
      note.textContent = "";
    }
  }
  $("estimate-label").hidden = $("milestones").childElementCount === 1;
  if (window.showEstimate) window.showEstimate();
  $("add-ms").hidden = $("milestones").childElementCount >= 10;
  $("c-out").replaceChildren();
}
function numberRows() {
  document.querySelectorAll(".ms-group").forEach((row, i) => {
    row.querySelector("strong").textContent = "Milestone " + (i + 1);
    row.querySelector("button").hidden = i === 0;
    row.querySelector(".ms-heading").hidden = $("milestones").childElementCount === 1;
  });
  total();
}
function addMs() {
  if ($("milestones").childElementCount >= 10) return;
  const d = document.createElement("div");
  d.className = "ms-group";
  d.innerHTML = `<div class="ms-heading"><strong></strong><button type="button">Remove</button></div>
 <div class="two"><label class="amt-label">Amount (XLM)<input class="ms-amt" inputmode="decimal" value="1"><span class="estimate-note"></span></label>
 <label>Days to submit proof<input class="ms-days" type="number" min="1" value="7"></label></div>
 <label>How did you agree on the file?<select class="ms-mode">
 <option value="outer">I reviewed a preview</option>
 <option value="file">I have the exact file</option>
 <option value="text">I have the exact text</option></select></label>
 <label class="text-mode"><span class="ms-label">Paste the worker’s commitment</span><input class="ms-del" autocomplete="off" placeholder="64 characters from the worker"></label>
 <label class="file-mode" hidden>Exact agreed file<input class="ms-file" type="file"></label>
 <small class="helper"><a href="../ui/#file-check">Get a file commitment ↗</a>　Check the preview first. Start small.</small>`;
  if (!$("milestones").childElementCount) {
    const amount = new URLSearchParams(location.search).get("amount");
    const input = d.querySelector(".ms-amt");
    input.value = amount === null ? "20" : /^\d{1,12}(?:\.\d{1,7})?$/.test(amount) ? amount : "";
    const holder = document.createElement("div");
    holder.className = "amount-box";
    input.setAttribute("aria-label", "Amount to lock in XLM");
    holder.append(input);
    holder.insertAdjacentHTML("beforeend", "<span>XLM</span>");
    $("amount-field").append(holder);
    d.querySelector(".amt-label").remove();
  }
  d.querySelector(".ms-mode").onchange = (event) => {
    const text = event.target.value === "text";
    d.querySelector(".file-mode").hidden = event.target.value !== "file";
    d.querySelector(".text-mode").hidden = event.target.value === "file";
    d.querySelector(".helper").hidden = event.target.value !== "outer";
    d.querySelector(".ms-file").value = "";
    const input = d.querySelector(".ms-del");
    input.value = "";
    input.placeholder = text ? "Exact text to hash twice locally" : "64 hexadecimal characters";
    d.querySelector(".ms-label").textContent = text
      ? "Deliverable text"
      : "Public commitment · SHA-256 of the file hash";
  };
  $("milestones").appendChild(d);
  d.querySelector("button").onclick = () => {
    d.remove();
    numberRows();
  };
  (d.querySelector(".ms-amt") || document.querySelector("#amount-field input")).oninput = total;
  numberRows();
}
$("add-ms").onclick = addMs;
addMs();
$("review").onclick = async () => {
  const out = $("form-error");
  out.replaceChildren();
  $("c-out").replaceChildren();
  agreement = null;
  try {
    lock(true);
    const worker = $("c-worker").value.trim(),
      arb = $("c-arbiter").value.trim();
    if (!StellarSdk.StrKey.isValidEd25519PublicKey(worker))
      throw new Error("Enter the worker’s full Stellar address starting with G.");
    if (arb && !StellarSdk.StrKey.isValidEd25519PublicKey(arb))
      throw new Error("Enter a valid referee address starting with G or leave it blank.");
    if (arb && arb === worker) throw Error("Choose a referee other than the worker.");
    const specs = [];
    const rows = [];
    const start = Math.floor(Date.now() / 1000);
    let lastDeadline = 0;
    for (const el of document.querySelectorAll(".ms-group")) {
      const amount = parseXlm(
        (el.querySelector(".ms-amt") || document.querySelector("#amount-field input")).value,
      );
      if (amount <= 0n) throw new Error("Enter an amount greater than zero.");
      const value = el.querySelector(".ms-del").value;
      const isText = el.querySelector(".ms-mode").value === "text";
      const isFile = el.querySelector(".ms-mode").value === "file";
      const file = el.querySelector(".ms-file").files[0];
      if (isFile && !file) throw Error("Choose the agreed file.");
      if (!isFile && !value.trim())
        throw Error("Provide a commitment or text for every milestone.");
      if (!isFile && !isText && !/^[0-9a-f]{64}$/i.test(value.trim()))
        throw Error("A public commitment must contain 64 hexadecimal characters.");
      const commitment = isFile
        ? await digest(await digest(await file.arrayBuffer()))
        : isText
          ? await digest(await sha256(value))
          : Uint8Array.from(value.trim().match(/../g), (pair) => parseInt(pair, 16));
      if (
        specs.some(
          (spec) => hex(StellarSdk.scValToNative(spec).proof_commitment) === hex(commitment),
        )
      )
        throw Error("Use a distinct commitment for each milestone. A reveal can be reused.");
      const days = Number(el.querySelector(".ms-days").value);
      if (!Number.isSafeInteger(days) || days < 1)
        throw new Error("Use a whole number of days, starting at one.");
      const deadline = BigInt(start + days * 86400);
      if (deadline < lastDeadline)
        throw Error("Each deadline must be on or after the previous one.");
      lastDeadline = deadline;
      const date = new Date(Number(deadline) * 1000);
      if (!Number.isFinite(date.getTime())) throw Error("Choose a shorter deadline.");
      const units = fmt(amount).replace(/\.?0+$/, "");
      const source = isFile ? file.name : isText ? "Exact text" : "Worker’s file commitment";
      rows.push(`<div class="review-item">
       ${$("milestones").childElementCount > 1 ? `<strong>${units} XLM</strong><span class="estimate-note" data-xlm="${units}"></span>` : ""}
       <div>${esc(source)} · Due ${date.toISOString().slice(0, 19).replace("T", " ")} UTC</div>
       <details><summary>Proof details</summary>${isText ? "<pre>" + esc(value) + "</pre>" : ""}
       File commitment <code>${hex(commitment)}</code></details></div>`);
      specs.push(
        StellarSdk.xdr.ScVal.scvMap([
          new StellarSdk.xdr.ScMapEntry({
            key: StellarSdk.nativeToScVal("amount", { type: "symbol" }),
            val: StellarSdk.nativeToScVal(amount, { type: "i128" }),
          }),
          new StellarSdk.xdr.ScMapEntry({
            key: StellarSdk.nativeToScVal("deadline", { type: "symbol" }),
            val: StellarSdk.nativeToScVal(deadline, { type: "u64" }),
          }),
          new StellarSdk.xdr.ScMapEntry({
            key: StellarSdk.nativeToScVal("proof_commitment", { type: "symbol" }),
            val: StellarSdk.nativeToScVal(commitment, { type: "bytes" }),
          }),
        ]),
      );
    }
    const args = [
      addr(worker),
      addr(NATIVE_SAC),
      StellarSdk.xdr.ScVal.scvVec(specs),
      arb ? addr(arb) : StellarSdk.xdr.ScVal.scvVoid(),
    ];
    const terms = $("terms").value;
    if (terms.trim()) args.push(StellarSdk.nativeToScVal(await sha256(terms), { type: "bytes" }));
    // Keep the exact arguments, including UTC deadlines, between review and wallet connection.
    agreement = {
      method: terms.trim() ? "create_with_terms" : "create_milestone_latch",
      args,
      worker,
      arb,
      expires: StellarSdk.scValToNative(specs[0]).deadline,
    };
    const description = $("delivery").value.trim();
    $("summary-body").innerHTML = `
      <div class="due"><strong>${esc($("c-total").textContent)}</strong>
      <span class="estimate-note" data-xlm="${esc($("c-total").textContent.split(" ")[0])}"></span>
      <small>CoinGecko · <span data-rate></span></small></div>
      <dl><dt>Pay to</dt><dd><code>${esc(worker)}</code></dd>
      <dt>Delivery</dt><dd>${description ? esc(description) + " · Local label" : "Agreed work"}
      ${rows.join("")}</dd>
      ${terms.trim() ? "<dt>Job terms</dt><dd class='terms-copy'>" + esc(terms) + "</dd>" : ""}
      <dt>Payment rule</dt><dd>When the worker reveals the matching fingerprint, anyone can release payment. This closes disputes. Check the actual file separately.</dd>
      <dt>Missed deadline</dt><dd>Anyone can return an expired, open payment to you.</dd>
      <dt>Disputes</dt><dd>${arb ? "Either party can dispute an open milestone by its deadline. After seven days without a ruling, anyone can trigger a 50/50 split. You receive any odd stroop.<br>Referee <code>" + esc(arb) + "</code>" : "No referee selected. Neither side can open a dispute."}</dd></dl>`;
    showEstimate();
    location.hash = "review";
  } catch (e) {
    out.innerHTML = "<div class='banner bad'><strong>" + esc(e.message) + "</strong></div>";
  } finally {
    lock(false);
  }
};
$("c-submit").onclick = async () => {
  const out = $("c-out");
  if (!agreement || busy || $("agreement").hidden) return;
  try {
    lock(true);
    if (wallet === agreement.worker || wallet === agreement.arb)
      throw Error("The payer, worker and referee must have separate accounts.");
    if (agreement.expires <= Math.floor(Date.now() / 1000))
      throw Error("The deadline has passed. Edit your agreement and review it again.");
    await submit(out, agreement.method, [addr(wallet || READ_SOURCE), ...agreement.args]);
  } catch (e) {
    out.innerHTML = "<div class='banner bad'>" + esc(e.message) + "</div>";
  } finally {
    lock(false);
  }
};
$("a-submit").onclick = async () => {
  const out = $("a-out");
  try {
    const latch = BigInt($("a-latch").value),
      ms = $("ms-wrap").hidden ? 0 : Number($("a-ms").value),
      act = $("operation").value;
    lock(true);
    if (!$("a-latch").value || latch < 0n || latch > 18446744073709551615n)
      throw Error("Enter a valid job ID.");
    if (!$("ms-wrap").hidden && (!$("a-ms").value || !Number.isInteger(ms) || ms < 0 || ms > 9))
      throw Error("Milestone index must be 0–9.");
    const file = act === "proof" && $("a-file").files[0];
    if (file && $("a-text").value) throw Error("Choose a file or enter text, never both.");
    if (!file && !$("text-wrap").hidden && !$("a-text").value.trim())
      throw Error("Enter the required text.");
    if (act === "resolve" && (!/^\d+$/.test($("a-bps").value) || Number($("a-bps").value) > 10000))
      throw Error("Enter a worker share between 0 and 10000.");
    const hash = file ? await digest(await file.arrayBuffer()) : await sha256($("a-text").value);
    const me = wallet || READ_SOURCE;
    const map = {
      proof: [
        "submit_proof",
        [addr(me), u64(latch), u32(ms), StellarSdk.nativeToScVal(hash, { type: "bytes" })],
      ],
      checkpoint: [
        "submit_checkpoint",
        [addr(me), u64(latch), StellarSdk.nativeToScVal(hash, { type: "bytes" })],
      ],
      timeout: ["timeout_dispute", [u64(latch), u32(ms)]],
      release: ["release", [u64(latch)]],
      refund: ["refund", [u64(latch)]],
      dispute: [
        "raise_dispute",
        [addr(me), u64(latch), u32(ms), StellarSdk.nativeToScVal(hash, { type: "bytes" })],
      ],
      resolve: [
        "resolve_dispute",
        [
          addr(me),
          u64(latch),
          u32(ms),
          u32(act === "resolve" ? Number($("a-bps").value) : 0),
          StellarSdk.nativeToScVal(hash, { type: "bytes" }),
        ],
      ],
    };
    await submit(out, ...map[act]);
  } catch (e) {
    out.innerHTML = "<div class='banner bad'><strong>" + esc(e.message) + "</strong></div>";
  } finally {
    lock(false);
  }
};
// explorer + chain verify (read-only)
async function refresh() {
  if ($("refresh").disabled) return;
  $("refresh").disabled = true;
  const out = $("explorer");
  out.innerHTML = "<p class='mut'>Checking payments and receipts on Stellar testnet…</p>";
  try {
    const account = await readWithRetry(() => server.getAccount(READ_SOURCE));
    const callView = (method, ...args) => readContract(server, CONTRACT, account, method, ...args);
    const lc = Number(await callView("latch_count")),
      rc = Number(await callView("receipt_count"));
    if (lc > 10000 || rc > 10000) throw Error("Too many entries to verify in browser.");
    const head = hex(await callView("head_hash"));
    const events = [];
    let prev = new Uint8Array(32),
      chainOk = true;
    const KIND = { Checkpoint: 0, Proof: 1, Dispute: 2, Resolution: 3, Timeout: 4 };
    const latches = [];
    for (let i = 0; i < lc; i++) latches.push(await callView("get_latch", u64(i)));
    for (let i = 0; i < rc; i++) {
      const r = await callView("get_receipt", u64(i));
      if (norm(r.kind) === "Proof") {
        const milestone = latches[Number(r.latch_id)]?.milestones[r.milestone_index];
        if (
          !milestone ||
          hex(await digest(new Uint8Array(r.hash))) !== hex(milestone.proof_commitment)
        )
          chainOk = false;
      }
      // recompute link: SHA256(prev||latch_be64||kind||ms_be32|FFFFFFFF||bps_be32|FFFFFFFF||hash||ts_be64)
      const buf = new Uint8Array(32 + 8 + 1 + 4 + 4 + 32 + 8);
      let o = 0;
      buf.set(prev, o);
      o += 32;
      const dv = new DataView(buf.buffer);
      dv.setBigUint64(o, BigInt(r.latch_id));
      o += 8;
      buf[o++] = KIND[norm(r.kind)];
      dv.setUint32(o, r.milestone_index == null ? 0xffffffff : Number(r.milestone_index));
      o += 4;
      dv.setUint32(o, r.worker_bps == null ? 0xffffffff : Number(r.worker_bps));
      o += 4;
      buf.set(new Uint8Array(r.hash), o);
      o += 32;
      dv.setBigUint64(o, BigInt(r.timestamp));
      const calc = hex(await crypto.subtle.digest("SHA-256", buf));
      if (
        BigInt(r.index) !== BigInt(i) ||
        !(norm(r.kind) in KIND) ||
        calc !== hex(r.receipt_hash) ||
        hex(r.prev_hash) !== hex(prev)
      )
        chainOk = false;
      prev = new Uint8Array(r.receipt_hash);
      events.push({ index: i, job: r.latch_id, kind: norm(r.kind), time: r.timestamp });
    }
    if (hex(prev) !== head) chainOk = false;
    const rows = events
      .reverse()
      .map(({ index, job, kind, time }) => {
        const label = esc(receiptEvent(kind));
        const subject =
          chainOk && kind === "Proof" ? `<a href="../ui/?receipt=${index}">${label} ↗</a>` : label;
        return `<li>${subject}<small>Job ${esc(job)} · Receipt #${index} · ${esc(new Date(Number(time) * 1000).toUTCString())}</small></li>`;
      })
      .join("");
    let latchRows = "";
    for (let i = 0; i < lc; i++) {
      const l = latches[i];
      const ms = l.milestones
        .map((m, j) => {
          const units = fmt(m.amount).replace(/\.?0+$/, "");
          const amount =
            String(l.token) === NATIVE_SAC
              ? `${units} XLM<span class="estimate-note" data-xlm="${units}"></span>`
              : esc(String(m.amount)) + " raw units · " + esc(String(l.token));
          return `<div class="activity-row"><div>${l.milestones.length > 1 ? "Milestone " + j + " · " : ""}${amount}</div>
        <strong>${esc(paymentStatus(norm(m.status), m.deadline))}</strong></div>`;
        })
        .join("");
      latchRows =
        `<article class="activity-job"><div>Job ${i} · <span class="mono">${esc(String(l.funder).slice(0, 6))}… → ${esc(String(l.worker).slice(0, 6))}…</span></div>${ms}</article>` +
        latchRows;
    }
    out.innerHTML = `<div class="banner ${chainOk ? "ok" : "bad"}"><strong>${chainOk ? "Chain integrity verified" : "Receipt chain mismatch"}</strong> · ${rc} receipts · ${lc} jobs</div>
    <h3>Payments</h3><small>CoinGecko · <span data-rate></span>. Test XLM has no cash value.</small>${latchRows}
    <h3>Latest activity</h3><ol class="events">${rows}</ol><details><summary>Technical details</summary><p>Chain head <code>${esc(head)}</code></p><a class="inline" href="../ui/">Inspect all receipts ↗</a></details>`;
    showEstimate();
  } catch (e) {
    out.innerHTML =
      "<div class='banner bad'><strong>Couldn’t load payments.</strong> " +
      esc(e.message) +
      "</div>";
  } finally {
    $("refresh").disabled = false;
  }
}
$("refresh").onclick = refresh;
tab(false);
